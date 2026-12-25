//! Windows media sessions are read on a dedicated MTA worker. Event callbacks
//! only mark the state dirty and wake the worker, even during bursts.

use muelle_shell::{icons::IconImage, imagery};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::RuntimeType,
};
use windows_future::IAsyncOperation;

mod local;
mod selection;
use local::LocalPlayer;
pub use local::{LOCAL_PLAYER_ID, LibrarySnapshot, LocalSong, filter_songs};
use selection::{Candidate, Selection};

const SESSION: u8 = 1;
const TRACK: u8 = 2;
const PLAYBACK: u8 = 4;
const TIMELINE: u8 = 8;
const LOCAL: u8 = 16;
const TIMEOUT: Duration = Duration::from_secs(3);

/// Bitmask flags for independent timeline/progress consumers sharing one `Watch`.
pub const PROGRESS_MENUBAR: u8 = 1;
pub const PROGRESS_DOCK: u8 = 2;

/// A local monotonic anchor, advanced without querying the player on each tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    position: Duration,
    pub duration: Duration,
    recorded: Instant,
    rate: f64,
    seek: Option<SeekRange>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SeekRange {
    start: i64,
    end: i64,
    minimum: i64,
    maximum: i64,
}
impl SeekRange {
    fn new(start: i64, end: i64, minimum: i64, maximum: i64) -> Option<Self> {
        end.checked_sub(start).filter(|length| *length > 0)?;
        let (minimum, maximum) = (minimum.max(start), maximum.min(end));
        (minimum < maximum).then_some(Self {
            start,
            end,
            minimum,
            maximum,
        })
    }
    fn position(self, fraction: f64) -> Option<i64> {
        if !fraction.is_finite() {
            return None;
        }
        let offset = ((self.end - self.start) as f64 * fraction.clamp(0.0, 1.0)).round() as i64;
        Some(
            self.start
                .saturating_add(offset)
                .clamp(self.minimum, self.maximum),
        )
    }
}

impl Timeline {
    fn new(start: i64, end: i64, position: i64, age: Duration, rate: f64) -> Option<Self> {
        let length = end.checked_sub(start).filter(|length| *length > 0)?;
        let duration = Duration::from_secs_f64(length as f64 / 10_000_000.0);
        let relative = position.clamp(start, end).checked_sub(start)?;
        let rate = if rate.is_finite() { rate } else { 1.0 };
        let seconds = (relative as f64 / 10_000_000.0 + age.as_secs_f64() * rate)
            .clamp(0.0, duration.as_secs_f64());
        Some(Self {
            position: Duration::from_secs_f64(seconds),
            duration,
            recorded: Instant::now(),
            rate,
            seek: None,
        })
    }

    pub fn position_at(self, now: Instant) -> Duration {
        Duration::from_secs_f64(
            (self.position.as_secs_f64()
                + now.saturating_duration_since(self.recorded).as_secs_f64() * self.rate)
                .clamp(0.0, self.duration.as_secs_f64()),
        )
    }

    pub fn advancing(self, now: Instant) -> bool {
        let position = self.position_at(now);
        (self.rate > 0.0 && position < self.duration) || (self.rate < 0.0 && !position.is_zero())
    }
    pub fn seekable(self) -> bool {
        self.seek.is_some()
    }
    pub fn same_range(self, other: Self) -> bool {
        self.duration == other.duration && self.seek == other.seek
    }
    /// Local drag feedback only; the authoritative player snapshot replaces it.
    pub fn preview(mut self, fraction: f64) -> Self {
        if let Some(position) = self.seek.and_then(|range| range.position(fraction)) {
            let start = self.seek.map_or(0, |range| range.start);
            self.position = Duration::from_secs_f64((position - start) as f64 / 10_000_000.0);
            self.recorded = Instant::now();
            self.rate = 0.0;
        }
        self
    }
}

fn timeline_age(updated: i64, now: SystemTime) -> Duration {
    const UNIX_OFFSET: u128 = 116_444_736_000_000_000;
    if updated <= 0 {
        return Duration::ZERO;
    }
    let ticks = now
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() / 100 + UNIX_OFFSET)
        .unwrap_or(0)
        .saturating_sub(updated as u128);
    Duration::from_secs_f64(ticks as f64 / 10_000_000.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Shuffle,
    Previous,
    PlayPause,
    Next,
    Repeat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    fn from_windows(mode: MediaPlaybackAutoRepeatMode) -> Self {
        match mode {
            MediaPlaybackAutoRepeatMode::List => Self::All,
            MediaPlaybackAutoRepeatMode::Track => Self::One,
            _ => Self::Off,
        }
    }

    fn to_windows(self) -> MediaPlaybackAutoRepeatMode {
        match self {
            Self::Off => MediaPlaybackAutoRepeatMode::None,
            Self::All => MediaPlaybackAutoRepeatMode::List,
            Self::One => MediaPlaybackAutoRepeatMode::Track,
        }
    }

    /// Cycles repeat modes in standard media-player order: Off -> All -> One -> Off.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Track {
    generation: u64,
    pub player: u64,
    pub players: Vec<Player>,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
    pub shuffle: bool,
    pub shuffle_enabled: bool,
    pub repeat: RepeatMode,
    pub repeat_enabled: bool,
    pub artwork: Option<Arc<IconImage>>,
    pub timeline: Option<Timeline>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub id: u64,
    pub name: String,
    pub playing: bool,
}

impl Track {
    pub fn same_item(&self, other: &Self) -> bool {
        self.generation == other.generation && self.player == other.player
    }
    pub fn seekable(&self) -> bool {
        self.timeline.is_some_and(Timeline::seekable)
    }
    pub fn same_seek_target(&self, other: &Self) -> bool {
        self.same_item(other)
            && self.seekable()
            && self
                .timeline
                .zip(other.timeline)
                .is_some_and(|(a, b)| a.same_range(b))
    }
    pub fn same_content(&self, other: &Self) -> bool {
        self.generation == other.generation
            && self.player == other.player
            && self.players == other.players
            && self.title == other.title
            && self.artist == other.artist
            && self.playing == other.playing
            && self.previous == other.previous
            && self.toggle == other.toggle
            && self.next == other.next
            && self.shuffle == other.shuffle
            && self.shuffle_enabled == other.shuffle_enabled
            && self.repeat == other.repeat
            && self.repeat_enabled == other.repeat_enabled
            && self.timeline.is_some() == other.timeline.is_some()
            && self.seekable() == other.seekable()
            && match (&self.artwork, &other.artwork) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
    pub fn adjacent_player(&self, direction: i8) -> Option<u64> {
        let index = self
            .players
            .iter()
            .position(|player| player.id == self.player)?;
        let next = (index as isize + isize::from(direction)).rem_euclid(self.players.len() as isize)
            as usize;
        (self.players.len() > 1).then_some(self.players[next].id)
    }
}

#[cfg(test)]
impl Track {
    pub fn test_fixture() -> Self {
        Self {
            title: "A deliberately long track title for clipping".into(),
            artist: "Artist".into(),
            playing: true,
            previous: true,
            toggle: true,
            next: true,
            shuffle: false,
            shuffle_enabled: true,
            repeat: RepeatMode::Off,
            repeat_enabled: true,
            timeline: Timeline::new(0, 2_400_000_000, 420_000_000, Duration::ZERO, 1.0).map(
                |mut timeline| {
                    timeline.seek = SeekRange::new(0, 2_400_000_000, 0, 2_400_000_000);
                    timeline
                },
            ),
            ..Default::default()
        }
    }
}

/// The supplied fallback is bundled, so it works offline and after installation.
#[cfg(test)]
pub fn artwork(track: &Track) -> Option<&IconImage> {
    static FALLBACK: std::sync::OnceLock<Option<IconImage>> = std::sync::OnceLock::new();
    track.artwork.as_deref().or_else(|| {
        FALLBACK
            .get_or_init(|| {
                imagery::decode(
                    include_bytes!("../../../assets/media-fallback.png"),
                    128,
                    1_000_000,
                )
                .map(imagery::circular)
            })
            .as_ref()
    })
}

#[cfg(test)]
fn read_artwork(thumbnail: IRandomAccessStreamReference) -> Option<Arc<IconImage>> {
    read_artwork_hashed(thumbnail).map(|(image, _)| image)
}

/// The cover, with a hash of its encoded bytes to tell whether a session
/// still reports the same picture as before.
fn read_artwork_hashed(thumbnail: IRandomAccessStreamReference) -> Option<(Arc<IconImage>, u64)> {
    let stream =
        complete_with_timeout(thumbnail.OpenReadAsync().ok()?, Duration::from_millis(400))?;
    let size = stream.Size().ok()?;
    // Reject oversized streams before allocating or asking Windows to decode.
    if size == 0 || size > 2 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    if complete_with_timeout(
        reader.LoadAsync(size as u32).ok()?,
        Duration::from_millis(400),
    )? != size as u32
    {
        return None;
    }
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let hash = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut hasher);
        hasher.finish()
    };
    imagery::decode(&bytes, 128, 16_000_000)
        .map(imagery::circular)
        .map(|image| (Arc::new(image), hash))
}

