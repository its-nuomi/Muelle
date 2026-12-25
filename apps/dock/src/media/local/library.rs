//! Finding the local music library: the folders it lives in, a bounded
//! scan of their audio files, and search over the songs found.

use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use windows::{
    Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
            FOLDERID_PublicMusic, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        },
    },
    core::{GUID, PCWSTR},
};

use super::tags::read_title_and_artist;

const MAX_SONGS: usize = 5_000;
const MAX_DEPTH: usize = 8;

const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "m4a", "flac", "wav", "ogg", "opus", "aac", "wma"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalSong {
    pub id: u64,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    /// Pre-lowercased `"title artist"` for instant zero-allocation search filtering.
    pub search_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibrarySnapshot {
    pub folder: Option<PathBuf>,
    pub songs: Arc<[LocalSong]>,
    pub scanning: bool,
    pub active_id: Option<u64>,
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `SHGetKnownFolderPath` allocates a CoTaskMem wide string which we
    // immediately copy into a `PathBuf` and free with `CoTaskMemFree`.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(raw.0.cast()));
        path
    }
}

/// Resolves the user's Windows Music library folder (`FOLDERID_Music`).
pub fn default_music_folder() -> Option<PathBuf> {
    known_folder(&FOLDERID_Music)
}

pub fn resolve_music_folder(override_folder: Option<&str>) -> Option<PathBuf> {
    override_folder
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(default_music_folder)
}

fn push_unique_dir(out: &mut Vec<PathBuf>, seen: &mut HashSet<String>, path: PathBuf) {
    if !path.is_dir() {
        return;
    }
    let key = fs::canonicalize(&path)
        .unwrap_or_else(|_| path.clone())
        .to_string_lossy()
        .to_lowercase();
    if seen.insert(key) {
        out.push(path);
    }
}

fn fixed_drive_music_folders() -> Vec<PathBuf> {
    const DRIVE_FIXED: u32 = 3;
    let mut dirs = Vec::new();
    // SAFETY: Pure read-only Win32 drive enumeration.
    let mask = unsafe { GetLogicalDrives() };
    for index in 0..26u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = (b'A' + index as u8) as char;
        // C:\ is already covered by known user profile folders.
        if letter.eq_ignore_ascii_case(&'C') {
            continue;
        }
        let root: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
        // SAFETY: `root` is a NUL-terminated UTF-16 drive root string.
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
            continue;
        }
        for sub in ["Music", "Música", "Musica"] {
            let candidate = PathBuf::from(format!("{letter}:\\{sub}"));
            if candidate.is_dir() {
                dirs.push(candidate);
            }
        }
    }
    dirs
}

/// Discovers the user's music library automatically when no custom folder is
/// configured:
/// 1. Dedicated Music locations (`FOLDERID_Music`, `%USERPROFILE%\Music`,
///    OneDrive Music/Música, Public Music).
/// 2. If none of those contain audio files, falls back to secondary fixed-drive
///    `Music`/`Música` folders, `Documents`/`Desktop` music subfolders, and
///    finally `Downloads` (bounded depth 3).
pub fn discover_library(override_folder: Option<&str>) -> (Option<PathBuf>, Vec<LocalSong>) {
    if let Some(custom) = override_folder.map(str::trim).filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(custom);
        let songs = scan_folders(&[(&dir, MAX_DEPTH)]);
        return (Some(dir), songs);
    }

    let mut seen = HashSet::new();
    let mut primary = Vec::new();
    if let Some(music) = known_folder(&FOLDERID_Music) {
        push_unique_dir(&mut primary, &mut seen, music);
    }
    if let Some(profile) = env::var_os("USERPROFILE") {
        let profile = PathBuf::from(profile);
        for sub in ["Music", "Música"] {
            push_unique_dir(&mut primary, &mut seen, profile.join(sub));
        }
    }
    for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Some(root) = env::var_os(var) {
            let root = PathBuf::from(root);
            for sub in ["Music", "Música"] {
                push_unique_dir(&mut primary, &mut seen, root.join(sub));
            }
        }
    }
    if let Some(public_music) = known_folder(&FOLDERID_PublicMusic) {
        push_unique_dir(&mut primary, &mut seen, public_music);
    }

    let primary_refs: Vec<(&Path, usize)> =
        primary.iter().map(|p| (p.as_path(), MAX_DEPTH)).collect();
    let songs = scan_folders(&primary_refs);
    if !songs.is_empty() {
        return (primary.into_iter().next(), songs);
    }

    // Tier 2 fallback: check secondary drive Music folders, Documents/Desktop
    // music subfolders, and Downloads (bounded shallow depth).
    let mut fallbacks: Vec<(PathBuf, usize)> = Vec::new();
    for dir in fixed_drive_music_folders() {
        let mut tmp = Vec::new();
        push_unique_dir(&mut tmp, &mut seen, dir);
        for d in tmp {
            fallbacks.push((d, MAX_DEPTH));
        }
    }
    for folder_id in [&FOLDERID_Documents, &FOLDERID_Desktop] {
        if let Some(base) = known_folder(folder_id) {
            for sub in ["Music", "Música", "Musica"] {
                let mut tmp = Vec::new();
                push_unique_dir(&mut tmp, &mut seen, base.join(sub));
                for d in tmp {
                    fallbacks.push((d, MAX_DEPTH));
                }
            }
        }
    }
    if let Some(downloads) = known_folder(&FOLDERID_Downloads) {
        let mut tmp = Vec::new();
        push_unique_dir(&mut tmp, &mut seen, downloads);
        for d in tmp {
            fallbacks.push((d, 3));
        }
    }

    for (dir, max_depth) in fallbacks {
        let found = scan_folders(&[(&dir, max_depth)]);
        if !found.is_empty() {
            return (Some(dir), found);
        }
    }

    (
        primary.into_iter().next().or_else(default_music_folder),
        Vec::new(),
    )
}

