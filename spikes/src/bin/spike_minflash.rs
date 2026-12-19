//! Issue #249: how long a window with its DWM transition off stays gone
//! before an out-of-context `EVENT_SYSTEM_MINIMIZESTART` listener can put a
//! stand-in thumbnail where it was, and whether a VSync falls in that gap
//! (the flash). Variants mirror the dock's UI thread: EcoQoS on or off, the
//! working set trimmed while idle or not, the stand-in window created on the
//! event or kept ready.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering},
    thread::{self, sleep},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWM_THUMBNAIL_PROPERTIES, DWM_TIMING_INFO, DWM_TNP_OPACITY,
                DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE, DWMWA_TRANSITIONS_FORCEDISABLED,
                DwmGetCompositionTimingInfo, DwmRegisterThumbnail, DwmSetWindowAttribute,
                DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
            },
            Gdi::{CreateSolidBrush, HBRUSH},
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            ProcessStatus::EmptyWorkingSet,
            Threading::{
                GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, SetThreadInformation,
                THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED,
                THREAD_POWER_THROTTLING_STATE, ThreadPowerThrottling,
            },
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                EVENT_SYSTEM_MINIMIZESTART, GetMessageW, HWND_TOPMOST, LWA_ALPHA, MSG, PM_REMOVE,
                PeekMessageW, PostThreadMessageW, RegisterClassW, SW_HIDE, SW_SHOWMINNOACTIVE,
                SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
                SetLayeredWindowAttributes, SetWindowPos, ShowWindow, WM_APP, WM_QUIT, WNDCLASSW,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW, WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
    fn QueryPerformanceFrequency(value: *mut i64) -> i32;
}

const RUNS: usize = 20;
const TARGET: RECT = RECT {
    left: 400,
    top: 250,
    right: 1100,
    bottom: 700,
};
const HIDE_STAND_IN: u32 = WM_APP + 1;
const WINDOW_COLOUR: u32 = 0x0030_A0E0;

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static READY_STAND_IN: AtomicIsize = AtomicIsize::new(0);
static SHOWN_STAND_IN: AtomicIsize = AtomicIsize::new(0);
static THUMB: AtomicIsize = AtomicIsize::new(0);
static EVENT_AT: AtomicI64 = AtomicI64::new(0);
static SHOWN_AT: AtomicI64 = AtomicI64::new(0);
static KEEP_READY: AtomicBool = AtomicBool::new(false);
/// 0: SetWindowPos(show), 1: ShowWindow(SW_SHOWNA), 2: SetWindowPos(move+size+show).
static SHOW_MODE: AtomicIsize = AtomicIsize::new(0);
/// Mode 5: a thumbnail of the window registered before the minimize, hidden
/// in the already shown stand-in window until the event makes it visible.
static PRE_THUMB: AtomicIsize = AtomicIsize::new(0);
const PRE_REGISTERED: isize = 5;
/// Mode 5 with the thumbnail's size read before the minimize.
static SKIP_QUERY: AtomicBool = AtomicBool::new(false);

fn show_pre_registered(visible: bool) {
    let thumbnail = PRE_THUMB.load(Ordering::Relaxed);
    if thumbnail == 0 {
        return;
    }
    let properties = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
        rcDestination: TARGET,
        opacity: 255,
        fVisible: visible.into(),
        ..Default::default()
    };
    // SAFETY: Our own thumbnail.
    unsafe {
        if visible && !SKIP_QUERY.load(Ordering::Relaxed) {
            // The dock also reads the source size to place it.
            let _ = windows::Win32::Graphics::Dwm::DwmQueryThumbnailSourceSize(thumbnail);
        }
        let _ = DwmUpdateThumbnailProperties(thumbnail, &properties);
    }
}
/// After creating, registering, updating and showing, in order.
static STEPS: [AtomicI64; 4] = [const { AtomicI64::new(0) }; 4];
static STEP_SUMS: [AtomicI64; 4] = [const { AtomicI64::new(0) }; 4];

fn now() -> i64 {
    let mut value = 0;
    // SAFETY: Writes one integer.
    unsafe {
        QueryPerformanceCounter(&mut value);
    }
    value
}

fn ms(ticks: i64) -> f64 {
    let mut frequency = 0;
    // SAFETY: Writes one integer.
    unsafe {
        QueryPerformanceFrequency(&mut frequency);
    }
    ticks as f64 * 1000.0 / frequency as f64
}

