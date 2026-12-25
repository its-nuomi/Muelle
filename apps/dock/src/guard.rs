//! Watchdog process: a minimal second `muelle.exe` that waits for the dock to
//! exit (normally, after a failure, or via End Task) and then restores the
//! Windows taskbar. Explicit recovery requests also replace that instance,
//! after a bounded graceful close and restoration of the desktop.

use std::{
    env,
    os::windows::process::CommandExt,
    process::Command,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use muelle_shell::{
    dock_link::DOCK_WINDOW_CLASS, power, system::set_window_transitions, taskbar,
    tracker::WindowTracker,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM},
        System::Diagnostics::Debug::CheckRemoteDebuggerPresent,
        System::Threading::{
            CreateEventW, EVENT_MODIFY_STATE, GetExitCodeProcess, NORMAL_PRIORITY_CLASS,
            OpenEventW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            PROCESS_TERMINATE, SYNCHRONIZATION_SYNCHRONIZE, SetEvent, TerminateProcess,
            WaitForMultipleObjects, WaitForSingleObject,
        },
        UI::WindowsAndMessaging::{
            FindWindowW, GetSystemMetrics, GetWindowThreadProcessId, PostMessageW, SM_SHUTTINGDOWN,
            SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_CLOSE,
        },
    },
    core::{BOOL, HSTRING, Owned},
};

pub const FLAG: &str = "--guard";
/// Short-lived relay that spawns the actual watchdog and exits immediately,
/// breaking the parent-child process tree so Task Manager's "End task" on
/// Muelle does not kill the watchdog along with the dock (issue #169).
pub const LAUNCH_FLAG: &str = "--guard-launch";

/// Starts without a console in its own process group so Ctrl+C in the dock's
/// terminal does not also terminate the watchdog.
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
const HEALTH_INTERVAL_MS: u32 = 5_000;
const PING_TIMEOUT_MS: u32 = 250;
const MISSES_BEFORE_RESTORE: u8 = 4;
/// About a minute in which its window exists but doesn't answer: the dock is
/// replaced, not just covered for. A hung dock keeps its topmost windows, its
/// AppBar reservation and its low-level mouse hook, which lags the mouse
/// system-wide until Windows drops it.
const MISSES_BEFORE_REPLACE: u8 = 12;
/// A hung UI cannot process WM_CLOSE; don't wait long before terminating it.
const HUNG_CLOSE_TIMEOUT_MS: u32 = 1_000;
/// `recovery::can_restart` window for a hang. Longer than device loss's minute,
/// which a hang (itself a minute to detect) would always outlast.
const REPLACE_AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);
const CLOSE_TIMEOUT_MS: u32 = 8_000;

fn recovery_event(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\Muelle.Recover.{pid}"))
}

fn ready_event(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\Muelle.GuardReady.{pid}"))
}

pub struct Channels {
    _restart: Owned<HANDLE>,
    _ready: Owned<HANDLE>,
}

/// Signal the existing guard, even if the UI thread can no longer pump messages.
/// A per-process channel keeps an old guard from restarting a newer instance.
pub fn request_restart(pid: u32) -> Result<()> {
    // SAFETY: The event name is local to this session and contains only a PID.
    unsafe {
        let ready = Owned::new(OpenEventW(
            SYNCHRONIZATION_SYNCHRONIZE,
            false,
            &ready_event(pid),
        )?);
        // Only recovery waits for readiness, never ordinary startup. This also
        // covers device creation failing before the child guard has started.
        anyhow::ensure!(
            WaitForSingleObject(*ready, 2_000) == WAIT_OBJECT_0,
            "el guardián de Muelle no confirmó que esté preparado"
        );
        let event = Owned::new(OpenEventW(EVENT_MODIFY_STATE, false, &recovery_event(pid))?);
        SetEvent(*event)?;
    }
    Ok(())
}

