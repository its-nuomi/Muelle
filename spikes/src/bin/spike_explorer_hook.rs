//! Issue #249: does File Explorer's minimize reach the dock through
//! `muelle_hook.dll` before the window goes? The running dock's hook is
//! already in `explorer.exe`; this plays the dock with a window of its class,
//! raised so the hook's `FindWindowW` finds it first. It opens one Explorer
//! window of its own, minimizes it through the caption button's path
//! (`SC_MINIMIZE`) and the dock's (`ShowWindowAsync`), and reports for each:
//! the notice, whether the window was still visible then, and when
//! `EVENT_SYSTEM_MINIMIZESTART` came. Closes only that window.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{
    collections::HashSet,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicIsize, Ordering},
    },
    thread::sleep,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                EVENT_SYSTEM_MINIMIZESTART, EnumWindows, FindWindowW, GetClassNameW,
                GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, IsWindowVisible, MSG, PM_REMOVE,
                PeekMessageW, PostMessageW, RegisterClassW, RegisterWindowMessageW, SC_MINIMIZE,
                SW_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync,
                WINEVENT_OUTOFCONTEXT, WM_CLOSE, WM_SYSCOMMAND, WNDCLASSW, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};

static TARGET: AtomicIsize = AtomicIsize::new(0);
static LOG: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());

fn note(text: String) {
    if let Ok(mut log) = LOG.lock() {
        log.push((Instant::now(), text));
    }
}

unsafe extern "system" fn dock_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Registered message name; read-only window queries.
    unsafe {
        if msg == RegisterWindowMessageW(w!("Muelle.PreMinimize")) {
            let target = HWND(wp.0 as *mut _);
            let mut class = [0u16; 64];
            let n = GetClassNameW(target, &mut class) as usize;
            note(format!(
                "notice for {:#x} ({}), visible {} iconic {}",
                wp.0,
                String::from_utf16_lossy(&class[..n]),
                IsWindowVisible(target).as_bool(),
                IsIconic(target).as_bool()
            ));
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_MINIMIZESTART && object == 0 {
        // SAFETY: Read-only window query.
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        note(format!(
            "MINIMIZESTART {:#x}, visible {visible}",
            hwnd.0 as isize
        ));
    }
}

fn cabinets() -> HashSet<isize> {
    unsafe extern "system" fn each(hwnd: HWND, list: LPARAM) -> BOOL {
        let mut class = [0u16; 32];
        // SAFETY: `list` is the set below, alive for the enumeration.
        unsafe {
            let n = GetClassNameW(hwnd, &mut class) as usize;
            if String::from_utf16_lossy(&class[..n]) == "CabinetWClass" {
                (*(list.0 as *mut HashSet<isize>)).insert(hwnd.0 as isize);
            }
        }
        true.into()
    }
    let mut set = HashSet::new();
    // SAFETY: The callback only touches `set`.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut set as *mut _ as isize));
    }
    set
}

fn pump(for_ms: u64) {
    let end = Instant::now() + Duration::from_millis(for_ms);
    while Instant::now() < end {
        let mut msg = MSG::default();
        // SAFETY: Standard message pump on this thread.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        sleep(Duration::from_millis(2));
    }
}

fn main() {
    // SAFETY: Our own window, event hook and Explorer window.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(dock_proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleWindow"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(dock) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("MuelleWindow"),
            w!("spike"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            println!("no window");
            return;
        };
        // `--real`: leave the notice to the running dock and time how long
        // its answer holds the minimize (start to `MINIMIZESTART`).
        let real = std::env::args().any(|arg| arg == "--real");
        if real {
            let _ = DestroyWindow(dock);
        } else {
            let _ = ShowWindow(dock, SW_SHOWNOACTIVATE);
        }
        let hook = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZESTART,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        let before = cabinets();
        let _ = Command::new("explorer.exe").arg(r"C:\Windows").spawn();
        let mut target = None;
        for _ in 0..100 {
            pump(50);
            if let Some(&new) = cabinets().difference(&before).next() {
                target = Some(new);
                break;
            }
        }
        let Some(raw) = target else {
            println!("no new Explorer window");
            return;
        };
        TARGET.store(raw, Ordering::Relaxed);
        let window = HWND(raw as *mut _);
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        println!("Explorer window {raw:#x} in pid {pid}");
        pump(1500);

        for round in 0..3 {
            for (name, by_caption) in [("SC_MINIMIZE", true), ("ShowWindowAsync", false)] {
                let _ = SetWindowPos(
                    if real { HWND::default() } else { dock },
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                let found = FindWindowW(w!("MuelleWindow"), None).unwrap_or_default();
                if let Ok(mut log) = LOG.lock() {
                    log.clear();
                }
                let start = Instant::now();
                if by_caption {
                    let _ = PostMessageW(
                        Some(window),
                        WM_SYSCOMMAND,
                        WPARAM(SC_MINIMIZE as usize),
                        LPARAM(0),
                    );
                } else {
                    let _ = ShowWindowAsync(window, SW_MINIMIZE);
                }
                pump(700);
                println!(
                    "round {round} {name} (FindWindow finds spike: {}):",
                    found == dock
                );
                if let Ok(log) = LOG.lock() {
                    if log.is_empty() {
                        println!("  nothing");
                    }
                    for (at, text) in log.iter() {
                        println!("  {:+7.2} ms {text}", (*at - start).as_secs_f64() * 1000.0);
                    }
                }
                let _ = ShowWindowAsync(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
                pump(700);
            }
        }

        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        let _ = UnhookWinEvent(hook);
        let _ = DestroyWindow(dock);
    }
}