/// Scans `roots` recursively for supported audio files, deduplicating paths and
/// returning songs sorted by title then artist.
pub fn scan_folders(roots: &[(&Path, usize)]) -> Vec<LocalSong> {
    let mut paths = Vec::new();
    let mut seen_files = HashSet::new();
    for &(root, max_depth) in roots {
        collect_audio_files(root, 0, max_depth, &mut paths, &mut seen_files);
        if paths.len() >= MAX_SONGS {
            break;
        }
    }
    let mut songs: Vec<LocalSong> = paths
        .into_iter()
        .map(|path| {
            let (title, artist) = read_title_and_artist(&path);
            let search_key = format!("{} {}", title.to_lowercase(), artist.to_lowercase());
            LocalSong {
                id: stable_song_id(&path),
                path,
                title,
                artist,
                search_key,
            }
        })
        .collect();
    songs.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    songs
}

fn collect_audio_files(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<PathBuf>,
    seen: &mut HashSet<String>,
) {
    if depth > max_depth || out.len() >= MAX_SONGS {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_SONGS {
            break;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let name_lossy = name.to_string_lossy();
        if name_lossy.starts_with('.') || name_lossy.starts_with('$') {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_audio_files(&path, depth + 1, max_depth, out, seen);
        } else if file_type.is_file() && is_audio_file(&path) {
            let key = path.to_string_lossy().to_lowercase();
            if seen.insert(key) {
                out.push(path);
            }
        }
    }
}

fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            AUDIO_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

fn stable_song_id(path: &Path) -> u64 {
    let mut hash: u64 = 14_695_981_039_346_656_037;
    for byte in path.to_string_lossy().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(1_099_511_628_211);
    }
    hash.max(1)
}

/// Converts a Windows file path into a properly percent-encoded `file:///` URI
/// accepted by `Windows::Foundation::Uri::CreateUri`.
pub fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let mut uri = String::with_capacity(stripped.len() + 16);
    uri.push_str("file:///");
    for byte in stripped.bytes() {
        match byte {
            b'\\' => uri.push('/'),
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                uri.push(byte as char)
            }
            other => {
                use std::fmt::Write as _;
                let _ = write!(uri, "%{other:02X}");
            }
        }
    }
    uri
}

/// Filters `songs` against a user search query (all whitespace-separated terms
/// must appear in the song's title or artist, case-insensitively).
pub fn filter_songs<'a>(songs: &'a [LocalSong], query: &str) -> Vec<&'a LocalSong> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return songs.iter().collect();
    }
    songs
        .iter()
        .filter(|song| terms.iter().all(|term| song.search_key.contains(term)))
        .collect()
}
