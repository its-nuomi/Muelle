//! Muelle: a macOS-style dock for Windows 11.
//!
//! Usage:
//! - `muelle`                     starts or recovers the dock
//! - `muelle --quit`              closes the running dock
//! - `muelle --restore`           restores the Windows taskbar
//! - `muelle --autostart on|off`  enables or disables startup with Windows
//! - `muelle --guard <pid>`       internal watchdog process
//! - `muelle --usage-worker`      internal one-shot quota reader
//! - `muelle --shell-worker`      internal one-shot shell action
//! - `muelle --search-worker <pid>` internal search window process

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accessories;
mod app;
mod appearance;
mod assets;
mod bluetooth;
mod claude;
mod clock;
mod desktop_corner;
mod dock_media;
mod dock_monitor;
mod dock_notice;
mod dock_popup;
mod dock_quote;
mod dock_shelf;
mod dock_status;
mod dock_usage;
mod drop;
mod edge_watch;
mod flight;
mod focus;
mod folder_menu;
mod folder_stack_view;
mod gfx;
mod group_view;
mod guard;
mod holiday;
mod mascot;
mod media;
mod menu;
mod menubar;
mod minimize_hook;
mod moments;
mod multi_window_view;
mod overlays;
mod postcards;
mod quote;
mod recovery;
mod scene;
mod search_worker;
mod shelf;
mod shell_work;
mod strings;
mod thumbnails;
use muelle_shell::tiles;
mod tray;
mod usage;
mod weather;
mod worker_job;

use std::env;

use anyhow::{Context, Result, bail};
use muelle_shell::{autostart, taskbar};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::{
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode},
            Threading::CreateMutexW,
            WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions,
            },
        },
        UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
    },
    core::{Owned, w},
};

fn main() -> Result<()> {
    // Suppress system modal error dialogs (missing DLLs, missing ordinals in 3rd-party shell extensions).
    // SAFETY: Affects process-level error mode without side effects on memory or concurrency.
    unsafe {
        let _ = SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    }
    leave_working_folder();
    let args: Vec<String> = env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] => run_dock(false),
        [claude::REMOVE_FLAG] => {
            claude::remove_settings();
            Ok(())
        }
        [claude::FLAG] => {
            claude::hook_main();
            Ok(())
        }
        [recovery::RECOVERED_FLAG] => run_dock(true),
        ["--quit"] => {
            app::request_quit();
            Ok(())
        }
        ["--restore"] => {
            app::request_quit();
            let restored = taskbar::give_back();
            muelle_shell::desktop_icons::finish();
            if !restored {
                bail!(
                    "no se confirmó la restauración de la barra de Windows; se conserva el respaldo"
                );
            }
            Ok(())
        }
        ["--autostart", "on"] => {
            let exe = env::current_exe().context("no se pudo localizar muelle.exe")?;
            Ok(autostart::set(Some(&exe.to_string_lossy()))?)
        }
        ["--autostart", "off"] => Ok(autostart::set(None)?),
        [guard::FLAG, pid] => guard::run(pid.parse().context("pid no válido")?, false),
        [guard::FLAG, pid, recovery::RECOVERED_FLAG] => {
            guard::run(pid.parse().context("pid no válido")?, true)
        }
        [guard::LAUNCH_FLAG, pid] => {
            guard::launch_detached(pid.parse().context("pid no válido")?, false)
        }
        [guard::LAUNCH_FLAG, pid, recovery::RECOVERED_FLAG] => {
            guard::launch_detached(pid.parse().context("pid no válido")?, true)
        }
        ["--usage-worker"] => usage::worker_main(None),
        ["--usage-worker", "--scope", scope] => usage::worker_main(Some(scope)),
        [accessories::FLAG] => accessories::worker_main(None),
        [accessories::FLAG, visibility] => accessories::worker_main(Some(visibility)),
        [accessories::USB_FLAG] => accessories::usb_worker_main(),
        [shell_work::FLAG] => shell_work::worker_main(),
        [muelle_search::FLAG, dock] => {
            Ok(muelle_search::run(dock.parse().context("pid no válido")?)?)
        }
        _ => bail!("uso: muelle [--quit | --restore | --autostart on|off]"),
    }
}

fn run_dock(recovered: bool) -> Result<()> {
    // SAFETY: The static name is valid; the handle is released when the process exits.
    let _single = unsafe { Owned::new(CreateMutexW(None, false, w!("Local\\Muelle.Dock"))?) };
    // SAFETY: Reads the thread's last error immediately after the call.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        guard::recover_existing()?;
        return Ok(());
    }

    recovery::configure(recovered);
    let startup = std::time::Instant::now();
    muelle_shell::log::line(&format!(
        "proceso iniciado, versión {}; Windows lo creó hace {} ms",
        env!("CARGO_PKG_VERSION"),
        launch_delay_ms().map_or_else(|| "?".to_owned(), |ms| ms.to_string())
    ));
    // Wait for Explorer (`Local\ShellReadyEvent`, `Progman`, `Shell_TrayWnd`)
    // before spawning the watchdog, allocating D3D/D2D/Compositor resources or
    // touching the taskbar. Uses 0% CPU during logon and returns immediately on
    // warm launches (issue #189).
    let (shell_state, shell_wait) = muelle_shell::system::wait_for_shell_ready();
    match shell_state {
        muelle_shell::system::ShellWaitOutcome::ShuttingDown => {
            muelle_shell::log::line("sesión cerrándose durante la espera al shell; salida limpia");
            muelle_shell::log::flush();
            return Ok(());
        }
        muelle_shell::system::ShellWaitOutcome::Ready => {
            if shell_wait.as_millis() >= 20 {
                muelle_shell::log::line(&format!(
                    "inicio: shell de Windows listo tras {} ms",
                    shell_wait.as_millis()
                ));
            }
        }
        muelle_shell::system::ShellWaitOutcome::TimedOut => {
            muelle_shell::log::line(&format!(
                "inicio: espera al shell agotada tras {} ms; se continúa",
                shell_wait.as_millis()
            ));
        }
    }
    // Keep the recovery channel alive through startup errors and final cleanup.
    let _recovery_event = guard::spawn(recovered)?;
    let result = initialize_dock();
    if let Err(error) = &result {
        recovery::graphics_error(error);
        muelle_shell::log::line(&format!(
            "el dock falló tras {} ms desde el inicio del proceso: {error:#}",
            startup.elapsed().as_millis()
        ));
    }
    taskbar::give_back_on_exit();
    // Icons the work-area changes moved to another display go back before
    // the process, and the thread putting them back, end.
    muelle_shell::desktop_icons::finish();
    muelle_shell::log::flush();
    result
}

