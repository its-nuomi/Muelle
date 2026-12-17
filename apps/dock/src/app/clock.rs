//! The cards at the Dock's end: the clock's lifecycle (issue #159), and
//! dragging either card along the Dock to put it before or after the other.
//! The clock wakes once a minute, on the minute, and only while it shows.
use super::{
    App, CLOCK_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside, Stage,
};
use crate::{
    menu,
    weather::{Card, Key, Placement, card_spans, cards_length, event, place_card},
};
use anyhow::Result;
use muelle_config::DockWidget;
use muelle_shell::launcher;
use windows::Win32::{
    Foundation::{HWND, POINT},
    System::SystemInformation::GetLocalTime,
    UI::WindowsAndMessaging::{GetCursorPos, KillTimer, SetTimer},
};

const DATE_SETTINGS: u32 = 1;
const HIDE: u32 = 2;

#[derive(Default)]
pub(super) struct State {
    card: Option<Card>,
    pub(super) hovering: bool,
    /// The minute the timer is set to end.
    armed: Option<u64>,
    /// The minute a card failed to draw: no retry until the next one.
    failed: Option<u64>,
    pub(super) drag: Option<CardDrag>,
}

/// A card following the pointer along the Dock.
pub(super) struct CardDrag {
    widget: DockWidget,
    /// The cards in the order they would drop in.
    order: Vec<DockWidget>,
    /// Where the card starts along the run of cards, following the pointer.
    at: f32,
    /// `at` and the pointer along the Dock when the drag began.
    from: (f32, f32),
}

/// Where the weather and the clock sit this frame, `right` being the Dock's
/// end as magnified and `slide` how far it has slid away.
pub(super) fn card_places(
    stage: &Stage,
    drag: Option<&CardDrag>,
    right: f32,
    slide: f32,
) -> (Option<Placement>, Option<Placement>) {
    let order = drag.map_or(&stage.key.widgets, |drag| &drag.order);
    let (edge, compact) = (stage.frame.edge, stage.key.weather_compact);
    let run = cards_length(order, stage.icon, edge, compact);
    let (mut weather, mut clock) = (None, None);
    for (widget, start, length) in card_spans(order, stage.icon, edge, compact) {
        let start = match drag {
            Some(drag) if drag.widget == widget => drag.at,
            _ => start,
        };
        let place = place_card(
            stage.frame,
            &stage.layout,
            stage.icon,
            right,
            slide,
            (run, start, length),
        );
        match widget {
            DockWidget::Weather => {
                weather = place.map(|place| Placement {
                    compact: place.compact || compact,
                    ..place
                })
            }
            DockWidget::Clock => clock = place,
            DockWidget::Unknown => {}
        }
    }
    (weather, clock)
}

/// The order that puts `widget`, starting `at` along the run, nearest where
/// it would land among the others.
fn order_for(
    cards: &[DockWidget],
    widget: DockWidget,
    at: f32,
    icon: f32,
    edge: muelle_core::frame::DockEdge,
    compact: bool,
) -> Vec<DockWidget> {
    let others: Vec<DockWidget> = cards.iter().copied().filter(|&w| w != widget).collect();
    (0..=others.len())
        .map(|index| {
            let mut order = others.clone();
            order.insert(index, widget);
            order
        })
        .min_by(|a, b| {
            let distance = |order: &[DockWidget]| {
                card_spans(order, icon, edge, compact)
                    .find(|&(w, _, _)| w == widget)
                    .map_or(f32::MAX, |(_, start, _)| (start - at).abs())
            };
            distance(a).total_cmp(&distance(b))
        })
        .unwrap_or_else(|| cards.to_vec())
}

/// The local time to the minute, as one number that changes every minute.
fn minute_now() -> (u64, u32) {
    // SAFETY: Plain query.
    let now = unsafe { GetLocalTime() };
    let stamp = ((u64::from(now.wYear) * 13 + u64::from(now.wMonth)) * 32 + u64::from(now.wDay))
        * 1440
        + u64::from(now.wHour) * 60
        + u64::from(now.wMinute);
    let elapsed = u32::from(now.wSecond) * 1000 + u32::from(now.wMilliseconds);
    (stamp, 60_000 - elapsed.min(59_900) + 50)
}

