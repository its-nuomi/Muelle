//! Built-in local music library scanner, lightweight tag/cover reader, and
//! native Windows `MediaPlayer` backend.
//!
//! Design invariants:
//! - Zero continuous polling: scanning runs once on enable / folder change /
//!   explicit refresh, and playback advances via `MediaPlayer::MediaEnded`.
//! - Lazy `MediaPlayer` instantiation: keeping the island visible in idle mode
//!   allocates no Media Foundation pipeline until the user presses Play.
//! - Bounded I/O: metadata reads inspect at most 128 KiB per file during scans,
//!   and embedded cover art is decoded lazily only for the active track (<= 2 MiB).

use std::{
    collections::HashSet,
    env,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use muelle_shell::{icons::IconImage, imagery};
use serde::{Deserialize, Serialize};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs},
    },
    Storage::StorageFile,
    Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
            FOLDERID_PublicMusic, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
        },
    },
    core::{GUID, HSTRING, PCWSTR},
};

use super::{Control, RepeatMode, SeekRange, Timeline, Track};

/// Dedicated synthetic player ID for Muelle's built-in local music player.
/// External Windows SMTC sessions start at `1` and increment sequentially.
pub const LOCAL_PLAYER_ID: u64 = u64::MAX;

const MAX_SONGS: usize = 5_000;
const MAX_DEPTH: usize = 8;
const MAX_TAG_READ: usize = 128 * 1024;
const MAX_COVER_READ: usize = 2 * 1024 * 1024;
const RESTART_THRESHOLD_SECS: f64 = 3.0;
/// If fewer than 2 seconds remain when saved, restart from 0:00 on next boot.
const MIN_RESUME_REMAINING_TICKS: i64 = 20_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum PersistedRepeat {
    #[default]
    Off,
    All,
    One,
}

impl From<RepeatMode> for PersistedRepeat {
    fn from(mode: RepeatMode) -> Self {
        match mode {
            RepeatMode::Off => Self::Off,
            RepeatMode::All => Self::All,
            RepeatMode::One => Self::One,
        }
    }
}

impl From<PersistedRepeat> for RepeatMode {
    fn from(mode: PersistedRepeat) -> Self {
        match mode {
            PersistedRepeat::Off => Self::Off,
            PersistedRepeat::All => Self::All,
            PersistedRepeat::One => Self::One,
        }
    }
}

/// Last selected/playing local track & progress remembered across restarts
/// while "always show local music" is enabled: `%LOCALAPPDATA%\Muelle\local-music.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PersistedPlayback {
    path: Option<String>,
    position_ticks: i64,
    duration_ticks: i64,
    shuffle: bool,
    repeat: PersistedRepeat,
}

impl PersistedPlayback {
    fn default_path() -> Option<PathBuf> {
        Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Muelle\\local-music.json"))
    }

    fn load_from(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn save_to(&self, path: &Path) {
        if let Some(folder) = path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let Ok(bytes) = serde_json::to_vec(self) else {
            return;
        };
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            if fs::rename(&tmp, path).is_err() {
                let _ = fs::write(path, &bytes);
                let _ = fs::remove_file(&tmp);
            }
        } else {
            let _ = fs::write(path, &bytes);
        }
    }
}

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

pub(super) struct LocalPlayer {
    player: Option<MediaPlayer>,
    opened_token: Option<i64>,
    ended_token: Option<i64>,
    failed_token: Option<i64>,
    state_token: Option<i64>,
    duration_token: Option<i64>,
    opened: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    opening: bool,
    songs: Arc<[LocalSong]>,
    folder: Option<PathBuf>,
    scanning: bool,
    current_index: Option<usize>,
    loaded_id: Option<u64>,
    artwork: Option<Arc<IconImage>>,
    playing: bool,
    shuffle: bool,
    repeat: RepeatMode,
    history: Vec<u64>,
    rng_state: u64,
    state_path: Option<PathBuf>,
    persist_enabled: bool,
    pending_restore: Option<PersistedPlayback>,
    saved_position_ticks: i64,
    saved_duration_ticks: i64,
    pending_seek_ticks: Option<i64>,
    last_saved: Option<PersistedPlayback>,
    pub generation: u64,
}

impl LocalPlayer {
    pub fn new() -> Self {
        Self::with_state_path(PersistedPlayback::default_path())
    }

