//! Desktop icons stay on their own display when Muelle changes the work area.
//!
//! Reserving the menu bar and the Dock, and giving the taskbar back, change
//! the space Windows leaves for desktop icons. Explorer then moves the icons
//! that no longer fit, and may also bring back the layout it remembers from
//! the last time the space was that size, with icons on another display they
//! have since been taken from (#292). Before the first change of a burst,
//! [`hold`] notes where every icon is; once the work area has been quiet for
//! a moment, the icons Explorer moved to another display go back to their
//! own, near their old spot. The notes are kept until Explorer has left the
//! icons there for a while, as it may move them more than once. Icons
//! Explorer kept on their display (a row moved up, as Windows does with one
//! display) are left alone, and so is a desktop that arranges itself.
//!
//! Only the documented Shell view interfaces are used (`IShellWindows`,
//! `IFolderView`), nothing runs inside Explorer, and nothing runs between
//! changes.

use std::{
    sync::{Condvar, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::MapWindowPoints,
        System::{
            Com::{
                CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, IServiceProvider,
            },
            Variant::{VARIANT, VT_I4},
        },
        UI::{
            Shell::{
                CSIDL_DESKTOP, Common::ITEMIDLIST, FWF_AUTOARRANGE, FWF_SNAPTOGRID, IEnumIDList,
                IFolderView2, ILGetSize, IShellBrowser, IShellWindows, SID_STopLevelBrowser,
                SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
            },
            WindowsAndMessaging::{
                FindWindowExW, GetShellWindow, GetSystemMetrics, SM_SHUTTINGDOWN,
            },
        },
    },
    core::{Interface, w},
};

/// How long the work area stays unchanged before icons are put back:
/// Explorer moves them a moment after each change, and Muelle makes several
/// changes in a row (taskbar, menu bar, Dock).
const SETTLE: Duration = Duration::from_millis(700);
/// The longest a work-area change waits for the icon positions. Past it
/// (Explorer restarting) the change goes ahead without them. Explorer was
/// measured busy for up to 0.9 s after a change, with 130 icons.
const READ_LIMIT: Duration = Duration::from_millis(1500);
/// How many looks in a row, `SETTLE` apart, must find every icon on its own
/// display before their old positions are forgotten.
const CLEAN_LOOKS: u8 = 2;
/// How many times icons are put back after one change, so that Muelle never
/// keeps fighting over them with Explorer or another program.
const MAX_TRIES: u8 = 4;
/// The longest quitting waits for the icons to be put back. The installer
/// ends a Muelle that takes 5 s to quit.
const FINISH_LIMIT: Duration = Duration::from_secs(3);

/// A desktop item and its position in screen pixels (top-left of its cell).
#[derive(Clone, Debug, PartialEq)]
struct Icon {
    /// The item's ID list, stable for the item while Explorer runs.
    id: Vec<u8>,
    at: POINT,
}

struct Hold {
    /// Where the icons were before the first change of the burst.
    before: Option<Vec<Icon>>,
    /// When the work area counts as settled.
    until: Option<Instant>,
    /// Looks in a row that found every icon on its own display.
    clean: u8,
    /// Times icons were put back since the last change.
    tries: u8,
    /// A thread is waiting to put the icons back.
    running: bool,
}

/// What a look at the icons found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Every icon is on its own display, or has no room there.
    InPlace,
    /// Some were on another display and were sent back.
    Moved,
    /// The desktop arranges itself: nothing to do, now or later.
    Arranged,
    /// Explorer did not answer.
    Unknown,
}

impl Hold {
    /// Counts a look at the icons; whether it was the last one needed.
    fn after(&mut self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Arranged => return true,
            Outcome::InPlace => self.clean += 1,
            Outcome::Moved | Outcome::Unknown => {
                self.clean = 0;
                self.tries += 1;
            }
        }
        self.clean >= CLEAN_LOOKS || self.tries >= MAX_TRIES
    }
}

static STATE: Mutex<Hold> = Mutex::new(Hold {
    before: None,
    until: None,
    clean: 0,
    tries: 0,
    running: false,
});
static SETTLED: Condvar = Condvar::new();

