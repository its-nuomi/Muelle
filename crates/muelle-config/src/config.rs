//! The settings themselves: every preference, its default and its limits.

use serde::{Deserialize, Serialize};

use crate::{
    Appearance, ClockFormat, DEFAULT_ICON_TILE_SCALE, DOCK_EDGE_GAP_RANGE, DOCK_WINDOW_GAP_RANGE,
    DockApps, DockAutoHideSpeed, DockDensity, DockGroup, DockPosition, DockWidget, ExplorerIcon,
    GenieSpeed, ICON_SIZE_RANGE, ICON_TILE_SCALE_RANGE, IconPlate, IconTileStyle, IslandPosition,
    IslandStyle, MAX_ICON_TILE_COLORS, MAX_MAGNIFIED_SIZE, MAX_QUOTE_CHARS, MAX_QUOTES,
    MascotCharacter, MenuBarIcon, PinnedFolder, PlayerStyle, QuoteChange, SearchConfig, StartIcon,
    UsageGauge, UsageGrouping, WeatherCity, WeatherLocation, WeatherLocationMode, WeatherStyle,
    WeatherTemperatureUnit, WindowPreviews,
};

pub const CURRENT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Es,
    En,
    Fr,
    De,
    Zh,
    #[serde(rename = "zh-TW")]
    ZhTw,
    Hi,
    Ar,
    Bn,
    Pt,
    Ru,
    Ko,
    Fa,
    Tr,
    /// Follow the Windows display language. Also what a language added by a
    /// newer version reads as, so the file stays valid for older versions
    /// (serde requires this fallback to be the last variant).
    #[default]
    #[serde(other)]
    Auto,
}