pub fn recover_existing() -> Result<()> {
    // A second launch may arrive before the first has created its HWND. Wait
    // briefly in this disposable process, never in the running dock's UI.
    for _ in 0..10 {
        // SAFETY: Read-only lookup; no messages or pointers cross process boundaries.
        if let Ok(window) = unsafe { FindWindowW(DOCK_WINDOW_CLASS, None) } {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(window, Some(&mut pid));
            }
            request_restart(pid).context("no se pudo recuperar la instancia de Muelle")?;
            muelle_shell::log::line(
                "segunda apertura: se solicita recuperar la instancia existente",
            );
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("Muelle aún está iniciándose o cerrándose; vuelve a abrirlo en unos segundos")
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Fine,
    /// Give the taskbar back while the dock may still recover by itself.
    RestoreTaskbar,
    /// The hang has lasted too long: stop this dock.
    Replace,
}

/// What one health check saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Probe {
    Answered,
    /// No dock window of this process: still starting, or already closing.
    NoWindow,
    /// The window exists and didn't answer in time.
    Hung,
}

#[derive(Default)]
struct Health {
    missed: u8,
    /// Consecutive `Probe::Hung`. Only these replace the dock: a missing
    /// window (a slow start at sign-in) only ever gives the taskbar back.
    hung: u8,
    restored: bool,
    replaced: bool,
}

impl Health {
    fn observe(&mut self, probe: Probe) -> Verdict {
        if probe == Probe::Answered {
            *self = Self::default();
            return Verdict::Fine;
        }
        self.missed = self.missed.saturating_add(1);
        self.hung = if probe == Probe::Hung {
            self.hung.saturating_add(1)
        } else {
            0
        };
        if self.hung >= MISSES_BEFORE_REPLACE && !self.replaced {
            self.replaced = true;
            return Verdict::Replace;
        }
        if self.missed >= MISSES_BEFORE_RESTORE && !self.restored {
            self.restored = true;
            return Verdict::RestoreTaskbar;
        }
        Verdict::Fine
    }
}

/// `recovered`: this dock is itself a replacement (`--recovered`), which the
/// guard needs to keep hang recovery from looping.
pub fn spawn(recovered: bool) -> Result<Channels> {
    // SAFETY: This process owns the event until run_dock finishes; the guard
    // opens its own handle, so it survives UI cleanup and forced termination.
    let event = unsafe {
        Owned::new(CreateEventW(
            None,
            true,
            false,
            &recovery_event(std::process::id()),
        )?)
    };
    let ready = unsafe {
        Owned::new(CreateEventW(
            None,
            true,
            false,
            &ready_event(std::process::id()),
        )?)
    };
    let exe = env::current_exe().context("no se pudo localizar muelle.exe")?;
    // Creating a process maps and scans its image synchronously; just after
    // sign-in, while antivirus is still starting, that took 1.6 s on the UI's
    // critical path. The dock does not need the guard to draw: it only hides
    // the Windows taskbar once the guard confirms it is watching (`wait_ready`).
    let pid = std::process::id();
    std::thread::Builder::new()
        .name("muelle-guard-launch".into())
        .spawn(move || {
            if let Err(error) = spawn_detached(&exe, LAUNCH_FLAG, pid, recovered) {
                muelle_shell::log::line(&format!("no se pudo lanzar el proceso guardián: {error}"));
            }
        })
        .context("no se pudo lanzar el proceso guardián")?;
    Ok(Channels {
        _restart: event,
        _ready: ready,
    })
}

/// Relay entry point (`--guard-launch`): spawns the actual watchdog detached
/// from the dock's process tree and job object, then exits immediately so the
/// watchdog survives Task Manager's "End task" on the dock group.
pub fn launch_detached(pid: u32, recovered: bool) -> Result<()> {
    let exe = env::current_exe().context("no se pudo localizar muelle.exe")?;
    spawn_detached(&exe, FLAG, pid, recovered).context("no se pudo lanzar el guardián desacoplado")
}

fn spawn_detached(
    exe: &std::path::Path,
    flag: &str,
    pid: u32,
    recovered: bool,
) -> std::io::Result<()> {
    spawn_with_breakaway(|flags| {
        let mut command = Command::new(exe);
        command.args([flag, &pid.to_string()]);
        if recovered {
            command.arg(crate::recovery::RECOVERED_FLAG);
        }
        command.creation_flags(flags).spawn().map(|_| ())
    })
}

