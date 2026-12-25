//! The usage monitor, shared by the menu bar and the Dock's usage card, and
//! that card's life (issue #314).
//!
//! One `usage::Monitor` serves both, so showing the usage twice asks the
//! providers once. With neither shown there is no monitor and nothing runs.

use std::rc::Rc;

use anyhow::Result;
use muelle_config::DockWidget;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WindowFromPoint},
};

use crate::{
    dock_usage::{
        Model, UsageFace,
        popup::{Context, Outcome, PopupEvent, Reading, UsagePopup},
    },
    menu,
    shell_work::SettingsPage,
    strings,
    usage::Monitor,
    weather::{Card, Key, event},
};

use super::{
    App, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside, USAGE_CHANGED,
    USAGE_TIMER, dock_media::cursor_pos,
};

const CMD_REFRESH: u32 = 1;
const CMD_SETTINGS: u32 = 2;
const CMD_HIDE: u32 = 3;
/// How often to look for AIs opened or closed while the card may show. The
/// providers themselves are asked every five minutes at most (`Monitor`).
const LOOK_MS: u32 = 60_000;

#[derive(Default)]
pub(super) struct State {
    pub(super) monitor: Option<Rc<Monitor>>,
    /// What the card shows; none while no AI has anything to show.
    model: Option<Model>,
    /// Counts the changes of `model`, for the card's `Key`.
    revision: u64,
    pub(super) card: Option<Card>,
    pub(super) popup: Option<UsagePopup>,
    hovering: bool,
    looking: bool,
}

impl App {
    pub(super) fn dock_usage_holds_open(&self) -> bool {
        self.dock_usage.hovering || self.dock_usage.popup.is_some()
    }

    /// Whether the card has anything to show; without it, no space is kept.
    pub(super) fn dock_usage_active(&self) -> bool {
        self.config.dock_usage && self.dock_usage.model.is_some()
    }

    /// Starts or stops the one monitor, by whether the bar or the Dock needs it.
    pub(super) fn sync_usage_monitor(&mut self) {
        let wanted = (self.config.menu_bar && self.config.ai_usage) || self.config.dock_usage;
        if !wanted {
            self.dock_usage.monitor = None;
        } else if self.dock_usage.monitor.is_none() {
            self.dock_usage.monitor =
                Some(Rc::new(Monitor::new(self.input.0 as isize, USAGE_CHANGED)));
        }
        if !self.config.dock_usage {
            self.dock_usage.model = None;
            self.suspend_dock_usage();
        }
    }

