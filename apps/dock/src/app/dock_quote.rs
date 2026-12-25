//! The user's phrase in the Dock (issue #320): its card, and the menu it
//! shares with the menu bar's. It wakes only when the phrase is to change,
//! and only while a card shows.

use anyhow::Result;
use muelle_config::{DockWidget, QuoteChange};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

use super::{
    App, DOCK_QUOTE_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside,
    status_menus::SETTINGS,
};
use crate::{
    dock_quote::QuoteFace,
    menu,
    quote::{self, Quotes},
    shell_work::SettingsPage,
    strings,
    weather::{Card, Key, event},
};

const HIDE: u32 = 390;
/// The first phrase's command; the others follow it.
pub(super) const QUOTE: u32 = 400;

#[derive(Default)]
pub(super) struct State {
    pub(super) card: Option<Card>,
    pub(super) hovering: bool,
    text: String,
    revision: u64,
    /// What the timer was set for.
    armed: Option<QuoteChange>,
}

/// The phrases, the one that shows checked, then where to edit them.
pub(super) fn menu_items(quotes: &Quotes) -> Vec<MenuItem> {
    let current = quotes.current();
    let mut items: Vec<_> = quotes
        .list
        .iter()
        .enumerate()
        .map(|(index, quote)| MenuItem::Action {
            command: QUOTE + index as u32,
            label: quote.replace('&', "&&"),
            checked: index == current,
            enabled: true,
            icon: None,
        })
        .collect();
    items.push(MenuItem::Separator);
    items.push(MenuItem::action(SETTINGS, strings::text().edit_quotes));
    items
}

impl App {
    pub(super) fn dock_quote_model(&self) -> (u64, &str) {
        (self.dock_quote.revision, &self.dock_quote.text)
    }

    pub(super) fn sync_dock_quote(&mut self) {
        if self.quote_card_on() {
            // The time left to concentrate takes the phrase's place.
            let text = self
                .focus_label()
                .or_else(|| quote::showing(&self.config).map(str::to_owned))
                .unwrap_or_default();
            if self.dock_quote.text != text {
                self.dock_quote.text = text;
                self.dock_quote.revision = self.dock_quote.revision.wrapping_add(1);
            }
        }
        self.sync_main_quote();
        self.sync_mirror_card(DockWidget::Quote);
        self.arm_dock_quote();
    }

    fn quote_card_on(&self) -> bool {
        self.config.dock_quote || self.focus_needs_card()
    }

    /// Wakes when the phrase is to change, while one shows.
    fn arm_dock_quote(&mut self) {
        let shows = self.dock_quote.card.is_some() || self.mirrors_show(DockWidget::Quote);
        let wanted = (shows && self.config.quotes.len() > 1)
            .then_some(self.config.quote_change)
            .filter(|&change| change != QuoteChange::Never);
        if self.dock_quote.armed == wanted {
            return;
        }
        self.dock_quote.armed = wanted;
        // SAFETY: Our own window, on its thread; the same id replaces an
        // earlier timer.
        unsafe {
            match quote::time_left(&self.config).filter(|_| wanted.is_some()) {
                Some(wait) => {
                    SetTimer(Some(self.input), DOCK_QUOTE_TIMER, wait, None);
                }
                None => {
                    let _ = KillTimer(Some(self.input), DOCK_QUOTE_TIMER);
                }
            }
        }
    }

    /// The phrase's time is up, or the computer woke or changed its clock.
    pub(super) fn dock_quote_tick(&mut self) -> Result<()> {
        self.dock_quote.armed = None;
        self.sync_dock_quote();
        Ok(())
    }

