//! Issue #249: what an always-shown, empty stand-in host costs while nothing
//! minimizes. Compares the idle desktop with the host hidden and shown (a
//! hidden thumbnail of a small window armed in it): DWM frames composed, the
//! dock process's CPU time, and the user notification state (a covering
//! window must not read as a full-screen app).

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{thread::sleep, time::Duration};

use windows::{
    Win32::{
        Foundation::{COLORREF, FILETIME, HWND, POINT},
        Graphics::Dwm::{
            DWM_THUMBNAIL_PROPERTIES, DWM_TIMING_INFO, DWM_TNP_OPACITY, DWM_TNP_VISIBLE,
            DwmGetCompositionTimingInfo, DwmRegisterThumbnail, DwmUnregisterThumbnail,
            DwmUpdateThumbnailProperties,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
        UI::{
            Shell::SHQueryUserNotificationState,
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, HWND_TOPMOST,
                LWA_ALPHA, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
                SetWindowPos, ShowWindow, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
                WS_POPUP, WindowFromPoint,
            },
        },
    },
    core::w,
};

const WINDOW: Duration = Duration::from_secs(3);

fn frames() -> u64 {
    let mut timing = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Fills one struct.
    let _ = unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing) };
    timing.cFrame
}

fn cpu_ms() -> f64 {
    let (mut a, mut b, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: Our own process.
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user) };
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ticks(kernel) + ticks(user)) as f64 / 10_000.0
}

fn measure(label: &str) {
    let (f0, c0) = (frames(), cpu_ms());
    sleep(WINDOW);
    let (f1, c1) = (frames(), cpu_ms());
    // SAFETY: Read-only query.
    let state = unsafe { SHQueryUserNotificationState() }.map_or(-1, |state| state.0);
    println!(
        "{label:<32} DWM frames/s {:6.1} | our CPU {:5.2} ms | notification state {state}",
        (f1 - f0) as f64 / WINDOW.as_secs_f64(),
        c1 - c0,
    );
}

unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    w: windows::Win32::Foundation::WPARAM,
    l: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn main() {
    // SAFETY: Our own windows and thumbnail, all released below.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleSpikeStandInCost"),
            ..Default::default()
        });
        let make = |ex, x, y, cx, cy| {
            CreateWindowExW(
                ex,
                w!("MuelleSpikeStandInCost"),
                w!("Muelle stand-in cost"),
                WS_POPUP,
                x,
                y,
                cx,
                cy,
                None,
                None,
                Some(instance.into()),
                None,
            )
        };
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        // `--inset N`: the host leaves the screen's top N rows out.
        let inset = std::env::args()
            .skip_while(|arg| arg != "--inset")
            .nth(1)
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        println!("host leaves {inset} top rows out");
        let Ok(host) = make(
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            0,
            inset,
            width,
            height - inset,
        ) else {
            return;
        };
        let _ = SetLayeredWindowAttributes(host, COLORREF(0), 255, LWA_ALPHA);
        // A small source window, as the front window would be.
        let Ok(source) = make(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            width - 260,
            height - 260,
            200,
            150,
        ) else {
            return;
        };
        let _ = ShowWindow(source, SW_SHOWNOACTIVATE);
        sleep(Duration::from_millis(500));

        for round in 1..=1 {
            println!("round {round}");
            measure("host hidden");
            let _ = SetWindowPos(
                host,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let Ok(thumbnail) = DwmRegisterThumbnail(host, source) else {
                return;
            };
            let _ = DwmUpdateThumbnailProperties(
                thumbnail,
                &DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                    opacity: 255,
                    fVisible: false.into(),
                    ..Default::default()
                },
            );
            sleep(Duration::from_millis(300));
            let hit = WindowFromPoint(POINT {
                x: width / 2,
                y: height / 2,
            });
            println!("    host hit by the pointer: {}", hit == host);
            measure("host shown, thumbnail armed");
            let _ = DwmUnregisterThumbnail(thumbnail);
            let _ = ShowWindow(host, SW_HIDE);
            sleep(Duration::from_millis(300));
        }
        let _ = DestroyWindow(source);
        let _ = DestroyWindow(host);
    }
}
