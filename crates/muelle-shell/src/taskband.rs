//! Where apps send their taskbar buttons' overlay icons (issue #65): the
//! red dot or unread count Slack, Zoom or Teams put on their button.
//!
//! Windows has no way to read another app's overlay. But an app does not
//! talk to the taskbar directly: its `ITaskbarList` finds the window to send
//! each call to in the `TaskbandHWND` property of the taskbar
//! (`Shell_TrayWnd`), normally Explorer's own task band (`MSTaskSwWClass`).
//! Pointing that property at a window of ours brings us the calls, as
//! ManagedShell-based taskbars (RetroBar, Cairo) do with Explorer running.
//!
//! The taskbar is hidden while the dock runs, so Explorer missing those
//! calls shows nowhere; the property goes back to Explorer when the dock
//! stops, and the watchdog gives it back if the dock dies.
//!
//! An app reads the property when it creates its `ITaskbarList`: apps
//! started after the dock reach it, one already running may keep talking to
//! Explorer until it is restarted.

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumChildWindows, GetClassNameW, GetPropW, IsWindow, SetPropW, WM_USER,
        },
    },
    core::{BOOL, PCWSTR, w},
};

const PROPERTY: PCWSTR = w!("TaskbandHWND");
/// The class of the window that takes the calls, so the watchdog can tell
/// a property left behind by a dock that died.
pub const WINDOW_CLASS: PCWSTR = w!("MuelleTaskband");

/// `ITaskbarList3::SetOverlayIcon`: the button's window in `wParam`, the icon
/// in `lParam` (null to remove it). The caller may destroy the icon once the
/// message returns: copy it before.
pub const SET_OVERLAY_ICON: u32 = WM_USER + 79;
/// `ITaskbarList3::SetProgressValue`: the button's window in `wParam`, how
/// much is done in `lParam`, scaled to `0..=0xFFFF` whatever the app's own
/// total.
pub const SET_PROGRESS_VALUE: u32 = WM_USER + 64;
/// `ITaskbarList3::SetProgressState`: the button's window in `wParam`, a
/// `TBPF_*` flag in `lParam`.
pub const SET_PROGRESS_STATE: u32 = WM_USER + 65;
/// Every `ITaskbarList` call arrives in this range of messages (progress,
/// thumbnail buttons, tabs...); answered with success, as the hidden
/// taskbar would show none of them.
pub const CALLS: std::ops::RangeInclusive<u32> = (WM_USER + 50)..=(WM_USER + 100);

/// What a taskbar button's progress bar shows, as Explorer draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressState {
    /// Green on the taskbar: work going on.
    Normal,
    Paused,
    Error,
    /// Busy, with no fraction to show.
    Indeterminate,
}

/// A taskbar button's progress bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub state: ProgressState,
    /// How much is done, from 0 to 1.
    pub fraction: f32,
}

impl Progress {
    /// The bar after `SetProgressState`, from `current`; `None` once the app
    /// removes it (`TBPF_NOPROGRESS`).
    pub fn with_state(current: Option<Progress>, flags: isize) -> Option<Progress> {
        // TBPF_INDETERMINATE 1, TBPF_NORMAL 2, TBPF_ERROR 4, TBPF_PAUSED 8.
        let state = match flags {
            0 => return None,
            flags if flags & 1 != 0 => ProgressState::Indeterminate,
            flags if flags & 4 != 0 => ProgressState::Error,
            flags if flags & 8 != 0 => ProgressState::Paused,
            _ => ProgressState::Normal,
        };
        Some(Progress {
            state,
            fraction: current.map_or(0.0, |progress| progress.fraction),
        })
    }

    /// The bar after `SetProgressValue` (`raw` as the message carries it).
    /// As on the taskbar, a value shows the bar if it had none and ends an
    /// indeterminate one; a paused or failed bar stays so.
    pub fn with_value(current: Option<Progress>, raw: isize) -> Progress {
        let state = match current.map(|progress| progress.state) {
            None | Some(ProgressState::Indeterminate) => ProgressState::Normal,
            Some(state) => state,
        };
        Progress {
            state,
            fraction: raw.clamp(0, 0xFFFF) as f32 / 65535.0,
        }
    }
}

fn tray() -> Option<HWND> {
    // SAFETY: Read-only lookup with a static class name.
    crate::taskbar::explorer_taskbar()
}

/// Give external ITaskbarList callers the same task band when their class
/// lookup reaches our proxy. This only sets a property on the proxy.
pub fn mirror_target(shell: HWND, proxy: HWND) -> windows::core::Result<()> {
    // SAFETY: Both names and handles are scalar. The property belongs to our window.
    let target = unsafe { GetPropW(shell, PROPERTY) };
    if !target.is_invalid() {
        unsafe { SetPropW(proxy, PROPERTY, Some(target))? };
    }
    Ok(())
}

