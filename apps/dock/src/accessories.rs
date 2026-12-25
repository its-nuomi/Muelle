//! Event-driven accessory reader. Slow Windows providers live in a disposable
//! process; the menu bar only reads an immutable cached snapshot.

#[cfg(test)]
mod tests;
mod usb;
mod visibility;
mod worker;

use std::{
    env,
    io::{BufRead, BufReader, Read},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use crate::worker_job::WorkerJob;
use anyhow::{Context, Result, bail, ensure};
use muelle_shell::accessories::{Snapshot, State};
use serde::{Deserialize, Serialize};
use windows::Win32::{
    Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WPARAM},
    System::Threading::{RegisterWaitForSingleObject, UnregisterWaitEx, WT_EXECUTEONLYONCE},
    UI::WindowsAndMessaging::PostMessageW,
};

pub const FLAG: &str = "--accessories-worker";
pub const USB_FLAG: &str = usb::FLAG;
pub fn usb_worker_main() -> Result<()> {
    usb::query_main()
}
const MAX_FRAME: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "event",
    content = "data",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Frame {
    Busy,
    Ready(Snapshot),
    Diagnostic(String),
    Failed(String),
}

// Private protocol diagnostics never contain device paths, names or packets.
// Keep them single-line and bounded before serialization and before logging.
fn diagnostic(message: &str) -> String {
    let text: String = message
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect();
    text[..text.floor_char_boundary(text.len().min(512))].to_owned()
}

pub fn worker_main(visibility: Option<&str>) -> Result<()> {
    if let Err(error) = worker::run(visibility) {
        let _ = worker::emit(&Frame::Failed(diagnostic(&format!("{error:#}"))));
        return Err(error);
    }
    Ok(())
}

struct Shared {
    visibility: visibility::Controller,
    snapshot: Mutex<Arc<Snapshot>>,
    child: Mutex<Option<Child>>,
    alive: AtomicBool,
    timed_out: AtomicBool,
    executable: PathBuf,
    window: isize,
    message: u32,
}