/// Everything a session says about a track apart from its title. Players
/// that play a file with no tags often leave the previous file's values here.
#[derive(Clone, PartialEq, Eq)]
struct Details {
    artist: String,
    album: String,
    album_artist: String,
    track_number: i32,
    cover: Option<u64>,
}

#[derive(Clone)]
struct Events {
    wake: SyncSender<()>,
    dirty: Arc<AtomicU8>,
    order: Arc<AtomicU64>,
}

impl Events {
    fn mark(&self, flags: u8) {
        self.dirty.fetch_or(flags, Ordering::Release);
        let _ = self.wake.try_send(());
    }
}

enum LocalCommand {
    Configure {
        always_visible: bool,
        folder: Option<String>,
    },
    EnsureLoaded,
    Refresh,
    PlaySong(u64),
    Pause,
    Save,
    Stop(Option<SyncSender<()>>),
}

pub struct Watch {
    window: Arc<AtomicIsize>,
    state: Arc<Mutex<Option<Track>>>,
    library: Arc<Mutex<LibrarySnapshot>>,
    events: Events,
    commands: SyncSender<(u64, Control)>,
    local_commands: SyncSender<LocalCommand>,
    seek: Arc<Mutex<SeekMailbox>>,
    progress: Arc<AtomicBool>,
    progress_mask: AtomicU8,
    selection: Arc<Mutex<Option<(u64, u64)>>>,
}

#[derive(Clone, Copy)]
struct SeekRequest {
    generation: u64,
    fraction: f64,
    serial: u64,
}
#[derive(Default)]
struct SeekMailbox {
    pending: Option<SeekRequest>,
    serial: u64,
    completed: Option<(u64, bool)>,
}
struct Requests {
    buttons: Receiver<(u64, Control)>,
    local: Receiver<LocalCommand>,
    seek: Arc<Mutex<SeekMailbox>>,
    selection: Arc<Mutex<Option<(u64, u64)>>>,
}

impl Watch {
    #[cfg(test)]
    pub fn test_snapshot(track: Track) -> Self {
        let (wake, _inbox) = mpsc::sync_channel(1);
        let (commands, _requests) = mpsc::sync_channel(4);
        let (local_commands, _local_rx) = mpsc::sync_channel(8);
        Self {
            window: Arc::new(AtomicIsize::new(0)),
            state: Arc::new(Mutex::new(Some(track))),
            library: Arc::new(Mutex::new(LibrarySnapshot::default())),
            events: Events {
                wake,
                dirty: Arc::new(AtomicU8::new(0)),
                order: Arc::new(AtomicU64::new(0)),
            },
            commands,
            local_commands,
            seek: Arc::new(Mutex::new(SeekMailbox::default())),
            progress: Arc::new(AtomicBool::new(false)),
            progress_mask: AtomicU8::new(0),
            selection: Arc::new(Mutex::new(None)),
        }
    }

    pub fn start(hwnd: HWND, message: u32) -> Option<Self> {
        let window = Arc::new(AtomicIsize::new(hwnd.0 as isize));
        let state = Arc::new(Mutex::new(None));
        let library = Arc::new(Mutex::new(LibrarySnapshot::default()));
        let progress = Arc::new(AtomicBool::new(false));
        let (wake, inbox) = mpsc::sync_channel(1);
        let (commands, requests) = mpsc::sync_channel(4);
        let (local_commands, local_rx) = mpsc::sync_channel(8);
        let seek = Arc::new(Mutex::new(SeekMailbox::default()));
        let selection = Arc::new(Mutex::new(None));
        let requests = Requests {
            buttons: requests,
            local: local_rx,
            seek: seek.clone(),
            selection: selection.clone(),
        };
        let events = Events {
            wake,
            dirty: Arc::new(AtomicU8::new(0)),
            order: Arc::new(AtomicU64::new(0)),
        };
        {
            let (window, state, library, events) = (
                window.clone(),
                state.clone(),
                library.clone(),
                events.clone(),
            );
            let progress = progress.clone();
            thread::Builder::new()
                .name("muelle-media".into())
                .spawn(move || {
                    // SAFETY: This is a new thread. The apartment is kept alive
                    // until all of the worker's WinRT objects have been dropped.
                    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok() {
                        run(
                            &window, message, &state, &library, &events, &inbox, &requests,
                            &progress,
                        );
                        unsafe { RoUninitialize() };
                    }
                })
                .ok()?;
        }
        Some(Self {
            window,
            state,
            library,
            events,
            commands,
            local_commands,
            seek,
            progress,
            progress_mask: AtomicU8::new(0),
            selection,
        })
    }

    pub fn snapshot(&self) -> Option<Track> {
        self.state.lock().ok().and_then(|state| state.clone())
    }

    pub fn library(&self) -> LibrarySnapshot {
        self.library
            .lock()
            .map(|lib| lib.clone())
            .unwrap_or_default()
    }

    pub fn set_local_music(&self, always_visible: bool, folder: Option<String>) {
        if self
            .local_commands
            .try_send(LocalCommand::Configure {
                always_visible,
                folder,
            })
            .is_ok()
        {
            self.events.mark(LOCAL);
        }
    }

    pub fn ensure_library(&self) {
        if self
            .local_commands
            .try_send(LocalCommand::EnsureLoaded)
            .is_ok()
        {
            self.events.mark(LOCAL);
        }
    }

    pub fn refresh_library(&self) {
        if self.local_commands.try_send(LocalCommand::Refresh).is_ok() {
            self.events.mark(LOCAL);
        }
    }