fn pointer() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Writes only the local point.
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

/// Order in which retained Dock cards are raised above the Dock visual/input
/// windows: always both cards, with an actively dragged card raised last so it
/// stays on top of its sibling.
fn card_raise_order(dragged: Option<DockWidget>) -> [DockWidget; 2] {
    match dragged {
        Some(DockWidget::Weather) => [DockWidget::Clock, DockWidget::Weather],
        _ => [DockWidget::Weather, DockWidget::Clock],
    }
}

impl App {
    pub(super) fn clock_holds_open(&self) -> bool {
        self.clock.hovering || self.clock.drag.is_some()
    }

    pub(super) fn raise_cards(&self) {
        let dragged = self.clock.drag.as_ref().map(|drag| drag.widget);
        for widget in card_raise_order(dragged) {
            let card = match widget {
                DockWidget::Weather => self.weather.card.as_ref(),
                DockWidget::Clock => self.clock.card.as_ref(),
                DockWidget::Unknown => None,
            };
            if let Some(card) = card {
                card.raise();
            }
        }
    }

    /// Live card windows ordered top-to-bottom for atomic Z-order placement.
    pub(super) fn card_hwnds_top_down(&self) -> Vec<HWND> {
        let dragged = self.clock.drag.as_ref().map(|drag| drag.widget);
        card_raise_order(dragged)
            .into_iter()
            .rev()
            .filter_map(|widget| match widget {
                DockWidget::Weather => self.weather.card.as_ref().map(Card::hwnd),
                DockWidget::Clock => self.clock.card.as_ref().map(Card::hwnd),
                DockWidget::Unknown => None,
            })
            .collect()
    }

    pub(super) fn refresh_clock_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.clock.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    pub(super) fn clock_resumed(&mut self) {
        self.clock.failed = None;
        self.clock.armed = None;
        self.sync_clock();
    }