    fn sync_main_quote(&mut self) {
        let shown = self.quote_card_on() && self.cards_allowed();
        let key = self
            .stage
            .as_ref()
            .filter(|_| shown)
            .and_then(|stage| {
                Some(Key {
                    placement: stage.places.get(DockWidget::Quote)?,
                    screen: stage.key.screen,
                    look: stage.key.look,
                    scale: stage.scale,
                    revision: self.dock_quote.revision,
                    language: strings::language(),
                    temperature_unit: self.config.weather_temperature_unit,
                    style: muelle_config::WeatherStyle::Glass,
                })
            })
            .filter(|key| key.visible_bounds().is_some());
        let Some(key) = key else {
            self.suspend_dock_quote();
            return;
        };
        let state = &mut self.dock_quote;
        let face = QuoteFace(&state.text);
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
            self.suspend_dock_quote();
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("tarjeta de la frase: {error:#}"));
            return;
        }
        if !moved {
            self.queue_weather_graphics_trim();
        }
    }

    fn suspend_dock_quote(&mut self) {
        if self.dock_quote.card.take().is_some() {
            self.queue_weather_graphics_trim();
        }
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Quote);
        if std::mem::take(&mut self.dock_quote.hovering) && self.config.hides_automatically() {
            // SAFETY: A one-shot timer on our own window.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_quote_after_menu(&mut self, pointer: HWND) {
        self.dock_quote.hovering = self
            .dock_quote
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_quote_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_quote.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    /// Either click opens the phrases, as in the menu bar.
    pub(super) fn dock_quote_card_event(&mut self, ev: usize) -> Result<Option<Outside>> {
        if ev <= event::ENTER {
            self.dock_quote.hovering = ev == event::ENTER;
            self.card_hover(ev == event::ENTER)?;
            return Ok(None);
        }
        if !matches!(ev, event::CLICK | event::MENU)
            || self.drag.is_some()
            || self.drag_over
            || self.switching
        {
            return Ok(None);
        }
        let Some(context) = self.popup_context(DockWidget::Quote) else {
            return Ok(None);
        };
        let mut items = if self.focus.is_some() {
            self.focus_items()
        } else {
            menu_items(&Quotes::new(&self.config))
        };
        if self.config.dock_quote {
            items.extend([
                MenuItem::Separator,
                MenuItem::action(HIDE, strings::text().remove_from_dock),
            ]);
        }
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Quote,
            items,
            anchor: POINT {
                x: (context.anchor.left + context.anchor.right) / 2,
                y: context.anchor.top,
            },
            placement: self
                .site_stage()
                .map_or(menu::Placement::Above, super::Stage::menu_placement),
            look: context.look,
        })))
    }

    pub(super) fn dock_quote_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        match command {
            SETTINGS => {
                return Ok(Some(Outside::OpenSettings {
                    page: SettingsPage::Dock,
                    point,
                }));
            }
            HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockQuote".to_owned(), false.into())]),
                )?;
                self.config.dock_quote = false;
                self.sync_dock_quote();
                self.refresh_dock()?;
                self.hide_if_unused()?;
            }
            command if command >= QUOTE => {
                self.choose_quote(&Quotes::new(&self.config), command)?;
            }
            _ => {}
        }
        Ok(None)
    }

    /// Shows the phrase picked in either menu, in both places, and keeps it.
    pub(super) fn choose_quote(&mut self, quotes: &Quotes, command: u32) -> Result<()> {
        let offset = quotes.offset_for(command.saturating_sub(QUOTE) as usize);
        self.config.quote_offset = offset;
        if let Some(bar) = &mut self.menubar {
            bar.set_quotes(&self.gfx, Quotes::in_menu_bar(&self.config))?;
        }
        self.sync_dock_quote();
        let patch = serde_json::Map::from_iter([("quoteOffset".to_owned(), offset.into())]);
        muelle_config::update_preferences(&muelle_config::default_path(), patch)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quote_that_shows_is_checked_and_editing_comes_last() {
        let items = menu_items(&Quotes::new(&muelle_config::Config {
            quotes: vec!["Rest & go".into(), "Small steps".into()],
            quote_offset: 1,
            ..muelle_config::Config::default()
        }));
        let commands: Vec<_> = items
            .iter()
            .map(|item| match item {
                MenuItem::Action {
                    command, checked, ..
                } => (*command, *checked),
                _ => (0, false),
            })
            .collect();
        assert_eq!(
            commands,
            [
                (QUOTE, false),
                (QUOTE + 1, true),
                (0, false),
                (SETTINGS, false)
            ]
        );
        assert!(matches!(&items[0], MenuItem::Action { label, .. } if label == "Rest && go"));
    }
}
