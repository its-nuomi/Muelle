//! The shelf: copies of files dropped on the menu bar or on the Dock's card,
//! kept there to be dragged into another app later.
//!
//! Each copy lives in `%LOCALAPPDATA%\Muelle\Shelf\<id>\`, under its own
//! name, so a file dragged out keeps it. The copies are deleted when they are
//! removed, when the shelf is turned off and when the dock quits; a dock that
//! crashed deletes what was left when it starts again (`reset`).
//!
//! Copies and thumbnails are made on a worker thread, never on the UI thread;
//! the bar hears of every change through [`CHANGED`].

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    thread,
};

use muelle_shell::icons::IconImage;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};

/// Posted to each listener's window whenever the shelf changes.
pub const CHANGED: u32 = WM_APP + 56;
/// The largest file the shelf copies: a few photos, documents or a short
/// video fit; copying more would keep the disk busy for too long.
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// All the copies together, so the shelf cannot fill the disk.
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// As many as its popup shows at once.
pub const MAX_ITEMS: usize = 16;
/// Pixels of each thumbnail: crisp at the popup's size on a 200 % display.
const THUMBNAIL_PIXELS: u32 = 96;
/// Files looked at to decide whether a drag carries anything to keep.
const PEEK: usize = 32;

/// Why some of the files last dropped were not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// Over [`MAX_FILE_BYTES`].
    TooLarge,
    /// The shelf had no room left: [`MAX_ITEMS`] or [`MAX_TOTAL_BYTES`].
    Full,
    /// Folders are not copied.
    Folder,
    /// The file could not be read or copied.
    Failed,
}

/// A thumbnail, compared by identity: the bar redraws when one arrives,
/// without comparing pixels on every refresh.
#[derive(Clone, Debug)]
pub struct Thumbnail(pub Arc<IconImage>);

impl PartialEq for Thumbnail {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What the bar shows of a file on the shelf.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: u64,
    pub name: String,
    /// Still being copied: it cannot be opened or dragged yet.
    pub copying: bool,
    pub thumbnail: Option<Thumbnail>,
}

/// The shelf as the bar draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub items: Vec<Item>,
    /// Why files of the last drop were left out, until the shelf changes.
    pub skipped: Option<Skipped>,
}

struct Entry {
    item: Item,
    /// The copy, inside `root()`.
    path: PathBuf,
    bytes: u64,
}

struct State {
    entries: Vec<Entry>,
    next_id: u64,
    skipped: Option<Skipped>,
}

static STATE: Mutex<State> = Mutex::new(State {
    entries: Vec::new(),
    next_id: 1,
    skipped: None,
});
/// The windows told of changes, by `Listener`; 0 for none.
static LISTENERS: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
/// A file of the shelf is being dragged out: the bar must not take it back.
static DRAGGING: AtomicBool = AtomicBool::new(false);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn root() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Muelle\\Shelf"))
}

/// Who shows the shelf.
#[derive(Clone, Copy, Debug)]
pub enum Listener {
    /// The primary bar.
    MenuBar,
    /// The Dock's card.
    Dock,
}

/// Tells `window` of every change from now on; 0 stops telling.
pub fn set_listener(listener: Listener, window: isize) {
    LISTENERS[listener as usize].store(window, Ordering::Relaxed);
}

fn notify() {
    for window in LISTENERS
        .iter()
        .map(|window| window.load(Ordering::Relaxed))
    {
        if window == 0 {
            continue;
        }
        // SAFETY: Posting a scalar message to our own window; one that is
        // gone makes the call fail harmlessly.
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut _)), CHANGED, WPARAM(0), LPARAM(0));
        }
    }
}

/// What the bar draws.
pub fn snapshot() -> Snapshot {
    let state = state();
    Snapshot {
        items: state
            .entries
            .iter()
            .map(|entry| entry.item.clone())
            .collect(),
        skipped: state.skipped,
    }
}

/// Whether a drag of `paths` carries a file to keep. Folders alone do not,
/// nor does a file dragged out of the shelf itself.
pub fn accepts(paths: &[String]) -> bool {
    !DRAGGING.load(Ordering::Relaxed)
        && paths
            .iter()
            .take(PEEK)
            .any(|path| fs::metadata(path).is_ok_and(|meta| meta.is_file()))
}

/// What a dropped path is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    File(u64),
    Folder,
    Missing,
}