/// User settings. Missing fields use their default values, so adding fields
/// does not break existing configuration files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    /// Pinned items in dock order: apps, and the ids of `groups`.
    pub pinned: Vec<String>,
    /// Pinned apps gathered in one dock icon each.
    pub groups: Vec<DockGroup>,
    pub recent: Vec<String>,
    /// The apps pinned to the Windows taskbar when the dock last looked, to
    /// bring pins and unpins made there (even while Muelle was closed) to the
    /// dock. `None` until it first looks.
    pub taskbar_pins: Option<Vec<String>>,
    #[serde(alias = "auto_hide")]
    pub auto_hide: bool,
    /// Hide only when the foreground app overlaps the dock; leave desktop visible.
    /// Missing in an existing file means the legacy always-visible mode. New
    /// installations and Reset use Config::default(), which enables this mode.
    #[serde(default)]
    pub smart_hide: bool,
    /// Icon side at rest, in logical pixels.
    pub icon_size: u32,
    /// Every Dock icon on the same rounded tile, tinted from the icon
    /// itself (issue #195). Off by default: the apps' own icons.
    pub icon_tiles: bool,
    /// What those tiles are made of.
    pub icon_tile_style: IconTileStyle,
    /// File Explorer's picture on the Dock.
    pub explorer_icon: ExplorerIcon,
    /// The Start button's picture on the Dock.
    pub start_icon: StartIcon,
    /// The color of tinted tiles as `#rrggbb`; empty takes Windows' accent.
    pub icon_tint: String,
    /// Tiles the user chose from an app's menu, by Dock id: `"#rrggbb"`, or
    /// `"none"` for the app's own icon. See `Config::icon_plate`.
    pub icon_tile_colors: std::collections::BTreeMap<String, String>,
    /// Percentage scale applied to the rounded tile margin and inner artwork
    /// inside each fixed Dock slot when squircle tiles are enabled. Saved
    /// independently so switching to Original does not discard the preference.
    pub icon_tile_scale: u32,
    pub magnification: bool,
    /// Side of the icon under the cursor, in logical pixels.
    pub magnified_size: u32,
    /// The screen edge the dock sits on. Bottom by default, as on macOS;
    /// never the top, which belongs to the menu bar.
    pub dock_position: DockPosition,
    /// Optional per-display edge overrides when `dock_all_displays` is enabled,
    /// keyed by the same display identity as `dock_monitor` (issue #194).
    pub dock_position_by_display: std::collections::BTreeMap<String, DockPosition>,
    /// Fixed display interface identity; None preserves automatic edge switching.
    pub dock_monitor: Option<String>,
    /// Show simultaneous Docks on every connected display at the same time.
    pub dock_all_displays: bool,
    /// Which running windows each dock displays; pins remain available everywhere.
    pub dock_apps: DockApps,
    /// Distance from the chosen screen edge, in logical pixels.
    pub dock_edge_gap: u32,
    /// Space between the resting dock and maximized windows, in logical
    /// pixels. 0 lets windows touch the dock, as on macOS.
    pub dock_window_gap: u32,
    pub dock_density: DockDensity,
    pub dock_auto_hide_speed: DockAutoHideSpeed,
    pub show_start: bool,
    /// A tap of the Windows key opens Start on the display with the pointer,
    /// beside its dock's Start icon, rather than on the primary display.
    /// Off by default: Muelle then leaves the key alone.
    pub start_on_pointer_display: bool,
    pub show_trash: bool,
    pub show_downloads: bool,
    /// Keep Explorer pinned; otherwise it appears only while its windows are open.
    pub pin_explorer: bool,
    /// Genie effect when minimizing. On by default; while enabled, the dock
    /// turns off the system's own window transitions (see plan, "Efecto genio").
    pub genie: bool,
    /// How long the genie takes (issue #27). `Normal` is the original speed.
    pub genie_speed: GenieSpeed,
    /// Minimized windows get a live thumbnail in the right section of the
    /// dock. Off by default: they go into their app's icon instead.
    pub show_minimized: bool,
    /// Include shell-cloaked windows from Windows/tiling-WM workspaces.
    /// Off by default to preserve the current-desktop taskbar behavior.
    pub show_other_workspaces: bool,
    /// Which apps open their window previews while hovered (issue #156).
    pub window_previews: WindowPreviews,
    /// A click on an app with several windows shows them to pick from, as on
    /// the Windows taskbar. Off, the click brings the app forward with its
    /// most recently used window in front, as on macOS, and a click on the app
    /// already in front switches to its next window instead of minimizing it.
    pub click_shows_windows: bool,
    /// An app's right-click menu starts with its jump list (pinned and recent
    /// items, tasks), as on the Windows taskbar. Off, the menu has only the
    /// dock's own items and no jump list is read.
    pub jump_lists: bool,
    /// macOS-style bar across the top with the clock and status items.
    pub menu_bar: bool,
    /// Mirrors live images and callbacks for Windows' visible tray icons.
    #[serde(alias = "menu_bar_live_tray")]
    pub menu_bar_live_tray: bool,
    /// Keep the menu bar off screen until the pointer touches the top edge.
    pub menu_bar_auto_hide: bool,
    /// Intelligent hiding of the menu bar, as the dock's (issue #61): it
    /// shows unless the window in front reaches under it. Settings offers it
    /// and `menu_bar_auto_hide` as one choice; auto-hide wins if both are on.
    pub menu_bar_smart_hide: bool,
    /// Show supported AI providers' plan usage in the menu bar.
    pub ai_usage: bool,
    /// Show what is playing (title, controls) in the menu bar. With this and
    /// `ai_usage` off there is no island at all (issue #28).
    pub menu_bar_music: bool,
    /// Animated audio equalizer bars next to the track title in the menu bar island.
    /// On by default; can be disabled in settings.
    pub menu_bar_music_visualizer: bool,
    /// Always show the music island in the menu bar backed by the PC's local
    /// music library (playback + searchable list), even when no external media
    /// session is active.
    pub menu_bar_local_music: bool,
    /// Optional override folder for the local music library. `None` scans the
    /// user's Windows Music library (`FOLDERID_Music`).
    pub menu_bar_music_folder: Option<String>,
    /// Visual style and placement of the music and AI usage island in the menu bar.
    pub menu_bar_island_style: IslandStyle,
    /// Expand the music or AI usage island automatically on pointer hover.
    pub menu_bar_island_hover_expand: bool,
    /// A bell at the right end of the menu bar that opens the Windows
    /// notification center and shows an unread indicator dot (issues #55, #322).
    /// On by default so unread notifications remain visible even while the Dock
    /// is hidden; can be disabled in Settings for a minimal bar.
    pub menu_bar_notifications: bool,
    /// What clicking the clock opens: an app, a shortcut, a document or a URI
    /// (e.g. the Clock app or a calendar). `None` keeps the notification
    /// center and calendar, as on the Windows taskbar.
    pub menu_bar_clock_target: Option<String>,
    /// CPU, memory and network speed in the menu bar (issue #64). Off by
    /// default: off, nothing is sampled; on, every 2 s only while the bar
    /// is on screen.
    pub menu_bar_system_monitor: bool,
    /// A circle before the name of the app in front.
    pub menu_bar_circle: bool,
    /// Pressing the circle opens a menu like macOS's Apple menu: settings,
    /// Force Quit, sleep, restart and shut down.
    pub menu_bar_circle_menu: bool,
    /// Add Lock Screen and Sign Out to the circle's system menu.
    pub menu_bar_circle_extra_actions: bool,
    /// What the icon before the app's name looks like.
    pub menu_bar_icon: MenuBarIcon,
    /// Muelle's copy of the user's picture, for `MenuBarIcon::Custom`.
    pub menu_bar_icon_file: Option<String>,
    /// The menu bar on every display, as macOS draws it, not only on the
    /// primary one. On by default; the other displays show the same bar,
    /// with the app name dimmed where that app is not.
    pub menu_bar_all_displays: bool,
    /// With the bar on every display, the bars of the displays other than
    /// the one of the focused window dim, as on macOS. Off by default.
    pub menu_bar_dim_inactive: bool,
    /// An always visible bar takes the colour of the maximized window under
    /// it, keeping the blur. Off by default.
    pub menu_bar_window_tint: bool,
    /// The island with music and AI usage in the menu bar. On by default.
    pub menu_bar_island: bool,
    /// Where the island sits along the bar.
    pub menu_bar_island_position: IslandPosition,
    /// AI usage in capsules of its own, apart from the island. Off by default.
    pub menu_bar_usage_separate: bool,
    pub menu_bar_usage_position: IslandPosition,
    pub menu_bar_usage_grouping: UsageGrouping,
    pub menu_bar_usage_gauge: UsageGauge,
    /// Whether the two spaces below replace the automatic AI usage layout.
    pub menu_bar_usage_manual_spacing: bool,
    /// Space between one AI and the next, in logical pixels.
    pub menu_bar_usage_spacing: u8,
    /// Space between a plan's percentage and its ring or logo.
    pub menu_bar_usage_inner_spacing: u8,
    /// The weekly limit beside each AI's current one in the menu bar.
    pub menu_bar_usage_weekly: bool,
    /// Percentages beside each AI in the menu bar; without them, only logos.
    pub menu_bar_usage_percent: bool,
    pub menu_bar_player_style: PlayerStyle,
    /// Size of the icons and percentages on the right of the menu bar: the
    /// icon font size in logical pixels.
    pub menu_bar_icon_size: u8,
    /// Space between those items, in logical pixels.
    pub menu_bar_icon_spacing: u8,
    pub menu_bar_clock_format: ClockFormat,
    /// Font size of the clock, in logical pixels.
    pub menu_bar_clock_size: u8,
    /// One of the user's own phrases beside the status icons (issue #320),
    /// at the clock's size. Off by default.
    pub menu_bar_quote: bool,
    /// The phrases, for the menu bar and the Dock's card (`dock_quote`).
    pub quotes: Vec<String>,
    pub quote_change: QuoteChange,
    /// Which phrase shows: its place in the list, counted on from the hour or
    /// the day while they change by themselves (see the Dock's `quote`).
    pub quote_offset: u8,
    /// The notch grows into its popup, as one piece.
    pub menu_bar_island_merged: bool,
    /// The grown notch takes the colour of what is playing, as a solid shape,
    /// instead of the theme's material.
    pub menu_bar_island_cover_tint: bool,
    /// Media and AI usage popups use the same deep dark surface and light ink
    /// as the island itself, regardless of the active Muelle theme.
    pub menu_bar_island_dark_popups: bool,
    /// Claude Code notices (finished, permission request) in the menu bar;
    /// installs hooks in Claude Code's settings.
    pub menu_bar_island_ai_notices: bool,
    /// The island's shelf: files dropped on the island are copied there, to
    /// be dragged into another app later. Emptied when the dock quits. Off by
    /// default: it shows nothing until it is enabled and a file is dropped.
    pub menu_bar_shelf: bool,
    /// Opt-in peripheral monitoring. Off means no accessory reader or queries.
    pub accessory_battery: bool,
    /// Weather card; enabled by default.
    pub weather: bool,
    /// A shorter weather card along the bottom: the degrees and the sky,
    /// without the place and the conditions (issue #198). A side Dock always
    /// draws it compact.
    pub weather_compact: bool,
    /// What the weather card is drawn on (issue #201): its blue sky, or the
    /// Dock's own glass, as the clock card.
    pub weather_style: WeatherStyle,
    /// The time and date in the Dock, beside the weather (issue #159). Off
    /// by default: the menu bar already shows them.
    pub dock_clock: bool,
    /// A Now Playing media card at the Dock's end (issue #314). Off by
    /// default; automatically hides when nothing is playing unless local music
    /// is always visible.
    pub dock_music: bool,
    /// The AI plans' usage at the Dock's end (issue #314), apart from the menu
    /// bar's (`ai_usage`). Off by default; it shows while an AI is running.
    pub dock_usage: bool,
    /// System status icons (network, volume, control center, hidden tray icons,
    /// keyboard language, battery, privacy) grouped as a compact Control Center
    /// card in the Dock (issue #314). Off by default.
    pub dock_status: bool,
    /// Live system monitor card (CPU %, RAM %, and network throughput) at the
    /// Dock's end (issue #314). Off by default.
    pub dock_system_monitor: bool,
    /// The shelf as a card in the Dock (issue #314): files dropped on it are
    /// copied there, to be dragged into another app later. The same shelf as
    /// the menu bar's (`menu_bar_shelf`). Off by default.
    pub dock_shelf: bool,
    /// One of the user's own phrases (`quotes`) as a card in the Dock (issue
    /// #320), apart from the menu bar's. Off by default.
    pub dock_quote: bool,
    /// The order of the cards at the Dock's end, as dragged there. See
    /// `Config::dock_widgets`.
    pub dock_widget_order: Vec<DockWidget>,
    /// The menu bar's tray icons as dragged there, by their Windows id. Text,
    /// because they are 64-bit numbers that JavaScript would round. Empty:
    /// Windows' own order. See `Config::tray_order`.
    pub menu_bar_tray_order: Vec<String>,
    /// Display preference only: provider data and caches always remain Celsius.
    pub weather_temperature_unit: WeatherTemperatureUnit,
    /// A coarse Windows fix obtained by Settings with foreground consent.
    pub weather_location: Option<WeatherLocation>,
    /// City resolved from the automatic fix, never the manual city preference.
    pub weather_auto_city: Option<WeatherCity>,
    pub weather_location_mode: WeatherLocationMode,
    /// An explicit city never replaces the cached Windows location.
    pub weather_city: Option<WeatherCity>,
    /// The dot under apps that have windows open.
    pub show_indicators: bool,
    /// The section of recently used apps that are not pinned.
    pub show_recents: bool,
    /// A divider between the pinned apps and the running apps that are not
    /// pinned. On by default.
    pub separate_pinned: bool,
    /// Icons bounce while the app they open is starting.
    pub bounce_on_open: bool,
    /// The soft highlight that sweeps across the Dock's glass. On by default.
    pub dock_shimmer: bool,
    /// The mascot comes out for moments worth it (an AI plan resetting or
    /// running out, the charger, energy saver).
    pub mascot: bool,
    /// Which one: Claude's crab by default, the cat, the fox, the capybara,
    /// the mochi or the girl.
    pub mascot_character: MascotCharacter,
    /// Keep a lively companion on the visible Dock between events, visiting
    /// the menu bar now and then. On by default; does not prevent automatic
    /// hiding or animate in energy saver.
    pub mascot_always_visible: bool,
    /// The mascot also suggests a break after 90 minutes of work without a
    /// pause. Off by default: a reminder is only welcome when asked for.
    pub mascot_break_reminder: bool,
    /// Settings asks GitHub Releases for a newer version when it opens. The
    /// only network access in Muelle, so it can be turned off.
    pub check_updates: bool,
    /// With `check_updates`: once a day, while the user is away from the
    /// computer, new versions are downloaded and installed without asking.
    pub auto_update: bool,
    pub language: Language,
    /// The look of the dock, the menu bar and their menus and panels.
    /// `Auto` (the default) follows Windows' light or dark mode.
    pub appearance: Appearance,
    /// A theme of its own for the menu bar and its menus and panels (issue
    /// #54). `None`, the default, gives it the dock's `appearance`.
    pub menu_bar_appearance: Option<Appearance>,
    /// A folder shown at the right of the dock whose contents open as a
    /// menu, with a submenu for each folder inside, like a Windows 10 taskbar
    /// toolbar. Only one: the user arranges the folder as they like.
    pub shortcuts_folder: Option<String>,
    /// Folders pinned to the dock's right section that open as macOS-style stacks (issue #176).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pinned_folders: Vec<PinnedFolder>,
    /// The search window, opened by its shortcut or the menu bar's button.
    pub search: SearchConfig,
    // Retired switches, whose saved values are ignored: the attention
    // indicator follows Windows' own "Show badges on taskbar apps"; icons
    // always bounce for attention; window previews always have a close
    // button.
}

