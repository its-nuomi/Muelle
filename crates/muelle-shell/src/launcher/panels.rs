//! Click-scoped placement of native panels, and of Start's host window on
//! the display it is opened from. Uses the Dock's existing WinEvents; no
//! hooks, timers or background threads are added.
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            SetThreadDpiAwarenessContext,
        },
        WindowsAndMessaging::{
            EnumWindows, FindWindowExW, GetForegroundWindow, GetWindowRect, IsWindow,
            IsWindowVisible, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowPos,
        },
    },
};
use windows::core::{BOOL, w};

/// Captured from the actual bar, in signed physical desktop coordinates.
#[derive(Clone, Copy)]
pub struct Origin {
    pub hwnd: isize,
    pub x: i32,
    pub y: i32,
}
impl Origin {
    pub(super) fn window(self) -> HWND {
        HWND(self.hwnd as *mut _)
    }
}

pub(super) struct PhysicalCoordinates(DPI_AWARENESS_CONTEXT);
impl PhysicalCoordinates {
    pub(super) fn new() -> Self {
        // SAFETY: Only the calling thread is changed, restored by Drop.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}
impl Drop for PhysicalCoordinates {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe {
                SetThreadDpiAwarenessContext(self.0);
            }
        }
    }
}

/// Which side of the anchor Start opens on: away from the dock's screen edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Above,
    Right,
    Left,
}

/// Where Start opens from a dock: the point just off its Start icon, in
/// signed physical desktop coordinates, and the side away from the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartAnchor {
    pub x: i32,
    pub y: i32,
    pub side: Side,
}

impl StartAnchor {
    /// The same place for a dock on display `to` as this one is on `from`:
    /// as far from the dock's screen edge, and as far from the middle along
    /// it, since a dock is centred on its edge.
    #[must_use]
    pub fn moved(self, from: RECT, to: RECT) -> Self {
        let middle = |low: i32, high: i32| low + (high - low) / 2;
        let along_x = middle(to.left, to.right) + (self.x - middle(from.left, from.right));
        let along_y = middle(to.top, to.bottom) + (self.y - middle(from.top, from.bottom));
        let (x, y) = match self.side {
            Side::Above => (along_x, to.bottom - (from.bottom - self.y)),
            Side::Right => (to.left + (self.x - from.left), along_y),
            Side::Left => (to.right - (from.right - self.x), along_y),
        };
        Self { x, y, ..self }
    }
}

#[derive(Clone, Copy)]
enum Request {
    /// A menu bar flyout, hung under the item clicked.
    Panel(Origin),
    /// Start, opened beside the dock icon clicked, on that icon's display.
    Start(StartAnchor),
}

struct Opening {
    request: Request,
    until: Instant,
    existing: Vec<isize>,
    target: Option<isize>,
}
impl Opening {
    fn accepts(&self, id: isize, now: Instant) -> bool {
        now < self.until
            && !self.existing.contains(&id)
            && self.target.is_none_or(|target| target == id)
    }
}
static OPENING: Mutex<Option<Opening>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(super) fn cancel() {
    ACTIVE.store(false, Ordering::Release);
    if let Ok(mut opening) = OPENING.lock() {
        *opening = None;
    }
}

/// Drops a pending request for Start, leaving one for a panel.
fn cancel_start() {
    if let Ok(mut opening) = OPENING.lock()
        && opening
            .as_ref()
            .is_some_and(|opening| matches!(opening.request, Request::Start(_)))
    {
        *opening = None;
        ACTIVE.store(false, Ordering::Release);
    }
}

fn panel_class(window: HWND) -> bool {
    matches!(
        crate::tracker::class_name(window).as_str(),
        "ControlCenterWindow" | "Windows.UI.Core.CoreWindow"
    )
}

pub(super) fn arm(origin: Origin) {
    arm_request(Request::Panel(origin));
}

/// Start opens on the primary display, where Explorer's taskbar is. Its host
/// is moved to the clicked display while still hidden, so Start appears there
/// without a jump; the request then corrects it should Windows move it back.
pub(super) fn arm_start(anchor: StartAnchor) {
    prepare_start(anchor);
    arm_request(Request::Start(anchor));
}