/// The `candidates` that fit on a shelf already holding `items` copies of
/// `bytes` in all, with their sizes, and why the first left out was. Files
/// that fit are kept even when an earlier one did not.
fn admit(
    candidates: Vec<(String, Kind)>,
    mut items: usize,
    mut bytes: u64,
) -> (Vec<(String, u64)>, Option<Skipped>) {
    let mut taken = Vec::new();
    let mut skipped = None;
    for (path, kind) in candidates {
        let reason = match kind {
            Kind::Folder => Some(Skipped::Folder),
            Kind::Missing => Some(Skipped::Failed),
            Kind::File(size) if size > MAX_FILE_BYTES => Some(Skipped::TooLarge),
            Kind::File(size)
                if items >= MAX_ITEMS || bytes.saturating_add(size) > MAX_TOTAL_BYTES =>
            {
                Some(Skipped::Full)
            }
            Kind::File(size) => {
                items += 1;
                bytes += size;
                taken.push((path, size));
                None
            }
        };
        skipped = skipped.or(reason);
    }
    (taken, skipped)
}

/// A copy to make on the worker.
struct Job {
    id: u64,
    source: PathBuf,
    target: PathBuf,
}

/// Keeps copies of the files among `paths` that fit, copying them on a
/// worker. Reads only their sizes here.
pub fn add(paths: Vec<String>) {
    if DRAGGING.load(Ordering::Relaxed) {
        return;
    }
    let Some(root) = root() else {
        return;
    };
    let candidates = paths
        .into_iter()
        .map(|path| {
            let kind = match fs::metadata(&path) {
                Ok(meta) if meta.is_dir() => Kind::Folder,
                Ok(meta) => Kind::File(meta.len()),
                Err(_) => Kind::Missing,
            };
            (path, kind)
        })
        .collect();
    let jobs: Vec<Job> = {
        let mut state = state();
        let bytes = state.entries.iter().map(|entry| entry.bytes).sum();
        let (taken, skipped) = admit(candidates, state.entries.len(), bytes);
        state.skipped = skipped;
        taken
            .into_iter()
            .map(|(source, bytes)| {
                let id = state.next_id;
                state.next_id += 1;
                let name = Path::new(&source).file_name().map_or_else(
                    || source.clone(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let target = root.join(id.to_string()).join(&name);
                state.entries.push(Entry {
                    item: Item {
                        id,
                        name,
                        copying: true,
                        thumbnail: None,
                    },
                    path: target.clone(),
                    bytes,
                });
                Job {
                    id,
                    source: PathBuf::from(source),
                    target,
                }
            })
            .collect()
    };
    if !jobs.is_empty() {
        let ids: Vec<u64> = jobs.iter().map(|job| job.id).collect();
        let spawned = thread::Builder::new()
            .name("muelle-shelf".into())
            .spawn(move || copy_all(jobs));
        if let Err(error) = spawned {
            muelle_shell::log::line(&format!("estantería: no se pudo copiar: {error}"));
            let mut state = state();
            state.entries.retain(|entry| !ids.contains(&entry.item.id));
            state.skipped = Some(Skipped::Failed);
        }
    }
    notify();
}

fn copy_all(jobs: Vec<Job>) {
    // SAFETY: This worker owns its COM apartment for the thumbnails and
    // balances it below, after every shell interface is released.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    for job in jobs {
        let copied = job
            .target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::copy(&job.source, &job.target));
        if let Err(error) = &copied {
            muelle_shell::log::line(&format!(
                "estantería: no se pudo copiar `{}`: {error}",
                job.source.display()
            ));
        }
        let thumbnail = (copied.is_ok() && com.is_ok())
            .then(|| {
                muelle_shell::icons::thumbnail(&job.target.to_string_lossy(), THUMBNAIL_PIXELS)
            })
            .flatten()
            .map(|image| Thumbnail(Arc::new(image)));
        let stale = {
            let mut state = state();
            match state
                .entries
                .iter_mut()
                .find(|entry| entry.item.id == job.id)
            {
                Some(entry) if copied.is_ok() => {
                    entry.item.copying = false;
                    entry.item.thumbnail = thumbnail;
                    false
                }
                Some(_) => {
                    state.entries.retain(|entry| entry.item.id != job.id);
                    state.skipped = Some(Skipped::Failed);
                    true
                }
                // Removed, or the shelf emptied, while it was being copied.
                None => true,
            }
        };
        if stale {
            delete_copy(&job.target);
        }
        notify();
    }
    if com.is_ok() {
        // SAFETY: Balances the successful initialization above.
        unsafe { CoUninitialize() };
    }
}

/// Deletes the folder holding the copy at `path`, only inside the shelf.
fn delete_copy(path: &Path) {
    let (Some(root), Some(folder)) = (root(), path.parent()) else {
        return;
    };
    if folder.parent() == Some(root.as_path()) {
        let _ = fs::remove_dir_all(folder);
    }
}