fn spawn_with_breakaway<T>(mut spawn: impl FnMut(u32) -> std::io::Result<T>) -> std::io::Result<T> {
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    // Break away from any shell/PCA job object when allowed; fall back cleanly
    // if the current job forbids breakaway (ERROR_ACCESS_DENIED).
    spawn(base | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| spawn(base))
}

/// Whether this dock's guard is running and watching it, waiting at most
/// `timeout`. Blocks, so call it off the UI thread. Without a guard, nothing
/// would give the taskbar back if the dock crashed, so it must not be hidden.
pub fn wait_ready(timeout: Duration) -> bool {
    wait_ready_for(std::process::id(), timeout)
}

fn wait_ready_for(pid: u32, timeout: Duration) -> bool {
    // SAFETY: The event name is local to this session and contains only a
    // PID; `run_dock` keeps the dock's event alive for the whole process.
    unsafe {
        let Ok(ready) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &ready_event(pid)) else {
            return false;
        };
        let ready = Owned::new(ready);
        WaitForSingleObject(
            *ready,
            u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX),
        ) == WAIT_OBJECT_0
    }
}

/// Watchdog body: restores the taskbar after exit or a sustained UI hang, and
/// replaces a dock that stays hung.
pub fn run(pid: u32, recovered: bool) -> Result<()> {
    // The watchdog may wait for weeks, so it should not compete for CPU or memory.
    power::run_as_background_process();
    // A fast startup failure can end the dock before this child opens it.
    // The taskbar still needs to be restored in that case.
    let process = match unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )
    } {
        Ok(process) => unsafe { Owned::new(process) },
        Err(error) => {
            muelle_shell::log::line(&format!(
                "el guardián no pudo abrir el dock (pid {pid}): {error}"
            ));
            restore_desktop();
            muelle_shell::log::flush();
            return Ok(());
        }
    };
    // SAFETY: The parent creates this event before launching its guard.
    let channels = (|| -> Result<_> {
        unsafe {
            let recovery = Owned::new(OpenEventW(
                SYNCHRONIZATION_SYNCHRONIZE,
                false,
                &recovery_event(pid),
            )?);
            let ready = Owned::new(OpenEventW(EVENT_MODIFY_STATE, false, &ready_event(pid))?);
            SetEvent(*ready)?;
            Ok(recovery)
        }
    })();
    let recovery = match channels {
        Ok(event) => event,
        Err(error) => {
            restore_desktop();
            return Err(error.context("no se pudo abrir el canal de recuperación"));
        }
    };
    let restart = match watch(pid, *process, *recovery, recovered) {
        Ok(restart) => restart,
        Err(error) => {
            muelle_shell::log::line(&format!("no se pudo supervisar Muelle: {error:#}"));
            false
        }
    };
    restore_desktop();
    drop(recovery);
    drop(process);
    // Never race the previous instance's mutex or the old guard's restoration.
    // A logoff/shutdown must not start a replacement during session teardown.
    if restart && unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } == 0 {
        let exe = env::current_exe().context("no se pudo localizar muelle.exe")?;
        Command::new(exe)
            .arg(crate::recovery::RECOVERED_FLAG)
            // The guard runs at IDLE priority; the replacement UI must not
            // inherit it or its animations/startup would be starved under load.
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | NORMAL_PRIORITY_CLASS.0)
            .spawn()
            .context("no se pudo reiniciar Muelle tras recuperar el escritorio")?;
        muelle_shell::log::line("escritorio recuperado; se inicia una interfaz gráfica nueva");
    }
    muelle_shell::log::flush();
    Ok(())
}