    pub fn play_local(&self, id: u64) {
        if self
            .local_commands
            .try_send(LocalCommand::PlaySong(id))
            .is_ok()
        {
            if let Ok(mut mailbox) = self.seek.lock() {
                mailbox.pending = None;
            }
            self.events.mark(LOCAL);
        }
    }

    pub fn pause_local(&self) {
        if self.local_commands.try_send(LocalCommand::Pause).is_ok() {
            self.events.mark(LOCAL);
        }
    }

    /// Saves the active track & live playback position without pausing (e.g. `WM_QUERYENDSESSION`).
    pub fn save_local(&self) {
        if self.local_commands.try_send(LocalCommand::Save).is_ok() {
            self.events.mark(LOCAL);
        }
    }

    /// Stops `MediaPlayer` and flushes the latest playback position to disk synchronously
    /// (bounded to 350 ms so Windows shutdown never terminates mid-save).
    pub fn stop_local(&self) {
        let (done_tx, done_rx) = mpsc::sync_channel(1);
        if self
            .local_commands
            .try_send(LocalCommand::Stop(Some(done_tx)))
            .is_ok()
        {
            self.events.mark(LOCAL);
            let _ = done_rx.recv_timeout(Duration::from_millis(350));
        }
    }

    pub fn select(&self, player: u64) {
        if let Ok(mut selection) = self.selection.lock() {
            *selection = Some((player, self.events.order.load(Ordering::Acquire)));
        }
        self.events.mark(0);
    }

    /// Subscribe only while a music popup or card progress bar is visible.
    /// Closing all consumers stops timeline reads independently of metadata/playback.
    pub fn show_progress(&self, visible: bool) {
        self.show_progress_for(PROGRESS_MENUBAR, visible);
    }

    /// Reference-counted timeline subscription per UI consumer (`PROGRESS_MENUBAR` / `PROGRESS_DOCK`).
    pub fn show_progress_for(&self, consumer: u8, visible: bool) {
        let previous = if visible {
            self.progress_mask.fetch_or(consumer, Ordering::AcqRel)
        } else {
            self.progress_mask.fetch_and(!consumer, Ordering::AcqRel)
        };
        let next = if visible {
            previous | consumer
        } else {
            previous & !consumer
        };
        let was = previous != 0;
        let now = next != 0;
        if was != now {
            self.progress.store(now, Ordering::Release);
            self.events.mark(TIMELINE);
        }
    }

    pub fn send(&self, track: &Track, control: Control) {
        if self.commands.try_send((track.generation, control)).is_ok() {
            if matches!(control, Control::Previous | Control::Next)
                && let Ok(mut mailbox) = self.seek.lock()
            {
                mailbox.pending = None;
            }
            self.events.mark(0);
        }
    }
    pub fn seek(&self, track: &Track, fraction: f64) -> Option<u64> {
        if !track.seekable() || !fraction.is_finite() {
            return None;
        }
        let serial = {
            let mut mailbox = self.seek.lock().ok()?;
            // One pending destination replaces older seeks while a player is
            // busy. No player API, artwork or allocation under this UI lock.
            mailbox.serial = mailbox.serial.wrapping_add(1);
            let serial = mailbox.serial;
            mailbox.pending = Some(SeekRequest {
                generation: track.generation,
                fraction: fraction.clamp(0.0, 1.0),
                serial,
            });
            serial
        };
        self.events.mark(0);
        Some(serial)
    }
    pub fn seek_result(&self, serial: u64) -> Option<bool> {
        self.seek
            .lock()
            .ok()
            .and_then(|mailbox| mailbox.completed)
            .filter(|(completed, _)| *completed >= serial)
            .map(|(_, accepted)| accepted)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // The worker can be inside a media app's asynchronous operation.
        self.window.store(0, Ordering::Release);
        self.events.mark(0);
    }
}

fn complete<T: RuntimeType>(operation: IAsyncOperation<T>) -> Option<T> {
    complete_with_timeout(operation, TIMEOUT)
}

fn complete_with_timeout<T: RuntimeType>(
    operation: IAsyncOperation<T>,
    timeout: Duration,
) -> Option<T> {
    let (send, receive) = mpsc::channel();
    operation
        .SetCompleted(&windows_future::AsyncOperationCompletedHandler::<T>::new(
            move |_, _| {
                // Only a wake-up crosses threads. Non-agile streams and all other
                // WinRT results are retrieved on the worker's original apartment.
                let _ = send.send(());
                Ok(())
            },
        ))
        .ok()?;
    match receive.recv_timeout(timeout) {
        Ok(()) => operation.GetResults().ok(),
        Err(_) => {
            let _ = operation.Cancel();
            None
        }
    }
}

/// The name of the app behind a media session, from its `id` (an AppUserModelID
/// or a program's path). An ID that is not a path is looked up among the
/// apps Start lists, as Windows names them: a desktop app can set its own,
/// and Spotify's `Chromium.XMKCWABY7LM27PKOU3VC6KPQ5E` showed as "Chromium",
/// what was left of it after its last dot (issue #130).
fn source_name(id: &str) -> String {
    if id.contains(['\\', '/', ':']) {
        return muelle_shell::names::display_name(id);
    }
    muelle_shell::names::shell_display_name(&format!("shell:AppsFolder\\{id}"))
        .unwrap_or_else(|| muelle_shell::names::display_name(id))
}

struct Current {
    session: Session,
    choice: Candidate,
    name: String,
    dirty: Arc<AtomicU8>,
    playback_order: Arc<AtomicU64>,
    track_event: Option<i64>,
    playback_event: Option<i64>,
    timeline_event: Option<i64>,
    title: String,
    artist: String,
    artwork: Option<Arc<IconImage>>,
    /// The title and details last accepted as belonging to a real track.
    accepted: Option<(String, Details)>,
    /// Details already judged to be left over from an earlier track.
    stale: Option<Details>,
    needs_track: bool,
}

