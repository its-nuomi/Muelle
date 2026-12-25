//! Keeps the tooltips of the hidden icons beside their flyout, which Explorer
//! still places as if it were at the bottom of the screen.

use std::{
    sync::atomic::{AtomicIsize, Ordering},
    time::Duration,
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsWindow, IsWindowVisible, SW_HIDE, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowPos, ShowWindowAsync, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    },
};

use super::{
    hidden_icons::{
        CLOSING_FLYOUT, FlyoutAdoption, HELD_FLYOUT, HIDDEN_ICONS_MARGIN, OPENING_HIDDEN_ICONS,
        flyout_adoption, is_overflow, open_overflow,
    },
    panels,
};

/// What to do with Explorer's hover tooltip while the hidden-icons flyout
/// hangs under the menu bar (see `handle_hidden_icons_tooltip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TooltipAction {
    /// It does not cover the flyout; leave it where Explorer put it.
    Leave,
    /// Move it to this top-left corner, below the flyout.
    Move { left: i32, top: i32 },
    /// It covers the flyout and cannot fit below it on this screen.
    Hide,
}

/// Explorer places the flyout's hover tooltip where it would sit above the
/// taskbar, which is over the flyout itself once Muelle has moved the flyout
/// under the menu bar: the tooltip then covers the icon and eats its click
/// (issue #258). Below the flyout is where it belongs, `gap` pixels under
/// its bottom edge and inside `screen`; a tooltip already clear of the
/// flyout is left alone, so moving one never retriggers a move.
fn tooltip_action(tooltip: RECT, flyout: RECT, screen: RECT, gap: i32) -> TooltipAction {
    let width = tooltip.right - tooltip.left;
    let height = tooltip.bottom - tooltip.top;
    let overlaps = tooltip.left < flyout.right
        && tooltip.right > flyout.left
        && tooltip.top < flyout.bottom
        && tooltip.bottom > flyout.top;
    if width <= 0 || height <= 0 || !overlaps {
        return TooltipAction::Leave;
    }
    let left = tooltip
        .left
        .clamp(screen.left, (screen.right - width).max(screen.left));
    let below = flyout.bottom + gap.max(0);
    if below + height <= screen.bottom {
        TooltipAction::Move { left, top: below }
    } else if screen.bottom - height >= flyout.bottom {
        // Not room for the full gap: sit flush with the screen's bottom
        // edge, still clear of the flyout.
        TooltipAction::Move {
            left,
            top: screen.bottom - height,
        }
    } else {
        TooltipAction::Hide
    }
}

/// Whether `class` is a window class Explorer uses for the flyout's hover
/// tooltip: the XAML popup on Windows 11, the classic tooltip control on
/// Windows 10 (whose overflow flyout Muelle already recognises).
fn is_tooltip_class(class: &str) -> bool {
    matches!(class, "Xaml_WindowedPopupClass" | "tooltips_class32")
}

/// Whether a tooltip-class popup is Explorer's hover tooltip rather than an
/// interactive context menu. On Windows 11 the menu shares the XAML class;
/// the tooltip of issue #258 eats clicks, so it is by definition not
/// click-through and `WS_EX_TRANSPARENT` cannot be required of it; it is
/// instead the popup that never activates — marked `WS_EX_NOACTIVATE` and
/// never the foreground window — while a context menu activates and takes
/// the foreground, so menus stay untouched. The classic Windows 10 tooltip
/// class is never a menu (menus are `#32768`), so there not being the
/// foreground window is enough, whatever styles that build sets.
fn is_tooltip_popup(
    classic: bool,
    transparent: bool,
    noactivate: bool,
    is_foreground: bool,
) -> bool {
    transparent || (!is_foreground && (classic || noactivate))
}

/// Delays before each delayed tooltip re-check, in milliseconds. Explorer
/// may announce its tooltip before placing it, and on a slower machine (or
/// with animations on) one re-check can still be too early; the stages land
/// about 120, 300 and 600 ms after the event. Bounded, and each re-check is
/// a no-op once the tooltip sits clear of the flyout.
const TOOLTIP_RECHECK_DELAYS_MS: [u64; 3] = [120, 180, 300];

