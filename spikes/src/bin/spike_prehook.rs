//! Issue #249: checks `muelle_hook.dll` end to end with a child process of
//! our own. The parent plays the dock (a window of the dock's class, raised
//! so `FindWindowW` finds it before a running dock's) and installs the hook
//! from a thread of its own, as the dock does. The child minimizes a window
//! five times. Reports: the DLL loaded in the child, the notice arriving
//! while the window is still visible, how long `ShowWindow` waited, and the
//! DLL leaving the child once the hook is removed.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread::{self, sleep},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{FreeLibrary, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Threading::GetCurrentThreadId,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
            GetMessageW, HOOKPROC, HWND_BROADCAST, HWND_TOPMOST, IsWindowVisible, MSG, PM_NOREMOVE,
            PM_REMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, RegisterClassW,
            RegisterWindowMessageW, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, SetWindowsHookExW, ShowWindow,
            UnhookWindowsHookEx, WH_CBT, WM_NULL, WM_QUIT, WM_USER, WNDCLASSW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
        },
    },
    core::{HSTRING, PCWSTR, s, w},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
    fn QueryPerformanceFrequency(value: *mut i64) -> i32;
}

fn now() -> i64 {
    let mut value = 0;
    // SAFETY: Writes one integer.
    unsafe { QueryPerformanceCounter(&mut value) };
    value
}

fn ms(ticks: i64) -> f64 {
    let mut frequency = 0;
    // SAFETY: Writes one integer.
    unsafe { QueryPerformanceFrequency(&mut frequency) };
    ticks as f64 * 1000.0 / frequency as f64
}

static PRE_MINIMIZE: AtomicU32 = AtomicU32::new(0);
/// (QPC when the notice came, the window still visible then).
static NOTICES: Mutex<Vec<(i64, bool)>> = Mutex::new(Vec::new());

unsafe extern "system" fn dock_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == PRE_MINIMIZE.load(Ordering::Relaxed) {
        let at = now();
        // SAFETY: Read-only query of the child's window.
        let visible = unsafe { IsWindowVisible(HWND(w.0 as *mut _)) }.as_bool();
        if let Ok(mut notices) = NOTICES.lock() {
            notices.push((at, visible));
        }
        // As the dock: put up a stand-in and wait for a composition.
        sleep(Duration::from_millis(15));
        return LRESULT(0);
    }
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

unsafe extern "system" fn plain_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn pump(duration: Duration) {
    let end = Instant::now() + duration;
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: Standard pump.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        sleep(Duration::from_millis(2));
    }
}

fn hook_loaded() -> bool {
    // SAFETY: Read-only lookup.
    unsafe { GetModuleHandleW(w!("muelle_hook.dll")) }.is_ok()
}