impl Current {
    fn new(session: Session, id: u64, events: &Events) -> Self {
        let dirty = Arc::new(AtomicU8::new(TRACK | PLAYBACK));
        let playback_order = Arc::new(AtomicU64::new(0));
        let name = session
            .SourceAppUserModelId()
            .ok()
            .map(|id| source_name(&id.to_string_lossy()))
            .unwrap_or_default();
        let track = events.clone();
        let playback = events.clone();
        let track_dirty = dirty.clone();
        let playback_dirty = dirty.clone();
        let order = playback_order.clone();
        let track_event = session
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                track_dirty.fetch_or(TRACK, Ordering::Release);
                track.mark(TRACK);
                Ok(())
            }))
            .ok();
        let playback_event = session
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                order.fetch_max(
                    playback.order.fetch_add(1, Ordering::AcqRel) + 1,
                    Ordering::Release,
                );
                playback_dirty.fetch_or(PLAYBACK, Ordering::Release);
                playback.mark(PLAYBACK);
                Ok(())
            }))
            .ok();
        Self {
            session,
            choice: Candidate {
                id,
                ..Default::default()
            },
            name,
            dirty,
            playback_order,
            track_event,
            playback_event,
            timeline_event: None,
            title: String::new(),
            artist: String::new(),
            artwork: None,
            accepted: None,
            stale: None,
            needs_track: true,
        }
    }

    fn update_track(&mut self) {
        // A failed read belongs to this metadata change, not to the previous
        // song. Never pair yesterday's title/artist with the current session.
        self.title.clear();
        self.artist.clear();
        self.artwork = None;
        if let Some(properties) = self
            .session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(complete)
        {
            self.title = properties
                .Title()
                .map(|value| value.to_string_lossy())
                .unwrap_or_default();
            self.artist = properties
                .Artist()
                .map(|value| value.to_string_lossy())
                .unwrap_or_default();
            let cover = properties.Thumbnail().ok().and_then(read_artwork_hashed);
            let details = Details {
                artist: self.artist.clone(),
                album: properties
                    .AlbumTitle()
                    .map(|value| value.to_string_lossy())
                    .unwrap_or_default(),
                album_artist: properties
                    .AlbumArtist()
                    .map(|value| value.to_string_lossy())
                    .unwrap_or_default(),
                track_number: properties.TrackNumber().unwrap_or(0),
                cover: cover.as_ref().map(|(_, hash)| *hash),
            };
            self.artwork = cover.map(|(image, _)| image);
            if self.is_stale(&details) {
                // An untagged file: show no artist, and let the island draw
                // its gradient cover instead of the last file's picture.
                self.artist.clear();
                self.artwork = None;
            }
        }
    }

    /// Whether `details` are the previous track's, repeated under a new title.
    /// Two tracks of one album differ at least in their track number, so a new
    /// title over the very same artist, album, track number and picture means
    /// the player did not update them.
    fn is_stale(&mut self, details: &Details) -> bool {
        if self.stale.as_ref() == Some(details) {
            return true;
        }
        let repeated = details.cover.is_some()
            && self
                .accepted
                .as_ref()
                .is_some_and(|(title, last)| *title != self.title && last == details);
        if repeated {
            self.stale = Some(details.clone());
        } else {
            self.stale = None;
            self.accepted = Some((self.title.clone(), details.clone()));
        }
        repeated
    }

    fn watch_timeline(&mut self, enabled: bool, events: &Events) {
        if enabled && self.timeline_event.is_none() {
            let events = events.clone();
            self.timeline_event = self
                .session
                .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                    events.mark(TIMELINE);
                    Ok(())
                }))
                .ok();
        } else if !enabled && let Some(token) = self.timeline_event.take() {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }

    fn snapshot(&self, generation: u64, progress: bool) -> Option<Track> {
        let info = self.session.GetPlaybackInfo().ok()?;
        let status = info.PlaybackStatus().ok()?;
        if !matches!(status, Status::Playing | Status::Paused | Status::Changing) {
            return None;
        }
        let playing = matches!(status, Status::Playing | Status::Changing);
        let controls = info.Controls().ok()?;
        let timeline = progress
            .then(|| {
                let timeline = self.session.GetTimelineProperties().ok()?;
                let rate = if playing {
                    info.PlaybackRate()
                        .ok()
                        .and_then(|rate| rate.Value().ok())
                        .unwrap_or(1.0)
                } else {
                    0.0
                };
                let mut result = Timeline::new(
                    timeline.StartTime().ok()?.Duration,
                    timeline.EndTime().ok()?.Duration,
                    timeline.Position().ok()?.Duration,
                    timeline
                        .LastUpdatedTime()
                        .map(|time| timeline_age(time.UniversalTime, SystemTime::now()))
                        .unwrap_or_default(),
                    rate,
                )?;
                if status != Status::Changing
                    && controls.IsPlaybackPositionEnabled().unwrap_or(false)
                {
                    result.seek = SeekRange::new(
                        timeline.StartTime().ok()?.Duration,
                        timeline.EndTime().ok()?.Duration,
                        timeline.MinSeekTime().ok()?.Duration,
                        timeline.MaxSeekTime().ok()?.Duration,
                    );
                }
                Some(result)
            })
            .flatten();
        let shuffle = info
            .IsShuffleActive()
            .ok()
            .and_then(|value| value.Value().ok())
            .unwrap_or(false);
        let repeat = info
            .AutoRepeatMode()
            .ok()
            .and_then(|value| value.Value().ok())
            .map(RepeatMode::from_windows)
            .unwrap_or(RepeatMode::Off);
        Some(Track {
            generation,
            player: self.choice.id,
            players: Vec::new(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            artwork: self.artwork.clone(),
            playing,
            timeline,
            previous: controls.IsPreviousEnabled().unwrap_or(false),
            next: controls.IsNextEnabled().unwrap_or(false),
            toggle: controls.IsPlayPauseToggleEnabled().unwrap_or(false)
                || if playing {
                    controls.IsPauseEnabled()
                } else {
                    controls.IsPlayEnabled()
                }
                .unwrap_or(false),
            shuffle,
            shuffle_enabled: controls.IsShuffleEnabled().unwrap_or(false),
            repeat,
            repeat_enabled: controls.IsRepeatEnabled().unwrap_or(false),
        })
    }

    fn command(&self, control: Control) {
        let operation = match control {
            Control::Shuffle => {
                let Ok(info) = self.session.GetPlaybackInfo() else {
                    return;
                };
                if !info
                    .Controls()
                    .and_then(|controls| controls.IsShuffleEnabled())
                    .unwrap_or(false)
                {
                    return;
                }
                let active = info
                    .IsShuffleActive()
                    .ok()
                    .and_then(|value| value.Value().ok())
                    .unwrap_or(false);
                self.session.TryChangeShuffleActiveAsync(!active)
            }
            Control::Previous => self.session.TrySkipPreviousAsync(),
            Control::Next => self.session.TrySkipNextAsync(),
            Control::PlayPause => {
                let Ok(info) = self.session.GetPlaybackInfo() else {
                    return;
                };
                if info
                    .Controls()
                    .and_then(|c| c.IsPlayPauseToggleEnabled())
                    .unwrap_or(false)
                {
                    self.session.TryTogglePlayPauseAsync()
                } else if info
                    .PlaybackStatus()
                    .is_ok_and(|status| matches!(status, Status::Playing | Status::Changing))
                {
                    self.session.TryPauseAsync()
                } else {
                    self.session.TryPlayAsync()
                }
            }
            Control::Repeat => {
                let Ok(info) = self.session.GetPlaybackInfo() else {
                    return;
                };
                if !info
                    .Controls()
                    .and_then(|controls| controls.IsRepeatEnabled())
                    .unwrap_or(false)
                {
                    return;
                }
                let mode = info
                    .AutoRepeatMode()
                    .ok()
                    .and_then(|value| value.Value().ok())
                    .map(RepeatMode::from_windows)
                    .unwrap_or(RepeatMode::Off);
                self.session
                    .TryChangeAutoRepeatModeAsync(mode.next().to_windows())
            }
        };
        if let Ok(operation) = operation {
            // Keep commands ordered even if the player acknowledges one slowly.
            let _ = complete(operation);
        }
    }
    fn seek(&self, fraction: f64) -> bool {
        // Revalidate capability and range on the media worker: both can change
        // during an advert or live stream without replacing the session.
        let position = (|| {
            let info = self.session.GetPlaybackInfo().ok()?;
            if info.PlaybackStatus().ok()? == Status::Changing {
                return None;
            }
            if !info.Controls().ok()?.IsPlaybackPositionEnabled().ok()? {
                return None;
            }
            let timeline = self.session.GetTimelineProperties().ok()?;
            SeekRange::new(
                timeline.StartTime().ok()?.Duration,
                timeline.EndTime().ok()?.Duration,
                timeline.MinSeekTime().ok()?.Duration,
                timeline.MaxSeekTime().ok()?.Duration,
            )?
            .position(fraction)
        })();
        position
            .and_then(|position| {
                self.session
                    .TryChangePlaybackPositionAsync(position)
                    .ok()
                    .and_then(complete)
            })
            .unwrap_or(false)
    }
}