    fn with_state_path(state_path: Option<PathBuf>) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
            | 1;
        Self {
            player: None,
            opened_token: None,
            ended_token: None,
            failed_token: None,
            state_token: None,
            duration_token: None,
            opened: Arc::new(AtomicBool::new(false)),
            ended: Arc::new(AtomicBool::new(false)),
            failed: Arc::new(AtomicBool::new(false)),
            opening: false,
            songs: Arc::from([]),
            folder: None,
            scanning: false,
            current_index: None,
            loaded_id: None,
            artwork: None,
            playing: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            history: Vec::new(),
            rng_state: seed,
            state_path,
            persist_enabled: false,
            pending_restore: None,
            saved_position_ticks: 0,
            saved_duration_ticks: 0,
            pending_seek_ticks: None,
            last_saved: None,
            generation: 1,
        }
    }

    /// Enables or disables persisting the active track & progress across reboots
    /// (tied to the user's "always show local music" toggle).
    pub fn set_persist_enabled(&mut self, enabled: bool) {
        if self.persist_enabled == enabled {
            return;
        }
        self.persist_enabled = enabled;
        if enabled {
            if self.loaded_id.is_none()
                && self.pending_restore.is_none()
                && let Some(path) = self.state_path.as_deref()
                && let Some(saved) = PersistedPlayback::load_from(path)
            {
                self.shuffle = saved.shuffle;
                self.repeat = saved.repeat.into();
                self.last_saved = Some(saved.clone());
                self.pending_restore = Some(saved);
                self.try_apply_restore();
            } else if self.current_song().is_some() {
                self.save_state();
            }
        }
    }

    fn try_apply_restore(&mut self) {
        if self.loaded_id.is_some() || self.songs.is_empty() {
            return;
        }
        let Some(saved) = self.pending_restore.take() else {
            return;
        };
        self.shuffle = saved.shuffle;
        self.repeat = saved.repeat.into();
        if let Some(saved_path) = saved.path.as_deref()
            && let Some(index) = self
                .songs
                .iter()
                .position(|song| song.path.to_string_lossy().eq_ignore_ascii_case(saved_path))
        {
            self.current_index = Some(index);
            self.artwork = read_embedded_artwork(&self.songs[index].path);
            if saved.duration_ticks > 0 {
                self.saved_duration_ticks = saved.duration_ticks;
                self.saved_position_ticks = if saved.position_ticks > 0
                    && saved.position_ticks
                        < saved
                            .duration_ticks
                            .saturating_sub(MIN_RESUME_REMAINING_TICKS)
                {
                    saved.position_ticks
                } else {
                    0
                };
            } else {
                self.saved_duration_ticks = 0;
                self.saved_position_ticks = 0;
            }
            self.generation = self.generation.wrapping_add(1).max(1);
        }
    }

    fn capture_live_progress(&mut self) {
        let Some(player) = &self.player else {
            return;
        };
        let Ok(session) = player.PlaybackSession() else {
            return;
        };
        let Ok(duration) = session.NaturalDuration() else {
            return;
        };
        if duration.Duration <= 0 {
            return;
        }
        self.saved_duration_ticks = duration.Duration;
        if let Some(pending) = self.pending_seek_ticks {
            self.saved_position_ticks = pending.clamp(0, duration.Duration);
        } else if let Ok(pos) = session.Position() {
            self.saved_position_ticks = pos.Duration.clamp(0, duration.Duration);
        }
    }

    pub fn save_state(&mut self) {
        if !self.persist_enabled {
            return;
        }
        self.capture_live_progress();
        let Some(song) = self.current_song() else {
            return;
        };
        let position_ticks = if self.saved_duration_ticks > 0
            && self.saved_position_ticks
                < self
                    .saved_duration_ticks
                    .saturating_sub(MIN_RESUME_REMAINING_TICKS)
        {
            self.saved_position_ticks.max(0)
        } else {
            0
        };
        let state = PersistedPlayback {
            path: Some(song.path.to_string_lossy().into_owned()),
            position_ticks,
            duration_ticks: self.saved_duration_ticks.max(0),
            shuffle: self.shuffle,
            repeat: self.repeat.into(),
        };
        if self.last_saved.as_ref() == Some(&state) {
            return;
        }
        if let Some(path) = self.state_path.as_deref() {
            state.save_to(path);
        }
        self.last_saved = Some(state);
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn has_loaded_song(&self) -> bool {
        self.loaded_id.is_some()
    }

    pub fn set_scanning(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
        self.scanning = true;
    }

    pub fn apply_library(&mut self, folder: Option<PathBuf>, songs: Vec<LocalSong>) {
        let active_id = self.current_song().map(|song| song.id);
        self.folder = folder;
        self.songs = Arc::from(songs);
        self.scanning = false;
        if let Some(id) = active_id {
            self.current_index = self.songs.iter().position(|song| song.id == id);
        }
        self.try_apply_restore();
        if self.current_index.is_none() && !self.songs.is_empty() {
            self.current_index = Some(0);
            self.saved_position_ticks = 0;
            self.saved_duration_ticks = 0;
            self.artwork = read_embedded_artwork(&self.songs[0].path);
            self.generation = self.generation.wrapping_add(1).max(1);
        }
        if self.current_index.is_none() {
            self.stop_and_release();
        }
    }

    pub fn library_snapshot(&self) -> LibrarySnapshot {
        LibrarySnapshot {
            folder: self.folder.clone(),
            songs: Arc::clone(&self.songs),
            scanning: self.scanning,
            active_id: self.current_song().map(|song| song.id),
        }
    }

    pub fn stop_and_release(&mut self) {
        // Persist live position BEFORE releasing MediaPlayer (shutdown / exit).
        self.save_state();
        if let Some(player) = self.player.take() {
            let _ = player.SetAutoPlay(false);
            let _ = player.Pause();
            if let Some(token) = self.opened_token.take() {
                let _ = player.RemoveMediaOpened(token);
            }
            if let Some(token) = self.ended_token.take() {
                let _ = player.RemoveMediaEnded(token);
            }
            if let Some(token) = self.failed_token.take() {
                let _ = player.RemoveMediaFailed(token);
            }
            if let Ok(session) = player.PlaybackSession() {
                if let Some(token) = self.state_token.take() {
                    let _ = session.RemovePlaybackStateChanged(token);
                }
                if let Some(token) = self.duration_token.take() {
                    let _ = session.RemoveNaturalDurationChanged(token);
                }
            }
            let _ = player.Close();
        }
        self.opening = false;
        self.playing = false;
        self.pending_seek_ticks = None;
        self.loaded_id = None;
        self.artwork = None;
    }

    pub fn pause(&mut self) {
        self.capture_live_progress();
        if let Some(player) = &self.player {
            let _ = player.SetAutoPlay(false);
            let _ = player.Pause();
        }
        self.opening = false;
        self.playing = false;
        self.save_state();
    }

    fn current_song(&self) -> Option<&LocalSong> {
        self.current_index.and_then(|index| self.songs.get(index))
    }

    fn ensure_player(
        &mut self,
        on_event: impl Fn() + Send + Sync + 'static,
    ) -> Option<&MediaPlayer> {
        if self.player.is_none() {
            let player = MediaPlayer::new().ok()?;
            // Keep Muelle's internal playback out of external SMTC session lists
            // so Muelle never appears twice in the media switcher.
            if let Ok(manager) = player.CommandManager() {
                let _ = manager.SetIsEnabled(false);
            }
            let wake = Arc::new(on_event);
            let opened_flag = Arc::clone(&self.opened);
            let wake_opened = Arc::clone(&wake);
            self.opened_token = player
                .MediaOpened(&TypedEventHandler::new(move |_, _| {
                    opened_flag.store(true, Ordering::Release);
                    wake_opened();
                    Ok(())
                }))
                .ok();
            let ended_flag = Arc::clone(&self.ended);
            let wake_ended = Arc::clone(&wake);
            self.ended_token = player
                .MediaEnded(&TypedEventHandler::new(move |_, _| {
                    ended_flag.store(true, Ordering::Release);
                    wake_ended();
                    Ok(())
                }))
                .ok();
            let failed_flag = Arc::clone(&self.failed);
            let wake_failed = Arc::clone(&wake);
            self.failed_token = player
                .MediaFailed(&TypedEventHandler::new(
                    move |_, args: windows::core::Ref<'_, MediaPlayerFailedEventArgs>| {
                        if let Some(args) = args.as_ref() {
                            let code = args.Error().ok();
                            let msg = args
                                .ErrorMessage()
                                .map(|s| s.to_string_lossy())
                                .unwrap_or_default();
                            muelle_shell::log::line(&format!(
                                "música local: error al reproducir ({code:?}): {msg}"
                            ));
                        }
                        failed_flag.store(true, Ordering::Release);
                        wake_failed();
                        Ok(())
                    },
                ))
                .ok();
            if let Ok(session) = player.PlaybackSession() {
                let wake_state = Arc::clone(&wake);
                self.state_token = session
                    .PlaybackStateChanged(&TypedEventHandler::new(move |_, _| {
                        wake_state();
                        Ok(())
                    }))
                    .ok();
                let wake_duration = Arc::clone(&wake);
                self.duration_token = session
                    .NaturalDurationChanged(&TypedEventHandler::new(move |_, _| {
                        wake_duration();
                        Ok(())
                    }))
                    .ok();
            }
            self.player = Some(player);
        }
        self.player.as_ref()
    }

    fn open_source(path: &Path) -> Option<MediaSource> {
        let raw = path.to_string_lossy();
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        if let Ok(operation) = StorageFile::GetFileFromPathAsync(&HSTRING::from(stripped))
            && let Some(file) = super::complete_with_timeout(operation, Duration::from_secs(5))
            && let Ok(source) = MediaSource::CreateFromStorageFile(&file)
        {
            return Some(source);
        }
        let uri_str = file_uri(path);
        let uri = Uri::CreateUri(&HSTRING::from(&uri_str)).ok()?;
        MediaSource::CreateFromUri(&uri).ok()
    }

    fn load_and_play(
        &mut self,
        index: usize,
        resume_ticks: Option<i64>,
        on_event: impl Fn() + Send + Sync + 'static,
    ) -> bool {
        let Some(song) = self.songs.get(index).cloned() else {
            return false;
        };
        let Some(source) = Self::open_source(&song.path) else {
            muelle_shell::log::line(&format!(
                "música local: no se pudo abrir {}",
                song.path.display()
            ));
            return false;
        };
        let Some(player) = self.ensure_player(on_event) else {
            return false;
        };
        let _ = player.SetAutoPlay(true);
        if player.SetSource(&source).is_err() {
            return false;
        }
        // Start playback once Media Foundation finishes opening the stream
        // (large >1h or VBR files open asynchronously via `MediaOpened`).
        let _ = player.Play();
        self.opened.store(false, Ordering::Release);
        self.ended.store(false, Ordering::Release);
        self.failed.store(false, Ordering::Release);
        self.opening = true;
        self.pending_seek_ticks = resume_ticks.filter(|&ticks| ticks > 0);
        if self.pending_seek_ticks.is_none() {
            self.saved_position_ticks = 0;
            self.saved_duration_ticks = 0;
        }
        self.current_index = Some(index);
        self.loaded_id = Some(song.id);
        self.artwork = read_embedded_artwork(&song.path);
        self.generation = self.generation.wrapping_add(1).max(1);
        self.playing = true;
        self.save_state();
        true
    }

    pub fn play_song_by_id(
        &mut self,
        id: u64,
        on_event: impl Fn() + Send + Sync + 'static,
    ) -> bool {
        let Some(index) = self.songs.iter().position(|song| song.id == id) else {
            return false;
        };
        if let Some(prev) = self.current_song().map(|song| song.id)
            && prev != id
        {
            self.push_history(prev);
        }
        self.load_and_play(index, None, on_event)
    }

    pub fn command(&mut self, control: Control, on_event: impl Fn() + Send + Sync + 'static) {
        match control {
            Control::Shuffle => {
                self.shuffle = !self.shuffle;
                self.save_state();
            }
            Control::Repeat => {
                self.repeat = self.repeat.next();
                self.save_state();
            }
            Control::PlayPause => {
                if self.playing {
                    self.pause();
                } else if self.loaded_id.is_some()
                    && self.loaded_id == self.current_song().map(|song| song.id)
                    && let Some(player) = &self.player
                {
                    let _ = player.SetAutoPlay(true);
                    if player.Play().is_ok() {
                        self.playing = true;
                    }
                } else if let Some(index) = self
                    .current_index
                    .or_else(|| (!self.songs.is_empty()).then_some(0))
                {
                    let resume = (self.current_index == Some(index)
                        && self.saved_position_ticks > 0)
                        .then_some(self.saved_position_ticks);
                    let _ = self.load_and_play(index, resume, on_event);
                }
            }
            Control::Next => {
                if let Some(next_index) = self.pick_next_index(true) {
                    if let Some(prev) = self.current_song().map(|song| song.id) {
                        self.push_history(prev);
                    }
                    let _ = self.load_and_play(next_index, None, on_event);
                }
            }
            Control::Previous => {
                if self.current_position_secs() > RESTART_THRESHOLD_SECS {
                    if self.player.is_some() {
                        if self.set_position_ticks(0) {
                            self.saved_position_ticks = 0;
                            self.save_state();
                            return;
                        }
                    } else {
                        self.saved_position_ticks = 0;
                        self.save_state();
                        return;
                    }
                }
                if let Some(prev_index) = self.pick_previous_index() {
                    let _ = self.load_and_play(prev_index, None, on_event);
                }
            }
        }
    }

    /// Handles asynchronous `MediaOpened` / `MediaEnded` / `MediaFailed` signals from `MediaPlayer`.
    pub fn poll_events(&mut self, on_event: impl Fn() + Send + Sync + 'static) -> bool {
        let mut changed = false;
        if self.opened.swap(false, Ordering::AcqRel) {
            self.opening = false;
            changed = true;
            if let Some(target_ticks) = self.pending_seek_ticks.take() {
                let clamped = self
                    .player
                    .as_ref()
                    .and_then(|p| p.PlaybackSession().ok())
                    .and_then(|s| s.NaturalDuration().ok())
                    .map(|d| d.Duration)
                    .filter(|&dur| dur > 0)
                    .map_or(target_ticks, |dur| {
                        target_ticks.clamp(0, dur.saturating_sub(10_000_000).max(0))
                    });
                if clamped > 0 {
                    let _ = self.set_position_ticks(clamped);
                }
            }
            self.save_state();
            if self.playing
                && let Some(player) = &self.player
            {
                let _ = player.Play();
            }
        }
        if self.ended.swap(false, Ordering::AcqRel) {
            self.opening = false;
            self.pending_seek_ticks = None;
            changed = true;
            match self.repeat {
                RepeatMode::One => {
                    if self.set_position_ticks(0)
                        && let Some(player) = &self.player
                    {
                        self.saved_position_ticks = 0;
                        self.playing = player.Play().is_ok();
                        self.save_state();
                    }
                }
                RepeatMode::All | RepeatMode::Off => {
                    let wrap = self.repeat == RepeatMode::All;
                    if let Some(next_index) = self.pick_next_index(wrap) {
                        if let Some(prev) = self.current_song().map(|song| song.id) {
                            self.push_history(prev);
                        }
                        let _ = self.load_and_play(next_index, None, on_event);
                    } else {
                        self.playing = false;
                        self.saved_position_ticks = 0;
                        self.save_state();
                    }
                }
            }
        } else if self.failed.swap(false, Ordering::AcqRel) {
            self.opening = false;
            self.pending_seek_ticks = None;
            changed = true;
            self.playing = false;
        } else if let Some(player) = &self.player
            && let Ok(session) = player.PlaybackSession()
            && let Ok(state) = session.PlaybackState()
        {
            let (now_playing, now_opening) =
                reconcile_playback_state(state, self.playing, self.opening);
            self.opening = now_opening;
            if now_playing != self.playing {
                self.playing = now_playing;
                changed = true;
                if !now_playing {
                    self.save_state();
                }
            }
        }
        changed
    }

    pub fn seek(&mut self, fraction: f64) -> bool {
        if !fraction.is_finite() {
            return false;
        }
        let fraction = fraction.clamp(0.0, 1.0);
        if let Some(player) = &self.player
            && let Ok(session) = player.PlaybackSession()
            && session.CanSeek().unwrap_or(false)
            && let Ok(duration) = session.NaturalDuration()
            && duration.Duration > 0
        {
            let target = ((duration.Duration as f64) * fraction)
                .round()
                .clamp(0.0, duration.Duration as f64) as i64;
            if self.set_position_ticks(target) {
                self.pending_seek_ticks = None;
                self.saved_duration_ticks = duration.Duration;
                self.saved_position_ticks = target;
                self.save_state();
                return true;
            }
            return false;
        }
        // Allow seeking on a restored track even before MediaPlayer is lazily opened.
        if self.loaded_id.is_none() && self.saved_duration_ticks > 0 {
            let target = ((self.saved_duration_ticks as f64) * fraction)
                .round()
                .clamp(0.0, self.saved_duration_ticks as f64) as i64;
            self.saved_position_ticks = target;
            self.save_state();
            return true;
        }
        false
    }

    fn current_position_secs(&self) -> f64 {
        if let Some(pos) = self
            .player
            .as_ref()
            .and_then(|player| player.PlaybackSession().ok())
            .and_then(|session| session.Position().ok())
            .filter(|pos| pos.Duration > 0)
        {
            return pos.Duration as f64 / 10_000_000.0;
        }
        self.saved_position_ticks.max(0) as f64 / 10_000_000.0
    }

    fn set_position_ticks(&self, ticks: i64) -> bool {
        self.player
            .as_ref()
            .and_then(|player| player.PlaybackSession().ok())
            .is_some_and(|session| session.SetPosition(TimeSpan { Duration: ticks }).is_ok())
    }

    fn push_history(&mut self, id: u64) {
        if self.history.len() >= 64 {
            self.history.remove(0);
        }
        self.history.push(id);
    }

    fn next_random(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn pick_next_index(&mut self, wrap: bool) -> Option<usize> {
        let len = self.songs.len();
        if len == 0 {
            return None;
        }
        let current = self.current_index.unwrap_or(0);
        if self.shuffle && len > 1 {
            let offset = (self.next_random() as usize) % (len - 1);
            return Some((current + 1 + offset) % len);
        }
        if current + 1 < len {
            Some(current + 1)
        } else if wrap {
            Some(0)
        } else {
            None
        }
    }

    fn pick_previous_index(&mut self) -> Option<usize> {
        let len = self.songs.len();
        if len == 0 {
            return None;
        }
        if let Some(prev_id) = self.history.pop()
            && let Some(index) = self.songs.iter().position(|song| song.id == prev_id)
        {
            return Some(index);
        }
        let current = self.current_index.unwrap_or(0);
        Some(if current == 0 { len - 1 } else { current - 1 })
    }

    pub fn snapshot(&self, progress: bool) -> Track {
        let has_songs = !self.songs.is_empty();
        let multiple = self.songs.len() > 1;
        let (title, artist) = self
            .current_song()
            .map(|song| (song.title.clone(), song.artist.clone()))
            .unwrap_or_default();
        let timeline = if progress {
            let live = self.loaded_id.and_then(|_| {
                let session = self.player.as_ref()?.PlaybackSession().ok()?;
                let end = session.NaturalDuration().ok()?.Duration;
                let position = self
                    .pending_seek_ticks
                    .unwrap_or_else(|| session.Position().map_or(0, |p| p.Duration));
                let rate = if self.playing && self.pending_seek_ticks.is_none() {
                    1.0
                } else {
                    0.0
                };
                let mut tl = Timeline::new(0, end, position, Duration::ZERO, rate)?;
                if session.CanSeek().unwrap_or(false) {
                    tl.seek = SeekRange::new(0, end, 0, end);
                }
                Some(tl)
            });
            live.or_else(|| {
                if self.saved_duration_ticks > 0 {
                    let pos = self.pending_seek_ticks.unwrap_or(self.saved_position_ticks);
                    let mut tl =
                        Timeline::new(0, self.saved_duration_ticks, pos, Duration::ZERO, 0.0)?;
                    tl.seek =
                        SeekRange::new(0, self.saved_duration_ticks, 0, self.saved_duration_ticks);
                    Some(tl)
                } else {
                    None
                }
            })
        } else {
            None
        };
        Track {
            generation: self.generation,
            player: LOCAL_PLAYER_ID,
            players: Vec::new(),
            title,
            artist,
            playing: self.playing,
            previous: has_songs && (multiple || self.loaded_id.is_some()),
            toggle: has_songs,
            next: multiple,
            shuffle: self.shuffle,
            shuffle_enabled: multiple,
            repeat: self.repeat,
            repeat_enabled: has_songs,
            artwork: self.artwork.clone(),
            timeline,
        }
    }
}