impl Config {
    /// Whether Claude Code's notices have somewhere to show: the menu bar, or
    /// the Dock's AI usage card without one.
    #[must_use]
    pub fn claude_notices(&self) -> bool {
        self.menu_bar_island_ai_notices && (self.menu_bar || self.dock_usage)
    }

    /// Whether anything takes files for the shelf.
    #[must_use]
    pub fn shelf(&self) -> bool {
        (self.menu_bar && self.menu_bar_shelf) || self.dock_shelf
    }

    /// The cards shown at the Dock's end, in their saved order. A card the
    /// saved order lacks (added by a newer version, or never dragged) goes
    /// where it first appears; repeats and unknown cards are ignored.
    #[must_use]
    pub fn dock_widgets(&self) -> Vec<DockWidget> {
        self.dock_widgets_showing(|_| true)
    }

    /// Same as [`Self::dock_widgets`], without the cards that have nothing to
    /// show now: they reserve no Dock space (no music, no AI running).
    #[must_use]
    pub fn dock_widgets_showing(
        &self,
        has_content: impl Fn(DockWidget) -> bool,
    ) -> Vec<DockWidget> {
        let mut order: Vec<DockWidget> = Vec::with_capacity(DockWidget::ALL.len());
        for &widget in &self.dock_widget_order {
            if widget != DockWidget::Unknown && !order.contains(&widget) {
                order.push(widget);
            }
        }
        for (at, widget) in DockWidget::ALL.into_iter().enumerate() {
            if !order.contains(&widget) {
                order.insert(at.min(order.len()), widget);
            }
        }
        order.retain(|&widget| {
            let on = match widget {
                DockWidget::Weather => self.weather,
                DockWidget::Clock => self.dock_clock,
                DockWidget::Media => self.dock_music,
                DockWidget::Usage => self.dock_usage,
                DockWidget::Monitor => self.dock_system_monitor,
                DockWidget::Shelf => self.dock_shelf,
                DockWidget::Quote => self.dock_quote && !self.quotes.is_empty(),
                DockWidget::Status => self.dock_status,
                DockWidget::Unknown => false,
            };
            on && has_content(widget)
        });
        order
    }
    pub fn display_weather_city(&self) -> Option<&WeatherCity> {
        match self.weather_location_mode {
            WeatherLocationMode::City => self.weather_city.as_ref(),
            WeatherLocationMode::Auto => self.weather_auto_city.as_ref().filter(|city| {
                self.weather_location.is_some_and(|loc| {
                    loc.latitude_e2 == city.latitude_e2 && loc.longitude_e2 == city.longitude_e2
                })
            }),
        }
    }