impl Drop for Current {
    fn drop(&mut self) {
        if let Some(token) = self.track_event {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback_event {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.timeline_event {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

fn session_is_live(manager: &Manager, session: &Session) -> bool {
    manager
        .GetSessions()
        .is_ok_and(|sessions| sessions.into_iter().any(|candidate| &candidate == session))
}

#[expect(
    clippy::too_many_arguments,
    reason = "Dedicated media worker loop owns SMTC and local library state"
)]
fn run(
    window: &AtomicIsize,
    message: u32,
    state: &Mutex<Option<Track>>,
    library: &Mutex<LibrarySnapshot>,
    events: &Events,
    inbox: &Receiver<()>,
    requests: &Requests,
    progress: &AtomicBool,
) {
    let manager = Manager::RequestAsync().ok().and_then(complete);
    let sessions_event = manager.as_ref().and_then(|manager| {
        let sessions = events.clone();
        manager
            .SessionsChanged(&TypedEventHandler::new(move |_, _| {
                sessions.mark(SESSION);
                Ok(())
            }))
            .ok()
    });
    let current_event = manager.as_ref().and_then(|manager| {
        let current_session = events.clone();
        manager
            .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
                current_session.mark(SESSION);
                Ok(())
            }))
            .ok()
    });
    let mut players: Vec<Current> = Vec::new();
    let mut selection = Selection::default();
    let mut next_id = 0;
    let mut initialized = false;
    let mut generation: u64 = 0;

    let mut local_always_visible = false;
    let mut local_scanned = false;
    let mut local_folder_override: Option<String> = None;
    let mut local = LocalPlayer::new();
    let mut local_candidate = Candidate {
        id: LOCAL_PLAYER_ID,
        ..Default::default()
    };
    let mut scan_serial: u64 = 0;
    let (scan_tx, scan_rx) = mpsc::channel::<(u64, Option<PathBuf>, Vec<LocalSong>)>();

    let trigger_scan = |scan_serial: &mut u64,
                        local_scanned: &mut bool,
                        retry_on_empty: bool,
                        folder_override: Option<&str>,
                        local: &mut LocalPlayer,
                        events: &Events| {
        *scan_serial = scan_serial.wrapping_add(1);
        *local_scanned = true;
        let id = *scan_serial;
        let override_owned = folder_override.map(str::to_owned);
        local.set_scanning(local::resolve_music_folder(folder_override));
        let tx = scan_tx.clone();
        let wake = events.clone();
        let _ = thread::Builder::new()
            .name("muelle-music-scan".into())
            .spawn(move || {
                let (mut folder, mut songs) = local::discover_library(override_owned.as_deref());
                // At cold Windows boot, OneDrive or secondary drives may finish
                // mounting a few seconds after login: do one bounded retry if empty.
                if songs.is_empty() && retry_on_empty {
                    let _ = tx.send((id, folder.clone(), Vec::new()));
                    wake.mark(LOCAL);
                    thread::sleep(Duration::from_secs(4));
                    let retry = local::discover_library(override_owned.as_deref());
                    if !retry.1.is_empty() {
                        folder = retry.0;
                        songs = retry.1;
                    }
                }
                let _ = tx.send((id, folder, songs));
                wake.mark(LOCAL);
            });
    };

    let make_local_wake = || {
        let wake = events.clone();
        move || wake.mark(LOCAL)
    };