fn watch(pid: u32, process: HANDLE, recovery: HANDLE, recovered: bool) -> Result<bool> {
    let started = Instant::now();
    let mut health = Health::default();
    loop {
        // Reuse the existing health wait. A recovery request wakes immediately;
        // no new polling thread, timer or periodic allocation is needed.
        let wait =
            unsafe { WaitForMultipleObjects(&[process, recovery], false, HEALTH_INTERVAL_MS) };
        if wait == WAIT_OBJECT_0 {
            let mut code = 0;
            // The handle is already signaled, so this is the final status,
            // not STILL_ACTIVE. Do not resume a corrupted process or add a
            // second automatic retry policy on top of Task Scheduler.
            match unsafe { GetExitCodeProcess(process, &mut code) } {
                Ok(()) if code != 0 => muelle_shell::log::line(&format!(
                    "el dock terminó de forma anormal (pid {pid}), código 0x{code:08X}"
                )),
                Err(error) => muelle_shell::log::line(&format!(
                    "no se pudo leer el estado final del dock: {error}"
                )),
                _ => {}
            }
            // The UI may exit immediately after signaling its device loss.
            return Ok(unsafe { WaitForSingleObject(recovery, 0) } == WAIT_OBJECT_0);
        }
        if wait.0 == WAIT_OBJECT_0.0 + 1 {
            muelle_shell::log::line("recuperación solicitada; se cierra la instancia anterior");
            return stop_dock(pid, process, CLOSE_TIMEOUT_MS);
        }
        if wait != WAIT_TIMEOUT {
            anyhow::bail!("el guardián no pudo esperar al dock: {wait:?}");
        }
        match health.observe(probe(pid)) {
            Verdict::Fine => {}
            Verdict::RestoreTaskbar => {
                muelle_shell::log::line(
                    "la interfaz dejó de responder; se restaura la barra de Windows",
                );
                // Keep monitoring this process. An unrelated hung app must not
                // hold the guard in window enumeration while it repairs the shell.
                taskbar::give_back_on_exit();
                // Apps must not wait on a hung window for their overlay calls.
                muelle_shell::taskband::restore_after_exit();
            }
            Verdict::Replace if debugger_attached(process) => {
                // Stopped at a breakpoint, not hung: never kill a debugged dock.
                muelle_shell::log::line(
                    "la interfaz sigue sin responder, pero hay un depurador; no se reemplaza",
                );
            }
            Verdict::Replace => {
                let relaunch =
                    crate::recovery::can_restart(recovered, started.elapsed(), REPLACE_AGAIN_AFTER);
                muelle_shell::log::line(if relaunch {
                    "la interfaz sigue sin responder; se reemplaza el dock"
                } else {
                    "la interfaz de reemplazo volvió a bloquearse; se cierra sin relanzar"
                });
                let stopped = stop_dock(pid, process, HUNG_CLOSE_TIMEOUT_MS)?;
                return Ok(stopped && relaunch);
            }
        }
    }
}

fn debugger_attached(process: HANDLE) -> bool {
    let mut present = BOOL::from(false);
    // SAFETY: `process` is the dock's live handle, owned by `run`; on failure
    // `present` stays false and the hang is handled as usual.
    unsafe {
        let _ = CheckRemoteDebuggerPresent(process, &mut present);
    }
    present.as_bool()
}