/// Takes the file with `id` off the shelf and deletes its copy. One still
/// being copied is deleted by the worker once the copy ends.
pub fn remove(id: u64) {
    let removed = {
        let mut state = state();
        let at = state.entries.iter().position(|entry| entry.item.id == id);
        let removed = at.map(|at| state.entries.remove(at));
        if removed.is_some() {
            state.skipped = None;
        }
        removed
    };
    if let Some(entry) = removed {
        if !entry.item.copying {
            delete_copy(&entry.path);
        }
        notify();
    }
}

/// Empties the shelf and deletes every copy.
pub fn clear() {
    let had = {
        let mut state = state();
        let had = !state.entries.is_empty() || state.skipped.is_some();
        state.entries.clear();
        state.skipped = None;
        had
    };
    reset();
    if had {
        notify();
    }
}

/// Deletes whatever copies are on disk: at startup, those left by a dock
/// that did not quit cleanly.
pub fn reset() {
    if let Some(root) = root() {
        let _ = fs::remove_dir_all(root);
    }
}

/// The copy of a file that is ready, to open or drag.
pub fn path(id: u64) -> Option<PathBuf> {
    state()
        .entries
        .iter()
        .find(|entry| entry.item.id == id && !entry.item.copying)
        .map(|entry| entry.path.clone())
}

/// Drags the copy of `id` into another app. Only a copy is offered, so the
/// file stays on the shelf. Runs a modal OLE loop: call it with no dock
/// state borrowed.
pub fn drag_out(id: u64) {
    let Some(path) = path(id) else {
        return;
    };
    DRAGGING.store(true, Ordering::Relaxed);
    if let Err(error) = muelle_shell::folder::drag_copy(&path.to_string_lossy()) {
        muelle_shell::log::line(&format!(
            "estantería: arrastrar `{}`: {error}",
            path.display()
        ));
    }
    DRAGGING.store(false, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    fn file(name: &str, bytes: u64) -> (String, Kind) {
        (name.to_owned(), Kind::File(bytes))
    }

    #[test]
    fn files_that_fit_are_kept_and_the_first_reason_for_leaving_one_out_is_told() {
        let (taken, skipped) = admit(
            vec![
                file("photo.jpg", 4 * MB),
                ("Folder".to_owned(), Kind::Folder),
                file("movie.mp4", MAX_FILE_BYTES + 1),
                file("notes.txt", 1),
            ],
            0,
            0,
        );
        assert_eq!(
            taken,
            [
                ("photo.jpg".to_owned(), 4 * MB),
                ("notes.txt".to_owned(), 1)
            ]
        );
        assert_eq!(skipped, Some(Skipped::Folder));

        let (taken, skipped) = admit(vec![file("exact.bin", MAX_FILE_BYTES)], 0, 0);
        assert_eq!(taken.len(), 1);
        assert_eq!(skipped, None);

        let (taken, skipped) = admit(vec![("gone.txt".to_owned(), Kind::Missing)], 0, 0);
        assert!(taken.is_empty());
        assert_eq!(skipped, Some(Skipped::Failed));
    }

    #[test]
    fn the_shelf_stops_at_its_item_and_total_size_limits() {
        let (taken, skipped) = admit(
            vec![file("one.txt", 1), file("two.txt", 1)],
            MAX_ITEMS - 1,
            0,
        );
        assert_eq!(taken, [("one.txt".to_owned(), 1)]);
        assert_eq!(skipped, Some(Skipped::Full));

        let almost = MAX_TOTAL_BYTES - 10 * MB;
        let (taken, skipped) = admit(
            vec![file("big.zip", 20 * MB), file("small.png", 5 * MB)],
            3,
            almost,
        );
        assert_eq!(taken, [("small.png".to_owned(), 5 * MB)]);
        assert_eq!(skipped, Some(Skipped::Full));

        let (taken, skipped) = admit(vec![file("huge.iso", u64::MAX)], 0, u64::MAX - 1);
        assert!(taken.is_empty());
        assert_eq!(skipped, Some(Skipped::TooLarge));
    }

    #[test]
    fn thumbnails_compare_by_identity_not_by_pixels() {
        let image = IconImage {
            width: 1,
            height: 1,
            bgra: vec![0, 0, 0, 255],
        };
        let one = Thumbnail(Arc::new(image.clone()));
        assert_eq!(one, one.clone());
        assert_ne!(one, Thumbnail(Arc::new(image)));
    }
}