/// Start's host, once found: checked again with `IsWindow` before use, since
/// a restart of StartMenuExperienceHost replaces it.
static HOST: AtomicIsize = AtomicIsize::new(0);
/// The host while Muelle has it away from home, 0 for none: a lock-free
/// check for every cloak event (see `start_hidden`).
static AWAY: AtomicIsize = AtomicIsize::new(0);
/// Where Windows had the host before Muelle moved it.
static HOME: Mutex<Option<(isize, (i32, i32))>> = Mutex::new(None);
/// The host and the position Muelle last asked for. The move is
/// asynchronous: until the host's thread makes it, the host's own rect is
/// out of date, as when Start is opened again during its closing animation.
static ASKED: Mutex<Option<(isize, (i32, i32))>> = Mutex::new(None);

/// Start's host, found by its class and process.
fn start_host() -> Option<HWND> {
    let cached = HWND(HOST.load(Ordering::Acquire) as *mut _);
    // SAFETY: Read-only checks of a window handle that may be stale.
    if !cached.is_invalid() && unsafe { IsWindow(Some(cached)) }.as_bool() {
        return Some(cached);
    }
    let mut after = None;
    // SAFETY: Read-only lookups of top-level windows.
    while let Ok(window) =
        unsafe { FindWindowExW(None, after, w!("Windows.UI.Core.CoreWindow"), None) }
    {
        if super::flyouts::is_start_host(window) {
            HOST.store(window.0 as isize, Ordering::Release);
            return Some(window);
        }
        after = Some(window);
    }
    None
}

/// Whether `window` is Start's host; remembers it if so.
pub(super) fn is_start_window(window: HWND) -> bool {
    let id = window.0 as isize;
    if id != 0 && HOST.load(Ordering::Acquire) == id {
        return true;
    }
    let host = super::flyouts::is_start_host(window);
    if host {
        HOST.store(id, Ordering::Release);
    }
    host
}

/// Whether Start is showing: its host exists and is not cloaked. For a
/// check after a show or hide event was missed.
pub(super) fn start_is_shown() -> bool {
    let host = HWND(HOST.load(Ordering::Acquire) as *mut _);
    // SAFETY: Read-only check of a window handle that may be stale.
    !host.is_invalid()
        && unsafe { IsWindow(Some(host)) }.as_bool()
        && !crate::tracker::is_cloaked(host)
}

/// The top left corner of Start's `host` at home: where Windows had it
/// before Muelle moved it; or where it was found, if that is on the primary
/// display, as Windows keeps it there; or else, after a dock that ended
/// without putting it back, the primary display's work area, which Windows
/// gives it.
fn home_of(host: isize, rect: RECT) -> Option<(i32, i32)> {
    let recorded = HOME
        .lock()
        .ok()
        .and_then(|home| home.filter(|(id, _)| *id == host).map(|(_, at)| at));
    if recorded.is_some() {
        return recorded;
    }
    let primary = crate::system::primary_monitor()?;
    let centre = windows::Win32::Foundation::POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };
    let on_primary = (primary.screen.left..primary.screen.right).contains(&centre.x)
        && (primary.screen.top..primary.screen.bottom).contains(&centre.y);
    Some(if on_primary {
        (rect.left, rect.top)
    } else {
        (primary.work_left, primary.work_top)
    })
}

/// The position Muelle last asked for `host`, if any.
fn asked_for(host: isize) -> Option<(i32, i32)> {
    ASKED
        .lock()
        .ok()
        .and_then(|asked| asked.filter(|(id, _)| *id == host).map(|(_, at)| at))
}

/// Moves Start's hidden host to the clicked display. An open Start is left
/// alone: the click closes it.
fn prepare_start(anchor: StartAnchor) {
    let Some(host) = start_host() else {
        return;
    };
    if !crate::tracker::is_cloaked(host) {
        return;
    }
    if let Err(error) = move_start(host, anchor) {
        crate::log::line(&format!("inicio: no se pudo mover: {error}"));
    }
}

