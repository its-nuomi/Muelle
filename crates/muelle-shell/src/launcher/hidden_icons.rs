//! The flyout of hidden notification icons: opened under the menu bar in place
//! of the bottom of the screen, and closed as Windows would.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM},
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{VK_B, VK_ESCAPE, VK_LWIN, VK_SPACE},
        WindowsAndMessaging::{
            GA_ROOT, GUI_INMENUMODE, GUI_POPUPMENUMODE, GUITHREADINFO, GWL_EXSTYLE, GWL_STYLE,
            GetAncestor, GetForegroundWindow, GetGUIThreadInfo, GetShellWindow, GetWindowLongPtrW,
            GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, LWA_ALPHA,
            SMTO_ABORTIFHUNG, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
            SendMessageTimeoutW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
            WM_NULL, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};

use super::{overflow, panels, send_keys, switching::bring_to_front, tap};

/// Minimum settle time after Win+B before sending Space so the taskbar's
/// notification area has keyboard focus even if the taskbar was already
/// foreground before the click.
const HIDDEN_ICONS_SETTLE: Duration = Duration::from_millis(50);

/// If a cold Windows 11 XAML taskbar was still moving keyboard focus to the
/// chevron when the first Space arrived, send one retry once it settles.
const HIDDEN_ICONS_RETRY: Duration = Duration::from_millis(220);

/// How long Win+B may take to give the taskbar the focus at all; past it the
/// key that opens the flyout is not sent, since it would reach another app.
const HIDDEN_ICONS_FOCUS_WAIT: Duration = Duration::from_millis(800);

/// How long the flyout is kept under the arrow while Windows finishes
/// opening it (it may place it again during its animation).
const HIDDEN_ICONS_HOLD: Duration = Duration::from_millis(1200);

/// Space kept between the flyout and the sides of the display, in physical
/// pixels. It hangs from the menu bar itself, as a macOS menu does.
pub(super) const HIDDEN_ICONS_MARGIN: i32 = 6;

/// Clear space Windows 11 leaves around the flyout inside its window, for
/// its shadow, in pixels at 96 DPI: measured on 25H2, 21 pixels at 175%.
const HIDDEN_ICONS_INSET: i32 = 12;

/// How long the flyout stays invisible once it appears. Windows opens it
/// sliding up from where the taskbar would be, the wrong way under the menu
/// bar; it slides unseen, already under the arrow.
const HIDDEN_ICONS_VEIL: Duration = Duration::from_millis(100);

/// Then it fades in where it stays, over the end of that slide.
const HIDDEN_ICONS_FADE: Duration = Duration::from_millis(70);

fn hidden_icons_timings(animations: bool) -> (Duration, Duration) {
    if animations {
        (HIDDEN_ICONS_VEIL, HIDDEN_ICONS_FADE)
    } else {
        (Duration::ZERO, Duration::ZERO)
    }
}

fn should_retry_hidden_icons(
    appeared: bool,
    retried: bool,
    closing: bool,
    elapsed: Duration,
    taskbar_focused: bool,
) -> bool {
    !appeared && !retried && !closing && elapsed >= HIDDEN_ICONS_RETRY && taskbar_focused
}

