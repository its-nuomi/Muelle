//! Minimal macOS-style menu bar across the top of the screen.
//!
//! Hiding the Windows taskbar also hides its clock and status area; this bar
//! brings them back: the name of the app in front, the battery, a control
//! center button (opens the Windows quick settings: network, volume,
//! brightness) and the date and time (opens the notification center).
//!
//! Cost while idle: one timer that fires once a minute, on the minute, to
//! redraw the clock. Everything else is event-driven.
//!
//! With auto-hide on, the bar reserves no space and stays off screen. Resting
//! the pointer briefly at the top edge reveals it.
//!
//! Status items, right to left as on a Mac: clock, control center, search,
//! network, volume, battery, then Task View and Widgets. Search, Task View and
//! Widgets appear only if the user has them on the Windows taskbar. Network
//! and volume changes arrive through separate notifications; nothing polls.

mod clock;
pub(crate) mod controls;
mod events;
pub(crate) mod island;
pub(crate) mod keyboard;
mod lifecycle;
mod merged;
mod music_visualizer;
pub(crate) mod notice;
pub(crate) mod paint;
pub(crate) mod panels;
mod render;
pub(crate) mod shelf_panel;
mod status_menu;
mod status_tip;
mod tray_drag;
mod usage_capsules;
mod visibility;
mod window;

#[cfg(test)]
mod island_tests;
#[cfg(test)]
mod mascot_tests;

use anyhow::Result;
use muelle_config::{
    ClockFormat, IslandPosition, IslandStyle, Language, MenuBarIcon, PlayerStyle, UsageGauge,
    UsageGrouping,
};
use muelle_shell::{
    accessories::{Kind as AccessoryKind, Snapshot as AccessorySnapshot},
    app_badges::ToastSummary,
    appbar::AppBar,
    status::{AudioWatch, Network, NetworkWatch, Privacy, TaskbarButtons, Volume},
    system::Battery,
    watch::RegistryWatch,
};
use std::{
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};
use windows::{
    Foundation::TimeSpan,
    UI::Color,
    UI::Composition::{
        CompositionBrush, CompositionRoundedRectangleGeometry, CompositionScopedBatch,
        CompositionSurfaceBrush, Compositor, ContainerVisual, Desktop::DesktopWindowTarget,
        ShapeVisual, SpriteVisual, Visual,
    },
    Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::WindowsAndMessaging::{HHOOK, WM_APP},
    },
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    accessories,
    appearance::{self, Glass, Material},
    bluetooth,
    gfx::Gfx,
    mascot,
    media::{self, Control as MediaControl, Track},
    scene::Theme,
    tray,
    usage::{ActiveProviders, Monitor as UsageMonitor, Provider, Snapshot},
};

pub(crate) use clock::{days_from_civil, short_date};
use controls::media_time;
use island::IslandGeometry;
use paint::rgba;
pub use shelf_panel::ShelfDrag;
pub use status_menu::StatusMenu;

// Logical pixels.
const HEIGHT: f32 = 28.0;
const SIDE_MARGIN: f32 = 14.0;
const ITEM_GAP: f32 = 16.0;
/// Left margin and spacing for the system-menu icon before the app's name,
/// tuned to match macOS's Apple menu spacing (issue #177).
const ICON_MARGIN: f32 = 24.0;
const ICON_PRESSED_INSET: f32 = 9.0;
/// The hollow circle before the app's name: its size, the thickness of its
/// line and the room after it.
const CIRCLE: f32 = 12.0;
const CIRCLE_LINE: f32 = 1.5;
const CIRCLE_GAP: f32 = 17.0;
/// The other looks' sizes: Windows' squares, with the room between them, and
/// the user's picture.
const SQUARES: f32 = 13.0;
const SQUARES_GAP: f32 = 1.0;
const MACOS: f32 = 15.0;
const PICTURE: f32 = 16.0;
/// Pixels read from the user's picture, enough for any scale.
const PICTURE_PIXELS: u32 = 64;
/// How long the icon takes to open or close, and how small it gets midway.
const ICON_MS: i64 = 260;
const ICON_DIP: f32 = 0.72;
/// Extra clickable room around an item.
const HIT_SLOP: f32 = 7.0;

