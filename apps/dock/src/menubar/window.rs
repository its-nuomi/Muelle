//! Window procedures of the bar and its copies, its hit testing, and the
//! low-level mouse hook that closes an open popup on an outside click.

use muelle_shell::launcher;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::GetCapture,
        WindowsAndMessaging::{
            CallNextHookEx, DefWindowProcW, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSLLHOOKSTRUCT,
            PBT_POWERSETTINGCHANGE, PostMessageW, SetCursor, WM_ACTIVATE, WM_CAPTURECHANGED,
            WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
            WM_NCHITTEST, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE,
            WM_TIMECHANGE, WM_TIMER, WM_XBUTTONDOWN,
        },
    },
};

use crate::app;

use super::{
    ACCESSORIES_CHANGED, AUDIO_CHANGED, AUDIO_TICK, AUDIO_TICK_PENDING, BLUETOOTH_CHANGED,
    DISMISS_ISLAND, HIDE_ANIMATION_DONE, HIDE_ANIMATION_TIMER, INPUT_TIMER, ISLAND_HOVER_TIMER,
    MEDIA_CHANGED, MONITOR_TIMER, MUSIC_FOCUS_LOST, MUSIC_LEVELS_CHANGED, MirrorEvent,
    NOTICE_TIMER, PANEL_CLOSE_DONE, PANEL_CLOSE_TIMER, POINTER_TIMER, PROGRESS_TIMER,
    REGISTRY_CHANGED, SECONDS_TIMER, SHELF_DRAG, SHRINK_WINDOW, SPI_SETWORKAREA, STATUS_CHANGED,
    TICK, TICK_PENDING, TRACK_GAP_TIMER, TRAY_CHANGED, TRAY_REGISTRY_CHANGED, VOLUME_CAPTURE_LOST,
    VOLUME_TIMER, WM_MOUSELEAVE, WM_POWERBROADCAST,
};

/// Where a bar's window takes the pointer and where its popup's hook sees a
/// click as inside, in screen pixels. Each bar (one per display) has its own.
#[derive(Clone, Copy, Default)]
pub(super) struct HitZones {
    pub(super) bar_top: i32,
    pub(super) bar_bottom: i32,
    /// The island, from left to right.
    pub(super) triggers: (i32, i32),
    /// AI capsules apart from the island, else empty.
    pub(super) usage: (i32, i32),
    /// The popup under it, with its bottom edge.
    pub(super) panel: (i32, i32),
    pub(super) panel_bottom: i32,
    /// The speaker icon while its volume slider is open, else empty.
    pub(super) speaker: (i32, i32),
    /// The shelf's capsule beside the island, else empty.
    pub(super) shelf: (i32, i32),
}

impl HitZones {
    /// Whether a click at `point` stays with the open popup.
    pub(super) fn keeps(&self, point: POINT) -> bool {
        let within = |(left, right): (i32, i32)| point.x >= left && point.x < right;
        let in_bar = point.y >= self.bar_top && point.y < self.bar_bottom;
        let in_panel = point.y >= self.bar_bottom && point.y < self.panel_bottom;
        (in_bar
            && (within(self.triggers)
                || within(self.usage)
                || within(self.speaker)
                || within(self.shelf)))
            || (in_panel && within(self.panel))
    }

    /// Whether the window lets the pointer through at `(x, y)`: below the
    /// bar, beside or under its popup.
    pub(super) fn passes(&self, x: i32, y: i32) -> bool {
        y >= self.bar_bottom && (y >= self.panel_bottom || x < self.panel.0 || x >= self.panel.1)
    }
}

pub(super) static HIT_ZONES: std::sync::Mutex<Vec<(isize, HitZones)>> =
    std::sync::Mutex::new(Vec::new());

pub(super) fn hit_zones(window: isize) -> HitZones {
    HIT_ZONES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(id, _)| *id == window)
        .map_or_else(HitZones::default, |(_, zones)| *zones)
}

pub(super) fn set_hit_zones(window: isize, zones: Option<HitZones>) {
    let mut all = HIT_ZONES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.retain(|(id, _)| *id != window);
    all.extend(zones.map(|zones| (window, zones)));
}