fn timing() -> DWM_TIMING_INFO {
    let mut info = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    // SAFETY: The structure has its size set.
    unsafe {
        let _ = DwmGetCompositionTimingInfo(HWND::default(), &mut info);
    }
    info
}

fn eco(enabled: bool) {
    let state = THREAD_POWER_THROTTLING_STATE {
        Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if enabled {
            THREAD_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        },
    };
    // SAFETY: Sized structure for the current thread.
    unsafe {
        let _ = SetThreadInformation(
            GetCurrentThread(),
            ThreadPowerThrottling,
            (&raw const state).cast::<c_void>(),
            size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn no_transitions(hwnd: HWND) {
    let disabled = BOOL::from(true);
    // SAFETY: Live window, value outlives the call.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const disabled).cast(),
            size_of::<BOOL>() as u32,
        );
    }
}

/// The dock's `create_window`, on the listening thread.
fn stand_in_window() -> HWND {
    // SAFETY: Window creation on this thread.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            w!("MuelleSpikeStandIn"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1920,
            1080,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap_or_default();
        no_transitions(hwnd);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        hwnd
    }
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
    if hwnd.0 as isize != TARGET_HWND.load(Ordering::Relaxed) {
        return;
    }
    EVENT_AT.store(now(), Ordering::Relaxed);
    if SHOW_MODE.load(Ordering::Relaxed) == PRE_REGISTERED {
        let stand = READY_STAND_IN.swap(0, Ordering::Relaxed);
        STEPS[0].store(now(), Ordering::Relaxed);
        STEPS[1].store(now(), Ordering::Relaxed);
        show_pre_registered(true);
        STEPS[2].store(now(), Ordering::Relaxed);
        SHOWN_STAND_IN.store(stand, Ordering::Relaxed);
        SHOWN_AT.store(now(), Ordering::Relaxed);
        return;
    }
    let ready = READY_STAND_IN.swap(0, Ordering::Relaxed);
    let stand = if ready != 0 {
        HWND(ready as *mut _)
    } else {
        stand_in_window()
    };
    STEPS[0].store(now(), Ordering::Relaxed);
    // SAFETY: Our own windows and thumbnail.
    unsafe {
        let Ok(thumbnail) = DwmRegisterThumbnail(stand, hwnd) else {
            return;
        };
        STEPS[1].store(now(), Ordering::Relaxed);
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: TARGET,
            opacity: 255,
            fVisible: true.into(),
            ..Default::default()
        };
        let _ = DwmUpdateThumbnailProperties(thumbnail, &properties);
        STEPS[2].store(now(), Ordering::Relaxed);
        match SHOW_MODE.load(Ordering::Relaxed) {
            1 => {
                let _ = ShowWindow(stand, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNA);
            }
            3 => {
                let _ = SetWindowPos(
                    stand,
                    None,
                    0,
                    0,
                    1920,
                    1080,
                    SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
                );
            }
            4 => {}
            2 => {
                let _ = SetWindowPos(
                    stand,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    1920,
                    1080,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            _ => {
                let _ = SetWindowPos(
                    stand,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        THUMB.store(thumbnail, Ordering::Relaxed);
    }
    SHOWN_STAND_IN.store(stand.0 as isize, Ordering::Relaxed);
    SHOWN_AT.store(now(), Ordering::Relaxed);
}

/// Between minimizes: hidden, or (modes 3, 4) already shown.
fn park(stand: HWND) {
    // SAFETY: Our own window.
    unsafe {
        match SHOW_MODE.load(Ordering::Relaxed) {
            3 => {
                let _ = SetWindowPos(
                    stand,
                    Some(HWND_TOPMOST),
                    -32000,
                    -32000,
                    1,
                    1,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            4 | PRE_REGISTERED => {
                let _ = SetWindowPos(
                    stand,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    1920,
                    1080,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            _ => {
                let _ = ShowWindow(stand, SW_HIDE);
            }
        }
    }
}

/// The dock's UI thread: waits in `GetMessage`, as the idle dock does.
fn listener(eco_qos: bool) {
    eco(eco_qos);
    // SAFETY: Hook and windows owned by this thread.
    unsafe {
        LISTENER_ID.store(GetCurrentThreadId() as isize, Ordering::Relaxed);
        let hook = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZESTART,
            None,
            Some(on_minimize),
            std::process::id(),
            0,
            windows::Win32::UI::WindowsAndMessaging::WINEVENT_OUTOFCONTEXT,
        );
        if KEEP_READY.load(Ordering::Relaxed) {
            let ready = stand_in_window();
            park(ready);
            if SHOW_MODE.load(Ordering::Relaxed) == PRE_REGISTERED
                && let Ok(thumbnail) =
                    DwmRegisterThumbnail(ready, HWND(TARGET_HWND.load(Ordering::Relaxed) as *mut _))
            {
                PRE_THUMB.store(thumbnail, Ordering::Relaxed);
                show_pre_registered(false);
            }
            READY_STAND_IN.store(ready.0 as isize, Ordering::Relaxed);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == HIDE_STAND_IN && SHOW_MODE.load(Ordering::Relaxed) == PRE_REGISTERED {
                show_pre_registered(false);
                READY_STAND_IN.store(SHOWN_STAND_IN.swap(0, Ordering::Relaxed), Ordering::Relaxed);
                eco(eco_qos);
                continue;
            }
            if msg.message == HIDE_STAND_IN {
                let thumbnail = THUMB.swap(0, Ordering::Relaxed);
                if thumbnail != 0 {
                    let _ = DwmUnregisterThumbnail(thumbnail);
                }
                let stand = HWND(SHOWN_STAND_IN.swap(0, Ordering::Relaxed) as *mut _);
                if KEEP_READY.load(Ordering::Relaxed) {
                    park(stand);
                    READY_STAND_IN.store(stand.0 as isize, Ordering::Relaxed);
                } else {
                    let _ = DestroyWindow(stand);
                }
                // Back to idle, as the dock is between minimizes.
                eco(eco_qos);
                continue;
            }
            DispatchMessageW(&msg);
        }
        let thumbnail = PRE_THUMB.swap(0, Ordering::Relaxed);
        if thumbnail != 0 {
            let _ = DwmUnregisterThumbnail(thumbnail);
        }
        let ready = READY_STAND_IN.swap(0, Ordering::Relaxed);
        if ready != 0 {
            let _ = DestroyWindow(HWND(ready as *mut _));
        }
        let _ = UnhookWinEvent(hook);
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

fn run(name: &str, eco_qos: bool, trim: bool, keep_ready: bool, target: HWND) {
    KEEP_READY.store(keep_ready, Ordering::Relaxed);
    let listener_handle = thread::spawn(move || listener(eco_qos));
    pump(Duration::from_millis(300));
    let (mut latencies, mut shows, mut flashes, mut content) = (Vec::new(), Vec::new(), 0, 0);
    for _ in 0..RUNS {
        // SAFETY: Our own window.
        unsafe {
            let _ = ShowWindow(target, SW_SHOWNOACTIVATE);
        }
        pump(Duration::from_millis(250));
        if trim {
            // SAFETY: This process's own working set, as the idle dock trims it.
            unsafe {
                let _ = EmptyWorkingSet(GetCurrentProcess());
            }
            pump(Duration::from_millis(100));
        }
        EVENT_AT.store(0, Ordering::Relaxed);
        SHOWN_AT.store(0, Ordering::Relaxed);
        let info = timing();
        // SAFETY: Our own window; the transition is off, so it vanishes now.
        unsafe {
            let _ = ShowWindow(target, SW_SHOWMINNOACTIVE);
        }
        let hidden = now();
        pump(Duration::from_millis(150));
        let (event, shown) = (
            EVENT_AT.load(Ordering::Relaxed),
            SHOWN_AT.load(Ordering::Relaxed),
        );
        if shown == 0 {
            flashes += 1;
            latencies.push(f64::NAN);
            continue;
        }
        latencies.push(ms(event - hidden));
        let mut previous = event;
        for (step, sum) in STEPS.iter().zip(&STEP_SUMS) {
            let at = if std::ptr::eq(step, &STEPS[3]) {
                shown
            } else {
                step.load(Ordering::Relaxed)
            };
            sum.fetch_add(at - previous, Ordering::Relaxed);
            previous = at;
        }
        shows.push(ms(shown - event));
        // VSyncs strictly between the window vanishing and the stand-in going up.
        let period = info.qpcRefreshPeriod as i64;
        let vblank = info.qpcVBlank as i64;
        if period > 0 {
            let index = |at: i64| (at - vblank).div_euclid(period);
            if index(shown) > index(hidden) {
                flashes += 1;
            }
        }
        // The window's own colour where it was: the stand-in shows its content.
        // SAFETY: Reads one pixel of the screen.
        let pixel = unsafe {
            let screen = windows::Win32::Graphics::Gdi::GetDC(None);
            let pixel = windows::Win32::Graphics::Gdi::GetPixel(
                screen,
                (TARGET.left + TARGET.right) / 2,
                (TARGET.top + TARGET.bottom) / 2,
            );
            windows::Win32::Graphics::Gdi::ReleaseDC(None, screen);
            pixel.0
        };
        if pixel == WINDOW_COLOUR {
            content += 1;
        }
        if let Some(id) = listener_thread_id() {
            // SAFETY: Posts to our listener thread.
            unsafe {
                let _ = PostThreadMessageW(id, HIDE_STAND_IN, WPARAM(0), LPARAM(0));
            }
        }
        pump(Duration::from_millis(60));
    }
    if let Some(id) = listener_thread_id() {
        // SAFETY: Posts to our listener thread.
        unsafe {
            let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    let _ = listener_handle.join();
    LISTENER_ID.store(0, Ordering::Relaxed);
    let mean = |index: usize| ms(STEP_SUMS[index].swap(0, Ordering::Relaxed)) / RUNS as f64;
    println!(
        "    mean: create {:.2} ms, DwmRegisterThumbnail {:.2}, DwmUpdateThumbnailProperties {:.2}, SetWindowPos(show) {:.2}",
        mean(0),
        mean(1),
        mean(2),
        mean(3)
    );
    latencies.sort_by(f64::total_cmp);
    shows.sort_by(f64::total_cmp);
    let pick = |values: &[f64], q: f64| {
        values
            .get(((values.len() as f64 - 1.0) * q) as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    println!(
        "{name:<34} event after hide: p50 {:5.2} ms p90 {:5.2} max {:5.2} | stand-in up: p50 {:4.2} ms max {:4.2} | vsync in gap {flashes}/{RUNS} | content shown {content}/{RUNS}",
        pick(&latencies, 0.5),
        pick(&latencies, 0.9),
        pick(&latencies, 1.0),
        pick(&shows, 0.5),
        pick(&shows, 1.0),
    );
}

static LISTENER_ID: AtomicIsize = AtomicIsize::new(0);

fn listener_thread_id() -> Option<u32> {
    let id = LISTENER_ID.load(Ordering::Relaxed);
    (id != 0).then_some(id as u32)
}

fn main() {
    // SAFETY: Our own classes and window.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleSpikeMinFlash"),
            hbrBackground: HBRUSH(CreateSolidBrush(COLORREF(WINDOW_COLOUR)).0),
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleSpikeStandIn"),
            ..Default::default()
        });
        // A tool window: Muelle does not track it, so the installed dock leaves it alone.
        let Ok(target) = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("MuelleSpikeMinFlash"),
            w!("min flash"),
            WS_OVERLAPPEDWINDOW,
            TARGET.left,
            TARGET.top,
            TARGET.right - TARGET.left,
            TARGET.bottom - TARGET.top,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        no_transitions(target);
        TARGET_HWND.store(target.0 as isize, Ordering::Relaxed);
        let info = timing();
        println!(
            "refresh {:.2} Hz",
            info.rateRefresh.uiNumerator as f64 / info.rateRefresh.uiDenominator.max(1) as f64
        );
        for (name, eco_qos, trim, keep_ready, mode, skip_query) in [
            ("idle dock, made on the event", true, true, false, 0, false),
            (
                "idle dock, kept ready (v0.1.42)",
                true,
                true,
                true,
                2,
                false,
            ),
            ("pre-shown full screen", true, true, true, 4, false),
            (
                "pre-shown + pre-registered",
                true,
                true,
                true,
                PRE_REGISTERED,
                false,
            ),
            (
                "same, size read ahead",
                true,
                true,
                true,
                PRE_REGISTERED,
                true,
            ),
        ] {
            SHOW_MODE.store(mode, Ordering::Relaxed);
            SKIP_QUERY.store(skip_query, Ordering::Relaxed);
            run(name, eco_qos, trim, keep_ready, target);
        }
        let _ = DestroyWindow(target);
    }
}
