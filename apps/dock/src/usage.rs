//! Read-only plan quota snapshots for locally active AI clients.

//!
//! One file per provider (`claude`, `codex`, `opencode`, `zai`, `gemini`);
//! `clients` finds the running AI clients and `monitor` runs the queries in a
//! short-lived worker process. This file holds the shared types.

mod auth;
mod claude;
mod clients;
mod codex;
mod desktop;
mod gemini;
mod monitor;
mod opencode;
mod zai;

#[cfg(test)]
mod auth_tests;
#[cfg(test)]
mod tests;

pub(crate) use desktop::LocalAccount;
pub use monitor::{Monitor, worker_main};

use std::{env, path::PathBuf, time::SystemTime};

use chrono::{DateTime, Local, Utc};
use muelle_shell::icons::IconImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Loading,
    Ready,
    SignIn,
    Unavailable,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    #[serde(default)]
    pub label: Option<String>,
    pub minutes: i64,
    pub used_percent: u8,
    pub resets_at: Option<DateTime<Utc>>,
}

impl Window {
    pub fn title(&self) -> String {
        if let Some(label) = &self.label {
            label.clone()
        } else if self.minutes >= 25 * 24 * 60 {
            "30 d".to_owned()
        } else if self.minutes >= 2 * 24 * 60 {
            "7 d".to_owned()
        } else if self.minutes >= 60 {
            format!("{} h", self.minutes / 60)
        } else {
            format!("{} min", self.minutes)
        }
    }

