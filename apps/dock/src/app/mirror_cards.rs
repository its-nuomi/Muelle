//! The cards on the other displays' Docks, painted from what the main Dock's
//! already know, and which Dock the pointer is using: its cards' popups and
//! menus open there. Dragging a card to another place is the main Dock's.

use anyhow::Result;
use muelle_config::{DockWidget, WeatherStyle};
use muelle_core::frame::DockEdge;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::SetTimer,
};

use super::{App, HIDE_DELAY_MS, HIDE_TIMER, Stage, mirrors::DockMirror};
use crate::{
    dock_media::{MediaFace, ProgressSlot},
    dock_monitor::MonitorFace,
    dock_popup::Context,
    dock_quote::QuoteFace,
    dock_shelf::{DropZone, ShelfFace},
    dock_status::StatusFace,
    dock_usage::UsageFace,
    strings,
    weather::{Card, Face, Key, Sizes, event},
};

pub(super) struct MirrorCard {
    pub(super) widget: DockWidget,
    // Before the card whose window it is registered on.
    _zone: Option<DropZone>,
    pub(super) card: Card,
    progress: Option<ProgressSlot>,
}

impl App {
    /// The cards that are on and have something to show, on every Dock.
    pub(super) fn shown_widgets(&self) -> Vec<DockWidget> {
        let mut shown = self.config.dock_widgets_showing(|widget| match widget {
            DockWidget::Media => self.dock_media_active(),
            DockWidget::Usage => self.dock_usage_active(),
            _ => true,
        });
        // The time left to concentrate, where the phrase would be.
        if self.focus_needs_card() && !shown.contains(&DockWidget::Quote) {
            shown.push(DockWidget::Quote);
        }
        shown
    }

    pub(super) fn card_sizes(&self, edge: DockEdge) -> Sizes {
        Sizes {
            weather_compact: self.config.weather_compact,
            tight: 0,
            status_columns: if self.config.dock_status {
                self.dock_status_columns(edge)
            } else {
                0
            },
        }
    }

    fn mirror_allows_cards(&self, mirror: &DockMirror) -> bool {
        self.cards_unlocked() && !mirror.fullscreen && mirror.slide.value < 1.0
    }

    /// Whether the cards may show on any Dock.
    pub(super) fn cards_awake(&self) -> bool {
        self.cards_allowed()
            || self
                .dock_mirrors
                .iter()
                .any(|mirror| self.mirror_allows_cards(mirror))
    }

    /// Whether another display's Dock shows `widget`.
    pub(super) fn mirrors_show(&self, widget: DockWidget) -> bool {
        self.mirror_cards().any(|card| card.widget == widget)
    }

    fn mirror_cards(&self) -> impl Iterator<Item = &MirrorCard> {
        self.dock_mirrors.iter().flat_map(|mirror| &mirror.cards)
    }

    /// The playing track's progress bars there.
    pub(super) fn mirror_progress(&self) -> impl Iterator<Item = &ProgressSlot> {
        self.mirror_cards()
            .filter_map(|card| card.progress.as_ref())
    }

    fn mirror_key(&self, mirror: &DockMirror, widget: DockWidget) -> Option<Key> {
        let stage = mirror.stage.as_ref()?;
        if !self.mirror_allows_cards(mirror) {
            return None;
        }
        let revision = match widget {
            DockWidget::Weather => self.weather_revision(),
            DockWidget::Clock => super::clock::minute_now().0,
            DockWidget::Media => self.dock_media_track()?.0,
            DockWidget::Usage => self.dock_usage_model()?.0,
            DockWidget::Monitor => self.dock_monitor_model().0,
            DockWidget::Shelf => self.dock_shelf_model().0,
            DockWidget::Quote => self.dock_quote_model().0,
            DockWidget::Status => self.dock_status_model().0,
            DockWidget::Unknown => return None,
        };
        let key = Key {
            placement: stage.places.get(widget)?,
            screen: mirror.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision,
            language: strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            style: if widget == DockWidget::Weather {
                self.config.weather_style
            } else {
                WeatherStyle::Glass
            },
        };
        key.visible_bounds().map(|_| key)
    }