impl Drop for LocalPlayer {
    fn drop(&mut self) {
        self.stop_and_release();
    }
}

/// Reconciles WinRT's asynchronous `PlaybackState` with our desired `playing`
/// flag while a large/long file is still opening asynchronously.
fn reconcile_playback_state(
    state: MediaPlaybackState,
    playing: bool,
    opening: bool,
) -> (bool, bool) {
    match state {
        MediaPlaybackState::Playing => (true, false),
        MediaPlaybackState::Opening | MediaPlaybackState::Buffering => (playing, opening),
        MediaPlaybackState::Paused | MediaPlaybackState::None => {
            if opening {
                (playing, true)
            } else {
                (false, false)
            }
        }
        _ => (playing, opening),
    }
}

// ---------------------------------------------------------------------------
// Lightweight bounded tag & embedded artwork parsing (ID3v2, FLAC, MP4/M4A)
// ---------------------------------------------------------------------------

fn read_title_and_artist(path: &Path) -> (String, String) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let parsed = match ext.as_str() {
        "mp3" => read_prefix(path, MAX_TAG_READ).and_then(|buf| parse_id3v2_text(&buf)),
        "flac" => read_prefix(path, MAX_TAG_READ).and_then(|buf| parse_flac_vorbis(&buf)),
        "m4a" | "aac" => read_prefix(path, MAX_TAG_READ).and_then(|buf| parse_mp4_text(&buf)),
        _ => None,
    };
    let (fallback_artist, fallback_title) = split_filename(path);
    match parsed {
        Some((title, artist)) => (
            if title.is_empty() {
                fallback_title
            } else {
                title
            },
            if artist.is_empty() {
                fallback_artist
            } else {
                artist
            },
        ),
        None => (fallback_title, fallback_artist),
    }
}

