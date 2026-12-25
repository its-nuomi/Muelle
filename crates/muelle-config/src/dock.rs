//! Choices about the Dock: its icons, folders, groups, size and motion.

use serde::{Deserialize, Serialize};

pub const ICON_SIZE_RANGE: (u32, u32) = (24, 96);
/// Percentage scale applied to the rounded tile margin and inner artwork inside
/// each fixed Dock slot when enclosed squircle tiles are active.
pub const ICON_TILE_SCALE_RANGE: (u32, u32) = (75, 125);
pub const DEFAULT_ICON_TILE_SCALE: u32 = 100;
pub const DOCK_EDGE_GAP_RANGE: (u32, u32) = (0, 32);
pub const DOCK_WINDOW_GAP_RANGE: (u32, u32) = (0, 32);
pub const MAX_MAGNIFIED_SIZE: u32 = 160;

/// Pinned apps the user gathered in one dock icon by dropping one on
/// another. Its `id` stands for it in `pinned`, in its place.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct DockGroup {
    pub id: String,
    pub apps: Vec<String>,
}

/// What the icons' tiles are made of, on the Dock and in the launcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconTileStyle {
    Dark,
    /// Glass of one color.
    Tinted,
    /// Also what an unknown value from a newer version reads as (serde needs
    /// this fallback last).
    #[default]
    #[serde(other)]
    Light,
}

/// At most this many apps keep a tile chosen by hand (issue #195).
pub const MAX_ICON_TILE_COLORS: usize = 512;

/// A tile chosen for one Dock item (issue #195).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconPlate {
    /// The tile in this sRGB color.
    Color([u8; 3]),
    /// The item's own icon, without a tile.
    None,
}

impl IconPlate {
    /// Reads `"#rrggbb"` or `"none"`, as `icon_tile_colors` stores them.
    pub fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("none") {
            return Some(Self::None);
        }
        let hex = value.strip_prefix('#').filter(|hex| hex.len() == 6)?;
        let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
        Some(Self::Color([channel(0)?, channel(2)?, channel(4)?]))
    }

    /// How `icon_tile_colors` stores it.
    pub fn stored(self) -> String {
        match self {
            Self::Color([red, green, blue]) => format!("#{red:02x}{green:02x}{blue:02x}"),
            Self::None => "none".to_owned(),
        }
    }
}

/// How a pinned dock folder displays its contents when clicked (issue #176).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderView {
    Fan,
    List,
    #[default]
    #[serde(other)]
    Grid,
}

/// How a pinned dock folder orders its items (issue #176).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FolderSort {
    DateAdded,
    DateModified,
    Kind,
    #[default]
    #[serde(other)]
    Name,
}

/// A real Windows folder pinned to the dock's right section (issue #176).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PinnedFolder {
    pub path: String,
    pub view: FolderView,
    pub sort: FolderSort,
}

/// Speed of the genie. Three steps, not a slider: a duration in milliseconds
/// would ask the user to guess, and these three cover what anyone asked for.
/// The screen edge the dock sits on: the three macOS offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockPosition {
    Left,
    Right,
    /// Also what an unknown value from a newer version reads as (serde
    /// needs this fallback last).
    #[default]
    #[serde(other)]
    Bottom,
}

/// Which mascot comes out for the moments worth it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MascotCharacter {
    Crab,
    Cat,
    Fox,
    Capybara,
    Mochi,
    Girl,
    /// Santa. Also what an unknown value from a newer version reads
    /// as (serde needs the fallback variant last).
    #[default]
    #[serde(other)]
    Santa,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GenieSpeed {
    Faster,
    Normal,
    /// Also what an unknown value from a newer version reads as (serde needs
    /// the fallback variant last).
    #[default]
    #[serde(other)]
    Fast,
}

/// A card at the Dock's end, after the apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockWidget {
    Weather,
    Clock,
    Media,
    Status,
    Usage,
    Monitor,
    Shelf,
    Quote,
    /// A card from a newer version; ignored.
    #[serde(other)]
    Unknown,
}

impl DockWidget {
    /// Every card, in the order they first appear.
    pub const ALL: [Self; 8] = [
        Self::Clock,
        Self::Weather,
        Self::Media,
        Self::Usage,
        Self::Monitor,
        Self::Shelf,
        Self::Quote,
        Self::Status,
    ];
}

/// Which apps open their window previews while hovered. A click on an app
/// with several windows shows them to pick from whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowPreviews {
    /// Only apps with two windows or more, where there is one to choose.
    #[default]
    Multiple,
    /// None: hovering magnifies the icon and names the app, as on macOS.
    Never,
    /// Every app with a window. Also what an unknown value from a newer
    /// version reads as (serde needs the fallback variant last).
    #[serde(other)]
    Always,
}

/// The picture of File Explorer on the Dock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExplorerIcon {
    /// macOS's Finder, which has the same role.
    Finder,
    /// The icon Windows gives it.
    #[default]
    #[serde(other)]
    Native,
}

/// The picture of the Start button on the Dock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartIcon {
    /// The white Windows logo on a blue tile.
    Tile,
    /// The Windows logo alone, in light greys, with no tile under it.
    #[default]
    #[serde(other)]
    Logo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockDensity {
    Compact,
    Spacious,
    #[default]
    #[serde(other)]
    Normal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockApps {
    Display,
    #[default]
    #[serde(other)]
    All,
}

impl DockDensity {
    /// Icon spacing and inner padding, in logical pixels, independent of icon size.
    #[must_use]
    pub const fn spacing(self) -> (f32, f32) {
        match self {
            Self::Compact => (8.0, 6.0),
            Self::Normal => (12.0, 9.0),
            Self::Spacious => (16.0, 12.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockAutoHideSpeed {
    Smooth,
    #[default]
    Fast,
    #[serde(other)]
    Normal,
}

impl DockAutoHideSpeed {
    /// Frequency of the existing critically damped slide spring; dwell is unchanged.
    #[must_use]
    pub const fn omega(self) -> f32 {
        match self {
            Self::Smooth => 16.0,
            Self::Normal => 24.0,
            Self::Fast => 36.0,
        }
    }
}

impl GenieSpeed {
    /// How long one genie flight lasts, minimizing or restoring.
    #[must_use]
    pub fn seconds(self) -> f32 {
        match self {
            Self::Normal => 0.5,
            Self::Fast => 0.35,
            Self::Faster => 0.25,
        }
    }
}