    pub fn reset_text(&self) -> Option<String> {
        self.resets_at
            .map(|time| time.with_timezone(&Local).format("%d/%m %H:%M").to_string())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderUsage {
    pub state: State,
    pub windows: Vec<Window>,
    pub fetched_at: Option<SystemTime>,
    /// Present only for a verified, passive Desktop observation; never a token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) local_account: Option<LocalAccount>,
}

impl Default for ProviderUsage {
    fn default() -> Self {
        Self {
            state: State::Loading,
            windows: Vec::new(),
            fetched_at: None,
            local_account: None,
        }
    }
}

impl ProviderUsage {
    pub fn compact_text(&self) -> String {
        if let Some(window) = self.main_window() {
            format!("{}%", window.used_percent)
        } else {
            "—".to_owned()
        }
    }

    /// What the menu bar says: the current limit and, if asked, the weekly one.
    pub fn bar_text(&self, weekly: bool) -> String {
        let text = self.compact_text();
        let week = self
            .main_window()
            .filter(|_| weekly)
            .and_then(|_| self.windows.iter().skip(1).find(|w| w.minutes == 10_080));
        match week {
            Some(week) => format!("{text} · {}%", week.used_percent),
            None => text,
        }
    }

    pub fn main_window(&self) -> Option<&Window> {
        self.windows
            .first()
            .filter(|_| !self.local_expired(SystemTime::now()))
    }

    fn local_expired(&self, now: SystemTime) -> bool {
        self.local_account.is_some()
            && self
                .fetched_at
                .and_then(|time| now.duration_since(time).ok())
                .is_none_or(|age| age > desktop::MAX_AGE)
    }

    fn expire_local(&mut self, now: SystemTime) {
        if self.local_expired(now) {
            self.windows.clear();
            self.state = State::Unavailable;
        }
    }

    pub fn age_minutes(&self) -> Option<u64> {
        Some(self.fetched_at?.elapsed().ok()?.as_secs() / 60)
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub providers: [ProviderUsage; Provider::COUNT],
}

impl Snapshot {
    pub fn get(&self, provider: Provider) -> &ProviderUsage {
        &self.providers[provider as usize]
    }

    /// A running client alone does not justify an indicator: it appears once
    /// there is a percentage to show, and leaves the island alone until then.
    pub fn visible_providers(&self, mut active: ActiveProviders) -> ActiveProviders {
        for provider in Provider::ALL {
            active.0[provider as usize] &= self.get(provider).main_window().is_some();
        }
        active
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Provider {
    Claude,
    Codex,
    OpenCode,
    Gemini,
    Zai,
}

impl Provider {
    pub const COUNT: usize = 5;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Claude,
        Self::Codex,
        Self::OpenCode,
        Self::Gemini,
        Self::Zai,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode Go",
            Self::Gemini => "Gemini",
            Self::Zai => "Z.ai GLM",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct ActiveProviders(pub [bool; Provider::COUNT]);

impl ActiveProviders {
    pub fn any(self) -> bool {
        self.0.iter().any(|active| *active)
    }

    pub fn count(self) -> usize {
        self.0.iter().filter(|active| **active).count()
    }

    pub fn has(self, provider: Provider) -> bool {
        self.0[provider as usize]
    }
}

pub fn logo(provider: Provider) -> Option<&'static IconImage> {
    static CLAUDE: std::sync::OnceLock<Option<IconImage>> = std::sync::OnceLock::new();
    static CODEX: std::sync::OnceLock<Option<IconImage>> = std::sync::OnceLock::new();
    static OPENCODE: std::sync::OnceLock<Option<IconImage>> = std::sync::OnceLock::new();
    static GEMINI: std::sync::OnceLock<Option<IconImage>> = std::sync::OnceLock::new();
    static ZAI: std::sync::OnceLock<Option<IconImage>> = std::sync::OnceLock::new();
    match provider {
        Provider::Claude => CLAUDE
            .get_or_init(|| decode_logo(include_bytes!("../../../assets/usage/claude.png")))
            .as_ref(),
        Provider::Codex => CODEX
            .get_or_init(|| decode_logo(include_bytes!("../../../assets/usage/codex.png")))
            .as_ref(),
        Provider::OpenCode => OPENCODE
            .get_or_init(|| decode_logo(include_bytes!("../../../assets/usage/opencode.png")))
            .as_ref(),
        Provider::Gemini => GEMINI
            .get_or_init(|| decode_logo(include_bytes!("../../../assets/usage/gemini.png")))
            .as_ref(),
        Provider::Zai => ZAI
            .get_or_init(|| decode_logo(include_bytes!("../../../assets/usage/zai.png")))
            .as_ref(),
    }
}

fn decode_logo(bytes: &[u8]) -> Option<IconImage> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let output = reader.next_frame(&mut rgba).ok()?;
    if output.color_type != png::ColorType::Rgba || output.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let mut bgra = Vec::with_capacity(output.buffer_size());
    for pixel in rgba[..output.buffer_size()].as_chunks::<4>().0 {
        let alpha = u16::from(pixel[3]);
        bgra.extend_from_slice(&[
            (u16::from(pixel[2]) * alpha / 255) as u8,
            (u16::from(pixel[1]) * alpha / 255) as u8,
            (u16::from(pixel[0]) * alpha / 255) as u8,
            pixel[3],
        ]);
    }
    Some(IconImage {
        width: output.width,
        height: output.height,
        bgra,
    })
}

fn unavailable_snapshot() -> Snapshot {
    Snapshot {
        providers: std::array::from_fn(|_| unavailable()),
    }
}

fn unavailable() -> ProviderUsage {
    ProviderUsage {
        state: State::Unavailable,
        ..ProviderUsage::default()
    }
}

fn sign_in() -> ProviderUsage {
    ProviderUsage {
        state: State::SignIn,
        ..ProviderUsage::default()
    }
}

fn ready(windows: Vec<Window>) -> ProviderUsage {
    ProviderUsage {
        state: State::Ready,
        windows,
        fetched_at: Some(SystemTime::now()),
        local_account: None,
    }
}

fn home() -> Option<PathBuf> {
    env::var_os("USERPROFILE").map(PathBuf::from)
}

fn percent(value: &Value) -> Option<u8> {
    let number = value.as_f64()?;
    (number.is_finite() && (0.0..=100.0).contains(&number)).then(|| number.round() as u8)
}