    events.mark(SESSION);
    while inbox.recv().is_ok() && window.load(Ordering::Acquire) != 0 {
        let dirty = events.dirty.swap(0, Ordering::AcqRel);
        let mut local_requested_focus = false;

        // 1. Drain completed background library scans.
        while let Ok((id, folder, songs)) = scan_rx.try_recv() {
            if id == scan_serial {
                local.apply_library(folder, songs);
            }
        }

        // 2. Drain local music configuration / playback commands.
        for cmd in requests.local.try_iter() {
            match cmd {
                LocalCommand::Configure {
                    always_visible,
                    folder,
                } => {
                    let folder_changed = local_folder_override != folder;
                    local_always_visible = always_visible;
                    local_folder_override = folder;
                    local.set_persist_enabled(always_visible);
                    if (folder_changed && (local_always_visible || local_scanned))
                        || (local_always_visible && !local_scanned)
                    {
                        let initial_boot_scan = !local_scanned && local_always_visible;
                        trigger_scan(
                            &mut scan_serial,
                            &mut local_scanned,
                            initial_boot_scan,
                            local_folder_override.as_deref(),
                            &mut local,
                            events,
                        );
                    }
                }
                LocalCommand::EnsureLoaded => {
                    if !local_scanned {
                        trigger_scan(
                            &mut scan_serial,
                            &mut local_scanned,
                            false,
                            local_folder_override.as_deref(),
                            &mut local,
                            events,
                        );
                    }
                }
                LocalCommand::Refresh => {
                    trigger_scan(
                        &mut scan_serial,
                        &mut local_scanned,
                        false,
                        local_folder_override.as_deref(),
                        &mut local,
                        events,
                    );
                }
                LocalCommand::PlaySong(id) => {
                    if local.play_song_by_id(id, make_local_wake()) {
                        let order = events.order.fetch_add(1, Ordering::AcqRel) + 1;
                        local_candidate.observe(true, local.is_playing(), order);
                        local_requested_focus = true;
                    }
                }
                LocalCommand::Pause => {
                    if local.is_playing() {
                        local.pause();
                        local_candidate.observe(
                            local_always_visible || local.has_loaded_song(),
                            false,
                            local_candidate.started,
                        );
                    }
                }
                LocalCommand::Save => {
                    local.save_state();
                }
                LocalCommand::Stop(ack) => {
                    local.stop_and_release();
                    local_candidate.observe(local_always_visible, false, local_candidate.started);
                    if let Some(done) = ack {
                        let _ = done.try_send(());
                    }
                }
            }
        }

        let local_visible = local_always_visible || local.is_playing() || local.has_loaded_song();
        if local_visible {
            if local.poll_events(make_local_wake()) {
                let order = if local.is_playing() {
                    events.order.fetch_add(1, Ordering::AcqRel) + 1
                } else {
                    local_candidate.started
                };
                local_candidate.observe(true, local.is_playing(), order);
            } else {
                local_candidate.observe(true, local.is_playing(), local_candidate.started);
            }
        } else {
            local_candidate.observe(false, false, 0);
        }

        if dirty & SESSION != 0
            && let Some(manager) = &manager
            && let Ok(sessions) = manager.GetSessions()
        {
            let sessions: Vec<_> = sessions.into_iter().collect();
            players.retain(|player| sessions.contains(&player.session));
            for session in sessions {
                if !players.iter().any(|player| player.session == session) {
                    next_id += 1;
                    let player = Current::new(session, next_id, events);
                    // At startup recency is unknown; Windows breaks ties. A
                    // newly connected player later can take over if playing.
                    if initialized {
                        player.playback_order.fetch_max(
                            events.order.fetch_add(1, Ordering::AcqRel) + 1,
                            Ordering::Release,
                        );
                    }
                    players.push(player);
                }
            }
            initialized = true;
        }
        let mut external_started_playing = false;
        for player in &mut players {
            let changed = player.dirty.swap(0, Ordering::AcqRel);
            player.needs_track |= changed & TRACK != 0;
            if changed & PLAYBACK != 0 {
                let was_playing = player.choice.playing;
                let status = player
                    .session
                    .GetPlaybackInfo()
                    .and_then(|info| info.PlaybackStatus())
                    .ok();
                let now_playing = status == Some(Status::Playing);
                if now_playing && !was_playing {
                    external_started_playing = true;
                }
                player.choice.observe(
                    matches!(
                        status,
                        Some(Status::Playing | Status::Paused | Status::Changing)
                    ),
                    now_playing,
                    player.playback_order.load(Ordering::Acquire),
                );
            }
        }
        if external_started_playing && local.is_playing() {
            local.pause();
            local_candidate.observe(local_visible, false, local_candidate.started);
        }

        let mut candidates: Vec<_> = players.iter().map(|player| player.choice).collect();
        if local_visible {
            candidates.push(local_candidate);
        }
        let system = manager
            .as_ref()
            .and_then(|manager| manager.GetCurrentSession().ok())
            .and_then(|session| {
                players
                    .iter()
                    .find(|player| player.session == session)
                    .map(|player| player.choice.id)
            });
        if local_requested_focus {
            selection.select(
                LOCAL_PLAYER_ID,
                events.order.load(Ordering::Acquire),
                &candidates,
            );
        } else if let Some((id, order)) = requests
            .selection
            .lock()
            .ok()
            .and_then(|mut choice| choice.take())
        {
            selection.select(id, order, &candidates);
        }
        let previous = selection.selected;
        let selected = selection.update(&candidates, system);
        let switched = previous != selected;
        let progress = progress.load(Ordering::Acquire);
        for player in &mut players {
            player.watch_timeline(progress && Some(player.choice.id) == selected, events);
        }
        let mut available: Vec<_> = players
            .iter()
            .filter(|player| player.choice.available)
            .map(|player| Player {
                id: player.choice.id,
                name: player.name.clone(),
                playing: player.choice.playing,
            })
            .collect();
        if local_visible {
            available.push(Player {
                id: LOCAL_PLAYER_ID,
                name: crate::strings::text().media_title.to_owned(),
                playing: local.is_playing(),
            });
        }

        let mut current = players
            .iter_mut()
            .find(|player| Some(player.choice.id) == selected);
        if let Some(active) = &mut current
            && (switched || active.needs_track)
        {
            generation = generation.wrapping_add(1);
            active.update_track();
            active.needs_track = false;
        }
        let latest = if selected == Some(LOCAL_PLAYER_ID) && local_visible {
            let mut track = local.snapshot(progress);
            track.players = available;
            Some(track)
        } else {
            current
                .as_ref()
                .and_then(|active| active.snapshot(generation, progress))
                .map(|mut track| {
                    track.players = available;
                    track
                })
        };

        let mut notify_ui = false;
        let latest_library = local.library_snapshot();
        if let Ok(mut lib) = library.lock()
            && *lib != latest_library
        {
            *lib = latest_library;
            notify_ui = true;
        }
        if let Ok(mut snapshot) = state.lock()
            && *snapshot != latest
        {
            *snapshot = latest;
            notify_ui = true;
        }
        if notify_ui {
            let hwnd = window.load(Ordering::Acquire);
            if hwnd != 0 {
                // SAFETY: The worker only posts a value to the live owner.
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(0), LPARAM(0));
                }
            }
        }

        let mut navigated = false;
        for (target, control) in requests.buttons.try_iter().take(4) {
            if window.load(Ordering::Acquire) == 0 {
                break;
            }
            if selected == Some(LOCAL_PLAYER_ID) && local_visible {
                if target == local.generation {
                    local.command(control, make_local_wake());
                    navigated |= matches!(control, Control::Previous | Control::Next);
                    let order = if local.is_playing() {
                        events.order.fetch_add(1, Ordering::AcqRel) + 1
                    } else {
                        local_candidate.started
                    };
                    local_candidate.observe(true, local.is_playing(), order);
                    events.mark(LOCAL);
                }
            } else if target == generation
                && events.dirty.load(Ordering::Acquire) & (SESSION | TRACK | PLAYBACK) == 0
                && let Some(manager) = &manager
                && let Some(active) = &current
                && session_is_live(manager, &active.session)
            {
                active.command(control);
                navigated |= matches!(control, Control::Previous | Control::Next);
                if matches!(control, Control::Shuffle | Control::Repeat) {
                    // Refresh playback state once after a mode change even if a
                    // player omits a follow-up PlaybackInfoChanged event.
                    active.dirty.fetch_or(PLAYBACK, Ordering::Release);
                    events.mark(PLAYBACK);
                }
            }
        }
        let seek = requests
            .seek
            .lock()
            .ok()
            .and_then(|mut mailbox| mailbox.pending.take());
        if let Some(seek) = seek {
            let accepted = if window.load(Ordering::Acquire) != 0 && !navigated {
                if selected == Some(LOCAL_PLAYER_ID) && local_visible {
                    seek.generation == local.generation && local.seek(seek.fraction)
                } else if seek.generation == generation
                    && events.dirty.load(Ordering::Acquire) & (SESSION | TRACK | PLAYBACK) == 0
                    && let Some(manager) = &manager
                    && let Some(active) = &current
                    && session_is_live(manager, &active.session)
                {
                    active.seek(seek.fraction)
                } else {
                    false
                }
            } else {
                false
            };
            if let Ok(mut mailbox) = requests.seek.lock() {
                mailbox.completed = Some((seek.serial, accepted));
            }
            // Read once after this user action, including rejection or a player
            // that omits the timeline event. Never add a polling timer.
            events.mark(if selected == Some(LOCAL_PLAYER_ID) {
                LOCAL
            } else {
                TIMELINE
            });
        }
    }
    if let Some(manager) = &manager {
        if let Some(token) = sessions_event {
            let _ = manager.RemoveSessionsChanged(token);
        }
        if let Some(token) = current_event {
            let _ = manager.RemoveCurrentSessionChanged(token);
        }
    }
}

#[cfg(test)]
mod native_probe {
    use super::*;
    use anyhow::Context;

