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
//!
//! This file holds the player itself; the rest lives beside it:
//! - `library`: the music folders, the bounded scan and song search.
//! - `tags`: titles, artists and covers read from ID3v2, FLAC and MP4 files.
//! - `persist`: the track and progress kept across restarts.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use muelle_shell::icons::IconImage;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs},
    },
    Storage::StorageFile,
    core::HSTRING,
};

use super::{Control, RepeatMode, SeekRange, Timeline, Track};

mod library;
mod persist;
mod tags;
#[cfg(test)]
mod tests;

use library::file_uri;
pub use library::{
    LibrarySnapshot, LocalSong, discover_library, filter_songs, resolve_music_folder,
};
use persist::PersistedPlayback;
use tags::read_embedded_artwork;

/// Dedicated synthetic player ID for Muelle's built-in local music player.
/// External Windows SMTC sessions start at `1` and increment sequentially.
pub const LOCAL_PLAYER_ID: u64 = u64::MAX;

const RESTART_THRESHOLD_SECS: f64 = 3.0;
/// If fewer than 2 seconds remain when saved, restart from 0:00 on next boot.
const MIN_RESUME_REMAINING_TICKS: i64 = 20_000_000;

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
        // Only a track that was opened (it has a length) was played; a saved
        // path without one is a track that was only offered, by older
        // versions, and nothing to bring back.
        if saved.duration_ticks > 0
            && let Some(saved_path) = saved.path.as_deref()
            && let Some(index) = self
                .songs
                .iter()
                .position(|song| song.path.to_string_lossy().eq_ignore_ascii_case(saved_path))
        {
            self.current_index = Some(index);
            self.artwork = read_embedded_artwork(&self.songs[index].path);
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
        // With no track the user played, the player stays idle instead of
        // offering the library's first file as the current track, which the
        // island showed at every start and which was then saved as if played
        // (#307). Play still starts from the top of the library.
        if self.songs.is_empty() {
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
        // From an idle player, Next starts at the top, as Play does.
        let Some(current) = self.current_index else {
            return Some(if self.shuffle {
                self.next_random() as usize % len
            } else {
                0
            });
        };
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
