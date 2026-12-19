//! Hears of a minimize before Windows hides the window (issue #249), through
//! `muelle_hook.dll` (`crates/muelle-hook`), installed next to `muelle.exe`.
//!
//! With the genie on, a window vanishes the instant it minimizes, and the
//! minimize event only comes afterwards: until the stand-in shows, the
//! desktop flashes through. Readying everything ahead (`flight::stand_in`)
//! shortened that gap to about 1.5 ms, still long enough for a refresh on
//! 120-240 Hz displays. The hook closes it: the minimizing program asks the
//! dock first, and waits for the stand-in to reach the screen
//! (`App::on_pre_minimize`).
//!
//! What it costs:
//!
//! - Windows loads the 12 KB DLL into the programs on the desktop, so it is
//!   installed only while the genie is on, and taken out when it goes off or
//!   the dock quits. Programs let go of it when they next handle a message,
//!   which the dock prompts; the installer moves aside a copy still in use
//!   before replacing it.
//! - A minimize waits for the dock: a few milliseconds, at most 150.
//! - 32-bit programs run the hook in the dock, on the thread that installed
//!   it, while they wait. That is a thread of its own, idle in its message
//!   loop, so a busy dock never holds up their other window events.
//!
//! Elevated programs are not hooked, and a missing DLL (a development
//! build) leaves only the minimize event: those minimizes still fly, from the
//! stand-in readied ahead.

use std::{
    cell::RefCell,
    sync::{OnceLock, mpsc},
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::{FreeLibrary, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            Threading::GetCurrentThreadId,
        },
        UI::WindowsAndMessaging::{
            GetMessageW, HHOOK, HOOKPROC, HWND_BROADCAST, MSG, PM_NOREMOVE, PeekMessageW,
            PostMessageW, PostThreadMessageW, RegisterWindowMessageW, SetWindowsHookExW,
            UnhookWindowsHookEx, WH_CBT, WM_NULL, WM_QUIT, WM_USER,
        },
    },
    core::{HSTRING, s, w},
};

const DLL: &str = "muelle_hook.dll";

/// The message `muelle_cbt_proc` sends the dock's window: `wParam` is the
/// window about to minimize.
pub fn message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: Registers a constant name.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Muelle.PreMinimize")) })
}

struct Hook {
    thread: u32,
    worker: JoinHandle<()>,
}

thread_local! {
    /// Owned by the dock's UI thread.
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
}

/// Installs the hook, or takes it out. Cheap to repeat.
pub fn set_enabled(on: bool) {
    HOOK.with(|hook| {
        let mut hook = hook.borrow_mut();
        if on && hook.is_none() {
            // Registered before any program can send it.
            message();
            *hook = start();
        } else if !on && let Some(running) = hook.take() {
            // SAFETY: Posts to a thread with a message queue (made before `start` returned).
            unsafe {
                let _ = PostThreadMessageW(running.thread, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            // Unhooking and posting a broadcast do not block.
            let _ = running.worker.join();
        }
    });
}

fn start() -> Option<Hook> {
    let path = std::env::current_exe().ok()?.with_file_name(DLL);
    if !path.is_file() {
        muelle_shell::log::line("genio: falta muelle_hook.dll; solo el evento de minimizar");
        return None;
    }
    let (sender, started) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("muelle-minimize-hook".into())
        .spawn(move || run(&path, &sender))
        .ok()?;
    match started.recv() {
        Ok(Some(thread)) => Some(Hook { thread, worker }),
        _ => {
            let _ = worker.join();
            None
        }
    }
}

/// The hook's thread: installs it, then waits in its message loop (where
/// 32-bit programs' calls arrive) until told to quit.
fn run(path: &std::path::Path, started: &mpsc::Sender<Option<u32>>) {
    // SAFETY: The library and hook are this thread's, released below; the
    // procedure has the `HOOKPROC` signature (`crates/muelle-hook`).
    unsafe {
        let mut msg = MSG::default();
        // Makes the queue `set_enabled` posts to.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let Ok(library) = LoadLibraryW(&HSTRING::from(path.as_os_str())) else {
            muelle_shell::log::line("genio: no se pudo cargar muelle_hook.dll");
            let _ = started.send(None);
            return;
        };
        let hook = GetProcAddress(library, s!("muelle_cbt_proc")).and_then(|procedure| {
            let procedure: HOOKPROC = Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
            >(procedure));
            SetWindowsHookExW(WH_CBT, procedure, Some(library.into()), 0).ok()
        });
        let Some(hook) = hook else {
            muelle_shell::log::line("genio: no se pudo instalar el gancho de minimizar");
            let _ = FreeLibrary(library);
            let _ = started.send(None);
            return;
        };
        muelle_shell::log::line("genio: gancho de minimizar activo");
        let _ = started.send(Some(GetCurrentThreadId()));
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        stop(hook);
        let _ = FreeLibrary(library);
    }
}

/// Takes the hook out, and prompts every program that loaded the DLL to let
/// go of it now: Windows unloads it when they next handle a message.
fn stop(hook: HHOOK) {
    // SAFETY: Our own hook, removed once; the broadcast is posted, never awaited.
    unsafe {
        let _ = UnhookWindowsHookEx(hook);
        let _ = PostMessageW(Some(HWND_BROADCAST), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
