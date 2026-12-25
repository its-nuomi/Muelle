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
mod process;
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

use crate::assets::decode_png;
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
    fn has_reset(&self, now: DateTime<Utc>) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }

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
    /// Gemini CLI and Antigravity share a slot but have different quotas and cadences.
    #[serde(default)]
    pub(crate) antigravity: bool,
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
            antigravity: false,
            local_account: None,
        }
    }
}

impl ProviderUsage {
    pub fn compact_text(&self) -> String {
        self.bar_text(false)
    }

    /// What the menu bar says: the current limit and, if asked, the weekly one.
    pub fn bar_text(&self, weekly: bool) -> String {
        let mut windows = self.windows_at(Utc::now());
        let Some(main) = windows.next() else {
            return "—".to_owned();
        };
        if weekly && let Some(week) = windows.find(|window| window.minutes == 10_080) {
            format!("{}% · {}%", main.used_percent, week.used_percent)
        } else {
            format!("{}%", main.used_percent)
        }
    }

    pub fn main_window(&self) -> Option<&Window> {
        self.windows_at(Utc::now()).next()
    }

    /// A view can outlive its snapshot. Once the main window resets, never
    /// promote a secondary limit into its place.
    pub fn windows_at(&self, now: DateTime<Utc>) -> impl Iterator<Item = &Window> {
        let current = !self.local_expired(now.into()) && !self.main_window_reset(now);
        self.windows
            .iter()
            .filter(move |window| current && !window.has_reset(now))
    }

    fn main_window_reset(&self, now: DateTime<Utc>) -> bool {
        self.windows
            .first()
            .is_some_and(|window| window.has_reset(now))
    }

    pub fn is_stale(&self) -> bool {
        let interval = if self.antigravity {
            monitor::ANTIGRAVITY_REFRESH_INTERVAL
        } else {
            monitor::REFRESH_INTERVAL
        };
        self.state == State::Unavailable
            || (self.local_account.is_none()
                && self
                    .age_minutes()
                    .is_some_and(|minutes| minutes > interval.as_secs() / 60))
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
    fn expire_resets(&mut self) {
        let now = Utc::now();
        for usage in &mut self.providers {
            if usage.main_window_reset(now) {
                usage.windows.clear();
                if usage.state == State::Ready {
                    usage.state = State::Loading;
                }
                usage.fetched_at = None;
            } else {
                usage.windows.retain(|window| !window.has_reset(now));
            }
        }
    }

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
            .get_or_init(|| decode_png(include_bytes!("../../../assets/usage/claude.png")))
            .as_ref(),
        Provider::Codex => CODEX
            .get_or_init(|| decode_png(include_bytes!("../../../assets/usage/codex.png")))
            .as_ref(),
        Provider::OpenCode => OPENCODE
            .get_or_init(|| decode_png(include_bytes!("../../../assets/usage/opencode.png")))
            .as_ref(),
        Provider::Gemini => GEMINI
            .get_or_init(|| decode_png(include_bytes!("../../../assets/usage/gemini.png")))
            .as_ref(),
        Provider::Zai => ZAI
            .get_or_init(|| decode_png(include_bytes!("../../../assets/usage/zai.png")))
            .as_ref(),
    }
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
        ..Default::default()
    }
}

fn home() -> Option<PathBuf> {
    env::var_os("USERPROFILE").map(PathBuf::from)
}

fn percent(value: &Value) -> Option<u8> {
    let number = value.as_f64()?;
    (number.is_finite() && (0.0..=100.0).contains(&number)).then(|| number.round() as u8)
}