    pub fn selected_weather_city(&self) -> Option<&WeatherCity> {
        (self.weather_location_mode == WeatherLocationMode::City)
            .then_some(self.weather_city.as_ref())
            .flatten()
    }

    pub fn weather_coordinates(&self) -> Option<(i32, i32)> {
        match self.weather_location_mode {
            WeatherLocationMode::Auto => self
                .weather_location
                .map(|loc| (loc.latitude_e2, loc.longitude_e2)),
            WeatherLocationMode::City => self
                .weather_city
                .as_ref()
                .map(|city| (city.latitude_e2, city.longitude_e2)),
        }
    }

    /// The tile the user chose for the Dock item `id`, if any.
    pub fn icon_plate(&self, id: &str) -> Option<IconPlate> {
        self.icon_tile_colors
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(id))
            .and_then(|(_, value)| IconPlate::parse(value))
    }

    /// Either policy needs a reveal strip and leaves maximized windows the full work area.
    pub fn hides_automatically(&self) -> bool {
        self.auto_hide || self.smart_hide
    }

    /// `menu_bar_tray_order` as numbers, without what is not one or is repeated.
    pub fn tray_order(&self) -> Vec<u64> {
        let mut order = Vec::new();
        for id in self.menu_bar_tray_order.iter().flat_map(|id| id.parse()) {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        order
    }

    /// Brings out-of-range values (a hand-edited file) back into range.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let order = self.tray_order();
        self.menu_bar_tray_order = order.iter().map(u64::to_string).collect();
        self.icon_size = self.icon_size.clamp(ICON_SIZE_RANGE.0, ICON_SIZE_RANGE.1);
        self.icon_tile_scale = self
            .icon_tile_scale
            .clamp(ICON_TILE_SCALE_RANGE.0, ICON_TILE_SCALE_RANGE.1);
        self.dock_edge_gap = self
            .dock_edge_gap
            .clamp(DOCK_EDGE_GAP_RANGE.0, DOCK_EDGE_GAP_RANGE.1);
        self.dock_window_gap = self
            .dock_window_gap
            .clamp(DOCK_WINDOW_GAP_RANGE.0, DOCK_WINDOW_GAP_RANGE.1);
        self.dock_monitor = self.dock_monitor.filter(|id| {
            !id.trim().is_empty() && id.len() <= 512 && !id.chars().any(char::is_control)
        });
        let mut seen_displays = std::collections::HashSet::new();
        self.dock_position_by_display = self
            .dock_position_by_display
            .into_iter()
            .filter_map(|(id, pos)| {
                let trimmed = id.trim();
                if trimmed.is_empty()
                    || trimmed.len() > 512
                    || trimmed.chars().any(char::is_control)
                {
                    return None;
                }
                if !seen_displays.insert(trimmed.to_lowercase()) {
                    return None;
                }
                Some((trimmed.to_owned(), pos))
            })
            .collect();
        self.magnified_size = self
            .magnified_size
            .clamp(self.icon_size, MAX_MAGNIFIED_SIZE);
        self.icon_tile_colors = self
            .icon_tile_colors
            .into_iter()
            .filter(|(id, value)| {
                !id.trim().is_empty()
                    && id.len() <= 1024
                    && !id.chars().any(char::is_control)
                    && IconPlate::parse(value).is_some()
            })
            .map(|(id, value)| (id, value.to_ascii_lowercase()))
            .take(MAX_ICON_TILE_COLORS)
            .collect();
        self.shortcuts_folder = self
            .shortcuts_folder
            .map(|folder| folder.trim().to_owned())
            .filter(|folder| !folder.is_empty());
        let mut seen_folders = std::collections::HashSet::new();
        self.pinned_folders = self
            .pinned_folders
            .into_iter()
            .filter_map(|mut folder| {
                let trimmed = folder.path.trim().trim_end_matches(['\\', '/']);
                let normalized = if trimmed.len() == 2 && trimmed.ends_with(':') {
                    format!("{trimmed}\\")
                } else {
                    trimmed.to_owned()
                };
                if normalized.is_empty() || normalized.chars().any(char::is_control) {
                    return None;
                }
                if !seen_folders.insert(normalized.to_lowercase()) {
                    return None;
                }
                folder.path = normalized;
                Some(folder)
            })
            .collect();
        self.menu_bar_clock_target = self
            .menu_bar_clock_target
            .map(|target| target.trim().to_owned())
            .filter(|target| !target.is_empty());
        self.quotes = self
            .quotes
            .iter()
            .map(|quote| {
                let line = quote.replace(char::is_control, " ");
                let kept: String = line.trim().chars().take(MAX_QUOTE_CHARS).collect();
                kept.trim_end().to_owned()
            })
            .filter(|quote| !quote.is_empty())
            .take(MAX_QUOTES)
            .collect();
        self.menu_bar_music_folder = self
            .menu_bar_music_folder
            .map(|folder| folder.trim().to_owned())
            .filter(|folder| !folder.is_empty());
        self.menu_bar_icon_file = self
            .menu_bar_icon_file
            .map(|file| file.trim().to_owned())
            .filter(|file| !file.is_empty());
        self.search = self.search.sanitized();
        self.weather_location = self.weather_location.filter(|location| location.valid());
        self.weather_city = self.weather_city.filter(WeatherCity::valid);
        self.weather_auto_city = self.weather_auto_city.filter(|city| {
            city.valid()
                && self.weather_location.is_some_and(|loc| {
                    loc.latitude_e2 == city.latitude_e2 && loc.longitude_e2 == city.longitude_e2
                })
        });
        self
    }

    /// The effective dock edge for `display_id`: uses its override when
    /// `dock_all_displays` is enabled, otherwise falls back to `dock_position`.
    #[must_use]
    pub fn dock_position_for(&self, display_id: Option<&str>) -> DockPosition {
        if !self.dock_all_displays {
            return self.dock_position;
        }
        let Some(target) = display_id.map(str::trim).filter(|id| !id.is_empty()) else {
            return self.dock_position;
        };
        self.dock_position_by_display
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(target))
            .map_or(self.dock_position, |(_, pos)| *pos)
    }

    /// Whether the enclosed-tile margin and inner artwork scale currently
    /// applies: whenever squircle tiles are enabled, across all Dock densities.
    #[must_use]
    pub const fn icon_tile_scale_active(&self) -> bool {
        self.icon_tiles
    }

    /// Resting Dock icon slot side in logical pixels. Controlled exclusively by
    /// `icon_size`; `icon_tile_scale` adjusts the squircle tile and inner art
    /// inside this slot without changing Dock height.
    #[must_use]
    pub fn effective_icon_size(&self) -> u32 {
        self.icon_size.clamp(ICON_SIZE_RANGE.0, ICON_SIZE_RANGE.1)
    }

    /// Scale of the icon under the cursor (1.0 = no magnification).
    #[must_use]
    pub fn max_scale(&self) -> f32 {
        let icon = self.effective_icon_size();
        if self.magnification {
            self.magnified_size.max(icon) as f32 / icon as f32
        } else {
            1.0
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            pinned: Vec::new(),
            groups: Vec::new(),
            recent: Vec::new(),
            taskbar_pins: None,
            auto_hide: false,
            smart_hide: true,
            icon_size: 48,
            icon_tiles: false,
            icon_tile_style: IconTileStyle::Light,
            explorer_icon: ExplorerIcon::Native,
            start_icon: StartIcon::Logo,
            icon_tint: String::new(),
            icon_tile_colors: std::collections::BTreeMap::new(),
            icon_tile_scale: DEFAULT_ICON_TILE_SCALE,
            dock_monitor: None,
            dock_all_displays: false,
            dock_apps: DockApps::All,
            dock_edge_gap: 8,
            dock_window_gap: 8,
            magnification: true,
            dock_position: DockPosition::Bottom,
            dock_position_by_display: std::collections::BTreeMap::new(),
            dock_density: DockDensity::Normal,
            dock_auto_hide_speed: DockAutoHideSpeed::Fast,
            show_start: true,
            start_on_pointer_display: false,
            show_trash: true,
            show_downloads: true,
            pin_explorer: true,
            magnified_size: 77,
            genie: true,
            genie_speed: GenieSpeed::Fast,
            show_minimized: false,
            show_other_workspaces: false,
            window_previews: WindowPreviews::Multiple,
            click_shows_windows: true,
            jump_lists: true,
            menu_bar: true,
            menu_bar_live_tray: true,
            menu_bar_auto_hide: false,
            menu_bar_smart_hide: false,
            ai_usage: true,
            menu_bar_music: true,
            menu_bar_music_visualizer: true,
            menu_bar_local_music: true,
            menu_bar_music_folder: None,
            menu_bar_island_style: IslandStyle::Notch,
            menu_bar_island_hover_expand: false,
            menu_bar_notifications: true,
            menu_bar_system_monitor: false,
            menu_bar_all_displays: true,
            menu_bar_dim_inactive: false,
            menu_bar_window_tint: false,
            menu_bar_island: true,
            menu_bar_island_position: IslandPosition::Auto,
            menu_bar_usage_separate: false,
            menu_bar_usage_position: IslandPosition::Auto,
            menu_bar_usage_grouping: UsageGrouping::Together,
            menu_bar_usage_gauge: UsageGauge::Classic,
            menu_bar_usage_manual_spacing: false,
            menu_bar_usage_spacing: 16,
            menu_bar_usage_inner_spacing: 6,
            menu_bar_usage_weekly: false,
            menu_bar_usage_percent: true,
            menu_bar_player_style: PlayerStyle::Classic,
            menu_bar_icon_size: 15,
            menu_bar_icon_spacing: 16,
            menu_bar_clock_format: ClockFormat::Full,
            menu_bar_clock_size: 13,
            menu_bar_quote: false,
            quotes: Vec::new(),
            quote_change: QuoteChange::Never,
            quote_offset: 0,
            menu_bar_island_merged: false,
            menu_bar_island_cover_tint: false,
            menu_bar_island_dark_popups: true,
            menu_bar_island_ai_notices: true,
            menu_bar_shelf: false,
            menu_bar_clock_target: None,
            menu_bar_circle: true,
            menu_bar_circle_menu: true,
            menu_bar_circle_extra_actions: false,
            menu_bar_icon: MenuBarIcon::Windows,
            menu_bar_icon_file: None,
            accessory_battery: false,
            weather: true,
            weather_compact: false,
            weather_style: WeatherStyle::Sky,
            dock_clock: false,
            dock_music: false,
            dock_usage: false,
            dock_system_monitor: false,
            dock_shelf: false,
            dock_quote: false,
            dock_status: false,
            dock_widget_order: DockWidget::ALL.to_vec(),
            menu_bar_tray_order: Vec::new(),
            weather_temperature_unit: WeatherTemperatureUnit::Celsius,
            weather_location: None,
            weather_auto_city: None,
            weather_location_mode: WeatherLocationMode::Auto,
            weather_city: None,
            show_indicators: true,
            show_recents: true,
            separate_pinned: true,
            bounce_on_open: true,
            dock_shimmer: true,
            mascot: true,
            mascot_character: MascotCharacter::Santa,
            mascot_always_visible: true,
            mascot_break_reminder: false,
            check_updates: true,
            auto_update: true,
            language: Language::Auto,
            appearance: Appearance::Auto,
            menu_bar_appearance: None,
            shortcuts_folder: None,
            pinned_folders: Vec::new(),
            search: SearchConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests;