/// Call right before Muelle changes the work area. The first call of a burst
/// notes where the desktop icons are (cross-process, bounded by
/// `READ_LIMIT`); every call pushes back the moment they are put back.
pub fn hold() {
    if shutting_down() {
        return;
    }
    let Ok(mut state) = STATE.lock() else {
        return;
    };
    state.clean = 0;
    state.tries = 0;
    state.until = Some(Instant::now() + SETTLE);
    if state.before.is_some() {
        return;
    }
    // None yet: an empty desktop, or one Explorer is still filling at sign-in.
    let Some(icons) = read_with_limit().filter(|icons| !icons.is_empty()) else {
        return;
    };
    state.until = Some(Instant::now() + SETTLE);
    state.running = thread::Builder::new()
        .name("iconos del escritorio".into())
        .spawn(put_back_when_settled)
        .is_ok();
    // Without the thread, nothing would ever use them or forget them.
    state.before = state.running.then_some(icons);
}

/// Waits, briefly, for icons moved by the last work-area change to be put
/// back. For a process about to exit, whose threads would die with it.
pub fn finish() {
    if shutting_down() {
        return;
    }
    if let Ok(state) = STATE.lock() {
        let _ = SETTLED.wait_timeout_while(state, FINISH_LIMIT, |state| state.running);
    }
}

fn shutting_down() -> bool {
    // SAFETY: Read-only system query.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Reads the icons on a thread of its own, so a caller on a UI thread neither
/// pumps messages during the cross-process calls nor waits on a hung Explorer.
fn read_with_limit() -> Option<Vec<Icon>> {
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("iconos del escritorio".into())
        .spawn(move || {
            let _com = Mta::enter();
            let _ = send.send(Desktop::open().map(|desktop| desktop.icons()));
        })
        .ok()?;
    receive.recv_timeout(READ_LIMIT).ok().flatten()
}

fn put_back_when_settled() {
    let _com = Mta::enter();
    let Ok(mut state) = STATE.lock() else {
        return;
    };
    loop {
        let now = Instant::now();
        if let Some(until) = state.until.filter(|&until| until > now) {
            state = match SETTLED.wait_timeout(state, until - now) {
                Ok((state, _)) => state,
                Err(_) => return,
            };
            continue;
        }
        let Some(before) = state.before.clone() else {
            break;
        };
        state.until = None;
        // Not held while Explorer answers: a change must not wait for it.
        drop(state);
        let outcome = Desktop::open().map_or(Outcome::Unknown, |desktop| desktop.put_back(&before));
        state = match STATE.lock() {
            Ok(state) => state,
            Err(_) => return,
        };
        // The work area changed meanwhile: look again once it settles.
        if state.until.is_some() {
            continue;
        }
        if state.after(outcome) {
            state.before = None;
            break;
        }
        state.until = Some(Instant::now() + SETTLE);
    }
    state.running = false;
    drop(state);
    SETTLED.notify_all();
}

/// Joins the multithreaded apartment for the life of the value.
struct Mta(bool);

impl Mta {
    fn enter() -> Self {
        // SAFETY: Balanced by `Drop` on the same thread when it succeeds.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Mta {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Balances the successful `CoInitializeEx` in `enter`.
            unsafe { CoUninitialize() };
        }
    }
}

/// Explorer's desktop view.
struct Desktop {
    view: IFolderView2,
    /// The list view the positions are relative to.
    list: HWND,
}