impl Shared {
    fn kill(&self) {
        if let Some(child) = self
            .child
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
        {
            // TerminateProcess initiates termination; never wait on the UI thread.
            let _ = child.kill();
        }
    }
    fn publish(&self, value: Snapshot) {
        let changed = {
            let mut stored = self
                .snapshot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if **stored == value {
                false
            } else {
                *stored = Arc::new(value);
                true
            }
        };
        if changed && self.alive.load(Ordering::Acquire) {
            // SAFETY: Asynchronous scalar notification to the live owner.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.window as *mut _)),
                    self.message,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
    fn failed(&self) {
        let mut previous = (**self
            .snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))
        .clone();
        previous.state = State::Unavailable;
        self.publish(previous);
    }
}

pub struct Monitor {
    shared: Arc<Shared>,
}
impl Monitor {
    pub fn new(window: isize, message: u32, visible: bool) -> Result<Self> {
        Self::start(window, message, env::current_exe()?, visible)
    }
    fn start(window: isize, message: u32, executable: PathBuf, visible: bool) -> Result<Self> {
        let shared = Arc::new(Shared {
            visibility: visibility::Controller::new(visible)?,
            snapshot: Mutex::new(Arc::new(Snapshot::default())),
            child: Mutex::new(None),
            alive: AtomicBool::new(true),
            timed_out: AtomicBool::new(false),
            executable,
            window,
            message,
        });
        let background = shared.clone();
        thread::Builder::new()
            .name("muelle-accessories".into())
            .spawn(move || {
                if background.alive.load(Ordering::Acquire)
                    && let Err(error) = read_worker(&background)
                    && background.alive.load(Ordering::Acquire)
                    && !background.timed_out.load(Ordering::Acquire)
                {
                    muelle_shell::log::line(&format!(
                        "accessory reader failed: {}",
                        diagnostic(&format!("{error:#}"))
                    ));
                }
                background.kill();
                background
                    .child
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take();
                if background.alive.load(Ordering::Acquire) {
                    background.failed();
                }
            })?;
        Ok(Self { shared })
    }
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.shared
            .snapshot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
    pub fn set_visible(&self, visible: bool) {
        self.shared.visibility.set(visible);
    }
    pub fn audio_changed(&self) {
        self.shared.visibility.audio_changed();
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        self.shared.alive.store(false, Ordering::Release);
        self.shared.kill();
    }
}

struct Deadline {
    wait: HANDLE,
    _target: Arc<Shared>,
}
impl Deadline {
    fn arm(shared: Arc<Shared>, process: HANDLE) -> Result<Self> {
        Self::arm_after(shared, process, 5000)
    }
    fn arm_after(shared: Arc<Shared>, process: HANDLE, milliseconds: u32) -> Result<Self> {
        let target = shared;
        let mut wait = HANDLE::default();
        // SAFETY: Child handle and Arc context outlive registration. Revoked
        // on the reader thread before its child handle/context can be released.
        unsafe {
            RegisterWaitForSingleObject(
                &mut wait,
                process,
                Some(expired),
                Some(Arc::as_ptr(&target).cast()),
                milliseconds,
                WT_EXECUTEONLYONCE,
            )?;
        }
        Ok(Self {
            wait,
            _target: target,
        })
    }
}
impl Drop for Deadline {
    fn drop(&mut self) {
        // SAFETY: Wait for a running callback on this background reader only.
        unsafe {
            let _ = UnregisterWaitEx(self.wait, Some(INVALID_HANDLE_VALUE));
        }
    }
}
unsafe extern "system" fn expired(context: *mut std::ffi::c_void, _: bool) {
    // SAFETY: The registered wait owns a reference until Deadline drops.
    let shared = unsafe { &*context.cast::<Shared>() };
    shared.timed_out.store(true, Ordering::Release);
    if shared.alive.load(Ordering::Acquire) {
        muelle_shell::log::line("accessory reader exceeded its response deadline or exited");
        shared.failed();
    }
    shared.kill();
}

fn read_worker(shared: &Arc<Shared>) -> Result<()> {
    let job = WorkerJob::new()?;
    let mut child = Command::new(&shared.executable)
        .arg(FLAG)
        .arg(&shared.visibility.name)
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .context("accessory worker output unavailable")?;
    let process = HANDLE(child.as_raw_handle());
    job.assign(&mut child)?;
    *shared
        .child
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(child);
    if !shared.alive.load(Ordering::Acquire) {
        shared.kill();
        return Ok(());
    }
    let mut deadline = Some(Deadline::arm(shared.clone(), process)?);
    let mut reader = BufReader::new(stdout);
    loop {
        let mut line = Vec::with_capacity(1024);
        let size = (&mut reader)
            .take(MAX_FRAME + 1)
            .read_until(b'\n', &mut line)?;
        ensure!(
            !shared.timed_out.load(Ordering::Acquire),
            "accessory query expired"
        );
        ensure!(
            size != 0 && size as u64 <= MAX_FRAME && line.last() == Some(&b'\n'),
            "invalid accessory frame"
        );
        match serde_json::from_slice::<Frame>(&line)? {
            Frame::Busy => {
                if deadline.is_none() {
                    deadline = Some(Deadline::arm(shared.clone(), process)?);
                }
            }
            Frame::Ready(snapshot) => {
                ensure!(
                    snapshot.state == State::Ready && snapshot.valid(),
                    "invalid accessory snapshot"
                );
                drop(deadline.take());
                // Revoking a wait can finish a timeout callback that raced with
                // the read above. Never resurrect its failed snapshot.
                ensure!(
                    !shared.timed_out.load(Ordering::Acquire),
                    "accessory query expired"
                );
                shared.publish(snapshot);
            }
            Frame::Diagnostic(message) => {
                ensure!(message.len() <= 512, "oversized accessory diagnostic");
                muelle_shell::log::line(&format!("accessories: {}", diagnostic(&message)));
            }
            Frame::Failed(message) => {
                ensure!(message.len() <= 512, "oversized accessory failure");
                bail!("{}", diagnostic(&message));
            }
        }
        if !shared.alive.load(Ordering::Acquire) {
            return Ok(());
        }
    }
}