fn split_filename(path: &Path) -> (String, String) {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .unwrap_or_default();
    if let Some((artist, title)) = stem.split_once(" - ") {
        let artist = artist.trim();
        let title = title.trim();
        if !artist.is_empty() && !title.is_empty() {
            return (artist.to_owned(), title.to_owned());
        }
    }
    (String::new(), stem.to_owned())
}

fn read_prefix(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.by_ref()
        .take(limit as u64)
        .read_to_end(&mut buf)
        .ok()?;
    Some(buf)
}

fn read_embedded_artwork(path: &Path) -> Option<Arc<IconImage>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let raw_bytes = match ext.as_str() {
        "mp3" => read_prefix(path, MAX_COVER_READ).and_then(|buf| parse_id3v2_apic(&buf)),
        "flac" => read_prefix(path, MAX_COVER_READ).and_then(|buf| parse_flac_picture(&buf)),
        "m4a" => read_prefix(path, MAX_COVER_READ).and_then(|buf| parse_mp4_covr(&buf)),
        _ => None,
    }?;
    if raw_bytes.is_empty() || raw_bytes.len() > MAX_COVER_READ {
        return None;
    }
    imagery::decode(&raw_bytes, 128, 16_000_000)
        .map(imagery::circular)
        .map(Arc::new)
}