fn move_start(host: HWND, anchor: StartAnchor) -> windows::core::Result<()> {
    use windows::Win32::Foundation::POINT;
    let _dpi = PhysicalCoordinates::new();
    let mut rect = RECT::default();
    // SAFETY: Reads the rect of a window that may be gone, into a local.
    unsafe { GetWindowRect(host, &mut rect)? };
    let id = host.0 as isize;
    // Where the host is, or will be once a move already asked for is made.
    let current = asked_for(id).unwrap_or((rect.left, rect.top));
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    let (Some(home), Some(primary), Some(to)) = (
        home_of(
            id,
            RECT {
                left: current.0,
                top: current.1,
                right: current.0 + size.0,
                bottom: current.1 + size.1,
            },
        ),
        crate::system::primary_monitor(),
        crate::system::monitor_at(POINT {
            x: anchor.x,
            y: anchor.y,
        }),
    ) else {
        return Ok(());
    };
    let min_top = (!crate::system::is_windows_11()).then_some(to.work_top);
    let at = start_position(size, home, primary.screen, to.screen, anchor, min_top);
    if current == at {
        return Ok(());
    }
    if let Ok(mut recorded) = HOME.lock() {
        *recorded = Some((id, home));
    }
    AWAY.store(if at == home { 0 } else { id }, Ordering::Release);
    set_position(host, at)
}

/// Move only: never activate, resize or restack the shell's window.
fn set_position(window: HWND, at: (i32, i32)) -> windows::core::Result<()> {
    if let Ok(mut asked) = ASKED.lock() {
        *asked = Some((window.0 as isize, at));
    }
    // SAFETY: Moves another process's window without waiting for it.
    unsafe {
        SetWindowPos(
            window,
            None,
            at.0,
            at.1,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    }
}

/// A point on Start's display, in physical coordinates: the middle of its
/// host's foot, which stays on the display however tall the host is.
pub(super) fn start_point() -> Option<windows::Win32::Foundation::POINT> {
    let host = start_host()?;
    let _dpi = PhysicalCoordinates::new();
    let mut rect = RECT::default();
    // SAFETY: Reads the rect of a window that may be gone, into a local.
    unsafe { GetWindowRect(host, &mut rect) }.ok()?;
    Some(windows::Win32::Foundation::POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.bottom - 1,
    })
}

/// Start's host was hidden (cloaked): a pending request must not move it
/// out again, and if it is away it goes home, so the Windows key opens
/// Start where Windows puts it.
pub(super) fn start_hidden(window: HWND) {
    cancel_start();
    if AWAY.load(Ordering::Acquire) == window.0 as isize {
        restore_start();
    }
}

/// Puts Start's host back where Windows keeps it, unless it is there: when
/// Start closes, and when the dock starts or exits, in case a dock that
/// ended without exiting left it away.
pub(super) fn restore_start() {
    AWAY.store(0, Ordering::Release);
    let Some(host) = start_host() else {
        return;
    };
    let _dpi = PhysicalCoordinates::new();
    let mut rect = RECT::default();
    // SAFETY: Reads the rect of a window that may be gone, into a local.
    if unsafe { GetWindowRect(host, &mut rect) }.is_err() {
        return;
    }
    let id = host.0 as isize;
    let current = asked_for(id).unwrap_or((rect.left, rect.top));
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    let Some(home) = home_of(
        id,
        RECT {
            left: current.0,
            top: current.1,
            right: current.0 + size.0,
            bottom: current.1 + size.1,
        },
    ) else {
        return;
    };
    if let Ok(mut recorded) = HOME.lock() {
        *recorded = None;
    }
    if current == home {
        return;
    }
    if let Err(error) = set_position(host, home) {
        crate::log::line(&format!("inicio: no se pudo devolver: {error}"));
    }
}

fn arm_request(request: Request) {
    let mut existing = Vec::<isize>::new();
    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(window) }.as_bool()
            && panel_class(window)
            && !crate::tracker::is_cloaked(window)
        {
            // SAFETY: EnumWindows is synchronous and the vector stays alive.
            unsafe { &mut *(data.0 as *mut Vec<isize>) }.push(window.0 as isize);
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM((&raw mut existing) as isize));
    }
    if let Ok(mut opening) = OPENING.lock() {
        *opening = Some(Opening {
            request,
            until: Instant::now() + Duration::from_millis(1200),
            existing,
            target: None,
        });
        ACTIVE.store(true, Ordering::Release);
    }
}