const MEDIA_CHANGED: u32 = WM_APP + 28;
const TRAY_CHANGED: u32 = WM_APP + 52;
const TRAY_REGISTRY_CHANGED: u32 = WM_APP + 53;
const VOLUME_CAPTURE_LOST: u32 = WM_APP + 31;
const AUDIO_CHANGED: u32 = WM_APP + 32;
const AUDIO_TICK: u32 = WM_APP + 33;
const BLUETOOTH_CHANGED: u32 = WM_APP + 34;
const MUSIC_LEVELS_CHANGED: u32 = WM_APP + 54;
const MUSIC_FOCUS_LOST: u32 = WM_APP + 35;
const VOLUME_TIMER: usize = 4;
const PROGRESS_TIMER: usize = 5;
/// The system monitor's samples (issue #64): every 2 s while it shows, and
/// a first one soon after it appears.
const MONITOR_TIMER: usize = 6;
const MONITOR_EVERY_MS: u32 = 2_000;
const MONITOR_FIRST_MS: u32 = 500;
/// Its two lines per column, smaller than the bar's text so both fit.
const MONITOR_FONT: f32 = 10.0;
/// How far each line reaches past the middle of the bar, in logical pixels.
const MONITOR_TUCK: f32 = 1.0;
const MONITOR_COLUMN_GAP: f32 = 8.0;
/// The network lost this long is worth a word from the mascot; shorter
/// drops (Wi-Fi roaming, a router restarting) say nothing.
const NETWORK_TIMER: usize = 7;
pub(crate) const OFFLINE_GRACE: Duration = Duration::from_secs(8);
/// A player between tracks (YouTube loading the next video, a browser tab
/// navigating) drops its media session for a second or two. The last track
/// stays shown that long, so Next and Previous keep the music popup open.
const TRACK_GAP_TIMER: usize = 8;
pub(crate) const TRACK_GAP: Duration = Duration::from_secs(4);
/// Brief dwell before hovering the notch/island expands its popup, so passing
/// through the top edge does not flash it open.
const ISLAND_HOVER_TIMER: usize = 9;
const ISLAND_HOVER_DELAY_MS: u32 = 150;
const PANEL_CLOSE_TIMER: usize = 10;
/// Keyboard layout switches via Alt+Shift / Win+Space do not reliably fire
/// `HSHELL_LANGUAGE` on Windows 11, and IME mode toggles ("KO:한" to "KO:A")
/// fire no layout event at all. While the bar is visible and shows a language
/// indicator, re-check on this timer and redraw only on change.
const INPUT_TIMER: usize = 11;
/// Rereads the Claude Code notices while one shows.
const NOTICE_TIMER: usize = 12;
const INPUT_EVERY_MS: u32 = 250;
/// Redraws the clock each second while Windows shows seconds in the taskbar
/// clock; the minute tick still does the rest.
const SECONDS_TIMER: usize = 13;
const PANEL_CLOSE_MS: u32 = 140;
const PANEL_CLOSE_FALLBACK_MS: u32 = PANEL_CLOSE_MS + 140;
const PANEL_CLOSE_DONE: u32 = WM_APP + 36;
/// Deferred shrink of the bar HWND after a popup closes, so WinRT's
/// `Compositor` commits the bar-only tree before `SetWindowPos` reduces height.
const SHRINK_WINDOW: u32 = WM_APP + 55;
const ACCESSORIES_CHANGED: u32 = WM_APP + 30;
/// Starts dragging a file of the shelf out (`wParam`: its id), from the
/// window's own message so no dock state is borrowed during the drag.
const SHELF_DRAG: u32 = WM_APP + 57;

const CLOCK_TIMER: usize = 1;
const POINTER_TIMER: usize = 2;
const POINTER_CHECK_MS: u32 = 100;
const HIDE_ANIMATION_TIMER: usize = 3;
const REVEAL_MS: u32 = 180;
const HIDE_MS: u32 = 130;
// Recovery only; normal completion comes from the compositor, not this timer.
const HIDE_FALLBACK_MS: u32 = HIDE_MS + 250;
const HIDE_ANIMATION_DONE: u32 = WM_APP + 29;
const ISLAND_SINGLE_WIDTH: f32 = 145.0;
pub(crate) const ISLAND_EXPANDED_WIDTH: f32 = 440.0;
const ISLAND_ROW_HEIGHT: f32 = 118.0;
const BUBBLE_VERTICAL_INSET: f32 = 2.5;
const BUBBLE_MUSIC_WIDTH: f32 = 164.0;
const BUBBLE_PROVIDER_WIDTH: f32 = 62.0;
const BUBBLE_USAGE_PADDING: f32 = 16.0;
const PANEL_GAP: f32 = 5.0;
/// The card's first row: artwork, track, progress and transport.
pub(crate) const PLAYER_CARD_ROW: f32 = 84.0;
/// The whole card: that row, then the library, volume, shuffle and repeat.
pub(crate) const PLAYER_CARD_HEIGHT: f32 = 124.0;
pub(crate) const PLAYER_CARD_WIDTH: f32 = 430.0;
/// What the music library adds under either player while it is open.
pub(crate) const LIBRARY_HEIGHT: f32 = 248.0;
pub(crate) const NOTICE_WIDTH: f32 = 380.0;
pub(crate) const NOTICE_HEIGHT: f32 = 46.0;
/// Row the card adds to switch between players, when there are several.
pub(crate) const PLAYER_SOURCE_HEIGHT: f32 = 28.0;
pub(crate) const PANEL_RADIUS: f32 = 18.0;
pub(crate) const PANEL_SHADOW_MARGIN: f32 = 20.0;
const WM_POWERBROADCAST: u32 = 0x0218;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// AppBar notifications need a message id; the bar ignores them.
const APPBAR_CALLBACK: u32 = WM_APP + 20;
/// Posted by the network watch; audio uses its own coalesced notification.
const STATUS_CHANGED: u32 = WM_APP + 21;
/// Posted by the bar to itself to update from the message loop.
const TICK: u32 = WM_APP + 22;
const DISMISS_ISLAND: u32 = WM_APP + 24;
/// Privacy activity or the user's taskbar preferences changed.
const REGISTRY_CHANGED: u32 = WM_APP + 25;
/// `wParam` of WM_SETTINGCHANGE when the work area changes, which every
/// AppBar reservation (the dock's, this bar's) causes.
const SPI_SETWORKAREA: usize = 0x002F;
/// A `TICK` is already posted.
static TICK_PENDING: AtomicBool = AtomicBool::new(false);
static AUDIO_TICK_PENDING: AtomicBool = AtomicBool::new(false);
/// Segoe Fluent Icons code points.
pub(crate) mod glyph {
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const AIRPLANE: char = '\u{E709}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const SEARCH: char = '\u{E721}';
    pub const TASK_VIEW: char = '\u{E7C4}';
    pub const WIDGETS: char = '\u{F246}';
    /// The taskbar's "show hidden icons" arrow, pointing down: the icons open
    /// below a bar at the top of the screen.
    pub const HIDDEN_ICONS: char = '\u{E70D}';
    pub const MICROPHONE: char = '\u{E720}';
    pub const CAMERA: char = '\u{E722}';
    pub const MOUSE: char = '\u{E962}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const HEADSET: char = '\u{E95B}';
    pub const BLUETOOTH: char = '\u{E702}';
    /// The bell of the Windows 11 notification center ("Ringer").
    pub const NOTIFICATIONS: char = '\u{EA8F}';
    /// The same bell crossed out ("RingerSilent").
    pub const NOTIFICATIONS_SILENCED: char = '\u{E7ED}';

