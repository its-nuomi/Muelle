//! Read-only: lists the hidden-icons flyout windows (Windows 10 and 11
//! classes) with what Win32 and DWM say about them. Changes nothing.
//!
//! cargo run -p spikes --bin spike_overflow_state

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_EXSTYLE, GetClassNameW, GetLayeredWindowAttributes, GetWindowLongPtrW,
            GetWindowRect, IsWindowVisible, LAYERED_WINDOW_ATTRIBUTES_FLAGS, WS_EX_LAYERED,
        },
    },
    core::BOOL,
};

unsafe extern "system" fn each(window: HWND, _: LPARAM) -> BOOL {
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(window, &mut name) } as usize;
    let class = String::from_utf16_lossy(&name[..len]);
    if class == "TopLevelWindowForOverflowXamlIsland" || class == "NotifyIconOverflowWindow" {
        let mut rect = RECT::default();
        let _ = unsafe { GetWindowRect(window, &mut rect) };
        let mut cloaked = 0u32;
        let _ = unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        };
        let ex = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
        let layered = ex & WS_EX_LAYERED.0 as isize != 0;
        let mut alpha = 255u8;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        if layered {
            let _ = unsafe {
                GetLayeredWindowAttributes(window, None, Some(&mut alpha), Some(&mut flags))
            };
        }
        println!(
            "{class} {:?} visible={} cloaked={cloaked} layered={layered} alpha={alpha} flags={} rect=({},{})-({},{})",
            window.0,
            unsafe { IsWindowVisible(window) }.as_bool(),
            flags.0,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom
        );
    }
    BOOL(1)
}

fn main() {
    let _ = unsafe { EnumWindows(Some(each), LPARAM(0)) };
}