/// Moves to the user's folder, as programs Explorer starts without a folder
/// of their own do. Whatever Muelle starts without a folder of its own (a folder, a document, a jump list
/// item, its own helpers) starts in Muelle's working folder. That was the
/// folder Muelle was started from: its install folder from the Start menu,
/// or a repository from a terminal, which then stayed in use and could not
/// be moved or removed while those programs ran. On failure Muelle keeps the
/// folder it has.
fn leave_working_folder() {
    if let Some(home) = env::var_os("USERPROFILE") {
        let _ = env::set_current_dir(home);
    }
}

/// Time between Windows creating this process and its first line of code.
/// At sign-in that is mostly antivirus holding an image it has not yet
/// trusted, which no code in the process can shorten; logged to tell it apart
/// from Muelle's own startup.
fn launch_delay_ms() -> Option<u64> {
    use windows::Win32::{
        Foundation::FILETIME,
        System::{
            SystemInformation::GetSystemTimeAsFileTime,
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: Queries this process's own times into local out-parameters.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
        .ok()?;
        Some(ticks(GetSystemTimeAsFileTime()).saturating_sub(ticks(created)) / 10_000)
    }
}

/// See `initialize_dock`.
fn keep_mta_alive() -> Result<()> {
    // SAFETY: No arguments; the cookie is dropped without decrementing.
    unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }
        .context("no se pudo mantener el apartamento COM multihilo")?;
    Ok(())
}

fn initialize_dock() -> Result<()> {
    // Worker threads (Task Scheduler, icons, the tray) join and leave COM's
    // multithreaded apartment. When the last one left, COM tore the MTA down
    // and unloaded DLLs with it, dcomp.dll included, while the UI thread's
    // compositor still used it: an access violation at sign-in, where those
    // workers overlap the compositor's creation (crash dumps 7992, 8408,
    // 7336). Keeping the MTA alive for the whole process, as Microsoft
    // recommends for this, stops that. The usage is never released: the
    // process ends with it.
    keep_mta_alive()?;
    // SAFETY: Sets DPI awareness (if not already locked by the application manifest)
    // and initializes the dispatcher before creating windows.
    let _queue = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // The compositor requires a dispatcher queue on its thread; this also
        // initializes COM, which icon extraction requires.
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };

    // Moves the `Run` autostart of 0.1.9-0.1.10 to the logon task, off the UI thread.
    let _ = std::thread::Builder::new()
        .name("muelle-autostart".into())
        .spawn(autostart::migrate);
    app::run()
}

#[cfg(test)]
mod startup_com_tests {
    use super::*;
    use std::process::Command;
    use windows::{
        UI::Composition::Compositor,
        Win32::System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            LibraryLoader::GetModuleHandleW,
        },
    };

    /// Runs in a child process: the MTA is process-wide state.
    #[test]
    fn mta_child() -> Result<()> {
        let Ok(mode) = env::var("MUELLE_MTA_TEST_CHILD") else {
            return Ok(());
        };
        if mode == "kept" {
            keep_mta_alive()?;
        }
        // As at startup: the UI thread's dispatcher queue and compositor...
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        // ...created while a worker is inside the MTA, which it leaves only
        // afterwards, as `autostart::migrate` does at sign-in.
        let (entered, inside) = std::sync::mpsc::channel();
        let (created, leave) = std::sync::mpsc::channel::<()>();
        let worker = std::thread::spawn(move || unsafe {
            let ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let _ = entered.send(());
            let _ = leave.recv();
            if ok {
                CoUninitialize();
            }
        });
        inside.recv()?;
        let compositor = Compositor::new()?;
        let _visual = compositor.CreateSpriteVisual()?;
        created.send(())?;
        worker
            .join()
            .map_err(|_| anyhow::anyhow!("worker panicked"))?;
        let loaded = unsafe { GetModuleHandleW(w!("dcomp.dll")) }.is_ok();
        anyhow::ensure!(loaded, "dcomp.dll was unloaded under the compositor");
        compositor.CreateSpriteVisual()?;
        Ok(())
    }

    #[test]
    fn the_compositor_survives_workers_leaving_the_multithreaded_apartment() -> Result<()> {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "startup_com_tests::mta_child", "--nocapture"])
            .env("MUELLE_MTA_TEST_CHILD", "kept")
            .status()?;
        anyhow::ensure!(status.success(), "child failed: {status}");
        Ok(())
    }
}