    /// Runs `draw` with what `widget` shows now, and hands back the media
    /// card's progress bar.
    fn with_face(
        &self,
        widget: DockWidget,
        key: Key,
        edge: DockEdge,
        draw: impl FnOnce(&dyn Face) -> Result<()>,
    ) -> Result<Option<ProgressSlot>> {
        match widget {
            DockWidget::Weather => draw(&self.weather_model(key))?,
            DockWidget::Clock => draw(&crate::clock::Face::now(key.placement.compact))?,
            DockWidget::Media => {
                if let Some((_, track)) = self.dock_media_track() {
                    let face = MediaFace::new(track);
                    draw(&face)?;
                    return Ok(face.take_progress_slot());
                }
            }
            DockWidget::Usage => {
                if let Some((_, model)) = self.dock_usage_model() {
                    draw(&UsageFace(model))?;
                }
            }
            DockWidget::Monitor => draw(&MonitorFace(self.dock_monitor_model().1))?,
            DockWidget::Shelf => draw(&ShelfFace(self.dock_shelf_model().1))?,
            DockWidget::Quote => draw(&QuoteFace(self.dock_quote_model().1))?,
            DockWidget::Status => {
                let mut snapshot = self.dock_status_model().1.clone();
                snapshot.edge = edge;
                snapshot.volume_open &= self.popup_screen == Some(key.screen);
                draw(&StatusFace::new(&snapshot))?;
            }
            DockWidget::Unknown => {}
        }
        Ok(None)
    }

    /// Draws, moves or removes `widget`'s card on every other display.
    pub(super) fn sync_mirror_card(&mut self, widget: DockWidget) {
        for index in 0..self.dock_mirrors.len() {
            let mirror = &self.dock_mirrors[index];
            let key = self.mirror_key(mirror, widget);
            let edge = mirror
                .stage
                .as_ref()
                .map_or(DockEdge::Bottom, |stage| stage.frame.edge);
            let at = mirror.cards.iter().position(|card| card.widget == widget);
            let Some(key) = key else {
                if let Some(at) = at {
                    self.dock_mirrors[index].cards.remove(at);
                    self.queue_weather_graphics_trim();
                }
                continue;
            };
            if let Some(at) = at
                && self.dock_mirrors[index].cards[at]
                    .card
                    .key
                    .same_surface(key)
            {
                if let Err(error) = self.dock_mirrors[index].cards[at].card.reposition(key) {
                    self.drop_mirror_card(index, at, &error);
                }
                continue;
            }
            // Out of the list while it is drawn from the rest of the app.
            let mut card = at.map(|at| self.dock_mirrors[index].cards.remove(at).card);
            let drawn = self.with_face(widget, key, edge, |face| match &mut card {
                Some(card) => card.update(&self.gfx, key, face),
                None => {
                    card = Some(Card::new(&self.gfx, key, face)?);
                    Ok(())
                }
            });
            match (drawn, card) {
                (Ok(progress), Some(card)) => {
                    let zone = (widget == DockWidget::Shelf)
                        .then(|| DropZone::new(card.hwnd()))
                        .flatten();
                    self.dock_mirrors[index].cards.push(MirrorCard {
                        widget,
                        _zone: zone,
                        card,
                        progress,
                    });
                    self.queue_weather_graphics_trim();
                }
                (Err(error), _) => {
                    crate::recovery::graphics_error(&error);
                    muelle_shell::log::line(&format!("tarjeta en otra pantalla: {error:#}"));
                }
                (Ok(_), None) => {}
            }
        }
    }

    fn drop_mirror_card(&mut self, index: usize, at: usize, error: &anyhow::Error) {
        self.dock_mirrors[index].cards.remove(at);
        crate::recovery::graphics_error(error);
        muelle_shell::log::line(&format!("tarjeta en otra pantalla: {error:#}"));
    }

    /// Every card there, after those Docks were drawn or moved.
    pub(super) fn sync_mirror_cards(&mut self) {
        let before = self.mirror_cards().count();
        for widget in DockWidget::ALL {
            self.sync_mirror_card(widget);
        }
        if self.mirror_cards().count() != before {
            // What feeds them starts and stops with them.
            self.sync_weather();
        }
    }

    pub(super) fn mirror_cards_after_menu(&mut self, pointer: HWND) {
        for mirror in &mut self.dock_mirrors {
            let mut over = false;
            for card in &mirror.cards {
                over |= card.card.track_after_menu(pointer == card.card.hwnd());
            }
            mirror.card_hover = over;
        }
    }

    /// The Dock whose cards' popups and menus are in use.
    pub(super) fn site_stage(&self) -> Option<&Stage> {
        match self.popup_screen {
            None => self.stage.as_ref(),
            Some(screen) => self.site_mirror(screen)?.stage.as_ref(),
        }
    }