fn tooltip_recheck_delay(stage: usize) -> Option<u64> {
    TOOLTIP_RECHECK_DELAYS_MS.get(stage).copied()
}

/// Whether a failed attempt to move the tooltip below the flyout should
/// hide it instead: a tooltip left covering the icon eats its click, which
/// is the bug; a hidden one only loses its text.
fn hide_after_failed_move(move_succeeded: bool) -> bool {
    !move_succeeded
}

/// The tooltip window with a re-check chain already running, so the stream
/// of location-change events a hover raises cannot spawn a thread each.
static TOOLTIP_RECHECK_PENDING: AtomicIsize = AtomicIsize::new(0);

/// Schedules the next re-check stage for `window`, unless one is already
/// pending for it or the stages are exhausted.
fn schedule_tooltip_recheck(window: HWND, stage: usize) {
    let Some(delay) = tooltip_recheck_delay(stage) else {
        return;
    };
    let hwnd = window.0 as isize;
    if TOOLTIP_RECHECK_PENDING
        .compare_exchange(0, hwnd, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(delay));
        TOOLTIP_RECHECK_PENDING.store(0, Ordering::Relaxed);
        // SAFETY: Read-only validity check; the handler re-validates.
        if unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool() {
            handle_hidden_icons_tooltip_inner(HWND(hwnd as *mut _), stage + 1);
        }
    });
}

/// Call when a window shows, moves, resizes or changes name. Space leaves
/// the keyboard focus on the flyout's first icon, and Windows then shows
/// that icon's tooltip over the menu bar, a moment after the flyout
/// opened; that one is hidden. A hover tooltip shown later is moved below
/// the flyout instead, where Explorer would have put it above the taskbar
/// (issue #258).
pub fn handle_hidden_icons_tooltip(window: HWND) {
    handle_hidden_icons_tooltip_inner(window, 0);
}