    pub(super) fn sync_clock(&mut self) {
        let shown = self.config.dock_clock && self.cards_allowed();
        let Some(stage) = self.stage.as_ref().filter(|_| shown) else {
            self.suspend_clock();
            return;
        };
        let Some(placement) = stage.clock_place else {
            self.suspend_clock();
            return;
        };
        let (minute, wait) = minute_now();
        let key = Key {
            placement,
            screen: stage.key.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision: minute,
            language: crate::strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            // The clock is always on the glass.
            style: muelle_config::WeatherStyle::Glass,
        };
        if key.visible_bounds().is_none() {
            self.suspend_clock();
            return;
        }
        let result = match &mut self.clock.card {
            // Moving with the Dock: no text is formatted or drawn.
            Some(card) if card.key.same_surface(key) => card.reposition(key),
            _ if self.clock.failed == Some(minute) => return,
            Some(card) => card.update(&self.gfx, key, &crate::clock::Face::now(placement.compact)),
            None => Card::new(&self.gfx, key, &crate::clock::Face::now(placement.compact))
                .map(|card| self.clock.card = Some(card)),
        };
        if let Err(error) = result {
            self.suspend_clock();
            self.clock.failed = Some(minute);
            // Keep the minute timer armed so a transient graphics failure
            // recovers automatically on the next minute without polling.
            self.clock.armed = Some(minute);
            // SAFETY: Our own window, on its thread; the same id replaces it.
            unsafe { SetTimer(Some(self.input), CLOCK_TIMER, wait, None) };
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("tarjeta del reloj: {error:#}"));
            return;
        }
        self.clock.failed = None;
        if self.clock.armed != Some(minute) {
            self.clock.armed = Some(minute);
            self.queue_weather_graphics_trim();
            // SAFETY: Our own window, on its thread; the same id replaces it.
            unsafe { SetTimer(Some(self.input), CLOCK_TIMER, wait, None) };
        }
    }

    fn suspend_clock(&mut self) {
        let released = self.clock.card.take().is_some();
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Clock);
        if self.clock.armed.take().is_some() {
            // SAFETY: Our own window, on its thread.
            unsafe {
                let _ = KillTimer(Some(self.input), CLOCK_TIMER);
            }
        }
        if released {
            self.queue_weather_graphics_trim();
        }
        if std::mem::take(&mut self.clock.hovering) && self.config.hides_automatically() {
            // SAFETY: Our own window, on its thread.
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
    }

    pub(super) fn clock_tick(&mut self) -> Result<()> {
        self.clock.armed = None;
        self.clock.failed = None;
        // SAFETY: Our own window, on its thread.
        unsafe {
            let _ = KillTimer(Some(self.input), CLOCK_TIMER);
        }
        self.sync_clock();
        Ok(())
    }

    /// Re-arms the pointer's leave tracking after a menu held it.
    pub(super) fn clock_after_menu(&mut self, pointer: HWND) {
        self.clock.hovering = self
            .clock
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    /// A card's window told something: the clock's, or a drag of either.
    pub(super) fn card_event(&mut self, source: HWND, event: usize) -> Result<Option<Outside>> {
        let widget = if self
            .clock
            .card
            .as_ref()
            .is_some_and(|card| card.hwnd() == source)
        {
            DockWidget::Clock
        } else if self
            .weather
            .card
            .as_ref()
            .is_some_and(|card| card.hwnd() == source)
        {
            DockWidget::Weather
        } else {
            return Ok(None);
        };
        if event >= event::DRAG_START {
            self.drag_card(widget, event)?;
            return Ok(None);
        }
        if widget == DockWidget::Weather {
            return self.weather_event(source, event);
        }
        if event <= event::ENTER {
            self.clock.hovering = event == event::ENTER;
            self.card_hover(event == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        let Some(card) = &self.clock.card else {
            return Ok(None);
        };
        let r = card.key.placement.bounds;
        let anchor = POINT {
            x: (r.left + r.right) / 2,
            y: r.top,
        };
        if event == event::CLICK {
            // What the menu bar's clock opens: the calendar, or the app the
            // user chose for it. The calendar opens where Windows puts it, at
            // the corner of the screen: only the menu bar's clock, at the
            // top, brings it under itself.
            match &self.config.menu_bar_clock_target {
                Some(target)
                    if launcher::open_from(
                        target,
                        launcher::Origin {
                            hwnd: source.0 as isize,
                            x: anchor.x,
                            y: anchor.y,
                        },
                    )
                    .is_ok() => {}
                _ => launcher::open_calendar(),
            }
            return Ok(None);
        }
        let text = crate::strings::text();
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Clock,
            items: vec![
                MenuItem::Header(muelle_shell::system::long_date()),
                MenuItem::Separator,
                MenuItem::action(DATE_SETTINGS, text.date_time_settings),
                MenuItem::Separator,
                MenuItem::action(HIDE, text.hide_clock),
            ],
            anchor,
            placement: menu::Placement::Above,
            look: card.key.look,
        })))
    }

    pub(super) fn clock_command(&mut self, command: u32) -> Result<Option<Outside>> {
        Ok(match command {
            DATE_SETTINGS => Some(Outside::Open("ms-settings:dateandtime".into())),
            HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockClock".to_owned(), false.into())]),
                )?;
                self.config.dock_clock = false;
                self.sync_clock();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }

    fn drag_card(&mut self, widget: DockWidget, event: usize) -> Result<()> {
        let Some(stage) = &mut self.stage else {
            self.clock.drag = None;
            return Ok(());
        };
        let along = stage.to_dock(pointer()).0;
        let (edge, compact) = (stage.frame.edge, stage.key.weather_compact);
        match event {
            event::DRAG_START if !(self.drag.is_some() || self.drag_over || self.switching) => {
                let order = stage.key.widgets.clone();
                let Some((_, start, _)) =
                    card_spans(&order, stage.icon, edge, compact).find(|&(w, _, _)| w == widget)
                else {
                    return Ok(());
                };
                self.clock.drag = Some(CardDrag {
                    widget,
                    order,
                    at: start,
                    from: (start, along),
                });
                let card = match widget {
                    DockWidget::Clock => self.clock.card.as_ref(),
                    _ => self.weather.card.as_ref(),
                };
                if let Some(card) = card {
                    card.raise();
                }
            }
            event::DRAG_MOVE => {
                let Some(drag) = self
                    .clock
                    .drag
                    .as_mut()
                    .filter(|drag| drag.widget == widget)
                else {
                    return Ok(());
                };
                let length = crate::weather::card_spans(&[widget], stage.icon, edge, compact)
                    .next()
                    .map_or(0.0, |(_, _, length)| length);
                let room = (cards_length(&drag.order, stage.icon, edge, compact) - length).max(0.0);
                drag.at = (drag.from.0 + along - drag.from.1).clamp(0.0, room);
                drag.order = order_for(&drag.order, widget, drag.at, stage.icon, edge, compact);
            }
            event::DROP => {
                let Some(drag) = self.clock.drag.take() else {
                    return Ok(());
                };
                if drag.order != stage.key.widgets {
                    // Hidden cards keep their place after the shown ones.
                    let mut saved = drag.order.clone();
                    for &w in self.config.dock_widget_order.iter().chain(&DockWidget::ALL) {
                        if w != DockWidget::Unknown && !saved.contains(&w) {
                            saved.push(w);
                        }
                    }
                    // The same cards fill the same run: the stage stands.
                    stage.key.widgets = drag.order;
                    self.config.dock_widget_order = saved.clone();
                    if let Err(error) = muelle_config::update_preferences(
                        &muelle_config::default_path(),
                        serde_json::Map::from_iter([(
                            "dockWidgetOrder".to_owned(),
                            serde_json::to_value(&saved)?,
                        )]),
                    ) {
                        muelle_shell::log::line(&format!("orden de las tarjetas: {error:#}"));
                    }
                }
            }
            event::DRAG_CANCEL => self.clock.drag = None,
            _ => return Ok(()),
        }
        self.render()
    }
}