/// Explorer's task band, where the property points when nobody took it.
fn explorer_band(tray: HWND) -> Option<HWND> {
    unsafe extern "system" fn find(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut class = [0u16; 32];
        // SAFETY: `class` is a valid buffer; `found` points to the Option
        // below, alive for the whole enumeration.
        unsafe {
            let len = GetClassNameW(hwnd, &mut class);
            if String::from_utf16_lossy(&class[..len.max(0) as usize]) == "MSTaskSwWClass" {
                *(found.0 as *mut Option<HWND>) = Some(hwnd);
                return false.into();
            }
        }
        true.into()
    }
    let mut found: Option<HWND> = None;
    // SAFETY: The callback only writes to `found`, which outlives the call.
    unsafe {
        let _ = EnumChildWindows(Some(tray), Some(find), LPARAM(&raw mut found as isize));
    }
    found
}

/// Points the taskbar's property at `window`: from now on, apps that create
/// an `ITaskbarList` send their calls there. `false` without a taskbar or while
/// Explorer has not yet created its own task band (`MSTaskSwWClass`).
pub fn claim(window: HWND) -> bool {
    let Some(tray) = tray() else {
        return false;
    };
    if explorer_band(tray).is_none() {
        return false;
    }
    // SAFETY: A property on Explorer's window, holding a window handle.
    unsafe { SetPropW(tray, PROPERTY, Some(HANDLE(window.0))) }.is_ok()
}

/// Gives the property back to Explorer if `window` still holds it.
pub fn release(window: HWND) {
    let Some(tray) = tray() else {
        return;
    };
    // SAFETY: Read-only property lookup.
    if unsafe { GetPropW(tray, PROPERTY) }.0 == window.0 {
        give_back(tray);
    }
}

/// For the watchdog: gives the property back to Explorer if a dock left it
/// pointing at a window that is gone or is ours; another taskbar replacement
/// holding it is left alone.
pub fn restore_after_exit() {
    let Some(tray) = tray() else {
        return;
    };
    // SAFETY: Read-only lookups on window handles.
    let held = unsafe { GetPropW(tray, PROPERTY) };
    let holder = HWND(held.0);
    let stale = held.is_invalid() || !unsafe { IsWindow(Some(holder)) }.as_bool() || {
        let mut class = [0u16; 32];
        // SAFETY: `class` is a valid buffer.
        let len = unsafe { GetClassNameW(holder, &mut class) };
        // SAFETY: A static, null-terminated class name.
        let ours = unsafe { WINDOW_CLASS.to_string() }.unwrap_or_default();
        String::from_utf16_lossy(&class[..len.max(0) as usize]) == ours
    };
    if stale {
        give_back(tray);
    }
}

fn give_back(tray: HWND) {
    if let Some(band) = explorer_band(tray) {
        // SAFETY: Explorer's own task band, as Windows set it.
        let _ = unsafe { SetPropW(tray, PROPERTY, Some(HANDLE(band.0))) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calls_cover_the_overlay_icon() {
        assert!(CALLS.contains(&SET_OVERLAY_ICON));
        assert_eq!(SET_OVERLAY_ICON, 0x400 + 79);
        assert!(CALLS.contains(&SET_PROGRESS_VALUE) && CALLS.contains(&SET_PROGRESS_STATE));
    }

    #[test]
    fn progress_follows_the_taskbars_rules() {
        use ProgressState::*;
        // A value alone shows a bar, scaled from the message's 0..=0xFFFF.
        let started = Progress::with_value(None, 0x4ccc);
        assert_eq!(started.state, Normal);
        assert!((started.fraction - 0.3).abs() < 0.001);
        // Out-of-range values are clamped.
        assert_eq!(Progress::with_value(None, 0x1_0000).fraction, 1.0);
        assert_eq!(Progress::with_value(None, -5).fraction, 0.0);
        // A state keeps the fraction; paused and failed bars keep theirs.
        let paused = Progress::with_state(Some(started), 8);
        assert_eq!(
            paused.map(|p| (p.state, p.fraction)),
            Some((Paused, started.fraction))
        );
        assert_eq!(Progress::with_value(paused, 0x8000).state, Paused);
        assert_eq!(Progress::with_state(None, 4).map(|p| p.state), Some(Error));
        // A value ends an indeterminate bar.
        let busy = Progress::with_state(None, 1);
        assert_eq!(busy.map(|p| p.state), Some(Indeterminate));
        assert_eq!(Progress::with_value(busy, 0).state, Normal);
        // TBPF_NOPROGRESS removes it.
        assert_eq!(Progress::with_state(Some(started), 0), None);
        assert_eq!(Progress::with_state(None, 2).map(|p| p.state), Some(Normal));
    }

    #[test]
    #[ignore = "Points the live taskbar's TaskbandHWND at a test window for a moment"]
    fn claiming_and_releasing_gives_the_taskbar_back_to_explorer() -> windows::core::Result<()> {
        let Some(tray) = tray() else {
            return Ok(());
        };
        // SAFETY: Read-only lookups and our own hidden window.
        unsafe {
            let before = GetPropW(tray, PROPERTY);
            let window = windows::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("taskband test"),
                Default::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?;
            assert!(claim(window));
            assert_eq!(GetPropW(tray, PROPERTY).0, window.0);
            release(window);
            assert_eq!(GetPropW(tray, PROPERTY).0, before.0);
            // Left behind by a dock that died: given back.
            assert!(claim(window));
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
            restore_after_exit();
            assert_eq!(GetPropW(tray, PROPERTY).0, before.0);
        }
        Ok(())
    }
}