impl Desktop {
    fn open() -> Option<Self> {
        // SAFETY: COM calls on a thread in the multithreaded apartment; every
        // pointer passed lives through its synchronous call.
        unsafe {
            let windows: IShellWindows =
                CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
            let mut location = VARIANT::default();
            (*location.Anonymous.Anonymous).vt = VT_I4;
            (*location.Anonymous.Anonymous).Anonymous.lVal = CSIDL_DESKTOP as i32;
            let root = VARIANT::default();
            let mut window = 0;
            let found = windows
                .FindWindowSW(
                    &location,
                    &root,
                    SWC_DESKTOP,
                    &mut window,
                    SWFO_NEEDDISPATCH,
                )
                .ok()?;
            let provider: IServiceProvider = found.cast().ok()?;
            let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser).ok()?;
            let shell_view = browser.QueryActiveShellView().ok()?;
            Some(Self {
                view: shell_view.cast().ok()?,
                list: desktop_list()?,
            })
        }
    }

    fn put_back(&self, before: &[Icon]) -> Outcome {
        // SAFETY: Synchronous COM query on this thread's apartment.
        let Ok(flags) = (unsafe { self.view.GetCurrentFolderFlags() }) else {
            return Outcome::Unknown;
        };
        if flags & FWF_AUTOARRANGE.0 as u32 != 0 {
            return Outcome::Arranged;
        }
        let mut spacing = POINT::default();
        // SAFETY: `spacing` is a valid output for the synchronous call.
        if unsafe { self.view.GetSpacing(&mut spacing) }.is_err()
            || spacing.x <= 0
            || spacing.y <= 0
        {
            return Outcome::Unknown;
        }
        let displays: Vec<Display> = crate::system::monitors()
            .into_iter()
            .map(|monitor| Display {
                screen: monitor.screen,
                work: RECT {
                    left: monitor.work_left,
                    top: monitor.work_top,
                    right: monitor.work_right,
                    bottom: monitor.work_bottom,
                },
            })
            .collect();
        let now = self.icons();
        let snaps = flags & FWF_SNAPTOGRID.0 as u32 != 0;
        let moves = plan(before, &now, &displays, spacing, snaps);
        if moves.is_empty() {
            return Outcome::InPlace;
        }
        // All in one call: one at a time, Explorer took 3.4 s for 120 icons,
        // longer than quitting waits.
        let items: Vec<*const ITEMIDLIST> = moves
            .iter()
            .map(|(index, _)| now[*index].id.as_ptr().cast())
            .collect();
        let targets: Vec<POINT> = moves
            .iter()
            .map(|(_, to)| self.screen_to_list(*to))
            .collect();
        // SAFETY: Both arrays have `items.len()` elements, and the ID lists
        // they point at live in `now` through the synchronous call.
        let placed = unsafe {
            self.view.SelectAndPositionItems(
                items.len() as u32,
                items.as_ptr(),
                Some(targets.as_ptr()),
                SVSI_POSITIONITEM.0 as u32,
            )
        };
        if let Err(error) = placed {
            crate::log::line(&format!(
                "no se pudieron devolver los iconos del escritorio: {error}"
            ));
            return Outcome::Unknown;
        }
        crate::log::line(&format!(
            "iconos del escritorio devueltos a su pantalla: {}",
            moves.len()
        ));
        Outcome::Moved
    }

    fn icons(&self) -> Vec<Icon> {
        let mut icons = Vec::new();
        // SAFETY: Synchronous COM calls; each ID list the enumerator hands
        // out is read while alive and freed once.
        unsafe {
            let Ok(items) = self.view.Items::<IEnumIDList>(SVGIO_ALLVIEW) else {
                return icons;
            };
            loop {
                let mut pidl = [std::ptr::null_mut::<ITEMIDLIST>()];
                if items.Next(&mut pidl, None).is_err() || pidl[0].is_null() {
                    break;
                }
                let pidl = pidl[0];
                let size = ILGetSize(Some(pidl)) as usize;
                let id = std::slice::from_raw_parts(pidl.cast::<u8>(), size).to_vec();
                if let Ok(at) = self.view.GetItemPosition(pidl) {
                    icons.push(Icon {
                        id,
                        at: self.list_to_screen(at),
                    });
                }
                CoTaskMemFree(Some(pidl.cast()));
            }
        }
        icons
    }

    fn list_to_screen(&self, point: POINT) -> POINT {
        let mut points = [point];
        // SAFETY: Maps one point from the list view to the screen.
        unsafe { MapWindowPoints(Some(self.list), None, &mut points) };
        points[0]
    }

    fn screen_to_list(&self, point: POINT) -> POINT {
        let mut points = [point];
        // SAFETY: Maps one point from the screen to the list view.
        unsafe { MapWindowPoints(None, Some(self.list), &mut points) };
        points[0]
    }
}

/// The desktop's list view. Its host is under Progman, or under a WorkerW
/// once Windows has drawn the wallpaper behind it. Found by class, as asking
/// the view for its window is a call Windows refuses across processes.
fn desktop_list() -> Option<HWND> {
    // SAFETY: Read-only window lookups.
    unsafe {
        let host = FindWindowExW(Some(GetShellWindow()), None, w!("SHELLDLL_DefView"), None)
            .ok()
            .or_else(|| {
                let mut worker = None;
                loop {
                    worker = Some(FindWindowExW(None, worker, w!("WorkerW"), None).ok()?);
                    if let Ok(host) = FindWindowExW(worker, None, w!("SHELLDLL_DefView"), None) {
                        return Some(host);
                    }
                }
            })?;
        FindWindowExW(Some(host), None, w!("SysListView32"), None).ok()
    }
}