/// The notification area's hidden icons, the taskbar's "^" button: Win+B
/// moves the focus to that button and Space opens it. Not Enter: the button
/// opens on Enter's key-down, the flyout then puts the focus on its first
/// icon, and Enter's key-up started that app (issue #52). Space opens it on
/// its key-up, once the key is over. The taskbar itself
/// stays invisible while Muelle runs; only its flyout shows.
///
/// Windows opens the flyout at the bottom of the screen, above where the
/// taskbar would be, so it is then moved under the arrow that opened it:
/// `anchor` is the arrow's centre and the bottom of the menu bar.
///
/// A second click closes it, as with the taskbar's own button. Win+B with the
/// flyout open would instead move the focus, and the pointer, to its first
/// icon.
pub fn toggle_hidden_icons(anchor: (i32, i32)) {
    let was_open = OVERFLOW_OPEN_AT_PRESS.swap(false, Ordering::Relaxed);
    if let Some(flyout) = open_overflow() {
        OPENING_GENERATION.fetch_add(1, Ordering::AcqRel);
        OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
        dismiss_overflow(flyout);
        return;
    }
    if was_open {
        // The press itself already dismissed it.
        return;
    }
    // Publish the new anchor before opening can generate show/location events.
    let generation = OPENING_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    HELD_FLYOUT.store(0, Ordering::Relaxed);
    clear_overflow_origin();
    HELD_ANCHOR.store(pack(anchor), Ordering::Relaxed);
    CLOSING_FLYOUT.store(false, Ordering::Relaxed);
    FLYOUT_FOCUSED.store(false, Ordering::Relaxed);
    OPENING_HIDDEN_ICONS.store(true, Ordering::Release);
    // The rest runs on its own short-lived thread so the dock never blocks on
    // UIA or sleeps on the UI thread.
    std::thread::spawn(move || {
        let is_current = || OPENING_GENERATION.load(Ordering::Acquire) == generation;
        let uia = overflow::UiaSession::new();
        // Prefer invoking the taskbar chevron directly via UI Automation: no
        // simulated Win+B / Space keys, so a cold Windows 11 XAML taskbar whose
        // initial focus is StartButton can never open the Start menu (#273).
        let invoked_via_uia = uia
            .as_ref()
            .is_some_and(overflow::UiaSession::invoke_chevron);
        let space_sent = if invoked_via_uia {
            Instant::now()
        } else {
            if !is_current() {
                return;
            }
            // Fallback when UIA cannot find the chevron: Win+B + Space,
            // guarded so Space is never sent while StartButton holds focus.
            tap(&[VK_LWIN, VK_B]);
            let pressed = Instant::now();
            let taskbar = loop {
                if !is_current() {
                    return;
                }
                // SAFETY: Read-only lookup of the foreground window.
                let front = unsafe { GetForegroundWindow() };
                if crate::taskbar::is_taskbar(front) {
                    break front;
                }
                if pressed.elapsed() >= HIDDEN_ICONS_FOCUS_WAIT {
                    if is_current() {
                        OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            // Let the taskbar thread finish processing Win+B's focus transition.
            // SAFETY: Bounded ping on a live window handle; no pointers cross processes.
            unsafe {
                let _ = SendMessageTimeoutW(
                    taskbar,
                    WM_NULL,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    100,
                    None,
                );
            }
            std::thread::sleep(HIDDEN_ICONS_SETTLE.saturating_sub(pressed.elapsed()));
            loop {
                if !is_current() {
                    return;
                }
                let focus = uia.as_ref().map_or(
                    overflow::FocusCheck::Unknown,
                    overflow::UiaSession::focus_check,
                );
                if focus != overflow::FocusCheck::UnsafeTaskbarControl {
                    break;
                }
                if pressed.elapsed() >= HIDDEN_ICONS_FOCUS_WAIT {
                    if is_current() {
                        OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            // Send Space directly to the focused taskbar without stealing focus to
            // the dock (which would break elevated Explorer / LTSC / UAC-off).
            send_keys(&[VK_SPACE]);
            Instant::now()
        };
        let mut retried_space = invoked_via_uia;
        let (veil_duration, fade_duration) =
            hidden_icons_timings(crate::system::animations_enabled());
        let until = Instant::now() + HIDDEN_ICONS_HOLD;
        let mut appeared = None;
        let mut faded = false;
        while Instant::now() < until {
            if !is_current() {
                return;
            }
            if CLOSING_FLYOUT.load(Ordering::Relaxed) {
                // Closed while opening: `veil_closing` ends the veil.
                faded = true;
                break;
            }
            if let Some(flyout) = open_overflow() {
                // `follow_hidden_icons` may have veiled it already, as soon
                // as Windows placed it. Once only: veiling it again after
                // the fade blinked it out for a frame.
                if appeared.is_none() {
                    veil(flyout);
                }
                HELD_FLYOUT.store(flyout.0 as isize, Ordering::Relaxed);
                keep_under(flyout, anchor);
                appeared.get_or_insert_with(Instant::now);
            } else if should_retry_hidden_icons(
                appeared.is_some(),
                retried_space,
                CLOSING_FLYOUT.load(Ordering::Relaxed),
                space_sent.elapsed(),
                // SAFETY: Read-only foreground check so Space never reaches another app.
                crate::taskbar::is_taskbar(unsafe { GetForegroundWindow() })
                    && uia.as_ref().map_or(
                        overflow::FocusCheck::Unknown,
                        overflow::UiaSession::focus_check,
                    ) != overflow::FocusCheck::UnsafeTaskbarControl,
            ) {
                retried_space = true;
                send_keys(&[VK_SPACE]);
            }
            // Once faded in, the veil is no longer this opening's: closing
            // the flyout veils it again (`veil_closing`), and must stay so.
            if !faded
                && !CLOSING_FLYOUT.load(Ordering::Relaxed)
                && let Some(at) = appeared
                && let Some(shown) = at.elapsed().checked_sub(veil_duration)
            {
                let done = if fade_duration.is_zero() {
                    1.0
                } else {
                    (shown.as_secs_f32() / fade_duration.as_secs_f32()).min(1.0)
                };
                fade_veiled(done);
                faded = done >= 1.0;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if is_current() {
            if !faded {
                unveil();
            }
            OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
        }
    });
}

/// Closes `flyout` as Escape does, which it hears only in front.
fn dismiss_overflow(flyout: HWND) -> bool {
    // SAFETY: Focuses the flyout so that Escape reaches it and not the app
    // the user was working in.
    unsafe {
        if GetForegroundWindow() != flyout {
            bring_to_front(flyout);
        }
        if GetForegroundWindow() != flyout {
            return false;
        }
    }
    veil_closing(flyout);
    send_keys(&[VK_ESCAPE]);
    true
}

/// Closes the hidden-icons flyout, if open, before the menu bar opens
/// another menu or panel, as one taskbar flyout closes another. The flyout
/// never loses the focus to the menu bar, which takes none, so it would stay
/// open behind. Waits, a few frames at most, until it is gone: the Escape
/// that closes it must not reach the menu opening next.
pub fn close_hidden_icons() {
    let Some(flyout) = open_overflow() else {
        return;
    };
    if !dismiss_overflow(flyout) {
        return;
    }
    let started = Instant::now();
    // SAFETY: Read-only check of a window that may be gone.
    while unsafe { IsWindowVisible(flyout) }.as_bool() && started.elapsed() < HIDDEN_ICONS_DISMISS {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The most `close_hidden_icons` waits for the flyout to go.
const HIDDEN_ICONS_DISMISS: Duration = Duration::from_millis(150);

/// The hidden-icons flyout Muelle opened, and the arrow it hangs under.
pub(super) static HELD_FLYOUT: AtomicIsize = AtomicIsize::new(0);

static HELD_ANCHOR: AtomicI64 = AtomicI64::new(0);

static HELD_ORIGIN: Mutex<Option<OverflowOrigin>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverflowOrigin {
    hwnd: isize,
    dpi: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverflowPlacement {
    left: i32,
    top: i32,
    size: Option<(i32, i32)>,
}

fn clear_overflow_origin() {
    *HELD_ORIGIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

fn record_overflow_origin(
    hwnd: isize,
    dpi: i32,
    width: i32,
    height: i32,
) -> Option<OverflowOrigin> {
    if width <= 0 || height <= 0 || dpi <= 0 {
        return None;
    }
    let mut guard = HELD_ORIGIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.is_none_or(|origin| origin.hwnd != hwnd) {
        *guard = Some(OverflowOrigin {
            hwnd,
            dpi,
            width,
            height,
        });
    }
    *guard
}

fn scale_dimension(value: i32, from_dpi: i32, to_dpi: i32) -> i32 {
    if value <= 0 || from_dpi <= 0 || to_dpi <= 0 || from_dpi == to_dpi {
        return value;
    }
    ((i64::from(value) * i64::from(to_dpi) + i64::from(from_dpi) / 2) / i64::from(from_dpi))
        .clamp(1, i64::from(i32::MAX)) as i32
}

/// Computes the target position (and optional DPI-corrected size) for the
/// hidden-icons flyout under `anchor` on `screen` at `target_scale`.
///
/// Moving `TopLevelWindowForOverflowXamlIsland` across displays with different
/// DPI scales using `SWP_NOSIZE` rescales its XAML Island content without
/// resizing its host HWND, clipping the right column and bottom edge (#234).
/// To avoid `WM_DPICHANGED` double-scaling, the first move crosses displays
/// with `SWP_NOSIZE` positioned for the expected scaled size; once the window's
/// DPI matches the target display, if Explorer left the HWND stuck at the
/// origin DPI's dimensions, it is resized in place to match the target DPI.
fn overflow_layout(
    rect: RECT,
    current_dpi: i32,
    origin: Option<OverflowOrigin>,
    screen: RECT,
    target_scale: f32,
    (center, anchor_top): (i32, i32),
    is_xaml_island: bool,
) -> Option<OverflowPlacement> {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    let target_dpi = (target_scale * 96.0).round().max(96.0) as i32;
    let (layout_size, resize_to) = match origin {
        Some(origin)
            if is_xaml_island
                && origin.dpi > 0
                && origin.dpi != target_dpi
                && (width, height) == (origin.width, origin.height) =>
        {
            let scaled = (
                scale_dimension(origin.width, origin.dpi, target_dpi),
                scale_dimension(origin.height, origin.dpi, target_dpi),
            );
            if current_dpi == target_dpi && scaled != (width, height) {
                (scaled, Some(scaled))
            } else {
                (scaled, None)
            }
        }
        _ => ((width, height), None),
    };
    let inset = if is_xaml_island {
        (HIDDEN_ICONS_INSET * target_dpi + 48) / 96
    } else {
        0
    };
    let margin = (HIDDEN_ICONS_MARGIN * target_dpi + 48) / 96;
    let (left, top) = panels::position(screen, layout_size, (center, anchor_top - inset), margin);
    if (rect.left, rect.top) == (left, top) && resize_to.is_none() {
        return None;
    }
    Some(OverflowPlacement {
        left,
        top,
        size: resize_to,
    })
}

fn pack((center, top): (i32, i32)) -> i64 {
    (i64::from(center) << 32) | i64::from(top as u32)
}

fn unpack(packed: i64) -> (i32, i32) {
    ((packed >> 32) as i32, packed as i32)
}

/// Call when a window shows, moves or resizes. Windows places the hidden-icons
/// flyout again, above where the taskbar would be, whenever its icons change
/// while it is open: an app quit from it took the flyout to the bottom of the
/// screen. This puts it back under the arrow. One comparison for any other
/// window.
pub fn follow_hidden_icons(window: HWND) {
    let held = HELD_FLYOUT.load(Ordering::Relaxed);
    if held == 0 && OPENING_HIDDEN_ICONS.load(Ordering::Acquire) && is_overflow(window) {
        // Just opened: out of sight before it draws its first frame at the
        // bottom of the screen, and under the arrow at once.
        veil(window);
        HELD_FLYOUT.store(window.0 as isize, Ordering::Relaxed);
        keep_under(window, unpack(HELD_ANCHOR.load(Ordering::Relaxed)));
        return;
    }
    if held == 0 || window.0 as isize != held {
        return;
    }
    // SAFETY: Read-only check of a window that may be gone.
    if unsafe { IsWindowVisible(window) }.as_bool() {
        keep_under(window, unpack(HELD_ANCHOR.load(Ordering::Relaxed)));
    } else {
        HELD_FLYOUT.store(0, Ordering::Relaxed);
        clear_overflow_origin();
        FLYOUT_FOCUSED.store(false, Ordering::Relaxed);
    }
}

/// What the tooltip handler should do about the flyout it works against:
/// the held one may be stale (the flyout was opened straight from Explorer,
/// or Explorer recreated it), while a visible overflow window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FlyoutAdoption {
    /// The held flyout is the open one; work against it as before.
    Held,
    /// Adopt the visible flyout as held, and forget any stale closing veil:
    /// it cannot belong to a flyout that is open now.
    Adopt,
    /// No flyout is open; there is nothing for a tooltip to cover.
    None,
}

pub(super) fn flyout_adoption(held_is_open: bool, visible_overflow: bool) -> FlyoutAdoption {
    if held_is_open {
        FlyoutAdoption::Held
    } else if visible_overflow {
        FlyoutAdoption::Adopt
    } else {
        FlyoutAdoption::None
    }
}

struct ForegroundContext<'a> {
    class: &'a str,
    visible: bool,
    in_menu: bool,
    style: u32,
    ex_style: u32,
    is_shell_desktop: bool,
    covers_monitor: bool,
}

/// Whether the new foreground window belongs to a tray icon's context menu
/// (an active Win32 menu loop, a hidden tray owner window, an Explorer XAML
/// popup, or a custom popup/toolwindow menu) rather than the desktop or a
/// normal app taking focus away from the hidden-icons flyout.
fn is_tray_context_foreground(ctx: &ForegroundContext<'_>) -> bool {
    if ctx.is_shell_desktop || matches!(ctx.class, "Progman" | "WorkerW" | "CabinetWClass") {
        return false;
    }
    if ctx.in_menu {
        return true;
    }
    if matches!(
        ctx.class,
        "#32768"
            | "Xaml_WindowedPopupClass"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "TopLevelWindowForOverflowXamlIsland"
            | "NotifyIconOverflowWindow"
    ) {
        return true;
    }
    if !ctx.visible {
        return true;
    }
    let tool = ctx.ex_style & WS_EX_TOOLWINDOW.0 != 0;
    let app = ctx.ex_style & WS_EX_APPWINDOW.0 != 0;
    let popup_without_caption =
        ctx.style & WS_POPUP.0 != 0 && ctx.style & WS_CAPTION.0 == 0 && !app && !ctx.covers_monitor;
    tool || popup_without_caption
}

fn foreground_is_tray_context(front: HWND) -> bool {
    if front.0.is_null() {
        return true;
    }
    let class = crate::tracker::class_name(front);
    if matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        && !crate::taskbar::is_explorer_window(front)
    {
        return false;
    }
    // SAFETY: Read-only Win32 queries on a live or transiently destroyed HWND.
    let (visible, in_menu, style, ex_style, is_shell_desktop, covers_monitor) = unsafe {
        let visible = IsWindowVisible(front).as_bool();
        let thread = GetWindowThreadProcessId(front, None);
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let in_menu = thread != 0
            && GetGUIThreadInfo(thread, &mut gui).is_ok()
            && (gui.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0) != 0);
        let style = GetWindowLongW(front, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(front, GWL_EXSTYLE) as u32;
        let is_shell_desktop = front == GetShellWindow();
        let mut rect = RECT::default();
        let covers_monitor = visible
            && GetWindowRect(front, &mut rect).is_ok()
            && crate::system::window_screen(front.0 as isize).is_some_and(|screen| {
                rect.left <= screen.left
                    && rect.top <= screen.top
                    && rect.right >= screen.right
                    && rect.bottom >= screen.bottom
            });
        (
            visible,
            in_menu,
            style,
            ex_style,
            is_shell_desktop,
            covers_monitor,
        )
    };
    is_tray_context_foreground(&ForegroundContext {
        class: &class,
        visible,
        in_menu,
        style,
        ex_style,
        is_shell_desktop,
        covers_monitor,
    })
}

/// Call when another window comes to the front. The flyout closes when it
/// loses the focus, sliding down towards where the taskbar would be, away
/// from the menu bar it hangs from: it goes at once instead.
///
/// Right-clicking an icon inside the flyout gives foreground focus to that
/// app's hidden tray owner or context menu while the flyout stays open: leave
/// the flyout visible and keep focus armed so its real dismissal still veils.
pub fn hidden_icons_lost_focus() {
    let held = HELD_FLYOUT.load(Ordering::Relaxed);
    if held == 0 {
        return;
    }
    // What is in front now, not what the event named: these events arrive
    // late, and the flyout's own content window comes to the front too.
    // SAFETY: Read-only lookups.
    let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) };
    if front.0 as isize == held {
        FLYOUT_FOCUSED.store(true, Ordering::Relaxed);
        return;
    }
    if foreground_is_tray_context(front) {
        return;
    }
    // While it opens, the taskbar still has the focus it gave the flyout.
    if !FLYOUT_FOCUSED.swap(false, Ordering::Relaxed) {
        return;
    }
    let flyout = HWND(held as *mut _);
    // SAFETY: Read-only check of a window that may be gone.
    if unsafe { IsWindowVisible(flyout) }.as_bool() {
        veil_closing(flyout);
    }
}

/// Whether the flyout has had the focus since it opened: losing it then
/// closes it.
static FLYOUT_FOCUSED: AtomicBool = AtomicBool::new(false);

/// Set while the flyout is veiled as it closes (`veil_closing`), until the
/// next opening.
pub(super) static CLOSING_FLYOUT: AtomicBool = AtomicBool::new(false);

/// How long a flyout veiled as it closes may stay on screen before it is
/// taken for still open (an app's menu over it) and shown again.
const HIDDEN_ICONS_CLOSE: Duration = Duration::from_millis(600);

/// Makes the closing `flyout` invisible until Windows has hidden it, then
/// gives its window its own look back for the next opening.
fn veil_closing(flyout: HWND) {
    let raw = flyout.0 as isize;
    if CLOSING_FLYOUT.swap(true, Ordering::Relaxed) {
        return;
    }
    // Still veiled if it closes while it opens; the opening then stops.
    veil(flyout);
    if VEILED.load(Ordering::Relaxed) != raw {
        return;
    }
    // SAFETY: As in `veil`.
    unsafe {
        let _ = SetLayeredWindowAttributes(flyout, COLORREF(0), 0, LWA_ALPHA);
    }
    std::thread::spawn(move || {
        let started = Instant::now();
        // SAFETY: Read-only check of a window that may be gone.
        while unsafe { IsWindowVisible(HWND(raw as *mut _)) }.as_bool()
            && started.elapsed() < HIDDEN_ICONS_CLOSE
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        if VEILED.load(Ordering::Relaxed) == raw {
            unveil();
        }
        // Still open after all: its next close veils it again.
        // SAFETY: As above.
        if unsafe { IsWindowVisible(HWND(raw as *mut _)) }.as_bool() {
            CLOSING_FLYOUT.store(false, Ordering::Relaxed);
        }
    });
}

/// From Win+B until the hidden-icons flyout has had time to open.
pub(super) static OPENING_HIDDEN_ICONS: AtomicBool = AtomicBool::new(false);

/// Monotonic counter so a newer click on the hidden-icons button supersedes any
/// earlier worker thread before it can clear `OPENING_HIDDEN_ICONS` or unveil.
static OPENING_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Whether the taskbar has the focus because Muelle is opening its
/// hidden-icons flyout (see `toggle_hidden_icons`).
#[must_use]
pub fn opening_hidden_icons() -> bool {
    OPENING_HIDDEN_ICONS.load(Ordering::Relaxed)
}

/// Whether the hidden-icons flyout opened from the menu bar is currently
/// visible on screen. While it is open, transient focus on `Shell_TrayWnd`
/// (e.g. from Explorer's own tray context menu) must not be stolen away.
#[must_use]
pub fn hidden_icons_open() -> bool {
    let held = HWND(HELD_FLYOUT.load(Ordering::Relaxed) as *mut _);
    // SAFETY: Read-only check of a window that may be gone.
    !held.0.is_null() && unsafe { IsWindowVisible(held) }.as_bool() && is_overflow(held)
}

/// Whether the hidden-icons flyout was open when the mouse button went down
/// on the menu bar: if that press dismissed it, the click must not reopen it.
static OVERFLOW_OPEN_AT_PRESS: AtomicBool = AtomicBool::new(false);

/// Call on mouse-button down over the menu bar, before its click.
pub fn note_menu_bar_press() {
    panels::cancel();
    OVERFLOW_OPEN_AT_PRESS.store(open_overflow().is_some(), Ordering::Relaxed);
}

/// Whether `window` is the hidden-icons flyout, by its class.
pub(super) fn is_overflow(window: HWND) -> bool {
    let class = crate::tracker::class_name(window);
    [
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
    ]
    .contains(&class.as_str())
}

/// The flyout made invisible while it opens (`veil`), and its own extended
/// style, to give back once it shows.
static VEILED: AtomicIsize = AtomicIsize::new(0);

static VEILED_STYLE: AtomicIsize = AtomicIsize::new(0);

/// Makes `flyout` invisible, as Muelle makes the taskbar (see `taskbar`).
/// Once per opening, from whichever thread sees it first.
fn veil(flyout: HWND) {
    if VEILED
        .compare_exchange(0, flyout.0 as isize, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    // SAFETY: Style and opacity of a window of the same session; the calls
    // have no effect on a window that is gone.
    unsafe {
        let style = GetWindowLongPtrW(flyout, GWL_EXSTYLE);
        VEILED_STYLE.store(style, Ordering::Relaxed);
        SetWindowLongPtrW(flyout, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(flyout, COLORREF(0), 0, LWA_ALPHA);
    }
}

/// Shows the veiled flyout `done` (0 to 1) of the way.
fn fade_veiled(done: f32) {
    let veiled = VEILED.load(Ordering::Relaxed);
    if veiled == 0 {
        return;
    }
    if done >= 1.0 {
        unveil();
        return;
    }
    // SAFETY: As in `veil`.
    unsafe {
        let _ = SetLayeredWindowAttributes(
            HWND(veiled as *mut _),
            COLORREF(0),
            (done * 255.0) as u8,
            LWA_ALPHA,
        );
    }
}

/// Gives the veiled flyout, if any, its full opacity and own style back.
fn unveil() {
    let veiled = VEILED.swap(0, Ordering::Relaxed);
    if veiled == 0 {
        return;
    }
    let flyout = HWND(veiled as *mut _);
    let style = VEILED_STYLE.load(Ordering::Relaxed);
    // SAFETY: As in `veil`.
    unsafe {
        let _ = SetLayeredWindowAttributes(flyout, COLORREF(0), 255, LWA_ALPHA);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            SetWindowLongPtrW(flyout, GWL_EXSTYLE, style);
        }
    }
}

/// The hidden-icons flyout, if it is open.
pub(super) fn open_overflow() -> Option<HWND> {
    let held = HWND(HELD_FLYOUT.load(Ordering::Relaxed) as *mut _);
    if !held.0.is_null() && unsafe { IsWindowVisible(held) }.as_bool() && is_overflow(held) {
        return Some(held);
    }
    // FindWindow returns only the first instance, which can be a hidden panel
    // retained for another monitor. Select the visible instance instead.
    unsafe extern "system" fn find(window: HWND, data: LPARAM) -> windows::core::BOOL {
        if unsafe { IsWindowVisible(window) }.as_bool() && is_overflow(window) {
            unsafe {
                *(data.0 as *mut HWND) = window;
            }
            return windows::core::BOOL(0);
        }
        windows::core::BOOL(1)
    }
    let mut found = HWND::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
            Some(find),
            LPARAM((&raw mut found) as isize),
        );
    }
    (!found.0.is_null()).then_some(found)
}

/// Moves `flyout` so it hangs centred under `anchor`, inside the display of
/// that menu bar, rescaling its host window if Explorer kept the primary
/// monitor's pixel dimensions after moving to a display with a different DPI.
fn keep_under(flyout: HWND, (center, top): (i32, i32)) {
    let _dpi = panels::PhysicalCoordinates::new();
    // The bar's last row of pixels: `top` is its bottom edge.
    let Some(monitor) = crate::system::monitor_at(POINT {
        x: center,
        y: top - 1,
    }) else {
        return;
    };
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out parameter.
    if unsafe { GetWindowRect(flyout, &mut rect) }.is_err() {
        return;
    }
    // SAFETY: Read-only; 0 for a window that is gone.
    let current_dpi = unsafe { GetDpiForWindow(flyout) } as i32;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let origin = record_overflow_origin(flyout.0 as isize, current_dpi, width, height);
    let is_xaml_island =
        crate::tracker::class_name(flyout) == "TopLevelWindowForOverflowXamlIsland";
    let Some(placement) = overflow_layout(
        rect,
        current_dpi,
        origin,
        monitor.screen,
        monitor.scale,
        (center, top),
        is_xaml_island,
    ) else {
        return;
    };
    let (cx, cy, flags) = match placement.size {
        Some((w, h)) => (w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS),
        None => (
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        ),
    };
    // SAFETY: Moves (and, when crossing mixed-DPI displays, DPI-rescales) a
    // window of the same user session; its z-order stays as Windows set it.
    unsafe {
        let _ = SetWindowPos(flyout, None, placement.left, placement.top, cx, cy, flags);
    }
}

#[cfg(test)]
mod tests;