#[cfg(test)]
mod tests {
    use super::{card_raise_order, order_for};
    use muelle_config::DockWidget::{Clock, Weather};
    use muelle_core::frame::DockEdge;

    #[test]
    fn card_raise_order_always_raises_both_and_keeps_dragged_card_on_top() {
        assert_eq!(card_raise_order(None), [Weather, Clock]);
        assert_eq!(card_raise_order(Some(Clock)), [Weather, Clock]);
        assert_eq!(card_raise_order(Some(Weather)), [Clock, Weather]);
    }

    #[test]
    fn a_dragged_card_lands_on_the_side_it_is_dropped_on() {
        let icon = 48.0;
        for edge in [DockEdge::Bottom, DockEdge::Left] {
            let cards = [Weather, Clock];
            // Pulled to the very start, the clock goes first; barely moved,
            // it stays; the weather pulled to the end goes last.
            assert_eq!(
                order_for(&cards, Clock, 0.0, icon, edge, false),
                [Clock, Weather]
            );
            let clock_start = crate::weather::card_spans(&cards, icon, edge, false)
                .nth(1)
                .map_or(0.0, |(_, start, _)| start);
            assert_eq!(
                order_for(&cards, Clock, clock_start - 4.0, icon, edge, false),
                [Weather, Clock]
            );
            assert_eq!(
                order_for(&[Clock, Weather], Weather, 0.0, icon, edge, false),
                [Weather, Clock]
            );
            let end = crate::weather::cards_length(&cards, icon, edge, false);
            assert_eq!(
                order_for(&cards, Weather, end, icon, edge, false),
                [Clock, Weather]
            );
        }
    }
}