fn syncsafe_u32(bytes: [u8; 4]) -> usize {
    ((usize::from(bytes[0] & 0x7F)) << 21)
        | ((usize::from(bytes[1] & 0x7F)) << 14)
        | ((usize::from(bytes[2] & 0x7F)) << 7)
        | usize::from(bytes[3] & 0x7F)
}

fn decode_id3_text(payload: &[u8]) -> String {
    let Some((&encoding, rest)) = payload.split_first() else {
        return String::new();
    };
    let text = match encoding {
        0 => rest.iter().map(|&b| char::from(b)).collect(),
        1 => decode_utf16_bom(rest),
        2 => decode_utf16_be(rest),
        3 => String::from_utf8_lossy(rest).into_owned(),
        _ => String::new(),
    };
    text.trim_matches(['\0', ' ', '\t', '\r', '\n']).to_owned()
}

fn decode_utf16_bom(bytes: &[u8]) -> String {
    if bytes.len() < 2 {
        return String::new();
    }
    match (bytes[0], bytes[1]) {
        (0xFF, 0xFE) => {
            let units: Vec<u16> = bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        (0xFE, 0xFF) => decode_utf16_be(&bytes[2..]),
        _ => decode_utf16_be(bytes),
    }
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

fn id3v2_frames(buf: &[u8], mut visit: impl FnMut(&[u8; 4], &[u8]) -> bool) {
    if buf.len() < 10 || &buf[0..3] != b"ID3" {
        return;
    }
    let version = buf[3];
    if version != 3 && version != 4 {
        return;
    }
    let flags = buf[5];
    let tag_size = syncsafe_u32([buf[6], buf[7], buf[8], buf[9]]);
    let end = (10 + tag_size).min(buf.len());
    let mut pos = 10;
    // Skip extended header if present.
    if flags & 0x40 != 0 && pos + 4 <= end {
        let ext_size = if version == 4 {
            syncsafe_u32([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]])
        } else {
            u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]) as usize + 4
        };
        pos = pos.saturating_add(ext_size);
    }
    while pos + 10 <= end {
        let id: [u8; 4] = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        if id == [0, 0, 0, 0] {
            break;
        }
        let size = if version == 4 {
            syncsafe_u32([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]])
        } else {
            u32::from_be_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize
        };
        pos += 10;
        if size == 0 || pos + size > end {
            break;
        }
        let payload = &buf[pos..pos + size];
        pos += size;
        if !visit(&id, payload) {
            break;
        }
    }
}