#[derive(Clone, Copy, Debug)]
struct Display {
    screen: RECT,
    work: RECT,
}

/// The icons to move back, as indexes into `now` with their new screen
/// position: those that were on one display in `before` and are on another
/// now. Each goes to its old spot, pushed inside the work area, if icons do
/// not snap to the grid and the spot is free; else to the free grid cell
/// nearest to it. An icon whose display has no free cell left stays where
/// Explorer put it. `spacing` is the main display's.
fn plan(
    before: &[Icon],
    now: &[Icon],
    displays: &[Display],
    spacing: POINT,
    snaps: bool,
) -> Vec<(usize, POINT)> {
    let display_of = |at: POINT| {
        let middle = POINT {
            x: at.x + spacing.x / 2,
            y: at.y + spacing.y / 2,
        };
        displays
            .iter()
            .position(|display| inside(display.screen, middle))
    };
    let mut taken: Vec<POINT> = now.iter().map(|icon| icon.at).collect();
    let mut moves = Vec::new();
    for (index, icon) in now.iter().enumerate() {
        let Some(old) = before.iter().find(|old| old.id == icon.id) else {
            continue;
        };
        let (Some(home), Some(here)) = (display_of(old.at), display_of(icon.at)) else {
            continue;
        };
        if home == here {
            continue;
        }
        let on_home = |icons: &[Icon]| -> Vec<POINT> {
            icons
                .iter()
                .map(|other| other.at)
                .filter(|&at| display_of(at) == Some(home))
                .collect()
        };
        // Explorer's grid on that display now: the cells of the icons still
        // on it. Without any, the old spots keep their own grid.
        let kept = on_home(now);
        let origin = kept.first().copied().unwrap_or(old.at);
        let cell = if snaps {
            let sample = if kept.len() > 1 {
                kept
            } else {
                on_home(before)
            };
            pitch(&sample, spacing)
        } else {
            spacing
        };
        let work = displays[home].work;
        let free = |spot: &POINT| {
            taken.iter().all(|other| {
                (other.x - spot.x).abs() >= cell.x / 2 || (other.y - spot.y).abs() >= cell.y / 2
            })
        };
        let same = (!snaps)
            .then(|| POINT {
                x: old.at.x.min(work.right - cell.x).max(work.left),
                y: old.at.y.min(work.bottom - cell.y).max(work.top),
            })
            .filter(free);
        if let Some(spot) = same.or_else(|| {
            cells(origin, work, cell)
                .filter(free)
                .min_by_key(|spot| distance(*spot, old.at))
        }) {
            taken[index] = spot;
            moves.push((index, spot));
        }
    }
    moves
}

/// The grid's cell size on one display, from the icons on it: each display
/// has its own, by its scale and height, and the Shell only tells the main
/// one's (`spacing`, the answer when the icons do not show it).
fn pitch(icons: &[POINT], spacing: POINT) -> POINT {
    let step = |mut values: Vec<i32>, usual: i32| {
        values.sort_unstable();
        values
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .filter(|gap| (usual / 2..usual * 2).contains(gap))
            .min()
            .unwrap_or(usual)
    };
    POINT {
        x: step(icons.iter().map(|at| at.x).collect(), spacing.x),
        y: step(icons.iter().map(|at| at.y).collect(), spacing.y),
    }
}

/// Every cell of the grid through `grid` that fits whole inside `work`.
fn cells(grid: POINT, work: RECT, cell: POINT) -> impl Iterator<Item = POINT> {
    let first =
        |start: i32, origin: i32, size: i32| origin + (start - origin).div_euclid(size) * size;
    let left = first(work.left, grid.x, cell.x);
    let top = first(work.top, grid.y, cell.y);
    let columns = (left..work.right).step_by(cell.x as usize);
    columns
        .flat_map(move |x| {
            (top..work.bottom)
                .step_by(cell.y as usize)
                .map(move |y| POINT { x, y })
        })
        .filter(move |spot| {
            spot.x >= work.left
                && spot.y >= work.top
                && spot.x + cell.x <= work.right
                && spot.y + cell.y <= work.bottom
        })
}

fn inside(rect: RECT, point: POINT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

fn distance(a: POINT, b: POINT) -> i64 {
    let (x, y) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    x * x + y * y
}

#[cfg(test)]
mod tests;