    pub const fn bell(silenced: bool) -> char {
        if silenced {
            NOTIFICATIONS_SILENCED
        } else {
            NOTIFICATIONS
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// The circle at the left end: the menu like macOS's Apple menu.
    SystemMenu,
    AccessoryIndicator,
    QuickSettings,
    Notifications,
    /// The clock: the user's own target, or the notification center.
    Clock,
    /// The battery: power settings.
    Power,
    /// The Wi-Fi, Ethernet or offline icon: the list of networks.
    Network,
    Sound,
    Search,
    TaskView,
    Widgets,
    HiddenIcons,
    TrayIcon(u64),
    InputLanguage,
    Microphone,
    Camera,
    Bluetooth,
    /// The system monitor: Task Manager, which lists what uses each.
    SystemMonitor,
    /// The user's phrase: the menu to choose another.
    Quote,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuBarWidgets {
    pub island_style: IslandStyle,
    /// Expand the music or AI usage island on hover (`Config::menu_bar_island_hover_expand`).
    pub island_hover_expand: bool,
    /// Recent output levels in the compact music trigger (`Config::menu_bar_music_visualizer`).
    pub music_visualizer: bool,
    /// The notification bell at the right end (`Config::menu_bar_notifications`).
    pub notifications: bool,
    /// CPU, memory and network speed (`Config::menu_bar_system_monitor`).
    pub system_monitor: bool,
    /// A circle before the app's name (`Config::menu_bar_circle`).
    pub circle: bool,
    /// The circle opens a menu (`Config::menu_bar_circle_menu`).
    pub circle_menu: bool,
    /// What it looks like (`Config::menu_bar_icon`).
    pub icon: MenuBarIcon,
    /// Takes the colour of the maximized window (`Config::menu_bar_window_tint`).
    pub window_tint: bool,
    /// Whether the island shows (`Config::menu_bar_island`).
    pub island: bool,
    pub island_position: IslandPosition,
    /// AI usage apart from the island (`Config::menu_bar_usage_separate`).
    pub usage_separate: bool,
    pub usage_position: IslandPosition,
    pub usage_grouping: UsageGrouping,
    pub usage_gauge: UsageGauge,
    /// `(between AIs, inside one)` set by hand; `None` lays them out alone.
    pub usage_spacing: Option<(u8, u8)>,
    pub usage_weekly: bool,
    pub usage_percent: bool,
    pub player_style: PlayerStyle,
    /// Size and spacing of the items on the right, in logical pixels.
    pub icon_size: u8,
    pub icon_spacing: u8,
    pub clock_format: ClockFormat,
    pub clock_size: u8,
    /// Claude Code notices under the island.
    pub claude_notices: bool,
    pub island_merged: bool,
    /// The grown notch in the cover's colour.
    pub island_cover_tint: bool,
    /// Media and AI usage popups use the same deep dark surface as the island.
    pub island_dark_popups: bool,
    /// Files dropped on the bar are kept on the island's shelf (`Config::menu_bar_shelf`).
    pub shelf: bool,
}

impl Default for MenuBarWidgets {
    fn default() -> Self {
        Self {
            island_style: IslandStyle::Notch,
            island_hover_expand: false,
            music_visualizer: false,
            notifications: false,
            system_monitor: false,
            circle: true,
            circle_menu: true,
            icon: MenuBarIcon::Ring,
            window_tint: false,
            island: true,
            island_position: IslandPosition::Auto,
            usage_separate: false,
            usage_position: IslandPosition::Auto,
            usage_grouping: UsageGrouping::Together,
            usage_gauge: UsageGauge::Classic,
            usage_spacing: None,
            usage_weekly: false,
            usage_percent: true,
            player_style: PlayerStyle::Classic,
            icon_size: 15,
            icon_spacing: 16,
            clock_format: ClockFormat::Full,
            clock_size: 13,
            claude_notices: false,
            island_merged: false,
            island_cover_tint: false,
            island_dark_popups: false,
            shelf: false,
        }
    }
}

/// Network, volume and taskbar buttons, read only when Windows reports a change.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Status {
    bluetooth_on: bool,
    network: Network,
    volume: Option<Volume>,
    buttons: TaskbarButtons,
    privacy: Privacy,
    battery_percentage: bool,
    clock_seconds: bool,
}

/// What the bar was last drawn for.
#[derive(Clone, PartialEq)]
struct Look {
    tray: tray::Snapshot,
    accessories: [Option<AccessoryReading>; 3],
    /// The system monitor's lines (see `MenuBar::monitor_lines`) while on.
    monitor: Option<[String; 4]>,
    language: Language,
    screen: RECT,
    scale: f32,
    /// The theme's material; `light` and `glass` are its other two halves
    /// (see `appearance::Look`).
    material: Material,
    light: bool,
    /// See `appearance::Look::glass`.
    glass: Glass,
    app_name: String,
    /// The colour of the maximized window under the bar, while tinting.
    tint: Option<[u8; 3]>,
    /// The app in front is on another display: its name shows dimmed here,
    /// as macOS does on the menu bars of the other displays.
    dim_app: bool,
    clock: String,
    /// The user's phrase that shows now.
    quote: Option<String>,
    /// The input language indicator, when more than one is installed.
    input: Option<String>,
    battery: Option<Battery>,
    status: Status,
    widgets: MenuBarWidgets,
    usage: Snapshot,
    usage_enabled: bool,
    active_providers: ActiveProviders,
    panel: Option<Island>,
    notice: Option<crate::claude::Notice>,
    usage_refreshing: bool,
    track: Option<Track>,
    library: media::LibrarySnapshot,
    library_open: bool,
    library_search: muelle_search::textfield::TextField,
    library_search_focused: bool,
    library_selected: Option<usize>,
    /// The button whose panel is open: it shows pressed.
    held: Option<Action>,
    /// The file of the user's picture, while one is loaded.
    picture: Option<String>,
    /// Unread Windows toast notifications are waiting in Notification Center.
    unread_notifications: bool,
    /// Do not disturb, or notifications off: the bell is crossed out.
    notifications_silenced: bool,
    /// The island's shelf, and whether files are being dragged over it.
    shelf: crate::shelf::Snapshot,
    shelf_dropping: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccessoryReading {
    pub(crate) kind: AccessoryKind,
    pub(crate) percent: Option<u8>,
}

/// How large each look of the icon is, in logical pixels.
const fn icon_side(icon: MenuBarIcon) -> f32 {
    match icon {
        MenuBarIcon::Ring => CIRCLE,
        MenuBarIcon::Windows => SQUARES,
        MenuBarIcon::Macos => MACOS,
        MenuBarIcon::Custom => PICTURE,
    }
}

const fn icon_time() -> TimeSpan {
    TimeSpan {
        Duration: ICON_MS * 10_000,
    }
}

/// Scales `visual` through `keys`: how far along, and how large.
fn animate_scale(c: &Compositor, visual: &Visual, keys: &[(f32, f32)]) -> Result<()> {
    let animation = c.CreateVector3KeyFrameAnimation()?;
    for &(at, scale) in keys {
        animation.InsertKeyFrame(at, Vector3::new(scale, scale, 1.0))?;
    }
    animation.SetDuration(icon_time())?;
    visual.StartAnimation(h!("Scale"), &animation)?;
    Ok(())
}

/// Behind a button whose panel is open.
fn pressed_fill(light: bool) -> Color {
    if light {
        rgba(0, 0, 0, 30)
    } else {
        rgba(255, 255, 255, 50)
    }
}

// Compare only visible readings: unrelated names/devices do not redraw the bar.
pub(crate) fn accessory_readings(snapshot: &AccessorySnapshot) -> [Option<AccessoryReading>; 3] {
    snapshot.compact().map(|device| {
        device.map(|device| AccessoryReading {
            kind: device.kind,
            percent: device.percent,
        })
    })
}

impl Look {
    fn popup_theme(&self) -> Theme {
        Theme::for_popup_look(appearance::Look {
            material: self.material,
            light: self.light,
            glass: self.glass,
        })
    }
    /// Whether the media and AI usage popups use light-mode ink and controls.
    pub(super) fn island_popup_light(&self) -> bool {
        !self.widgets.island_dark_popups && self.light
    }
    /// Surface theme for the media and AI usage popups only (volume and notice
    /// popups continue using [`Self::popup_theme`]).
    pub(super) fn island_popup_theme(&self) -> Theme {
        if self.widgets.island_dark_popups {
            Theme::for_island_dark(self.glass)
        } else {
            self.popup_theme()
        }
    }
    fn player_height(&self) -> f32 {
        match self.widgets.player_style {
            PlayerStyle::Card => {
                let several = self.track.as_ref().is_some_and(|t| t.players.len() > 1);
                PLAYER_CARD_HEIGHT + if several { PLAYER_SOURCE_HEIGHT } else { 0.0 }
            }
            PlayerStyle::Classic => 180.0,
        }
    }

    fn usage_content_height(&self) -> f32 {
        panels::usage_panel_height(&island::usage_providers(&self.usage, self.active_providers))
    }

    fn panel_content_height(&self) -> f32 {
        match self.panel {
            Some(Island::Music) if self.library_open => self.player_height() + LIBRARY_HEIGHT,
            Some(Island::Music) => self.player_height(),
            Some(Island::Volume) => 180.0,
            Some(Island::Notice) => NOTICE_HEIGHT,
            Some(Island::Usage) => self.usage_content_height(),
            Some(Island::Shelf) => shelf_panel::height(&self.shelf),
            None => 0.0,
        }
    }

    fn panel_height(&self) -> f32 {
        let natural = self.panel_content_height();
        if self.panel == Some(Island::Usage) {
            let available = (self.screen.bottom - self.screen.top) as f32 / self.scale
                - HEIGHT
                - PANEL_GAP
                - PANEL_SHADOW_MARGIN;
            natural.min(available.max(0.0))
        } else {
            natural
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Island {
    Music,
    Usage,
    /// The volume slider under the speaker icon (issue #55): not opened
    /// from the island, so it has no trigger there.
    Volume,
    /// A Claude Code notice, which stays until it is answered or expires.
    Notice,
    /// Copies of files dropped on the bar, to drag into another app.
    Shelf,
}

impl Island {
    /// Whether it hangs under an icon of the bar rather than the island.
    fn hangs_from_icon(self) -> bool {
        self == Island::Volume
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Span {
    pub(crate) left: f32,
    pub(crate) right: f32,
}

impl Span {
    pub(crate) fn width(self) -> f32 {
        self.right - self.left
    }
    pub(crate) fn fraction(self, x: f32) -> Option<f64> {
        (x.is_finite() && self.width() > 0.0)
            .then(|| f64::from(((x - self.left) / self.width()).clamp(0.0, 1.0)))
    }
}

pub(crate) struct SeekGesture {
    pub(crate) span: Span,
    pub(crate) track: Track,
    pub(crate) fraction: f64,
    pub(crate) pending: Option<(u64, Instant)>,
}

impl SeekGesture {
    pub(crate) fn settled(
        &self,
        current: Option<&Track>,
        result: Option<bool>,
        now: Instant,
    ) -> bool {
        match result {
            None => false,
            Some(false) => true,
            Some(true) => self
                .track
                .timeline
                .zip(current.and_then(|track| track.timeline))
                .is_some_and(|(target, actual)| {
                    target
                        .preview(self.fraction)
                        .position_at(now)
                        .abs_diff(actual.position_at(now))
                        <= Duration::from_secs(3)
                }),
        }
    }
}

/// A volume slider in window pixels, from `start` (0 %) to `end` (100 %):
/// upwards for the speaker's capsule, rightwards for the player card's.
/// `across` is its centre on the other axis: a slider that moved sideways is
/// another slider, and a redraw ends a drag on the old one.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct VolumeTrack {
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) across: f32,
    pub(crate) horizontal: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum IslandAction {
    Toggle(Island),
    Media(MediaControl),
    Player(u64),
    Volume(VolumeTrack),
    Seek(Span),
    Mute,
    Refresh,
    ScrollUsage(i8),
    ToggleLibrary,
    FocusSearch,
    ClearSearch,
    RefreshLibrary,
    Notice(notice::NoticeButton),
    /// A file of the shelf: a click opens it, a drag takes it out.
    ShelfItem(u64),
    ShelfRemove(u64),
    ShelfClear,
}

/// Identifies a cached cover brush (either real embedded/SMTC artwork or one
/// of the 12 deterministic gradient covers at a given pixel size).
#[derive(Clone)]
pub(crate) enum CoverKey {
    Artwork(Arc<muelle_shell::icons::IconImage>),
    Gradient { palette: usize, side: u32 },
}

impl CoverKey {
    pub(crate) fn matches(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Artwork(a), Self::Artwork(b)) => Arc::ptr_eq(a, b),
            (
                Self::Gradient {
                    palette: p1,
                    side: s1,
                },
                Self::Gradient {
                    palette: p2,
                    side: s2,
                },
            ) => p1 == p2 && s1 == s2,
            _ => false,
        }
    }
}

/// Viewport hit geometry for the scrolled local song list.
pub(crate) struct LibraryListHit {
    pub(crate) bounds: (f32, f32, f32, f32),
    pub(crate) row_stride: f32,
    pub(crate) song_ids: Vec<u64>,
}

#[derive(Clone, Copy)]
pub(crate) struct IslandHit {
    pub(crate) bounds: (f32, f32, f32, f32),
    pub(crate) action: IslandAction,
}

/// A retained, clipped body. Wheel/arrow input only changes its transform and
/// arrow opacity; no quota queries or redraws.
pub(crate) struct UsageViewport {
    content: ContainerVisual,
    maximum: f32,
    scale: f32,
    bounds: (f32, f32, f32, f32),
    up: SpriteVisual,
    down: SpriteVisual,
}

impl UsageViewport {
    pub(crate) fn contains(&self, x: f32, y: f32) -> bool {
        let (left, top, right, bottom) = self.bounds;
        x >= left && x < right && y >= top && y < bottom
    }

    /// Moves the rows by `delta` from `scroll`, and returns where they are.
    pub(crate) fn scroll(&self, scroll: f32, delta: f32) -> Result<f32> {
        let next = (scroll + delta).clamp(0.0, self.maximum);
        if next != scroll {
            self.position(next)?;
        }
        Ok(next)
    }

    fn position(&self, scroll: f32) -> Result<()> {
        let offset = (scroll * self.scale).round();
        self.content.SetOffset(Vector3::new(0.0, -offset, 0.0))?;
        let arrow = |more: bool| if more { 0.8 } else { 0.22 };
        self.up.SetOpacity(arrow(scroll > 0.0))?;
        self.down.SetOpacity(arrow(scroll < self.maximum))?;
        Ok(())
    }
}

/// Virtualized song list viewport + macOS-style pill scrollbar.
/// Wheel and thumb drag move `content` and `thumb` on the GPU via `SetOffset`;
/// only crossing the sliding window boundary rebuilds the small row window.
pub(crate) struct LibraryViewport {
    pub(crate) content: ContainerVisual,
    pub(crate) thumb: ShapeVisual,
    pub(crate) maximum: f32,
    pub(crate) scale: f32,
    pub(crate) bounds: (f32, f32, f32, f32),
    pub(crate) track_bounds: (f32, f32, f32, f32),
    pub(crate) thumb_x: f32,
    pub(crate) track_top: f32,
    pub(crate) track_height: f32,
    pub(crate) thumb_height: f32,
    pub(crate) window_track_top: f32,
    pub(crate) viewport_logical: f32,
    pub(crate) row_logical: f32,
    pub(crate) window_start: usize,
    pub(crate) window_end: usize,
    pub(crate) total_rows: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct LibraryDrag {
    pub(crate) grab_offset: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct LibrarySearchHit {
    pub(crate) bounds: (f32, f32, f32, f32),
    pub(crate) text_left: f32,
    pub(crate) scroll_x: f32,
    pub(crate) scale: f32,
}

impl IslandHit {
    pub(crate) fn at(&self, x: f32, y: f32) -> bool {
        let (left, top, right, bottom) = self.bounds;
        x >= left && x < right && y >= top && y < bottom
    }
}

struct ExitAnimation {
    batch: CompositionScopedBatch,
    completed: i64,
}

/// Only these retained visuals move during a volume gesture. Album artwork,
/// track labels and the rest of the menu bar keep their existing visual tree.
pub(crate) struct VolumeControls {
    pub(crate) fill: CompositionRoundedRectangleGeometry,
    /// The capsule's percentage; the player card shows none.
    pub(crate) value: Option<SpriteVisual>,
    pub(crate) geometry: IslandGeometry,
    pub(crate) length: f32,
    pub(crate) horizontal: bool,
    pub(crate) position_percent: Option<u8>,
    pub(crate) label_percent: u8,
}

/// Only the progress fill and time labels change while the popup is open.
pub(crate) struct ProgressControls {
    pub(crate) fill: CompositionRoundedRectangleGeometry,
    pub(crate) elapsed: SpriteVisual,
    pub(crate) total: SpriteVisual,
    pub(crate) geometry: IslandGeometry,
    pub(crate) width: f32,
    pub(crate) elapsed_seconds: Option<u64>,
    pub(crate) total_seconds: Option<u64>,
}

impl ProgressControls {
    pub(crate) fn paint(
        &mut self,
        gfx: &Gfx,
        timeline: media::Timeline,
        now: Instant,
    ) -> Result<()> {
        let position = timeline.position_at(now);
        let px = |v| self.geometry.px(v);
        let filled = self.width * (position.as_secs_f64() / timeline.duration.as_secs_f64()) as f32;
        self.fill.SetSize(Vector2::new(filled, px(4.0)))?;
        self.fill
            .SetCornerRadius(Vector2::new(px(2.0).min(filled / 2.0), px(2.0)))?;
        for (visual, cached, seconds, right) in [
            (
                &self.elapsed,
                &mut self.elapsed_seconds,
                position.as_secs(),
                false,
            ),
            (
                &self.total,
                &mut self.total_seconds,
                timeline.duration.as_secs(),
                true,
            ),
        ] {
            if *cached == Some(seconds) {
                continue;
            }
            let label = gfx.text_brush_sized(
                &media_time(seconds),
                self.geometry.scale,
                10.0,
                false,
                self.geometry.ink(),
            )?;
            visual.SetBrush(&label.brush.cast::<CompositionBrush>()?)?;
            visual.SetSize(Vector2::new(label.width, label.height))?;
            if right {
                visual.SetOffset(Vector3::new(
                    px(26.0) + self.width - label.width,
                    px(148.0),
                    0.0,
                ))?;
            }
            *cached = Some(seconds);
        }
        Ok(())
    }
}

impl VolumeControls {
    pub(crate) fn move_to(&mut self, percent: u8) -> Result<()> {
        if self.position_percent == Some(percent) {
            return Ok(());
        }
        let px = |v| self.geometry.px(v);
        let filled = self.length * f32::from(percent) / 100.0;
        if self.horizontal {
            self.fill.SetSize(Vector2::new(filled, px(4.0)))?;
            self.fill
                .SetCornerRadius(Vector2::new(px(2.0).min(filled / 2.0), px(2.0)))?;
        } else {
            self.fill.SetSize(Vector2::new(px(4.0), filled))?;
            self.fill
                .SetOffset(Vector2::new(0.0, self.length - filled))?;
            self.fill
                .SetCornerRadius(Vector2::new(px(2.0), px(2.0).min(filled / 2.0)))?;
        }
        self.position_percent = Some(percent);
        Ok(())
    }

    pub(crate) fn paint(&mut self, gfx: &Gfx, percent: u8) -> Result<()> {
        self.move_to(percent)?;
        if let Some(value) = &self.value
            && self.label_percent != percent
        {
            let label = gfx.text_brush_sized(
                &format!("{percent}%"),
                self.geometry.scale,
                10.5,
                false,
                self.geometry.ink(),
            )?;
            value.SetBrush(&label.brush.cast::<CompositionBrush>()?)?;
            value.SetSize(Vector2::new(label.width, label.height))?;
            value.SetOffset(Vector3::new(
                (self.geometry.width - label.width) / 2.0,
                self.geometry.px(12.0),
                0.0,
            ))?;
            self.label_percent = percent;
        }
        Ok(())
    }
}

impl Drop for ExitAnimation {
    fn drop(&mut self) {
        let _ = self.batch.RemoveCompleted(self.completed);
    }
}

pub struct MenuBar {
    bluetooth: Option<bluetooth::Monitor>,
    /// In the bar row, where the pointer keeps the volume slider open: the
    /// speaker and the width of the slider under it. Empty while closed.
    /// The icon a panel was opened from and that panel, side by side: the
    /// pointer may rest anywhere along them.
    icon_row_span: Span,
    /// The button whose menu hangs from the bar, which stays on screen
    /// for it.
    held: Option<Action>,
    /// The user's picture for the icon, with the file it came from.
    picture: Option<(String, muelle_shell::icons::IconImage)>,
    /// The middle of the icon, in window pixels, while it shows.
    icon_center: Option<(f32, f32)>,
    /// Windows' tooltip of the battery, the speaker and the clock, made
    /// the first time the pointer rests on one.
    status_tip: Option<status_tip::StatusTip>,
    accessories: Option<accessories::Monitor>,
    accessories_enabled: bool,
    /// The Dock's status card shows them too: they stay read while the bar
    /// is hidden.
    accessories_shared: bool,
    accessory_retry_at: Instant,
    /// The system monitor's counters, only while it samples (issue #64).
    monitor: Option<muelle_shell::monitor::Sampler>,
    monitor_reading: muelle_shell::monitor::Reading,
    /// Widest each monitor column has been at this scale: digits changing
    /// width must not shift the rest of the bar every two seconds.
    monitor_widths: (f32, [f32; 2]),
    hwnd: HWND,
    _target: DesktopWindowTarget,
    /// Stable parent: content refreshes must not restart reveal animations.
    surface: ContainerVisual,
    /// Parent of `surface` that dims the bar of a display not in use
    /// (`set_dimmed`), apart from the reveal fades on `surface`.
    dimmer: ContainerVisual,
    dimmed: bool,
    appbar: Option<AppBar>,
    app_name: String,
    look: Option<Look>,
    tray: Option<tray::Watch>,
    tray_input: Option<tray::Interaction>,
    tray_slots: Vec<(u64, i32, i32)>,
    tray_registry: Option<RegistryWatch>,
    /// Clickable spans, in window pixels.
    zones: Vec<(f32, f32, Action)>,
    visible: bool,
    /// Whether the bar hides now, until the pointer reaches the top edge:
    /// always with "Automatically hide", and with "Intelligent" while the
    /// window in front reaches under it (`covered`).
    auto_hide: bool,
    /// The user's choice of hiding (`Config::menu_bar_auto_hide`).
    hide_setting: bool,
    /// Intelligent hiding (`Config::menu_bar_smart_hide`, issue #61): like
    /// the dock's, the bar hides only while the window in front reaches
    /// under it. It reserves no strip of the screen then, or each switch
    /// would resize every maximized window.
    smart: bool,
    /// The window in front reaches under the bar (see `set_covered`).
    covered: bool,
    /// With auto-hide on: the pointer is at the top edge, so the bar shows.
    revealed: bool,
    hide_until: Option<Instant>,
    animation_epoch: usize,
    exit_animation: Option<ExitAnimation>,
    /// Where the full bar goes on screen.
    bounds: RECT,
    /// Current display scale (updated during `build` before `place` runs).
    scale: f32,
    status: Status,
    widgets: MenuBarWidgets,
    /// What the clock opens (`Config::menu_bar_clock_target`). Not drawn, so
    /// it lives outside `widgets` and changing it redraws nothing.
    clock_target: Option<String>,
    quotes: crate::quote::Quotes,
    /// The time left to concentrate, in the phrase's place.
    focus: Option<String>,
    /// Shared with the Dock's card; `App` owns it and is told of its changes.
    usage: Option<Rc<UsageMonitor>>,
    /// Where each provider sits in the closed island, as screen x.
    usage_anchors: Vec<(Provider, i32)>,
    /// A moment for the crab, waiting for the dock (see `take_cue`).
    cue: Option<(mascot::Act, i32)>,
    /// Whether the network was up at the last reading (`None` before the
    /// first), since when it is down, and whether that was told.
    online: Option<bool>,
    offline_since: Option<Instant>,
    offline_told: bool,
    media: Option<Arc<media::Watch>>,
    /// Since when the player has shown no track while the bar still shows
    /// its last one (see `TRACK_GAP`).
    track_gone_since: Option<Instant>,
    /// "Show what is playing": off, nothing listens to media sessions.
    music_bars: Vec<ShapeVisual>,
    music_meter: Option<muelle_shell::audio_meter::Watch>,
    media_enabled: bool,
    local_music_enabled: bool,
    local_music_folder: Option<String>,
    library_open: bool,
    library_search: muelle_search::textfield::TextField,
    library_typing: muelle_search::input::Typing,
    library_search_focused: bool,
    library_search_hit: Option<LibrarySearchHit>,
    library_search_drag: bool,
    suppress_search_release: bool,
    last_search_click: Option<(Instant, f32)>,
    library_selected: Option<usize>,
    library_scroll: f32,
    library_viewport: Option<LibraryViewport>,
    library_drag: Option<LibraryDrag>,
    suppress_library_release: bool,
    library_list_hit: Option<LibraryListHit>,
    /// Lazy cache of up to 12 gradient mini-covers for library rows at one pixel size.
    library_covers: (u32, [Option<CompositionSurfaceBrush>; 12]),
    cover: Option<(CoverKey, CompositionSurfaceBrush)>,
    popup_cover: Option<(CoverKey, CompositionSurfaceBrush)>,
    volume_drag: Option<VolumeTrack>,
    seek_gesture: Option<SeekGesture>,
    suppress_seek_release: bool,
    pending_volume: Option<u8>,
    volume_target: Option<u8>,
    /// What the wheel has not yet turned into a whole percent, and the last
    /// level it set.
    wheel_remainder: f32,
    wheel_level: Option<(Instant, u8)>,
    /// The last movement of a touchpad over the volume.
    touchpad_at: Option<Instant>,
    volume_controls: Option<VolumeControls>,
    progress_controls: Option<ProgressControls>,
    progress_timer: bool,
    usage_scroll: f32,
    usage_viewport: Option<UsageViewport>,
    suppress_volume_release: bool,
    panel: Option<Island>,
    /// Island trigger the pointer is dwelling on while waiting for `ISLAND_HOVER_TIMER`.
    hover_island: Option<Island>,
    /// Retained container visual for the expanded island popup, used for smooth
    /// GPU-composited open, switch, and close animations.
    panel_visual: Option<ContainerVisual>,
    panel_exit: Option<ExitAnimation>,
    panel_epoch: usize,
    /// The maximized window the bar takes its colour from, and that colour.
    window_source: isize,
    window_color: Option<[u8; 3]>,
    visual_height: i32,
    triggers_span: Span,
    /// The AI capsules apart from the island; empty without them.
    usage_span: Span,
    /// The shelf's capsule beside the island; empty while it holds nothing.
    shelf_span: Span,
    /// The file of the shelf the button went down on, and where.
    shelf_press: Option<(u64, f32, f32)>,
    /// The user's order of the tray icons, by their Windows id.
    tray_order: Vec<u64>,
    tray_drag: Option<tray_drag::TrayDrag>,
    /// A drag changed `tray_order`, or ended, and the other displays and the
    /// configuration do not know yet.
    tray_moved: bool,
    /// A drag over the window carries files to keep (`shelf_accepts`), and
    /// the shelf is open as the place to drop them (`shelf_dropping`).
    shelf_accepts: bool,
    shelf_dropping: bool,
    /// Held while registered on the window (see `shelf_panel`).
    shelf_target: Option<windows::Win32::System::Ole::IDropTarget>,
    /// How the grown notch opens and closes; `None` for other popups.
    merged_clip: Option<merged::MergedClip>,
    previous_reveal: Option<merged::Reveal>,
    /// When the grown notch last started opening, and from what.
    opening: Option<(Instant, merged::Reveal)>,
    notice: Option<crate::claude::Notice>,
    /// The notice is on its way out.
    notice_closing: bool,
    /// The island's own extent, where the grown notch closes to.
    closed_island: Span,
    /// Last window rectangle and visibility applied via `SetWindowPos`.
    placed_window: Option<(RECT, bool)>,
    /// Whether `SHRINK_WINDOW` is queued to trim the HWND back to `visual_height`.
    pending_shrink: bool,
    panel_span: Span,
    /// The widest free stretch of the bar, where the mascot can walk (see
    /// `walkway`), in window pixels; empty when there is too little.
    walk_span: Span,
    island_hits: Vec<IslandHit>,
    outside_click_hook: Option<HHOOK>,
    keyboard: Option<keyboard::MusicKeyboard>,
    /// Held for their callbacks; dropping them unsubscribes.
    _network: Option<NetworkWatch>,
    /// Hears when apps start or stop using the microphone or camera.
    privacy_watch: Option<RegistryWatch>,
    /// Windows' taskbar preferences, including the battery percentage.
    settings_watch: Option<RegistryWatch>,
    /// Search uses its own Windows preference key.
    search_watch: Option<RegistryWatch>,
    /// Airplane mode on or off, which may not change any connection.
    airplane_watch: Option<RegistryWatch>,
    /// Energy saver on or off arrives as `WM_POWERBROADCAST`; glass follows.
    _saver_watch: Option<muelle_shell::power::SaverWatch>,
    audio: Option<AudioWatch>,
    /// Set on a copy of the bar for another display (see `create_mirror`):
    /// it draws what the primary bar reads and reads nothing itself.
    mirror: Option<Mirror>,
    /// The copies on the other displays, kept in step by `apply_look`.
    mirrors: Vec<MenuBar>,
    /// The display of the window in front, when known: the app name is
    /// dimmed on the bars of the other displays.
    active_display: Option<RECT>,
    /// Tracks whether `INPUT_TIMER` is currently armed on this window.
    input_timer_active: bool,
    /// Active Windows toast notifications and the newest id seen by clicking the bell.
    notifications: ToastSummary,
    notifications_seen: i64,
    notifications_silenced: bool,
}

/// What a copy of the bar on another display needs of its own.
struct Mirror {
    /// The display it is on, as its screen rectangle.
    display: RECT,
    /// What it last drew, from the primary bar's look: redrawn as is when
    /// it shows again, without reading anything.
    source: Option<Look>,
}

/// A part of the island that its context menu can hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandSection {
    /// The music player.
    Player,
    /// AI usage, in the island or in its own capsules.
    Usage,
}

/// What reaches a copy of the bar on another display (see `mirror_proc`).
pub enum MirrorEvent {
    /// Button down: a seek or volume drag may start.
    Press(f32, f32),
    /// Button up: ends a drag, or else is a click.
    Release(f32, f32),
    Context(f32, f32),
    /// The mouse capture was lost during a drag.
    CaptureLost,
    PointerMoved(f32, f32),
    CheckPointer,
    IslandHover,
    FinishHide(Option<usize>),
    FinishPanelClose(Option<usize>),
    FinishWindowShrink,
    Scroll(POINT, i16),
    VolumeFlush,
    ProgressTick,
    Dismiss,
    /// A key for its music popup, and whether it is a repetition.
    Key(u16, bool),
    Char(u16),
    FocusLost,
    /// The secondary display's DPI changed; refresh this copy at its new scale.
    DpiChanged,
}
