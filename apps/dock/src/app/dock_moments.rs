//! What the menu bar tells and the Dock tells without it: the mascot's
//! reactions to the network and to the AI plans' limits, and Claude Code's
//! notices.

use std::time::{Duration, Instant};

use anyhow::Result;
use muelle_config::DockWidget;
use muelle_shell::status::{self, Network, NetworkWatch};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

use super::{App, DOCK_NETWORK_TIMER, DOCK_NOTICE_TIMER, STATUS_NETWORK_CHANGED};
use crate::{
    claude,
    dock_notice::NoticePopup,
    dock_popup::Context,
    mascot::{Act, Place},
    menubar::{OFFLINE_GRACE, island, notice::POLL_MS},
    usage::{ActiveProviders, Snapshot},
};

#[derive(Default)]
pub(super) struct State {
    /// The last figures, to see which line the next ones cross.
    usage: Option<Snapshot>,
    /// Only without the status card, which has its own.
    network: Option<NetworkWatch>,
    online: Option<bool>,
    offline_since: Option<Instant>,
    offline_told: bool,
    pub(super) notice: Option<NoticePopup>,
}

impl App {
    /// Starts or stops what has to be told here, as the settings are now.
    pub(super) fn sync_dock_moments(&mut self) {
        let told = self.tells_network();
        if told && !self.config.dock_status {
            if self.dock_moments.network.is_none() {
                self.dock_moments.network =
                    NetworkWatch::new(self.input.0 as isize, STATUS_NETWORK_CHANGED);
            }
        } else {
            self.dock_moments.network = None;
        }
        if told {
            self.watch_dock_network();
        } else {
            self.forget_dock_network();
        }
        self.show_claude_notice();
    }

    fn tells_network(&self) -> bool {
        self.config.mascot && !self.config.menu_bar
    }

    fn forget_dock_network(&mut self) {
        let state = &mut self.dock_moments;
        state.online = None;
        state.offline_told = false;
        if state.offline_since.take().is_some() {
            // SAFETY: A timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.input), DOCK_NETWORK_TIMER);
            }
        }
    }

    /// The network gone for a few seconds, or back after that, as the bar's
    /// `watch_network`: brief drops say nothing.
    pub(super) fn watch_dock_network(&mut self) {
        if !self.tells_network() {
            return;
        }
        let online = !matches!(status::network(), Network::Offline | Network::Airplane);
        let state = &mut self.dock_moments;
        let before = state.online.replace(online);
        if online {
            let told = std::mem::take(&mut state.offline_told);
            if state.offline_since.take().is_some() {
                // SAFETY: A timer on our own window.
                unsafe {
                    let _ = KillTimer(Some(self.input), DOCK_NETWORK_TIMER);
                }
            }
            if told {
                self.perform_over_card(DockWidget::Status, Act::Online);
            }
        } else if before == Some(true) {
            state.offline_since = Some(Instant::now());
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(
                    Some(self.input),
                    DOCK_NETWORK_TIMER,
                    OFFLINE_GRACE.as_millis() as u32,
                    None,
                );
            }
        } else if !state.offline_told
            && state
                .offline_since
                .is_some_and(|since| since.elapsed() + Duration::from_millis(250) >= OFFLINE_GRACE)
        {
            state.offline_told = true;
            // SAFETY: A timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.input), DOCK_NETWORK_TIMER);
            }
            self.perform_over_card(DockWidget::Status, Act::Offline);
        }
    }

    /// The line an AI plan just crossed, unless the bar tells it.
    pub(super) fn usage_moment(
        &mut self,
        usage: &Snapshot,
        active: &ActiveProviders,
    ) -> Option<Act> {
        let before = self.dock_moments.usage.replace(usage.clone())?;
        if self.config.menu_bar && self.config.ai_usage {
            return None;
        }
        island::usage_moment(&before, usage, active).map(|(_, act)| act)
    }

    /// The mascot acts on the Dock's rim over `widget`'s card, or along the
    /// whole Dock without it.
    pub(super) fn perform_over_card(&mut self, widget: DockWidget, act: Act) {
        if !self.can_perform() {
            return;
        }
        if let Some(place) = self.rim_over_card(widget).or_else(|| self.dock_edge()) {
            self.perform(act, place);
        }
    }

    fn rim_over_card(&self, widget: DockWidget) -> Option<Place> {
        let stage = self.stage.as_ref()?;
        let bounds = stage.places.get(widget)?.bounds;
        let along = |x, y| stage.to_dock(POINT { x, y }).0;
        let (a, b) = (
            along(bounds.left, bounds.top),
            along(bounds.right, bounds.bottom),
        );
        // Room for the mascot over the narrow cards of a side Dock.
        let (middle, half) = ((a + b) / 2.0, ((a - b).abs() / 2.0).max(stage.icon * 1.5));
        self.rim(middle - half, middle + half)
    }

    /// Shows, replaces or closes Claude Code's notice over the Dock. With a
    /// menu bar, that one shows it.
    pub(super) fn show_claude_notice(&mut self) {
        let next = (self.menubar.is_none() && self.config.claude_notices())
            .then(|| claude::next(!self.fullscreen))
            .flatten();
        let Some((notice, context)) = next.zip(self.notice_context()) else {
            if self.dock_moments.notice.take().is_some() {
                // SAFETY: A timer on our own window.
                unsafe {
                    let _ = KillTimer(Some(self.input), DOCK_NOTICE_TIMER);
                }
                self.queue_weather_graphics_trim();
            }
            return;
        };
        let result = match &mut self.dock_moments.notice {
            Some(shown) => shown.update(&self.gfx, context, notice),
            None => NoticePopup::open(&self.gfx, context, notice).map(|shown| {
                self.dock_moments.notice = Some(shown);
                // SAFETY: A timer on our own window, ended with the notice.
                unsafe {
                    SetTimer(Some(self.input), DOCK_NOTICE_TIMER, POLL_MS, None);
                }
            }),
        };
        if let Err(error) = result {
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("aviso de Claude Code en el dock: {error:#}"));
        }
    }

    /// Over the usage card, or over the middle of the Dock while it is away.
    fn notice_context(&self) -> Option<Context> {
        let stage = self.stage.as_ref()?;
        Some(Context {
            anchor: self
                .main_card(DockWidget::Usage)
                .map_or(stage.rest_zone, |card| card.key.placement.bounds),
            screen: stage.key.screen,
            edge: stage.frame.edge,
            scale: stage.scale,
            look: stage.key.look,
            dark: self.config.menu_bar_island_dark_popups,
        })
    }

    pub(super) fn handle_dock_notice_event(&mut self, hwnd: HWND, x: f32, y: f32) -> Result<()> {
        let pressed = self
            .dock_moments
            .notice
            .as_ref()
            .filter(|shown| shown.hwnd() == hwnd)
            .and_then(|shown| shown.pressed(x, y).cloned());
        if let Some(notice) = pressed {
            claude::open(&notice);
            self.show_claude_notice();
        }
        Ok(())
    }
}