fn parse_id3v2_text(buf: &[u8]) -> Option<(String, String)> {
    let mut title = String::new();
    let mut artist = String::new();
    id3v2_frames(buf, |id, payload| {
        if id == b"TIT2" && title.is_empty() {
            title = decode_id3_text(payload);
        } else if id == b"TPE1" && artist.is_empty() {
            artist = decode_id3_text(payload);
        }
        title.is_empty() || artist.is_empty()
    });
    (!title.is_empty() || !artist.is_empty()).then_some((title, artist))
}

fn parse_id3v2_apic(buf: &[u8]) -> Option<Vec<u8>> {
    let mut found = None;
    id3v2_frames(buf, |id, payload| {
        if id != b"APIC" || payload.len() < 5 {
            return true;
        }
        let encoding = payload[0];
        let Some(mime_end) = payload[1..].iter().position(|&b| b == 0) else {
            return true;
        };
        let desc_start = 1 + mime_end + 1 + 1; // skip NUL + picture type byte
        if desc_start >= payload.len() {
            return true;
        }
        let img_start = match encoding {
            1 | 2 => {
                let mut idx = desc_start;
                while idx + 1 < payload.len() {
                    if payload[idx] == 0 && payload[idx + 1] == 0 {
                        idx += 2;
                        break;
                    }
                    idx += 2;
                }
                idx
            }
            _ => payload[desc_start..]
                .iter()
                .position(|&b| b == 0)
                .map_or(payload.len(), |offset| desc_start + offset + 1),
        };
        if img_start < payload.len() {
            found = Some(payload[img_start..].to_vec());
            return false;
        }
        true
    });
    found
}

fn flac_blocks(buf: &[u8], mut visit: impl FnMut(u8, &[u8]) -> bool) {
    if buf.len() < 8 || &buf[0..4] != b"fLaC" {
        return;
    }
    let mut pos = 4;
    while pos + 4 <= buf.len() {
        let header = buf[pos];
        let is_last = header & 0x80 != 0;
        let block_type = header & 0x7F;
        let len = ((usize::from(buf[pos + 1])) << 16)
            | ((usize::from(buf[pos + 2])) << 8)
            | usize::from(buf[pos + 3]);
        pos += 4;
        if pos + len > buf.len() {
            break;
        }
        let keep_going = visit(block_type, &buf[pos..pos + len]);
        pos += len;
        if is_last || !keep_going {
            break;
        }
    }
}

