//! Choices for the Dock's cards and the island: player, usage, clock.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerStyle {
    /// A compact card: round artwork, progress and controls in one row.
    Card,
    #[default]
    #[serde(other)]
    Classic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsageGrouping {
    /// One capsule for each AI.
    Capsules,
    /// One capsule for all of them.
    #[default]
    #[serde(other)]
    Together,
}

/// What the menu bar clock shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClockFormat {
    /// Weekday, date and time.
    #[default]
    Full,
    /// Weekday, day of the month and time.
    Day,
    Time,
}

/// When the menu bar moves on to the next of the user's phrases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuoteChange {
    /// Only when another one is chosen in its menu.
    #[default]
    Never,
    Hourly,
    Daily,
}

/// How many phrases are kept, and how many characters of each.
pub const MAX_QUOTES: usize = 6;
pub const MAX_QUOTE_CHARS: usize = 80;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsageGauge {
    /// The percentage with its ring, without the logo.
    Ring,
    /// An outline around each AI's capsule that fills with its usage.
    Border,
    /// Logo and percentage, with a ring where there is room.
    #[default]
    #[serde(other)]
    Classic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IslandPosition {
    Left,
    Center,
    Right,
    /// Where the style has always put it: the notch in the middle, the
    /// bubble by the status icons.
    #[default]
    #[serde(other)]
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IslandStyle {
    /// Compact rounded bubble placed next to the right-side status indicators.
    Bubble,
    /// Centered curved notch hanging from the top of the menu bar.
    #[default]
    #[serde(other)]
    Notch,
}