fn handle_hidden_icons_tooltip_inner(window: HWND, stage: usize) {
    // Every path below that can still turn into a tooltip covering the
    // flyout — announced before it is placed, styles not settled yet, the
    // flyout not adopted yet — schedules the next re-check stage first, so
    // an early return is never the last word. Paths that cannot (another
    // window class, another process, a context menu) return for good.
    let class = crate::tracker::class_name(window);
    if !is_tooltip_class(&class) {
        return;
    }
    let held = HELD_FLYOUT.load(Ordering::Relaxed);
    if window.0 as isize == held {
        return;
    }
    // The held flyout is only trusted while it is the visible overflow
    // window. One opened straight from Explorer (Win+B, the taskbar) or
    // recreated by Explorer was never adopted; adopt the visible one here
    // so its tooltip is handled too, and drop a closing veil left over
    // from an earlier flyout, which would otherwise disable handling for
    // good. Adoption only records the window; it is not moved.
    let held_window = HWND(held as *mut _);
    // SAFETY: Read-only checks of windows that may be gone.
    let held_is_open =
        held != 0 && unsafe { IsWindowVisible(held_window) }.as_bool() && is_overflow(held_window);
    let visible = if held_is_open { None } else { open_overflow() };
    let flyout = match (flyout_adoption(held_is_open, visible.is_some()), visible) {
        (FlyoutAdoption::Held, _) => held_window,
        (FlyoutAdoption::Adopt, Some(flyout)) => {
            if flyout.0 as isize == window.0 as isize {
                return;
            }
            HELD_FLYOUT.store(flyout.0 as isize, Ordering::Relaxed);
            CLOSING_FLYOUT.store(false, Ordering::Relaxed);
            flyout
        }
        (FlyoutAdoption::None, _) | (FlyoutAdoption::Adopt, None) => {
            // The flyout may still be opening; look again shortly.
            if OPENING_HIDDEN_ICONS.load(Ordering::Relaxed) {
                schedule_tooltip_recheck(window, stage);
            }
            return;
        }
    };
    // SAFETY: Read-only window style and foreground queries.
    let exstyle = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let transparent = exstyle & WS_EX_TRANSPARENT.0 as isize != 0;
    let noactivate = exstyle & WS_EX_NOACTIVATE.0 as isize != 0;
    let is_foreground = unsafe { GetForegroundWindow() } == window;
    if !is_tooltip_popup(
        class == "tooltips_class32",
        transparent,
        noactivate,
        is_foreground,
    ) {
        // A context menu stays untouched for good; but a tooltip announced
        // before its styles settled, or momentarily in the foreground,
        // deserves the next stage. The re-check re-reads the styles, and a
        // menu that still looks like a menu is still left alone.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    let process = |window: HWND| {
        let mut pid = 0;
        // SAFETY: Read-only lookup; a gone window leaves `pid` at 0.
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        pid
    };
    let pid = process(window);
    if pid == 0 || pid != process(flyout) {
        return;
    }
    if OPENING_HIDDEN_ICONS.load(Ordering::Relaxed) {
        // SAFETY: Asynchronous, so Explorer being busy never blocks the dock.
        unsafe {
            let _ = ShowWindowAsync(window, SW_HIDE);
        }
        // Explorer reuses this window for the first hover tooltip; if it
        // shows it again without a fresh event, the re-check moves it.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    if CLOSING_FLYOUT.load(Ordering::Relaxed) {
        // The veil belongs to the held flyout closing; if it is still
        // open after all, `veil_closing` clears the flag and a later
        // stage handles the tooltip.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    let _dpi = panels::PhysicalCoordinates::new();
    let mut tooltip = RECT::default();
    let mut flyout_rect = RECT::default();
    // SAFETY: Read-only checks and rect queries on windows that may be gone.
    let placed = unsafe {
        IsWindowVisible(window).as_bool()
            && IsWindowVisible(flyout).as_bool()
            && GetWindowRect(window, &mut tooltip).is_ok()
            && GetWindowRect(flyout, &mut flyout_rect).is_ok()
    };
    if !placed {
        // Announced before it was placed: look again once it settles.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    let Some(monitor) = crate::system::monitor_at(POINT {
        x: (flyout_rect.left + flyout_rect.right) / 2,
        y: flyout_rect.top,
    }) else {
        schedule_tooltip_recheck(window, stage);
        return;
    };
    let gap = (HIDDEN_ICONS_MARGIN as f32 * monitor.scale).round() as i32;
    match tooltip_action(tooltip, flyout_rect, monitor.screen, gap) {
        TooltipAction::Leave => {}
        TooltipAction::Move { left, top } => {
            // SAFETY: Moves a window of the same user session without taking
            // the focus or changing its z-order. Synchronous (no
            // SWP_ASYNCWINDOWPOS) so Explorer cannot silently drop the
            // request; the location change this raises finds the tooltip
            // clear of the flyout and leaves it.
            let moved = unsafe {
                SetWindowPos(
                    window,
                    None,
                    left,
                    top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            if hide_after_failed_move(moved.is_ok()) {
                // The move was refused (for example across an integrity
                // boundary): hiding beats leaving the tooltip over the
                // icon, eating its click.
                // SAFETY: Asynchronous, as above.
                unsafe {
                    let _ = ShowWindowAsync(window, SW_HIDE);
                }
            }
        }
        TooltipAction::Hide => {
            // SAFETY: Asynchronous, as above.
            unsafe {
                let _ = ShowWindowAsync(window, SW_HIDE);
            }
        }
    }
    // Explorer reuses its tooltip window across hovers, changing its text
    // and place without a fresh SHOW, and may place it a beat after the
    // event that announced it. The delayed re-check stages catch that;
    // each is a no-op once the tooltip sits clear of the flyout.
    schedule_tooltip_recheck(window, stage);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_eating_tooltip_is_told_from_a_context_menu() {
        // The keyboard-focus tooltip is click-through.
        assert!(is_tooltip_popup(false, true, false, false));
        // The hover tooltip of issue #258 eats clicks, so it is not
        // transparent; it is no-activate and never the foreground.
        assert!(is_tooltip_popup(false, false, true, false));
        // A context menu activates and takes the foreground: untouched,
        // even if it carries the no-activate style.
        assert!(!is_tooltip_popup(false, false, true, true));
        assert!(!is_tooltip_popup(false, false, false, false));
        assert!(!is_tooltip_popup(false, false, false, true));
        // The classic Windows 10 tooltip class is never a menu, so it
        // needs no particular style — but a foreground one is still left
        // alone.
        assert!(is_tooltip_popup(true, false, false, false));
        assert!(!is_tooltip_popup(true, false, false, true));
    }

    #[test]
    fn tooltip_classes_cover_windows_10_and_11() {
        assert!(is_tooltip_class("Xaml_WindowedPopupClass"));
        assert!(is_tooltip_class("tooltips_class32"));
        // Context menus and the flyout itself are not tooltips.
        assert!(!is_tooltip_class("#32768"));
        assert!(!is_tooltip_class("TopLevelWindowForOverflowXamlIsland"));
        assert!(!is_tooltip_class("NotifyIconOverflowWindow"));
    }

    #[test]
    fn tooltip_rechecks_are_bounded_and_spread_out() {
        assert_eq!(tooltip_recheck_delay(0), Some(120));
        assert_eq!(tooltip_recheck_delay(1), Some(180));
        assert_eq!(tooltip_recheck_delay(2), Some(300));
        // No fourth stage: the chain always ends.
        assert_eq!(tooltip_recheck_delay(3), None);
        assert_eq!(tooltip_recheck_delay(usize::MAX), None);
    }

    #[test]
    fn a_refused_move_hides_the_tooltip_instead() {
        assert!(!hide_after_failed_move(true));
        assert!(hide_after_failed_move(false));
    }

    #[test]
    fn a_tooltip_covering_the_flyout_moves_below_it() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // The flyout hangs under the menu bar; Explorer put the tooltip over
        // the icon it describes, inside the flyout (issue #258).
        let flyout = RECT {
            left: 1600,
            top: 42,
            right: 1840,
            bottom: 242,
        };
        let tooltip = RECT {
            left: 1650,
            top: 120,
            right: 1800,
            bottom: 150,
        };
        assert_eq!(
            tooltip_action(tooltip, flyout, screen, 6),
            TooltipAction::Move {
                left: 1650,
                top: 248,
            }
        );
        // Already below the flyout, as after a move: left alone, so the
        // location change a move raises never moves it again.
        let below = RECT {
            top: 248,
            bottom: 278,
            ..tooltip
        };
        assert_eq!(
            tooltip_action(below, flyout, screen, 6),
            TooltipAction::Leave
        );
        // Clear of the flyout sideways, and a degenerate rect: untouched.
        let beside = RECT {
            left: 1300,
            right: 1450,
            ..tooltip
        };
        assert_eq!(
            tooltip_action(beside, flyout, screen, 6),
            TooltipAction::Leave
        );
        let empty = RECT {
            right: tooltip.left,
            ..tooltip
        };
        assert_eq!(
            tooltip_action(empty, flyout, screen, 6),
            TooltipAction::Leave
        );
    }

    #[test]
    fn a_moved_tooltip_stays_on_its_screen() {
        let screen = RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        // Near the right edge: clamped back inside the screen.
        let flyout = RECT {
            left: 3560,
            top: 42,
            right: 3800,
            bottom: 242,
        };
        let tooltip = RECT {
            left: 3700,
            top: 120,
            right: 3900,
            bottom: 150,
        };
        assert_eq!(
            tooltip_action(tooltip, flyout, screen, 6),
            TooltipAction::Move {
                left: 3840 - 200,
                top: 248,
            }
        );
        // Near the bottom: the gap shrinks before the tooltip leaves the
        // screen, as long as it still clears the flyout.
        let low_flyout = RECT {
            left: 3000,
            top: 820,
            right: 3240,
            bottom: 1040,
        };
        let low_tooltip = RECT {
            left: 3050,
            top: 900,
            right: 3200,
            bottom: 940,
        };
        assert_eq!(
            tooltip_action(low_tooltip, low_flyout, screen, 6),
            TooltipAction::Move {
                left: 3050,
                top: 1080 - 40,
            }
        );
        // No room below at all: hidden rather than left over the icon.
        let tall_flyout = RECT {
            bottom: 1060,
            ..low_flyout
        };
        assert_eq!(
            tooltip_action(low_tooltip, tall_flyout, screen, 6),
            TooltipAction::Hide
        );
    }
}