fn child() {
    // SAFETY: Our own class and window.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(plain_proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleSpikePreHookChild"),
            ..Default::default()
        });
        let Ok(window) = CreateWindowExW(
            Default::default(),
            w!("MuelleSpikePreHookChild"),
            w!("Muelle pre-minimize probe"),
            WS_OVERLAPPEDWINDOW,
            500,
            300,
            500,
            320,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        let out = std::io::stdout();
        for _ in 0..5 {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            pump(Duration::from_millis(300));
            let start = now();
            let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
            let end = now();
            let _ = writeln!(out.lock(), "minimize {start} {end}");
            pump(Duration::from_millis(100));
        }
        let dock = FindWindowW(w!("MuelleWindow"), PCWSTR::null()).map_or(0, |d| d.0 as isize);
        let _ = writeln!(
            out.lock(),
            "loaded {} (child finds dock {dock:#x})",
            hook_loaded()
        );
        // Wait for the parent to remove the hook, handling messages meanwhile.
        let mut line = String::new();
        let (sender, read) = mpsc::channel();
        thread::spawn(move || {
            let _ = std::io::stdin().read_line(&mut line);
            let _ = sender.send(());
        });
        while read.try_recv().is_err() {
            pump(Duration::from_millis(10));
        }
        let unhooked = Instant::now();
        while hook_loaded() && unhooked.elapsed() < Duration::from_secs(2) {
            pump(Duration::from_millis(5));
        }
        let _ = writeln!(
            out.lock(),
            "after unhook loaded {} ({} ms)",
            hook_loaded(),
            unhooked.elapsed().as_millis()
        );
        let _ = DestroyWindow(window);
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--child") {
        child();
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let dll = exe.with_file_name("muelle_hook.dll");
    // SAFETY: Our own windows, hook and child process.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        PRE_MINIMIZE.store(
            RegisterWindowMessageW(w!("Muelle.PreMinimize")),
            Ordering::Relaxed,
        );
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(dock_proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleWindow"),
            ..Default::default()
        });
        let Ok(dock) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("MuelleWindow"),
            w!(""),
            WS_POPUP,
            -10,
            -10,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        let _ = SetWindowPos(
            dock,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(dock, SW_SHOWNOACTIVATE);
        let found = FindWindowW(w!("MuelleWindow"), PCWSTR::null()).ok();
        println!(
            "FindWindowW finds this spike's window: {} ({:#x})",
            found == Some(dock),
            dock.0 as isize
        );

        // The hook thread, as `minimize_hook::run`.
        let (sender, started) = mpsc::channel();
        let hook_thread = thread::spawn(move || {
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let Ok(library) = LoadLibraryW(&HSTRING::from(dll.as_os_str())) else {
                let _ = sender.send(None);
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
                let _ = sender.send(None);
                return;
            };
            let _ = sender.send(Some(GetCurrentThreadId()));
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
            let _ = UnhookWindowsHookEx(hook);
            let _ = PostMessageW(Some(HWND_BROADCAST), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = FreeLibrary(library);
        });
        let Ok(Some(hook_thread_id)) = started.recv() else {
            println!("hook not installed");
            return;
        };

        let Ok(mut child) = Command::new(&exe)
            .arg("--child")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
        else {
            return;
        };
        let (lines_tx, lines) = mpsc::channel();
        if let Some(out) = child.stdout.take() {
            thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = lines_tx.send(line);
                }
            });
        }
        let mut minimizes = Vec::new();
        loop {
            // Stay above a running dock's window, which `FindWindowW` would find first.
            let _ = SetWindowPos(
                dock,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            pump(Duration::from_millis(5));
            let Ok(line) = lines.try_recv() else { continue };
            if let Some(rest) = line.strip_prefix("minimize ") {
                let mut parts = rest.split(' ').filter_map(|part| part.parse::<i64>().ok());
                if let (Some(start), Some(end)) = (parts.next(), parts.next()) {
                    minimizes.push((start, end));
                }
            } else if line.starts_with("loaded") {
                println!("child: DLL {line}");
                break;
            }
        }
        let notices = NOTICES.lock().map(|n| n.clone()).unwrap_or_default();
        for (index, (start, end)) in minimizes.iter().enumerate() {
            let notice = notices.iter().find(|(at, _)| at >= start && at <= end);
            match notice {
                Some((at, visible)) => println!(
                    "minimize {index}: notice {:+.2} ms into ShowWindow, window visible then: {visible}, ShowWindow took {:.2} ms",
                    ms(at - start),
                    ms(end - start)
                ),
                None => println!(
                    "minimize {index}: no notice inside ShowWindow ({:.2} ms)",
                    ms(end - start)
                ),
            }
        }

        // Remove the hook as the dock does, then ask the child.
        let _ = PostThreadMessageW(hook_thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        let _ = hook_thread.join();
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = writeln!(stdin, "check");
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            pump(Duration::from_millis(5));
            if let Ok(line) = lines.try_recv() {
                println!("child: DLL {line}");
                break;
            }
        }
        let _ = child.wait();
        let _ = DestroyWindow(dock);
    }
}