    /// Read-only: names an app from the ID Start lists it under, as the
    /// Explorer's is, without a package's `!`; an unknown ID keeps the
    /// former fallback.
    #[test]
    #[ignore = "reads the Start menu's app list"]
    fn native_a_session_is_named_after_the_app_start_lists() {
        // SAFETY: This test's own thread; never uninitialized while it runs.
        let _ = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            )
        };
        let explorer = source_name("Microsoft.Windows.Explorer");
        assert!(
            !explorer.is_empty() && explorer != "Microsoft.Windows",
            "{explorer}"
        );
        assert_eq!(source_name("Muelle.NoSuchApp"), "Muelle");
    }

    #[test]
    fn the_player_selector_wraps_and_selection_never_sends_transport_commands() -> anyhow::Result<()>
    {
        let mut track = Track::test_fixture();
        track.player = 1;
        track.players = vec![
            Player {
                id: 1,
                name: "Spotify".into(),
                playing: true,
            },
            Player {
                id: 2,
                name: "Browser".into(),
                playing: false,
            },
            Player {
                id: 3,
                name: "Video".into(),
                playing: true,
            },
        ];
        assert_eq!(track.adjacent_player(-1), Some(3));
        assert_eq!(track.adjacent_player(1), Some(2));
        let mut watch = Watch::test_snapshot(track.clone());
        let (commands, requests) = mpsc::sync_channel(4);
        watch.commands = commands;
        watch.select(2);
        assert_eq!(
            *watch
                .selection
                .lock()
                .map_err(|_| anyhow::anyhow!("selection poisoned"))?,
            Some((2, 0))
        );
        assert!(
            requests.try_recv().is_err(),
            "choosing a player must not pause or play any session"
        );
        track.players.truncate(1);
        assert_eq!(track.adjacent_player(1), None);
        track.players.clear();
        assert_eq!(track.adjacent_player(-1), None);
        Ok(())
    }

    #[test]
    fn a_player_switch_invalidates_seek_and_content_even_for_identical_tracks() {
        let old = Track::test_fixture();
        let mut other = old.clone();
        other.player = 2;
        assert!(!old.same_seek_target(&other));
        assert!(!old.same_content(&other));
        assert!(!old.same_item(&other));
    }

    #[test]
    fn seeking_respects_nonzero_origins_player_limits_and_invalid_ranges() -> anyhow::Result<()> {
        let range = SeekRange::new(100, 1100, 300, 900).context("seek range")?;
        assert_eq!(range.position(0.0), Some(300));
        assert_eq!(range.position(0.5), Some(600));
        assert_eq!(range.position(1.0), Some(900));
        assert_eq!(range.position(-10.0), Some(300));
        assert_eq!(range.position(10.0), Some(900));
        assert_eq!(range.position(f64::NAN), None);
        assert_eq!(range.position(f64::INFINITY), None);
        for (start, end, min, max) in [
            (0, 0, 0, 0),
            (10, 0, 0, 10),
            (0, 100, 0, 0),
            (0, 100, 90, 20),
            (i64::MIN, i64::MAX, 0, 1),
        ] {
            assert!(SeekRange::new(start, end, min, max).is_none());
        }
        let timeline = Track::test_fixture().timeline.context("fixture")?;
        let preview = timeline.preview(0.5);
        assert_eq!(
            preview.position_at(Instant::now() + Duration::from_secs(90)),
            Duration::from_secs(120)
        );
        Ok(())
    }

    #[test]
    fn seek_mailbox_keeps_only_the_latest_destination_and_rejects_unavailable_progress()
    -> anyhow::Result<()> {
        let track = Track::test_fixture();
        let watch = Watch::test_snapshot(track.clone());
        let first = watch.seek(&track, 0.2).context("first seek")?;
        let last = watch.seek(&track, 0.8).context("last seek")?;
        assert!(last > first);
        assert!(watch.seek(&track, f64::NAN).is_none());
        assert!(watch.seek(&Track::default(), 0.5).is_none());
        let mut mailbox = watch
            .seek
            .lock()
            .map_err(|_| anyhow::anyhow!("mailbox poisoned"))?;
        let request = mailbox.pending.take().context("latest destination")?;
        assert_eq!(request.serial, last);
        assert_eq!(request.fraction, 0.8);
        assert_eq!(request.generation, track.generation);
        assert!(mailbox.pending.is_none());
        mailbox.completed = Some((last, true));
        drop(mailbox);
        assert_eq!(watch.seek_result(last), Some(true));
        Ok(())
    }

    #[test]
    fn skipping_tracks_discards_a_queued_seek_but_pausing_does_not() -> anyhow::Result<()> {
        let track = Track::test_fixture();
        let mut watch = Watch::test_snapshot(track.clone());
        let (commands, requests) = mpsc::sync_channel(4);
        watch.commands = commands;
        watch.seek(&track, 0.8).context("queued seek")?;
        watch.send(&track, Control::Next);
        assert!(matches!(requests.try_recv(), Ok((_, Control::Next))));
        assert!(
            watch
                .seek
                .lock()
                .map_err(|_| anyhow::anyhow!("mailbox poisoned"))?
                .pending
                .is_none()
        );
        let serial = watch.seek(&track, 0.4).context("seek while paused")?;
        watch.send(&track, Control::PlayPause);
        assert!(
            watch
                .seek
                .lock()
                .map_err(|_| anyhow::anyhow!("mailbox poisoned"))?
                .pending
                .is_some_and(|request| request.serial == serial)
        );
        Ok(())
    }

    #[test]
    fn seeks_are_invalidated_by_track_changes_or_updated_seek_limits() {
        let track = Track::test_fixture();
        let mut next = track.clone();
        next.generation += 1; // Same session and even the same title can be a new track.
        assert!(!track.same_seek_target(&next));
        next = track.clone();
        if let Some(timeline) = &mut next.timeline {
            timeline.seek = SeekRange::new(0, 2_400_000_000, 600_000_000, 2_400_000_000);
        }
        assert!(!track.same_seek_target(&next));
        assert!(
            track.same_content(&next),
            "changing only range limits needs no visual rebuild"
        );
        next.timeline = None;
        assert!(
            !track.same_content(&next),
            "losing seek support removes the interactive hit area"
        );
    }

    #[test]
    fn progress_uses_source_age_and_playback_rate_then_clamps_at_both_ends() -> anyhow::Result<()> {
        let mut timeline = Timeline::new(
            300_000_000,
            1_500_000_000,
            450_000_000,
            Duration::from_secs(5),
            2.0,
        )
        .context("finite playing timeline")?;
        let anchor = Instant::now();
        timeline.recorded = anchor;
        assert_eq!(timeline.position_at(anchor), Duration::from_secs(25));
        assert_eq!(
            timeline.position_at(anchor + Duration::from_secs(10)),
            Duration::from_secs(45)
        );
        assert!(timeline.advancing(anchor));
        assert_eq!(
            timeline.position_at(anchor + Duration::from_secs(100)),
            Duration::from_secs(120)
        );
        assert!(!timeline.advancing(anchor + Duration::from_secs(100)));
        timeline.rate = -2.0;
        assert_eq!(
            timeline.position_at(anchor + Duration::from_secs(100)),
            Duration::ZERO
        );
        assert!(!timeline.advancing(anchor + Duration::from_secs(100)));
        Ok(())
    }

    #[test]
    fn paused_live_and_invalid_timelines_do_not_invent_progress() -> anyhow::Result<()> {
        let paused = Timeline::new(0, 900_000_000, 150_000_000, Duration::from_secs(300), 0.0)
            .context("finite paused timeline")?;
        assert_eq!(
            paused.position_at(paused.recorded + Duration::from_secs(60)),
            Duration::from_secs(15)
        );
        assert!(!paused.advancing(paused.recorded));
        for (start, end) in [(0, 0), (100, 20), (i64::MIN, i64::MAX)] {
            assert!(Timeline::new(start, end, 0, Duration::ZERO, 1.0).is_none());
        }
        let normalized = Timeline::new(0, 900_000_000, -1, Duration::ZERO, f64::NAN)
            .context("normalized timeline")?;
        assert_eq!(normalized.position_at(normalized.recorded), Duration::ZERO);
        Ok(())
    }

    #[test]
    fn timeline_utc_age_ignores_missing_or_future_timestamps() {
        const UNIX_OFFSET: i64 = 116_444_736_000_000_000;
        let now = UNIX_EPOCH + Duration::from_secs(100);
        assert_eq!(
            timeline_age(UNIX_OFFSET + 970_000_000, now),
            Duration::from_secs(3)
        );
        assert_eq!(
            timeline_age(UNIX_OFFSET + 1_010_000_000, now),
            Duration::ZERO
        );
        assert_eq!(timeline_age(0, now), Duration::ZERO);
    }

    #[test]
    fn progress_visibility_wakes_the_worker_only_when_it_changes() {
        let (wake, inbox) = mpsc::sync_channel(1);
        let (commands, _requests) = mpsc::sync_channel(4);
        let (local_commands, _local_rx) = mpsc::sync_channel(8);
        let watch = Watch {
            window: Arc::new(AtomicIsize::new(0)),
            state: Arc::new(Mutex::new(None)),
            library: Arc::new(Mutex::new(LibrarySnapshot::default())),
            events: Events {
                wake,
                dirty: Arc::new(AtomicU8::new(0)),
                order: Arc::new(AtomicU64::new(0)),
            },
            commands,
            local_commands,
            seek: Arc::new(Mutex::new(SeekMailbox::default())),
            progress: Arc::new(AtomicBool::new(false)),
            progress_mask: AtomicU8::new(0),
            selection: Arc::new(Mutex::new(None)),
        };
        watch.show_progress(false);
        assert!(inbox.try_recv().is_err());
        watch.show_progress(true);
        assert!(inbox.try_recv().is_ok());
        watch.show_progress(true);
        assert!(inbox.try_recv().is_err());
        // A second consumer subscribing while the first is active does not wake twice,
        // and unsubscribing the first keeps timeline enabled until both are off.
        watch.show_progress_for(PROGRESS_DOCK, true);
        assert!(inbox.try_recv().is_err());
        watch.show_progress(false);
        assert!(inbox.try_recv().is_err());
        watch.show_progress_for(PROGRESS_DOCK, false);
        assert!(inbox.try_recv().is_ok());
    }

    #[test]
    fn a_position_update_does_not_invalidate_track_content_but_transport_changes_do() {
        let old = Track::test_fixture();
        let mut new = old.clone();
        new.timeline = Timeline::new(0, 2_400_000_000, 840_000_000, Duration::ZERO, 1.0).map(
            |mut timeline| {
                timeline.seek = old.timeline.and_then(|timeline| timeline.seek);
                timeline
            },
        );
        assert!(old.same_content(&new));
        new.playing = false;
        assert!(!old.same_content(&new));
    }

    #[test]
    fn shuffle_and_repeat_cycle_round_trip_and_invalidate_content() -> anyhow::Result<()> {
        assert_eq!(RepeatMode::Off.next(), RepeatMode::All);
        assert_eq!(RepeatMode::All.next(), RepeatMode::One);
        assert_eq!(RepeatMode::One.next(), RepeatMode::Off);
        for mode in [RepeatMode::Off, RepeatMode::All, RepeatMode::One] {
            assert_eq!(RepeatMode::from_windows(mode.to_windows()), mode);
        }

        let base = Track::test_fixture();
        let mut changed = base.clone();
        changed.shuffle = true;
        assert!(!base.same_content(&changed));

        let mut changed = base.clone();
        changed.shuffle_enabled = false;
        assert!(!base.same_content(&changed));

        let mut changed = base.clone();
        changed.repeat = RepeatMode::One;
        assert!(!base.same_content(&changed));

        let mut changed = base.clone();
        changed.repeat_enabled = false;
        assert!(!base.same_content(&changed));

        let mut watch = Watch::test_snapshot(base.clone());
        let (commands, requests) = mpsc::sync_channel(4);
        watch.commands = commands;
        let serial = watch.seek(&base, 0.5).context("queued seek")?;
        watch.send(&base, Control::Shuffle);
        watch.send(&base, Control::Repeat);
        assert_eq!(
            requests.try_recv().ok(),
            Some((base.generation, Control::Shuffle))
        );
        assert_eq!(
            requests.try_recv().ok(),
            Some((base.generation, Control::Repeat))
        );
        assert!(
            watch
                .seek
                .lock()
                .map_err(|_| anyhow::anyhow!("mailbox poisoned"))?
                .pending
                .is_some_and(|request| request.serial == serial),
            "toggling shuffle or repeat must not discard a queued seek"
        );
        Ok(())
    }

    #[test]
    #[ignore = "Read-only artwork probe of the current Windows media session"]
    fn native_artwork_stream_stays_on_its_apartment_and_fallback_decodes()
    -> windows::core::Result<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let result = (|| {
            use windows::{
                Storage::Streams::{
                    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
                },
                core::Interface,
            };
            let check_stream = || -> Option<()> {
                let stream = InMemoryRandomAccessStream::new().ok()?;
                let writer =
                    DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0).ok()?).ok()?;
                writer
                    .WriteBytes(include_bytes!("../../../assets/media-fallback.png"))
                    .ok()?;
                complete(writer.StoreAsync().ok()?)?;
                let reference = RandomAccessStreamReference::CreateFromStream(&stream).ok()?;
                let image = read_artwork(reference.cast().ok()?)?;
                assert!(image.width > 0 && image.width <= 128 && image.width == image.height);
                Some(())
            };
            assert!(
                check_stream().is_some(),
                "Known local thumbnail stream did not decode"
            );
            let fallback = artwork(&Track::default())
                .is_some_and(|image| image.width > 0 && image.width <= 128);
            let Some(manager) = Manager::RequestAsync().ok().and_then(complete) else {
                return fallback;
            };
            if let Ok(session) = manager.GetCurrentSession() {
                let (wake, _inbox) = mpsc::sync_channel(1);
                let events = Events {
                    wake,
                    dirty: Arc::new(AtomicU8::new(0)),
                    order: Arc::new(AtomicU64::new(0)),
                };
                let mut current = Current::new(session, 1, &events);
                current.update_track();
                current.watch_timeline(true, &events);
                assert!(current.timeline_event.is_some());
                if let Some(track) = current.snapshot(1, true) {
                    if let Some(timeline) = track.timeline {
                        eprintln!(
                            "Native timeline: {} / {} seconds",
                            timeline.position_at(Instant::now()).as_secs(),
                            timeline.duration.as_secs()
                        );
                    } else {
                        eprintln!("Current session does not publish a finite timeline");
                    }
                }
                current.watch_timeline(false, &events);
                assert!(current.timeline_event.is_none());
                if let Some(image) = &current.artwork {
                    assert!(image.width <= 128 && image.height <= 128);
                    eprintln!("Windows media artwork: {}x{}", image.width, image.height);
                } else {
                    eprintln!(
                        "Current session provides no readable artwork; bundled fallback is available"
                    );
                }
            } else {
                eprintln!("No active media session; bundled fallback is available");
            }
            fallback
        })();
        unsafe {
            RoUninitialize();
        }
        assert!(result);
        Ok(())
    }

    #[test]
    #[ignore = "Requires the Windows media session service"]
    fn windows_media_manager_responds_in_mta() -> windows::core::Result<()> {
        // SAFETY: Initialize this test thread's apartment and release it
        // after the manager has been dropped.
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let manager = Manager::RequestAsync().ok().and_then(complete);
        let connected = manager
            .as_ref()
            .is_some_and(|manager| manager.GetSessions().is_ok());
        drop(manager);
        // SAFETY: Balances this thread's successful initialization.
        unsafe {
            RoUninitialize();
        }
        assert!(connected);
        Ok(())
    }
}