/// Only the parent's process handle can be terminated. Try ordinary window
/// close first; a wedged renderer, destructor or Explorer worker has a deadline.
fn stop_dock(pid: u32, process: HANDLE, timeout: u32) -> Result<bool> {
    unsafe {
        if let Ok(window) = FindWindowW(DOCK_WINDOW_CLASS, None) {
            let mut owner = 0;
            GetWindowThreadProcessId(window, Some(&mut owner));
            if owner == pid {
                let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        match WaitForSingleObject(process, timeout) {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => {
                muelle_shell::log::line(
                    "cierre de recuperación agotó su plazo; se finaliza solo la instancia anterior de Muelle",
                );
                if let Err(error) = TerminateProcess(process, 1)
                    && WaitForSingleObject(process, 0) != WAIT_OBJECT_0
                {
                    return Err(error.into());
                }
                Ok(WaitForSingleObject(process, CLOSE_TIMEOUT_MS) == WAIT_OBJECT_0)
            }
            other => anyhow::bail!("no se pudo esperar el cierre del dock: {other:?}"),
        }
    }
}

fn probe(pid: u32) -> Probe {
    // SAFETY: The scalar-only health message runs on the dock's UI thread.
    // The timeout bounds an unresponsive peer; no COM call crosses threads.
    unsafe {
        let Ok(window) = FindWindowW(DOCK_WINDOW_CLASS, None) else {
            return Probe::NoWindow;
        };
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner != pid {
            return Probe::NoWindow;
        }
        let answered = SendMessageTimeoutW(
            window,
            crate::app::HEALTH_CHECK,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            PING_TIMEOUT_MS,
            None,
        )
        .0 != 0;
        if answered {
            Probe::Answered
        } else {
            Probe::Hung
        }
    }
}

fn restore_desktop() {
    // If the dock exited cleanly, repeating its restoration is harmless.
    taskbar::give_back_on_exit();
    // After a crash, icons that moved with the taskbar's return go back too.
    muelle_shell::desktop_icons::finish();
    // And the taskbar's overlay calls, if the dock still held them.
    muelle_shell::taskband::restore_after_exit();
    // The dock turns off window transitions while it runs (genie effect); if
    // it died without restoring them, do it here.
    // The opt-in workspace mode can also have calmed windows on other desktops.
    for window in WindowTracker::default().list_with_workspaces(true) {
        set_window_transitions(window.hwnd, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::io::AsRawHandle, process::Child};

    struct TestChild(Child);

    impl TestChild {
        fn spawn(mode: &str) -> Result<Self> {
            Ok(Self(
                Command::new(env::current_exe()?)
                    .args(["--exact", "guard::tests::recovery_child", "--nocapture"])
                    .env("MUELLE_RECOVERY_TEST_CHILD", mode)
                    .spawn()?,
            ))
        }

        fn handle(&self) -> HANDLE {
            HANDLE(self.0.as_raw_handle())
        }
    }

    impl Drop for TestChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn recovery_child() -> Result<()> {
        // Runs only in a dedicated child created by these tests, never the
        // user's dock or Explorer. No windows or shell settings are changed.
        let mode = env::var("MUELLE_RECOVERY_TEST_CHILD").unwrap_or_default();
        if mode == "access-violation-status" {
            // Model Windows' reported exit code without corrupting memory or
            // generating a WER dump on the developer's machine.
            std::process::exit(0xC0000005u32 as i32);
        }
        if mode == "blocked" {
            std::thread::sleep(Duration::from_secs(30));
        }
        if mode == "graphics-first" || mode == "graphics-repeat" {
            use windows::Win32::{
                Foundation::{D2DERR_RECREATE_TARGET, E_ACCESSDENIED},
                UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PM_REMOVE, PeekMessageW, WM_QUIT},
            };
            let pid = std::process::id();
            let event =
                unsafe { Owned::new(CreateEventW(None, true, false, &recovery_event(pid))?) };
            let _ready = unsafe { Owned::new(CreateEventW(None, true, true, &ready_event(pid))?) };
            let mut message = MSG::default();
            unsafe {
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            }
            crate::recovery::configure(mode == "graphics-repeat");
            crate::recovery::graphics_error(
                &windows::core::Error::from_hresult(E_ACCESSDENIED).into(),
            );
            assert!(!unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool());
            let error =
                anyhow::Error::from(windows::core::Error::from_hresult(D2DERR_RECREATE_TARGET))
                    .context("simulated drawing loss");
            crate::recovery::graphics_error(&error);
            let expected = if mode == "graphics-first" {
                WAIT_OBJECT_0
            } else {
                WAIT_TIMEOUT
            };
            assert_eq!(unsafe { WaitForSingleObject(*event, 0) }, expected);
            assert!(unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool());
            assert_eq!(message.message, WM_QUIT);
            // Errors bubbling up through several drawing/dispatch boundaries
            // must not enqueue another quit or request another recovery.
            crate::recovery::graphics_error(&error);
            assert!(!unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool());
        }
        Ok(())
    }

    #[test]
    fn device_loss_requests_recovery_but_a_repeated_loss_only_quits() -> Result<()> {
        for mode in ["graphics-first", "graphics-repeat"] {
            let mut child = TestChild::spawn(mode)?;
            assert_eq!(
                unsafe { WaitForSingleObject(child.handle(), 5_000) },
                WAIT_OBJECT_0
            );
            assert!(child.0.try_wait()?.is_some_and(|status| status.success()));
        }
        Ok(())
    }

    #[test]
    fn recovery_channel_wakes_without_a_responsive_ui() -> Result<()> {
        let pid = std::process::id();
        let restart = unsafe { Owned::new(CreateEventW(None, true, false, &recovery_event(pid))?) };
        let _ready = unsafe { Owned::new(CreateEventW(None, true, true, &ready_event(pid))?) };
        request_restart(pid)?;
        assert_eq!(unsafe { WaitForSingleObject(*restart, 0) }, WAIT_OBJECT_0);
        Ok(())
    }

    #[test]
    fn normal_exit_does_not_restart_but_a_simultaneous_recovery_request_does() -> Result<()> {
        let child = TestChild::spawn("exit")?;
        let request = unsafe { Owned::new(CreateEventW(None, true, false, None)?) };
        assert_eq!(
            unsafe { WaitForSingleObject(child.handle(), 5_000) },
            WAIT_OBJECT_0
        );
        assert!(!watch(child.0.id(), child.handle(), *request, false)?);
        unsafe { SetEvent(*request)? };
        assert!(watch(child.0.id(), child.handle(), *request, false)?);
        Ok(())
    }

    #[test]
    fn the_taskbar_waits_for_a_guard_that_has_confirmed_it_is_watching() -> Result<()> {
        // A PID no real process has here, so parallel tests cannot share the event.
        let pid = u32::MAX - 0x4D55;
        // No channel yet (the guard is still being launched): never ready.
        assert!(!wait_ready_for(pid, Duration::from_millis(20)));
        let ready = unsafe { Owned::new(CreateEventW(None, true, false, &ready_event(pid))?) };
        // The channel exists but the guard has not opened it: still not ready.
        assert!(!wait_ready_for(pid, Duration::from_millis(20)));
        // A guard waiting for its launch is woken as soon as it confirms.
        let waiter = std::thread::spawn(move || wait_ready_for(pid, Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(30));
        unsafe { SetEvent(*ready)? };
        let woken = waiter
            .join()
            .map_err(|_| anyhow::anyhow!("the waiting thread panicked"))?;
        assert!(woken);
        Ok(())
    }

    #[test]
    fn native_failure_status_does_not_create_an_unbounded_restart_loop() -> Result<()> {
        let child = TestChild::spawn("access-violation-status")?;
        let request = unsafe { Owned::new(CreateEventW(None, true, false, None)?) };
        assert_eq!(
            unsafe { WaitForSingleObject(child.handle(), 5_000) },
            WAIT_OBJECT_0
        );
        let mut code = 0;
        unsafe {
            GetExitCodeProcess(child.handle(), &mut code)?;
        }
        assert_eq!(code, 0xC0000005);
        assert!(!watch(child.0.id(), child.handle(), *request, false)?);
        Ok(())
    }

    #[test]
    fn blocked_process_is_stopped_with_a_deadline_before_replacement() -> Result<()> {
        let child = TestChild::spawn("blocked")?;
        assert!(stop_dock(child.0.id(), child.handle(), 100)?);
        assert_eq!(
            unsafe { WaitForSingleObject(child.handle(), 0) },
            WAIT_OBJECT_0
        );
        Ok(())
    }

    #[test]
    fn intermittent_delay_does_not_restore_the_taskbar() {
        let mut health = Health::default();
        for _ in 0..3 {
            assert_eq!(health.observe(Probe::Hung), Verdict::Fine);
        }
        assert_eq!(health.observe(Probe::Answered), Verdict::Fine);
        for _ in 0..3 {
            assert_eq!(health.observe(Probe::Hung), Verdict::Fine);
        }
    }

    #[test]
    fn sustained_hang_restores_once_until_recovery() {
        let mut health = Health::default();
        for _ in 0..3 {
            assert_eq!(health.observe(Probe::Hung), Verdict::Fine);
        }
        assert_eq!(health.observe(Probe::Hung), Verdict::RestoreTaskbar);
        assert_eq!(health.observe(Probe::Hung), Verdict::Fine);
        assert_eq!(health.observe(Probe::Answered), Verdict::Fine);
        for _ in 0..3 {
            assert_eq!(health.observe(Probe::Hung), Verdict::Fine);
        }
        assert_eq!(health.observe(Probe::Hung), Verdict::RestoreTaskbar);
    }

    #[test]
    fn a_hang_that_lasts_replaces_the_dock_once() {
        let mut health = Health::default();
        let verdicts: Vec<Verdict> = (0..MISSES_BEFORE_REPLACE + 3)
            .map(|_| health.observe(Probe::Hung))
            .collect();
        let at = |verdict: Verdict| verdicts.iter().position(|seen| *seen == verdict);
        assert_eq!(
            at(Verdict::RestoreTaskbar),
            Some(usize::from(MISSES_BEFORE_RESTORE) - 1)
        );
        assert_eq!(
            at(Verdict::Replace),
            Some(usize::from(MISSES_BEFORE_REPLACE) - 1)
        );
        assert_eq!(
            verdicts
                .iter()
                .filter(|seen| **seen == Verdict::Replace)
                .count(),
            1
        );
        // A dock that answers again starts over: no replacement is pending.
        assert_eq!(health.observe(Probe::Answered), Verdict::Fine);
        for _ in 1..MISSES_BEFORE_RESTORE {
            assert_eq!(health.observe(Probe::Hung), Verdict::Fine);
        }
    }

    #[test]
    fn a_dock_without_its_window_is_never_replaced() {
        let mut health = Health::default();
        let verdicts: Vec<Verdict> = (0..MISSES_BEFORE_REPLACE * 2)
            .map(|_| health.observe(Probe::NoWindow))
            .collect();
        assert!(verdicts.contains(&Verdict::RestoreTaskbar));
        assert!(!verdicts.contains(&Verdict::Replace));
        // A hang counts from when the window is there and stops answering.
        for _ in 1..MISSES_BEFORE_REPLACE {
            assert_ne!(health.observe(Probe::Hung), Verdict::Replace);
        }
        assert_eq!(health.observe(Probe::Hung), Verdict::Replace);
    }

    #[test]
    fn a_replacement_that_hangs_again_soon_is_not_relaunched() {
        use crate::recovery::can_restart;
        assert!(can_restart(false, Duration::ZERO, REPLACE_AGAIN_AFTER));
        assert!(!can_restart(
            true,
            Duration::from_secs(70),
            REPLACE_AGAIN_AFTER
        ));
        assert!(can_restart(true, REPLACE_AGAIN_AFTER, REPLACE_AGAIN_AFTER));
    }

    #[test]
    fn a_running_process_without_a_debugger_is_not_reported_as_debugged() -> Result<()> {
        let child = TestChild::spawn("blocked")?;
        assert!(!debugger_attached(child.handle()));
        Ok(())
    }

    #[test]
    fn detached_guard_launch_tries_job_breakaway_and_falls_back_when_denied() -> Result<()> {
        let mut seen = Vec::new();
        spawn_with_breakaway(|flags| {
            seen.push(flags);
            if flags & CREATE_BREAKAWAY_FROM_JOB != 0 {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            } else {
                Ok(())
            }
        })?;
        assert_eq!(
            seen,
            vec![
                DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB,
                DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
            ]
        );

        let mut single = Vec::new();
        spawn_with_breakaway(|flags| {
            single.push(flags);
            Ok(())
        })?;
        assert_eq!(
            single,
            vec![DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB]
        );
        Ok(())
    }
}