    pub(super) fn site_card(&self, widget: DockWidget) -> Option<&Card> {
        match self.popup_screen {
            None => self.main_card(widget),
            Some(screen) => self
                .site_mirror(screen)?
                .cards
                .iter()
                .find(|card| card.widget == widget)
                .map(|card| &card.card),
        }
    }

    fn site_mirror(&self, screen: RECT) -> Option<&DockMirror> {
        self.dock_mirrors
            .iter()
            .find(|mirror| mirror.screen == screen)
    }

    /// Where a popup of `widget`'s card opens.
    pub(super) fn popup_context(&self, widget: DockWidget) -> Option<Context> {
        let stage = self.site_stage()?;
        Some(Context {
            anchor: self.site_card(widget)?.key.placement.bounds,
            screen: stage.key.screen,
            edge: stage.frame.edge,
            scale: stage.scale,
            look: stage.key.look,
            dark: self.config.menu_bar_island_dark_popups,
        })
    }

    /// The Dock whose shelf card is `window`: the outer `None` is no card,
    /// the inner one the main Dock (`popup_screen`).
    pub(super) fn shelf_card_site(&self, window: isize) -> Option<Option<RECT>> {
        let is = |card: &Card| card.hwnd().0 as isize == window;
        if self.main_card(DockWidget::Shelf).is_some_and(is) {
            return Some(None);
        }
        self.dock_mirrors
            .iter()
            .find(|mirror| {
                mirror
                    .cards
                    .iter()
                    .any(|card| card.widget == DockWidget::Shelf && is(&card.card))
            })
            .map(|mirror| Some(mirror.screen))
    }

    /// Which card `source` is, making its Dock the one in use. None when
    /// there is nothing more to do with the event.
    pub(super) fn route_card(&mut self, source: HWND, event: usize) -> Option<DockWidget> {
        let main = DockWidget::ALL.into_iter().find(|&widget| {
            self.main_card(widget)
                .is_some_and(|card| card.hwnd() == source)
        });
        if let Some(widget) = main {
            return self.use_site(None, event).then_some(widget);
        }
        let (index, widget) =
            self.dock_mirrors
                .iter()
                .enumerate()
                .find_map(|(index, mirror)| {
                    let card = mirror
                        .cards
                        .iter()
                        .find(|card| card.card.hwnd() == source)?;
                    Some((index, card.widget))
                })?;
        if event <= event::ENTER {
            self.hover_mirror_card(index, event == event::ENTER);
            return None;
        }
        if (event::DRAG_START..=event::DRAG_CANCEL).contains(&event) {
            return None;
        }
        let screen = self.dock_mirrors[index].screen;
        self.use_site(Some(screen), event).then_some(widget)
    }

    fn use_site(&mut self, screen: Option<RECT>, event: usize) -> bool {
        if self.popup_screen == screen {
            return true;
        }
        if self.card_popup_open() {
            match event {
                event::CLICK | event::MENU => self.close_card_popups(),
                event::WHEEL_UP | event::WHEEL_DOWN => return false,
                _ => return true,
            }
        }
        self.popup_screen = screen;
        true
    }

    fn hover_mirror_card(&mut self, index: usize, entered: bool) {
        let mirror = &mut self.dock_mirrors[index];
        mirror.card_hover = entered;
        if entered {
            // It can take the pointer while its Dock is still sliding.
            mirror.slide.target = 0.0;
            self.last_frame = std::time::Instant::now();
        } else if self.config.hides_automatically() {
            // SAFETY: Timer on the main Dock's window, whose expiry decides
            // every Dock's hiding (`hide_if_unused`).
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn card_popup_open(&self) -> bool {
        self.weather.popup.is_some()
            || self.dock_media.popup.is_some()
            || self.dock_usage.popup.is_some()
            || self.dock_shelf.popup.is_some()
            || self.dock_status.volume_popup.is_some()
            || self.postcards.shown.is_some()
    }

    /// Only one card's popup is open at a time.
    pub(super) fn close_card_popups(&mut self) {
        if self.weather.popup.is_some() {
            self.close_weather_popup();
        }
        self.close_dock_media_popup();
        self.close_dock_usage_popup();
        self.close_dock_shelf_popup();
        self.close_dock_volume_popup();
        self.close_postcard();
    }
}