/// Only a newly shown, verified shell panel can be repositioned: one in front
/// for a menu bar request, Start's host for a Start request, as that host
/// never takes the focus. Expired requests are discarded on the next existing
/// event, even if no panel appeared. An already visible window is never moved
/// to another display.
pub fn follow_panel(window: HWND) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let request = {
        let Ok(mut pending) = OPENING.try_lock() else {
            return;
        };
        let Some(opening) = pending.as_mut() else {
            return;
        };
        if Instant::now() >= opening.until {
            *pending = None;
            ACTIVE.store(false, Ordering::Release);
            return;
        }
        let id = window.0 as isize;
        let claimed = opening.accepts(id, Instant::now())
            && panel_class(window)
            && match opening.request {
                Request::Panel(_) => {
                    (unsafe { GetForegroundWindow() }) == window
                        && super::flyouts::foreground_panel() == Some(window)
                }
                // Start's host never takes the focus (see `is_start_host`).
                Request::Start(_) => super::flyouts::is_start_host(window),
            };
        if !claimed {
            return;
        }
        opening.target = Some(id);
        opening.request
    }; // Release the lock before SetWindowPos can send window messages.
    let placed = match request {
        Request::Panel(origin) => place(window, origin),
        Request::Start(anchor) => place_start(window, anchor),
    };
    if let Err(error) = placed {
        cancel(); // A denied/native placement must not generate an event/log loop.
        crate::log::line(&format!("panel de Windows: no se pudo colocar: {error}"));
    }
}

fn place(window: HWND, origin: Origin) -> windows::core::Result<()> {
    let _dpi = PhysicalCoordinates::new();
    let Some(monitor) = crate::system::monitor_at(windows::Win32::Foundation::POINT {
        x: origin.x,
        y: origin.y.saturating_sub(1),
    }) else {
        return Ok(());
    };
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(window, &mut rect)?;
    }
    let area = RECT {
        left: monitor.work_left,
        top: monitor.work_top,
        right: monitor.work_right,
        bottom: monitor.work_bottom,
    };
    let at = position(
        area,
        (rect.right - rect.left, rect.bottom - rect.top),
        (origin.x, origin.y),
        (6.0 * monitor.scale).round() as i32,
    );
    if (rect.left, rect.top) != at {
        // Never activate, resize, reparent or change the panel's z-order/style.
        unsafe {
            SetWindowPos(
                window,
                None,
                at.0,
                at.1,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        }?;
    }
    Ok(())
}

fn place_start(window: HWND, anchor: StartAnchor) -> windows::core::Result<()> {
    move_start(window, anchor)
}

/// Start's host of `size`, moved from `home`, its top left corner on the
/// primary display, to the display `to`: centred on it, as Windows centres
/// it on the primary, so the menu Windows draws in its middle is centred
/// there; its foot as far off the display's bottom as Windows leaves it, over
/// the taskbar. Above a bottom dock the foot rests on the anchor instead, if
/// that is higher, so the menu clears the dock; the host's empty top may
/// then reach past the display. When `min_top` is set (Windows 10, where
/// fullscreen Start fills its host all the way to the top edge), the host is
/// not lifted above `min_top` so it never covers the menu bar or leaves a
/// blank strip above the dock (issue #251).
fn start_position(
    size: (i32, i32),
    home: (i32, i32),
    primary: RECT,
    to: RECT,
    anchor: StartAnchor,
    min_top: Option<i32>,
) -> (i32, i32) {
    let (width, height) = size;
    let x = to.left + (to.right - to.left - width) / 2;
    let default_foot = to.bottom - (primary.bottom - (home.1 + height));
    let foot = match anchor.side {
        Side::Above => default_foot.min(anchor.y),
        Side::Left | Side::Right => default_foot,
    };
    let mut y = foot - height;
    if let Some(top_limit) = min_top {
        let default_y = default_foot - height;
        y = y.max(top_limit.min(default_y));
    }
    (x, y)
}