fn parse_flac_vorbis(buf: &[u8]) -> Option<(String, String)> {
    let mut title = String::new();
    let mut artist = String::new();
    flac_blocks(buf, |block_type, data| {
        if block_type != 4 || data.len() < 8 {
            return true;
        }
        let vendor_len = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        let mut pos = 4usize.saturating_add(vendor_len);
        if pos + 4 > data.len() {
            return false;
        }
        let count =
            u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        for _ in 0..count.min(256) {
            if pos + 4 > data.len() {
                break;
            }
            let len = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                as usize;
            pos += 4;
            if pos + len > data.len() {
                break;
            }
            if let Ok(comment) = std::str::from_utf8(&data[pos..pos + len])
                && let Some((key, value)) = comment.split_once('=')
            {
                let value = value.trim();
                if key.eq_ignore_ascii_case("title") && title.is_empty() {
                    title = value.to_owned();
                } else if key.eq_ignore_ascii_case("artist") && artist.is_empty() {
                    artist = value.to_owned();
                }
            }
            pos += len;
        }
        false
    });
    (!title.is_empty() || !artist.is_empty()).then_some((title, artist))
}

fn parse_flac_picture(buf: &[u8]) -> Option<Vec<u8>> {
    let mut found = None;
    flac_blocks(buf, |block_type, data| {
        if block_type != 6 || data.len() < 32 {
            return true;
        }
        let mut pos = 4; // skip picture type
        let mime_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos = pos.saturating_add(4).saturating_add(mime_len);
        if pos + 4 > data.len() {
            return true;
        }
        let desc_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos = pos
            .saturating_add(4)
            .saturating_add(desc_len)
            .saturating_add(16);
        if pos + 4 > data.len() {
            return true;
        }
        let img_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        if img_len > 0 && pos + img_len <= data.len() {
            found = Some(data[pos..pos + img_len].to_vec());
            return false;
        }
        true
    });
    found
}

fn find_mp4_atom<'a>(mut buf: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
    while buf.len() >= 8 {
        let size = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let kind = &buf[4..8];
        if size < 8 || size > buf.len() {
            break;
        }
        if kind == target {
            return Some(&buf[8..size]);
        }
        buf = &buf[size..];
    }
    None
}

fn mp4_ilst(buf: &[u8]) -> Option<&[u8]> {
    let moov = find_mp4_atom(buf, b"moov")?;
    let udta = find_mp4_atom(moov, b"udta")?;
    let meta = find_mp4_atom(udta, b"meta")?;
    // `meta` is a FullBox (4 bytes version+flags before child atoms).
    if meta.len() < 4 {
        return None;
    }
    find_mp4_atom(&meta[4..], b"ilst")
}

fn mp4_data_payload<'a>(ilst: &'a [u8], atom: &[u8; 4]) -> Option<&'a [u8]> {
    let entry = find_mp4_atom(ilst, atom)?;
    let data = find_mp4_atom(entry, b"data")?;
    (data.len() > 8).then(|| &data[8..])
}

fn parse_mp4_text(buf: &[u8]) -> Option<(String, String)> {
    let ilst = mp4_ilst(buf)?;
    let title = mp4_data_payload(ilst, b"\xA9nam")
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .unwrap_or_default();
    let artist = mp4_data_payload(ilst, b"\xA9ART")
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .unwrap_or_default();
    (!title.is_empty() || !artist.is_empty()).then_some((title, artist))
}