/// The bar window's hit test: through its transparent area, else as usual.
pub(super) fn hit_test(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let x = (l.0 & 0xFFFF) as i16 as i32;
    let y = (l.0 >> 16) as i16 as i32;
    if hit_zones(hwnd.0 as isize).passes(x, y) {
        return LRESULT(-1);
    }
    // SAFETY: Default hit testing for the bar and the island.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}
/// The hook exists only while the island is expanded.
pub(super) static ISLAND_HOOK_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The window of a copy of the bar on another display: the bar's gestures,
/// popups, hiding and music keys, as on the primary bar.
pub(super) unsafe extern "system" fn mirror_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    let at = || ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // DirectComposition renders the window (`WS_EX_NOREDIRECTIONBITMAP`);
        // never let `DefWindowProcW` run GDI background erasure on resize.
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => MirrorEvent::Dismiss,
        WM_KEYDOWN => MirrorEvent::Key(w.0 as u16, l.0 as usize & (1 << 30) != 0),
        WM_CHAR => MirrorEvent::Char(w.0 as u16),
        // As on the primary bar: look again once the focus has settled.
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), MUSIC_FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        MUSIC_FOCUS_LOST => MirrorEvent::FocusLost,
        WM_LBUTTONDOWN => {
            launcher::note_menu_bar_press();
            let (x, y) = at();
            MirrorEvent::Press(x, y)
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            MirrorEvent::Release(x, y)
        }
        WM_RBUTTONUP => {
            let (x, y) = at();
            MirrorEvent::Context(x, y)
        }
        WM_MOUSEMOVE => {
            let (x, y) = at();
            MirrorEvent::PointerMoved(x, y)
        }
        WM_MOUSELEAVE => MirrorEvent::CheckPointer,
        WM_MOUSEWHEEL => {
            let point = POINT {
                x: (l.0 & 0xFFFF) as i16 as i32,
                y: (l.0 >> 16) as i16 as i32,
            };
            if app::menu_bar_mirror_event(
                hwnd,
                MirrorEvent::Scroll(point, (w.0 >> 16) as u16 as i16),
            ) {
                return LRESULT(0);
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        WM_TIMER if w.0 == POINTER_TIMER => MirrorEvent::CheckPointer,
        WM_TIMER if w.0 == ISLAND_HOVER_TIMER => MirrorEvent::IslandHover,
        WM_TIMER if w.0 == PANEL_CLOSE_TIMER => MirrorEvent::FinishPanelClose(None),
        WM_TIMER if w.0 == HIDE_ANIMATION_TIMER => MirrorEvent::FinishHide(None),
        WM_TIMER if w.0 == VOLUME_TIMER => MirrorEvent::VolumeFlush,
        WM_TIMER if w.0 == PROGRESS_TIMER => MirrorEvent::ProgressTick,
        HIDE_ANIMATION_DONE => MirrorEvent::FinishHide(Some(w.0)),
        PANEL_CLOSE_DONE => MirrorEvent::FinishPanelClose(Some(w.0)),
        SHRINK_WINDOW => MirrorEvent::FinishWindowShrink,
        DISMISS_ISLAND => MirrorEvent::Dismiss,
        WM_DPICHANGED => MirrorEvent::DpiChanged,
        // Outside the dock's borrow: the drag runs its own message loop.
        SHELF_DRAG => {
            crate::shelf::drag_out(w.0 as u64);
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            // Avoid reentering the app borrow inside Set/ReleaseCapture.
            unsafe {
                let _ = PostMessageW(Some(hwnd), VOLUME_CAPTURE_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        // A delayed notification must not cancel a newer drag.
        VOLUME_CAPTURE_LOST if unsafe { GetCapture() } != hwnd => MirrorEvent::CaptureLost,
        WM_NCHITTEST => return hit_test(hwnd, msg, w, l),
        WM_SETCURSOR => {
            // SAFETY: Keep the standard arrow throughout the bar.
            if let Ok(arrow) = unsafe { LoadCursorW(None, IDC_ARROW) } {
                unsafe { SetCursor(Some(arrow)) };
                return LRESULT(1);
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        // SAFETY: Standard forwarding of unhandled messages.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    app::menu_bar_mirror_event(hwnd, event);
    LRESULT(0)
}

pub(super) unsafe extern "system" fn bar_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    match msg {
        // Deliver the click without activating a persistent shell surface.
        // The music popup requests keyboard focus explicitly when opened.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // DirectComposition renders the window (`WS_EX_NOREDIRECTIONBITMAP`);
        // never let `DefWindowProcW` run GDI background erasure on resize.
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => {
            // Alt+F4 closes the focused popup, never the persistent bar window.
            app::menu_bar_dismiss_island();
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            app::menu_bar_music_key(w.0 as u16, l.0 as usize & (1 << 30) != 0);
            return LRESULT(0);
        }
        WM_CHAR => {
            app::menu_bar_music_char(w.0 as u16);
            return LRESULT(0);
        }
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            // Activation messages can arrive inside our own focus changes.
            // Defer the app borrow until SetForegroundWindow has returned.
            unsafe {
                let _ = PostMessageW(Some(hwnd), MUSIC_FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
        }
        MUSIC_FOCUS_LOST => app::menu_bar_music_focus_lost(),
        TRAY_CHANGED => app::menu_bar_tray_changed(false),
        TRAY_REGISTRY_CHANGED => app::menu_bar_tray_changed(true),
        WM_RBUTTONUP => {
            app::menu_bar_tray_context((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32)
        }
        WM_LBUTTONDOWN => {
            launcher::note_menu_bar_press();
            app::menu_bar_slider_press((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
        }
        WM_LBUTTONUP => {
            let x = (l.0 & 0xFFFF) as i16;
            let y = (l.0 >> 16) as i16;
            if !app::menu_bar_slider_release(Some((f32::from(x), f32::from(y)))) {
                app::menu_bar_clicked(f32::from(x), f32::from(y));
            }
        }
        WM_MOUSEMOVE => {
            let x = (l.0 & 0xFFFF) as i16;
            let y = (l.0 >> 16) as i16;
            app::menu_bar_pointer_moved(f32::from(x), f32::from(y));
        }
        WM_MOUSELEAVE => app::menu_bar_check_pointer(),
        WM_MOUSEWHEEL => {
            let delta = (w.0 >> 16) as u16 as i16;
            let point = POINT {
                x: (l.0 & 0xFFFF) as i16 as i32,
                y: (l.0 >> 16) as i16 as i32,
            };
            if app::menu_bar_scrolled(point, delta) {
                return LRESULT(0);
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        WM_TIMER if w.0 == POINTER_TIMER => app::menu_bar_check_pointer(),
        WM_TIMER if w.0 == ISLAND_HOVER_TIMER => app::menu_bar_island_hover_tick(),
        WM_TIMER if w.0 == VOLUME_TIMER => app::menu_bar_volume_flush(),
        WM_TIMER if w.0 == PROGRESS_TIMER => app::menu_bar_progress_tick(),
        WM_TIMER if w.0 == MONITOR_TIMER => app::menu_bar_monitor_tick(),
        WM_TIMER if w.0 == INPUT_TIMER => app::menu_bar_input_tick(),
        WM_TIMER if w.0 == SECONDS_TIMER => app::menu_bar_seconds_tick(),
        WM_TIMER if w.0 == NOTICE_TIMER => app::menu_bar_claude_changed(),
        WM_TIMER if w.0 == TRACK_GAP_TIMER => app::menu_bar_media_changed(),
        WM_CAPTURECHANGED => {
            // Avoid reentering the app borrow inside Set/ReleaseCapture.
            unsafe {
                let _ = PostMessageW(Some(hwnd), VOLUME_CAPTURE_LOST, WPARAM(0), LPARAM(0));
            }
        }
        VOLUME_CAPTURE_LOST => {
            // A delayed notification must not cancel a newer drag.
            if unsafe { GetCapture() } != hwnd {
                app::menu_bar_slider_release(None);
            }
        }
        WM_TIMER if w.0 == HIDE_ANIMATION_TIMER => app::menu_bar_finish_hide(None),
        HIDE_ANIMATION_DONE => app::menu_bar_finish_hide(Some(w.0)),
        WM_TIMER if w.0 == PANEL_CLOSE_TIMER => app::menu_bar_finish_panel_close(None),
        PANEL_CLOSE_DONE => app::menu_bar_finish_panel_close(Some(w.0)),
        SHRINK_WINDOW => app::menu_bar_finish_window_shrink(),
        DISMISS_ISLAND => app::menu_bar_dismiss_island(),
        // Outside the dock's borrow: the drag runs its own message loop.
        SHELF_DRAG => crate::shelf::drag_out(w.0 as u64),
        crate::shelf::CHANGED => app::menu_bar_shelf_changed(),
        REGISTRY_CHANGED => app::menu_bar_registry_changed(),
        ACCESSORIES_CHANGED => app::menu_bar_accessories_changed(),
        MEDIA_CHANGED => app::menu_bar_media_changed(),
        BLUETOOTH_CHANGED => app::menu_bar_bluetooth_changed(),
        AUDIO_CHANGED => {
            if !AUDIO_TICK_PENDING.swap(true, Ordering::Relaxed) {
                unsafe {
                    let _ = PostMessageW(Some(hwnd), AUDIO_TICK, WPARAM(0), LPARAM(0));
                }
            }
        }
        MUSIC_LEVELS_CHANGED => {
            app::menu_bar_music_levels_changed();
        }
        AUDIO_TICK => {
            AUDIO_TICK_PENDING.store(false, Ordering::Relaxed);
            app::menu_bar_audio_changed();
        }
        WM_SETCURSOR => {
            // SAFETY: Keep the standard arrow throughout the bar and popups.
            if let Ok(arrow) = unsafe { LoadCursorW(None, IDC_ARROW) } {
                unsafe { SetCursor(Some(arrow)) };
                return LRESULT(1);
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        WM_NCHITTEST => return hit_test(hwnd, msg, w, l),
        // The minute changed, the charger was plugged or unplugged, the
        // network or volume changed, or a Windows setting (taskbar buttons).
        // Nothing the bar shows depends on the work area.
        WM_SETTINGCHANGE if w.0 == SPI_SETWORKAREA => {}
        // Some of these are sent while the dock is busy reserving space, and
        // updating then was dropped. From the message loop the dock is never
        // busy, and a burst of them makes a single update.
        // WM_TIMECHANGE: the clock or time zone was changed.
        WM_TIMER | WM_POWERBROADCAST | WM_TIMECHANGE | STATUS_CHANGED | WM_SETTINGCHANGE
        | WM_DPICHANGED => {
            if msg == WM_POWERBROADCAST && matches!(w.0, 7 | 18) {
                app::menu_bar_accessories_reset();
            }
            if msg == WM_POWERBROADCAST && w.0 == PBT_POWERSETTINGCHANGE as usize {
                // SAFETY: Windows owns the setting payload for this message.
                unsafe {
                    muelle_shell::power::power_setting_changed(l);
                }
            }
            if !TICK_PENDING.swap(true, Ordering::Relaxed) {
                // SAFETY: Posting to our own live window.
                unsafe {
                    let _ = PostMessageW(Some(hwnd), TICK, WPARAM(0), LPARAM(0));
                }
            }
        }
        TICK => {
            TICK_PENDING.store(false, Ordering::Relaxed);
            app::menu_bar_tick();
        }
        // SAFETY: Standard forwarding of unhandled messages.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

pub(super) unsafe extern "system" fn outside_click_proc(
    code: i32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if code >= 0
        && matches!(
            w.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        // SAFETY: Windows provides an MSLLHOOKSTRUCT for mouse hook actions.
        let point = unsafe { (*(l.0 as *const MSLLHOOKSTRUCT)).pt };
        // The bar whose popup is open, on whichever display.
        let window = ISLAND_HOOK_WINDOW.load(Ordering::Relaxed);
        if window != 0 && !hit_zones(window).keeps(point) {
            {
                // SAFETY: The window remains live until the hook is removed in Drop.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        DISMISS_ISLAND,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }
    }
    // SAFETY: Never consume the click; the target application must receive it.
    unsafe { CallNextHookEx(None, code, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        Win32::{
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, HTCLIENT, MA_NOACTIVATE, RegisterClassW,
                SendMessageW, WM_MOUSEACTIVATE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_POPUP,
            },
        },
        core::w,
    };

    #[test]
    #[ignore = "Own hidden native bar HWNDs only; no input injection or foreground changes"]
    fn native_bar_activation_preserves_the_pointer_click_without_taking_focus()
    -> windows::core::Result<()> {
        for (class, procedure) in [
            (
                w!("MuellePrimaryActivationProbe"),
                bar_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            ),
            (
                w!("MuelleMirrorActivationProbe"),
                mirror_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            ),
        ] {
            unsafe {
                let instance = GetModuleHandleW(None)?;
                RegisterClassW(&WNDCLASSW {
                    hInstance: instance.into(),
                    lpszClassName: class,
                    lpfnWndProc: Some(procedure),
                    ..Default::default()
                });
                let window = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class,
                    w!(""),
                    WS_POPUP,
                    -32000,
                    -32000,
                    1,
                    1,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )?;
                let result = SendMessageW(
                    window,
                    WM_MOUSEACTIVATE,
                    Some(WPARAM(window.0 as usize)),
                    Some(LPARAM(((WM_LBUTTONDOWN << 16) | HTCLIENT) as isize)),
                );
                DestroyWindow(window)?;
                assert_eq!(
                    result.0, MA_NOACTIVATE as isize,
                    "native bar click must be delivered without activating the persistent window"
                );
            }
        }
        Ok(())
    }
}