    /// The monitor has news: for the bar, and for the Dock's card.
    pub(super) fn usage_changed(&mut self) -> Result<()> {
        if let Some(bar) = &mut self.menubar
            && let Err(error) = bar.tick(&self.gfx)
        {
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("barra superior (uso de IA): {error:#}"));
        }
        self.take_bar_cue();
        self.update_dock_usage()
    }

    /// Reads the monitor again, which looks for running AIs and asks the
    /// providers when it is time to, both off this thread.
    pub(super) fn update_dock_usage(&mut self) -> Result<()> {
        if !self.config.dock_usage || !self.cards_awake() {
            return Ok(());
        }
        let Some(monitor) = self.dock_usage.monitor.clone() else {
            return Ok(());
        };
        let active = monitor.active_providers();
        if active.any() {
            monitor.refresh(false);
        } else {
            monitor.mark_inactive();
        }
        let usage = monitor.snapshot();
        let moment = self.usage_moment(&usage, &active);
        let model = Model::new(&usage, active, chrono::Utc::now());
        let appeared = model.is_some() != self.dock_usage.model.is_some();
        if model != self.dock_usage.model {
            self.dock_usage.model = model;
            self.dock_usage.revision = self.dock_usage.revision.wrapping_add(1);
        }
        if appeared {
            // The run of cards changes length; a drag holds it as it was.
            self.clock.drag = None;
            self.refresh_dock()?;
        } else {
            self.sync_dock_usage();
        }
        if let Some(act) = moment {
            self.perform_over_card(DockWidget::Usage, act);
        }
        Ok(())
    }

    /// Draws, moves or removes the card, as the Dock is now.
    pub(super) fn sync_dock_usage(&mut self) {
        self.look_for_ais(self.cards_awake() && self.config.dock_usage);
        self.sync_main_usage();
        self.sync_mirror_card(DockWidget::Usage);
        self.sync_dock_usage_popup();
    }

    pub(super) fn dock_usage_model(&self) -> Option<(u64, &Model)> {
        let state = &self.dock_usage;
        Some((state.revision, state.model.as_ref()?))
    }

    fn sync_main_usage(&mut self) {
        let allowed = self.cards_allowed();
        let key = self
            .stage
            .as_ref()
            .filter(|_| allowed && self.config.dock_usage)
            .and_then(|stage| {
                Some(Key {
                    placement: stage.places.get(DockWidget::Usage)?,
                    screen: stage.key.screen,
                    look: stage.key.look,
                    scale: stage.scale,
                    revision: self.dock_usage.revision,
                    language: strings::language(),
                    temperature_unit: self.config.weather_temperature_unit,
                    style: muelle_config::WeatherStyle::Glass,
                })
            })
            .filter(|key| key.visible_bounds().is_some());
        let state = &mut self.dock_usage;
        let (Some(key), Some(model)) = (key, &state.model) else {
            self.suspend_dock_usage();
            return;
        };
        let face = UsageFace(model);
        let moved = state
            .card
            .as_ref()
            .is_some_and(|card| card.key.same_surface(key));
        let result = match &mut state.card {
            Some(card) if moved => card.reposition(key),
            Some(card) => card.update(&self.gfx, key, &face),
            None => Card::new(&self.gfx, key, &face).map(|card| state.card = Some(card)),
        };
        if let Err(error) = result {
            self.suspend_dock_usage();
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("tarjeta de uso de IA: {error:#}"));
            return;
        }
        if !moved {
            self.queue_weather_graphics_trim();
        }
    }

    fn sync_dock_usage_popup(&mut self) {
        if self.dock_usage.popup.is_none() {
            return;
        }
        let (Some(context), Some(reading)) =
            (self.dock_usage_popup_context(), self.dock_usage_reading())
        else {
            return self.close_dock_usage_popup();
        };
        if self.menu_open || self.drag.is_some() || self.drag_over {
            return self.close_dock_usage_popup();
        }
        if let Some(popup) = &mut self.dock_usage.popup
            && let Err(error) = popup.update(&self.gfx, context, &reading)
        {
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("panel de uso de IA: {error:#}"));
            self.close_dock_usage_popup();
        }
    }

    /// Keeps the minute's timer only while the card may show, and looks right
    /// away when it may again: the Dock may have been hidden for hours.
    fn look_for_ais(&mut self, wanted: bool) {
        if self.dock_usage.looking == wanted {
            return;
        }
        self.dock_usage.looking = wanted;
        // SAFETY: Our own window, on its thread.
        unsafe {
            if wanted {
                SetTimer(Some(self.input), USAGE_TIMER, LOOK_MS, None);
                // Posted: this runs while the Dock is being drawn.
                let _ = PostMessageW(Some(self.input), USAGE_CHANGED, WPARAM(0), LPARAM(0));
            } else {
                let _ = KillTimer(Some(self.input), USAGE_TIMER);
            }
        }
    }

    fn suspend_dock_usage(&mut self) {
        // Both go: the popup hangs from the card, unless another display's.
        let card = self.dock_usage.card.take();
        let popup = self
            .popup_screen
            .is_none()
            .then(|| self.dock_usage.popup.take())
            .flatten();
        if card.is_some() || popup.is_some() {
            self.queue_weather_graphics_trim();
        }
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Usage);
        if std::mem::take(&mut self.dock_usage.hovering) {
            self.hide_dock_later();
        }
    }

    fn hide_dock_later(&self) {
        if self.config.hides_automatically() {
            // SAFETY: A one-shot timer on our own window.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_usage_after_menu(&mut self, pointer: HWND) {
        self.dock_usage.hovering = self
            .dock_usage
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_usage_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_usage.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        if let Some(popup) = &self.dock_usage.popup {
            popup.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    fn dock_usage_popup_context(&self) -> Option<Context> {
        let stage = self.site_stage()?;
        Some(Context {
            anchor: self.site_card(DockWidget::Usage)?.key.placement.bounds,
            screen: stage.key.screen,
            edge: stage.frame.edge,
            scale: stage.scale,
            look: stage.key.look,
            dark: self.config.menu_bar_island_dark_popups,
        })
    }

    fn dock_usage_reading(&self) -> Option<Reading> {
        let monitor = self.dock_usage.monitor.as_ref()?;
        let usage = monitor.snapshot();
        let active = usage.visible_providers(monitor.active_providers());
        active.any().then(|| Reading {
            active,
            usage,
            refreshing: monitor.is_refreshing(),
        })
    }

    fn toggle_dock_usage_popup(&mut self) -> Result<()> {
        if self.dock_usage.popup.is_some() {
            self.close_dock_usage_popup();
            return self.render();
        }
        let (Some(context), Some(reading)) =
            (self.dock_usage_popup_context(), self.dock_usage_reading())
        else {
            return Ok(());
        };
        // As the weather's popup does: nothing else open, the Dock at rest.
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        self.close_card_popups();
        self.suspend_companion();
        self.on_mouse_leave()?;
        self.hovering = false;
        self.hovered = None;
        self.amount.target = 0.0;
        match UsagePopup::open(&self.gfx, context, reading) {
            Ok(popup) => self.dock_usage.popup = Some(popup),
            Err(error) => {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("abrir panel de uso de IA: {error:#}"));
            }
        }
        self.render()
    }

    /// Closes the popup, if open, and lets an auto-hiding Dock leave again.
    pub(super) fn close_dock_usage_popup(&mut self) {
        if self.dock_usage.popup.take().is_none() {
            return;
        }
        self.queue_weather_graphics_trim();
        // SAFETY: Reads the window under the pointer.
        let pointer = unsafe { WindowFromPoint(cursor_pos()) };
        self.dock_usage_after_menu(pointer);
        self.hide_dock_later();
    }

    pub(super) fn handle_dock_usage_popup_event(
        &mut self,
        hwnd: HWND,
        event: PopupEvent,
    ) -> Result<()> {
        let Some(popup) = self
            .dock_usage
            .popup
            .as_mut()
            .filter(|popup| popup.hwnd() == hwnd)
        else {
            return Ok(());
        };
        match popup.handle_event(event)? {
            Outcome::Stay => Ok(()),
            Outcome::Refresh => {
                self.ask_providers();
                Ok(())
            }
            Outcome::Close => {
                self.close_dock_usage_popup();
                self.render()
            }
        }
    }

    /// Asks now, whenever they were last asked; the answer comes as
    /// `USAGE_CHANGED`.
    fn ask_providers(&mut self) {
        if let Some(monitor) = &self.dock_usage.monitor {
            monitor.refresh(true);
        }
        // "Updating…" in the open panel.
        self.sync_dock_usage_popup();
    }

    /// The card's window told something other than a drag.
    pub(super) fn dock_usage_card_event(&mut self, ev: usize) -> Result<Option<Outside>> {
        let Some(card) = self.site_card(DockWidget::Usage) else {
            return Ok(None);
        };
        let (bounds, look) = (card.key.placement.bounds, card.key.look);
        if ev <= event::ENTER {
            self.dock_usage.hovering = ev == event::ENTER;
            self.card_hover(ev == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        if ev == event::CLICK {
            self.toggle_dock_usage_popup()?;
            return Ok(None);
        }
        self.close_dock_usage_popup();
        let text = strings::text();
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Usage,
            items: vec![
                MenuItem::Header(text.usage_title.to_owned()),
                MenuItem::Separator,
                MenuItem::action(CMD_REFRESH, text.usage_refresh),
                MenuItem::action(CMD_SETTINGS, text.settings),
                MenuItem::Separator,
                MenuItem::action(CMD_HIDE, text.island_hide_usage),
            ],
            anchor: POINT {
                x: (bounds.left + bounds.right) / 2,
                y: bounds.top,
            },
            placement: self
                .site_stage()
                .map_or(menu::Placement::Above, super::Stage::menu_placement),
            look,
        })))
    }

    pub(super) fn dock_usage_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        match command {
            CMD_REFRESH => self.ask_providers(),
            CMD_SETTINGS => {
                return Ok(Some(Outside::OpenSettings {
                    page: SettingsPage::Any,
                    point,
                }));
            }
            CMD_HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockUsage".to_owned(), false.into())]),
                )?;
                self.config.dock_usage = false;
                self.sync_usage_monitor();
                self.refresh_dock()?;
                self.hide_if_unused()?;
            }
            _ => {}
        }
        Ok(None)
    }
}