fn parse_mp4_covr(buf: &[u8]) -> Option<Vec<u8>> {
    let ilst = mp4_ilst(buf)?;
    mp4_data_payload(ilst, b"covr").map(<[u8]>::to_vec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uri_encodes_spaces_accents_and_reserved_characters() {
        let path = Path::new(r"C:\Users\Música\01 - Café & Rock #1 (50%).mp3");
        let uri = file_uri(path);
        assert!(uri.starts_with("file:///C:/Users/"));
        assert!(uri.contains("%20"));
        assert!(uri.contains("%231"));
        assert!(uri.contains("%25"));
        assert!(!uri.contains('\\'));
    }

    #[test]
    fn split_filename_extracts_artist_and_title_when_present() {
        assert_eq!(
            split_filename(Path::new(r"C:\Music\Canserbero - Querer Querernos.mp3")),
            ("Canserbero".to_owned(), "Querer Querernos".to_owned())
        );
        assert_eq!(
            split_filename(Path::new(r"C:\Music\Ambient Track.flac")),
            (String::new(), "Ambient Track".to_owned())
        );
    }

    #[test]
    fn filter_songs_matches_multiple_terms_across_title_and_artist() {
        let songs = vec![
            LocalSong {
                id: 1,
                path: PathBuf::from("a.mp3"),
                title: "Midnight City".into(),
                artist: "M83".into(),
                search_key: "midnight city m83".into(),
            },
            LocalSong {
                id: 2,
                path: PathBuf::from("b.mp3"),
                title: "Querer Querernos".into(),
                artist: "Canserbero".into(),
                search_key: "querer querernos canserbero".into(),
            },
        ];
        assert_eq!(filter_songs(&songs, "").len(), 2);
        let hits = filter_songs(&songs, "m83 city");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, 1);
        assert!(filter_songs(&songs, "nonexistent").is_empty());
    }

    #[test]
    fn id3v2_text_parser_reads_utf8_title_and_artist() {
        let mut tag = Vec::new();
        tag.extend_from_slice(b"ID3\x03\x00\x00");
        let mut frames = Vec::new();
        for (id, value) in [(b"TIT2", "Bohemian Rhapsody"), (b"TPE1", "Queen")] {
            frames.extend_from_slice(id);
            let len = (value.len() + 1) as u32;
            frames.extend_from_slice(&len.to_be_bytes());
            frames.extend_from_slice(&[0, 0]);
            frames.push(3); // UTF-8
            frames.extend_from_slice(value.as_bytes());
        }
        let size = frames.len();
        tag.push(((size >> 21) & 0x7F) as u8);
        tag.push(((size >> 14) & 0x7F) as u8);
        tag.push(((size >> 7) & 0x7F) as u8);
        tag.push((size & 0x7F) as u8);
        tag.extend_from_slice(&frames);
        assert_eq!(
            parse_id3v2_text(&tag),
            Some(("Bohemian Rhapsody".to_owned(), "Queen".to_owned()))
        );
    }

    #[test]
    fn local_player_shuffle_and_repeat_cycle_without_spawning_winrt_when_idle() {
        let mut player = LocalPlayer::new();
        player.apply_library(
            None,
            vec![
                LocalSong {
                    id: 1,
                    path: PathBuf::from("1.mp3"),
                    title: "One".into(),
                    artist: "A".into(),
                    search_key: "one a".into(),
                },
                LocalSong {
                    id: 2,
                    path: PathBuf::from("2.mp3"),
                    title: "Two".into(),
                    artist: "B".into(),
                    search_key: "two b".into(),
                },
            ],
        );
        let snap = player.snapshot(false);
        assert_eq!(snap.player, LOCAL_PLAYER_ID);
        assert_eq!(snap.title, "One");
        assert!(snap.toggle && snap.next && snap.shuffle_enabled && snap.repeat_enabled);
        assert!(
            player.player.is_none(),
            "idle library must not instantiate MediaPlayer"
        );
        player.command(Control::Shuffle, || {});
        player.command(Control::Repeat, || {});
        let snap = player.snapshot(false);
        assert!(snap.shuffle);
        assert_eq!(snap.repeat, RepeatMode::All);
    }

    #[test]
    fn reconcile_playback_state_keeps_playing_while_large_file_opens() {
        assert_eq!(
            reconcile_playback_state(MediaPlaybackState::None, true, true),
            (true, true)
        );
        assert_eq!(
            reconcile_playback_state(MediaPlaybackState::Paused, true, true),
            (true, true)
        );
        assert_eq!(
            reconcile_playback_state(MediaPlaybackState::Playing, true, true),
            (true, false)
        );
        assert_eq!(
            reconcile_playback_state(MediaPlaybackState::Paused, true, false),
            (false, false)
        );
        assert_eq!(
            reconcile_playback_state(MediaPlaybackState::None, true, false),
            (false, false)
        );
    }

    #[test]
    fn persistence_restores_last_song_and_progress_even_after_empty_cold_boot_scan()
    -> anyhow::Result<()> {
        use anyhow::Context;

        let state_file = env::temp_dir().join(format!(
            "muelle-local-music-test-{}.json",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let songs = vec![
            LocalSong {
                id: 10,
                path: PathBuf::from(r"C:\Music\First.mp3"),
                title: "First".into(),
                artist: "Artist A".into(),
                search_key: "first artist a".into(),
            },
            LocalSong {
                id: 20,
                path: PathBuf::from(r"C:\Music\Mix Rock Clasico.mp3"),
                title: "Mix Rock Clasico".into(),
                artist: "DJ".into(),
                search_key: "mix rock clasico dj".into(),
            },
        ];

        // Session 1: persist a song with >1h progress, shuffle, and repeat.
        let saved = PersistedPlayback {
            path: Some(r"c:\music\mix rock clasico.mp3".into()),
            position_ticks: 42 * 60 * 10_000_000, // 42:00
            duration_ticks: 78 * 60 * 10_000_000, // 1:18:00
            shuffle: true,
            repeat: PersistedRepeat::All,
        };
        saved.save_to(&state_file);

        // Session 2: cold boot with "always visible" enabled; first scan is empty, retry finds songs.
        let mut restored = LocalPlayer::with_state_path(Some(state_file.clone()));
        restored.set_persist_enabled(true);
        restored.apply_library(None, Vec::new());
        restored.apply_library(None, songs.clone());

        let snap = restored.snapshot(true);
        assert_eq!(snap.title, "Mix Rock Clasico");
        assert!(snap.shuffle);
        assert_eq!(snap.repeat, RepeatMode::All);
        assert!(
            restored.player.is_none(),
            "restoring state must keep MediaPlayer lazy until Play"
        );
        let tl = snap
            .timeline
            .context("restored timeline should be visible")?;
        assert_eq!(tl.duration.as_secs(), 78 * 60);
        assert_eq!(tl.position_at(std::time::Instant::now()).as_secs(), 42 * 60);
        assert!(tl.seekable());

        // Pre-play seeking updates saved position and persists immediately.
        assert!(restored.seek(0.5));
        let reloaded = PersistedPlayback::load_from(&state_file).context("state saved")?;
        assert_eq!(reloaded.position_ticks, 39 * 60 * 10_000_000);

        // Near-end position (<2s left) resets to 0 on next boot.
        PersistedPlayback {
            path: Some(r"C:\Music\First.mp3".into()),
            position_ticks: 299 * 10_000_000,
            duration_ticks: 300 * 10_000_000,
            shuffle: false,
            repeat: PersistedRepeat::Off,
        }
        .save_to(&state_file);
        let mut near_end = LocalPlayer::with_state_path(Some(state_file.clone()));
        near_end.set_persist_enabled(true);
        near_end.apply_library(None, songs);
        let snap2 = near_end.snapshot(true);
        assert_eq!(snap2.title, "First");
        let tl2 = snap2.timeline.context("duration kept")?;
        assert_eq!(tl2.position_at(std::time::Instant::now()).as_secs(), 0);

        let _ = fs::remove_file(&state_file);
        Ok(())
    }
}