/// Signed physical coordinates, including displays left/above the primary.
pub(super) fn position(
    area: RECT,
    size: (i32, i32),
    anchor: (i32, i32),
    margin: i32,
) -> (i32, i32) {
    let left = area.left.saturating_add(margin);
    let top = area.top.saturating_add(margin);
    let right = area
        .right
        .saturating_sub(margin)
        .saturating_sub(size.0)
        .max(left);
    let bottom = area
        .bottom
        .saturating_sub(margin)
        .saturating_sub(size.1)
        .max(top);
    (
        anchor.0.saturating_sub(size.0 / 2).clamp(left, right),
        anchor.1.clamp(top, bottom),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Own hidden window only; never opens or moves an actual shell panel"]
    fn native_placement_preserves_window_size_visibility_and_foreground()
    -> windows::core::Result<()> {
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
            },
            core::w,
        };
        let _dpi = PhysicalCoordinates::new();
        let Some(monitor) = crate::system::primary_monitor() else {
            return Ok(());
        };
        let before = unsafe { GetForegroundWindow() };
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Muelle isolated panel placement"),
                WS_POPUP,
                0,
                0,
                200,
                100,
                None,
                None,
                None,
                None,
            )?
        };
        struct Owned(HWND);
        impl Drop for Owned {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        let _owned = Owned(window);
        let origin = Origin {
            hwnd: 0,
            x: monitor.work_right - 10,
            y: monitor.work_top + 35,
        };
        place(window, origin)?;
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(window, &mut rect)?;
        }
        assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (200, 100));
        assert_eq!(unsafe { GetForegroundWindow() }, before);
        assert!(!unsafe { IsWindowVisible(window) }.as_bool());
        assert!(rect.left >= monitor.work_left && rect.right <= monitor.work_right);
        assert!(rect.top >= monitor.work_top && rect.bottom <= monitor.work_bottom);
        Ok(())
    }
    #[test]
    fn only_new_panels_in_the_click_window_can_be_claimed() {
        let now = Instant::now();
        let mut opening = Opening {
            request: Request::Panel(Origin {
                hwnd: 1,
                x: -900,
                y: -165,
            }),
            until: now + Duration::from_millis(1200),
            existing: vec![10],
            target: None,
        };
        assert!(
            !opening.accepts(10, now),
            "an existing window keeps its position"
        );
        assert!(opening.accepts(20, now));
        opening.target = Some(20);
        assert!(opening.accepts(20, now));
        assert!(
            !opening.accepts(30, now),
            "another panel cannot steal the origin"
        );
        assert!(
            !opening.accepts(20, opening.until),
            "no continuous repositioning"
        );
    }
    #[test]
    fn an_anchor_keeps_its_place_on_another_display() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let left = rect(0, 0, 3840, 2160);
        let right = rect(3840, 0, 7680, 2160);
        let above = StartAnchor {
            x: 1503,
            y: 1984,
            side: Side::Above,
        };
        assert_eq!(above.moved(left, right), StartAnchor { x: 5343, ..above });
        // A smaller display below and to the left: still 176 px off the
        // bottom and 417 px left of the middle.
        let small = rect(-1920, 2160, 0, 3240);
        assert_eq!(
            above.moved(left, small),
            StartAnchor {
                x: -1377,
                y: 3064,
                ..above
            }
        );
        let beside = StartAnchor {
            x: 120,
            y: 900,
            side: Side::Right,
        };
        assert_eq!(beside.moved(left, right), StartAnchor { x: 3960, ..beside });
        // A shorter display: as far from the middle of the side edge.
        assert_eq!(
            beside.moved(left, rect(3840, 0, 5760, 1080)),
            StartAnchor {
                x: 3960,
                y: 360,
                ..beside
            }
        );
        let other = StartAnchor {
            x: 3720,
            y: 900,
            side: Side::Left,
        };
        assert_eq!(other.moved(left, right), StartAnchor { x: 7560, ..other });
    }

    #[test]
    fn start_moves_to_the_clicked_display_and_clears_the_dock() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let primary = rect(0, 0, 3840, 2160);
        let right = rect(3840, 0, 7680, 2160);
        // Windows' host: the primary's work area under the menu bar and over
        // the taskbar.
        let home = (0, 49);
        let size = (3840, 2027);
        let anchor = |x, y, side| StartAnchor { x, y, side };
        // A bottom dock on the right display: its foot on the anchor.
        assert_eq!(
            start_position(
                size,
                home,
                primary,
                right,
                anchor(5349, 1986, Side::Above),
                None,
            ),
            (3840, -41)
        );
        // No dock there: as high off the bottom as over the taskbar.
        assert_eq!(
            start_position(
                size,
                home,
                primary,
                right,
                anchor(5760, 2159, Side::Above),
                None,
            ),
            (3840, 49)
        );
        // Back on the primary without a dock: home.
        assert_eq!(
            start_position(
                size,
                home,
                primary,
                primary,
                anchor(1920, 2159, Side::Above),
                None,
            ),
            (0, 49)
        );
        // Side docks: only the display changes.
        assert_eq!(
            start_position(
                size,
                home,
                primary,
                right,
                anchor(3960, 1080, Side::Right),
                None,
            ),
            (3840, 49)
        );
        assert_eq!(
            start_position(
                size,
                home,
                primary,
                right,
                anchor(7560, 1080, Side::Left),
                None,
            ),
            (3840, 49)
        );
    }

    #[test]
    fn windows_10_start_does_not_lift_over_the_menu_bar() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let primary = rect(0, 0, 1920, 1080);
        let right = rect(1920, 0, 3840, 1080);
        let menu_bar = 35;
        // Fullscreen Start fills the work area below the menu bar (y = 35..1018).
        let home = (0, menu_bar);
        let fullscreen = (1920, 983);
        // Clicking the magnified Start icon on a bottom dock must keep Start
        // at home rather than shifting it up over the menu bar (issue #251).
        assert_eq!(
            start_position(
                fullscreen,
                home,
                primary,
                primary,
                StartAnchor {
                    x: 400,
                    y: 980,
                    side: Side::Above,
                },
                Some(menu_bar),
            ),
            (0, menu_bar)
        );
        // Moving to a secondary display still centres horizontally while
        // staying below that display's menu bar.
        assert_eq!(
            start_position(
                fullscreen,
                home,
                primary,
                right,
                StartAnchor {
                    x: 2320,
                    y: 980,
                    side: Side::Above,
                },
                Some(menu_bar),
            ),
            (1920, menu_bar)
        );
        // A shorter Start host still clears the dock without crossing work_top.
        assert_eq!(
            start_position(
                (640, 700),
                (0, 318),
                primary,
                primary,
                StartAnchor {
                    x: 400,
                    y: 980,
                    side: Side::Above,
                },
                Some(menu_bar),
            ),
            (640, 280)
        );
        // On a smaller secondary display, keep Start's foot on that display.
        let large = rect(0, 0, 3840, 2160);
        let small = rect(3840, 0, 5760, 1080);
        assert_eq!(
            start_position(
                (3840, 2027),
                (0, 49),
                large,
                small,
                StartAnchor {
                    x: 4800,
                    y: 1000,
                    side: Side::Above,
                },
                Some(35),
            ),
            (2880, -1031)
        );
    }

    #[test]
    fn start_is_centred_on_a_smaller_display_and_its_foot_stays_on_it() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let primary = rect(0, 0, 3840, 2160);
        let home = (0, 49);
        let size = (3840, 2027);
        // A 1920x1080 display to the right, a bottom dock with its Start icon
        // at x 4800: the host hangs over both sides and the top, centred.
        let small = rect(3840, 0, 5760, 1080);
        let (x, y) = start_position(
            size,
            home,
            primary,
            small,
            StartAnchor {
                x: 4800,
                y: 1000,
                side: Side::Above,
            },
            None,
        );
        assert_eq!((x, y), (2880, -1031));
        // The menu, in the host's middle, is in the display's middle, and
        // the foot is on the display.
        assert_eq!(x + size.0 / 2, 4800);
        assert!((small.top..small.bottom).contains(&(y + size.1 - 1)));
    }

    #[test]
    fn panels_fit_portrait_negative_coordinates_and_oversized_windows() {
        let portrait = RECT {
            left: -1080,
            top: -200,
            right: 0,
            bottom: 1720,
        };
        assert_eq!(
            position(portrait, (400, 700), (-900, -165), 6),
            (-1074, -165)
        );
        assert_eq!(position(portrait, (400, 700), (-10, 1600), 6), (-406, 1014));
        assert_eq!(
            position(portrait, (2000, 2000), (-900, -165), 6),
            (-1074, -194)
        );
    }
}
