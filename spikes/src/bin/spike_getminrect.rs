//! Issue #249: does Windows ask the shell where a window minimizes to
//! (`HSHELL_GETMINRECT`) before the window disappears, and does the
//! minimizing thread wait for the answer? If so, a shell hook window can put
//! the genie's stand-in up while the window is still on screen.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{
    sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU32, Ordering},
    thread::{self, sleep},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DestroyWindow,
                DispatchMessageW, EVENT_SYSTEM_MINIMIZESTART, GetMessageW, IsIconic,
                IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, PostThreadMessageW, RegisterClassW,
                RegisterShellHookWindow, RegisterWindowMessageW, SW_MINIMIZE, SW_SHOWMINNOACTIVE,
                SW_SHOWNOACTIVATE, ShowWindow, WINEVENT_OUTOFCONTEXT, WM_QUIT, WNDCLASSW,
                WS_OVERLAPPEDWINDOW, WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
    fn QueryPerformanceFrequency(value: *mut i64) -> i32;
    fn GetCurrentThreadId() -> u32;
}

const HSHELL_GETMINRECT: usize = 5;
/// How long the shell hook holds the message: if `ShowWindow` takes at least
/// this long, the minimizing thread waited for the shell's answer.
const HOLD: Duration = Duration::from_millis(30);

static TARGET: AtomicIsize = AtomicIsize::new(0);
static SHELLHOOK: AtomicU32 = AtomicU32::new(0);
static LISTENER: AtomicU32 = AtomicU32::new(0);
static MINRECT_AT: AtomicI64 = AtomicI64::new(0);
static MINRECT_VISIBLE: AtomicBool = AtomicBool::new(false);
static MINRECT_ICONIC: AtomicBool = AtomicBool::new(false);
static EVENT_AT: AtomicI64 = AtomicI64::new(0);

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

unsafe extern "system" fn shell_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == SHELLHOOK.load(Ordering::Relaxed) && w.0 == HSHELL_GETMINRECT {
        MINRECT_AT.store(now(), Ordering::Relaxed);
        let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
        // SAFETY: Read-only state of our own window.
        unsafe {
            MINRECT_VISIBLE.store(IsWindowVisible(target).as_bool(), Ordering::Relaxed);
            MINRECT_ICONIC.store(IsIconic(target).as_bool(), Ordering::Relaxed);
        }
        sleep(HOLD);
        return LRESULT(0);
    }
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

unsafe extern "system" fn plain_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

unsafe extern "system" fn on_minimize(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.0 as isize == TARGET.load(Ordering::Relaxed) {
        EVENT_AT.store(now(), Ordering::Relaxed);
    }
}

/// The dock's side: a shell hook window and the minimize event, on their own thread.
fn listener() {
    // SAFETY: Window, hook and registration owned by this thread.
    unsafe {
        LISTENER.store(GetCurrentThreadId(), Ordering::Relaxed);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let Ok(window) = CreateWindowExW(
            Default::default(),
            w!("MuelleSpikeShellHook"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        SHELLHOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), Ordering::Relaxed);
        let registered = RegisterShellHookWindow(window).as_bool();
        println!("shell hook window registered: {registered}");
        let hook = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZESTART,
            None,
            Some(on_minimize),
            std::process::id(),
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        let _ = UnhookWinEvent(hook);
        let _ = DeregisterShellHookWindow(window);
        let _ = DestroyWindow(window);
    }
}

fn pump(duration: Duration) {
    let end = std::time::Instant::now() + duration;
    let mut msg = MSG::default();
    while std::time::Instant::now() < end {
        // SAFETY: Standard pump.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        sleep(Duration::from_millis(2));
    }
}

fn main() {
    // SAFETY: Our own classes, windows and thread.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        for (class, proc) in [
            (w!("MuelleSpikeShellHook"), shell_proc as _),
            (w!("MuelleSpikeMinRectTarget"), plain_proc as _),
        ] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
        }
        let Ok(target) = CreateWindowExW(
            Default::default(),
            w!("MuelleSpikeMinRectTarget"),
            w!("Muelle GETMINRECT probe"),
            WS_OVERLAPPEDWINDOW,
            400,
            250,
            700,
            450,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        // `--transitions` leaves the window's own minimize animation on.
        let disabled = BOOL::from(!std::env::args().any(|arg| arg == "--transitions"));
        let _ = DwmSetWindowAttribute(
            target,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const disabled).cast(),
            size_of::<BOOL>() as u32,
        );
        TARGET.store(target.0 as isize, Ordering::Relaxed);
        let listener = thread::spawn(listener);
        pump(Duration::from_millis(300));

        for (name, command) in [
            ("SW_SHOWMINNOACTIVE", SW_SHOWMINNOACTIVE),
            ("SW_MINIMIZE", SW_MINIMIZE),
        ] {
            for _ in 0..3 {
                let _ = ShowWindow(target, SW_SHOWNOACTIVATE);
                pump(Duration::from_millis(400));
                MINRECT_AT.store(0, Ordering::Relaxed);
                EVENT_AT.store(0, Ordering::Relaxed);
                let start = now();
                let _ = ShowWindow(target, command);
                let returned = now();
                pump(Duration::from_millis(200));
                let (asked, event) = (
                    MINRECT_AT.load(Ordering::Relaxed),
                    EVENT_AT.load(Ordering::Relaxed),
                );
                let at = |t: i64| {
                    if t == 0 {
                        "never".to_owned()
                    } else {
                        format!("{:+.2} ms", ms(t - start))
                    }
                };
                println!(
                    "{name:<18} ShowWindow took {:6.2} ms | GETMINRECT {} (window visible {}, iconic {}) | MINIMIZESTART {}",
                    ms(returned - start),
                    at(asked),
                    MINRECT_VISIBLE.load(Ordering::Relaxed),
                    MINRECT_ICONIC.load(Ordering::Relaxed),
                    at(event),
                );
            }
        }
        let _ = PostThreadMessageW(
            LISTENER.load(Ordering::Relaxed),
            WM_QUIT,
            WPARAM(0),
            LPARAM(0),
        );
        let _ = listener.join();
        let _ = DestroyWindow(target);
    }
}
