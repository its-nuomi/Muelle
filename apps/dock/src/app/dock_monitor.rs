//! Lifecycle, zero-idle sampling, and menu actions for the Dock System
//! Monitor Card (issue #314).
//!
//! Sampling runs only while `config.dock_monitor` is enabled and the card is
//! actually on screen. Hiding the Dock, locking the session, or entering
//! fullscreen drops the `Sampler` and kills the timer for 0 % idle cost.

use anyhow::Result;
use muelle_config::DockWidget;
use muelle_core::frame::DockEdge;
use muelle_shell::monitor::Sampler;
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

use crate::{
    dock_monitor::{MonitorFace, MonitorModel},
    menu,
    shell_work::SettingsPage,
    strings,
    weather::{Card, Key, event},
};

use super::{
    App, DOCK_MONITOR_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside,
};

const CMD_TASK_MANAGER: u32 = 1;
const CMD_SETTINGS: u32 = 2;
const CMD_HIDE: u32 = 3;

/// Short delay before the second sample so CPU % and network throughput appear
/// promptly after the card opens (matches the menu bar's monitor).
const FIRST_SAMPLE_MS: u32 = 500;
/// Regular sampling cadence while visible on screen.
const SAMPLE_EVERY_MS: u32 = 2_000;

#[derive(Default)]
pub(super) struct State {
    pub(super) card: Option<Card>,
    pub(super) hovering: bool,
    sampler: Option<Sampler>,
    model: MonitorModel,
    revision: u64,
    timer_armed: bool,
}

impl App {
    pub(super) fn dock_monitor_holds_open(&self) -> bool {
        self.dock_monitor.hovering
    }

    pub(super) fn sync_dock_monitor(&mut self) {
        self.sync_main_monitor();
        self.sync_mirror_card(DockWidget::Monitor);
        if self.mirrors_show(DockWidget::Monitor) {
            self.start_monitor_sampler();
        }
    }

    pub(super) fn dock_monitor_model(&self) -> (u64, &MonitorModel) {
        (self.dock_monitor.revision, &self.dock_monitor.model)
    }

    /// Starts reading, only once a card shows.
    fn start_monitor_sampler(&mut self) {
        if self.dock_monitor.sampler.is_some() {
            return;
        }
        let mut sampler = Sampler::default();
        let next = MonitorModel::from_reading(sampler.sample(), strings::language());
        self.dock_monitor.sampler = Some(sampler);
        if self.dock_monitor.model != next {
            self.dock_monitor.model = next;
            self.dock_monitor.revision = self.dock_monitor.revision.wrapping_add(1);
        }
        self.dock_monitor.timer_armed = true;
        // SAFETY: Our own window, on its owning UI thread.
        unsafe {
            SetTimer(Some(self.input), DOCK_MONITOR_TIMER, FIRST_SAMPLE_MS, None);
        }
    }

    fn sync_main_monitor(&mut self) {
        let shown = self.config.dock_system_monitor && self.cards_allowed();
        let Some(stage) = self.stage.as_ref().filter(|_| shown) else {
            self.suspend_dock_monitor();
            return;
        };
        let Some(placement) = stage.places.get(DockWidget::Monitor) else {
            self.suspend_dock_monitor();
            return;
        };

        let key = Key {
            placement,
            screen: stage.key.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision: self.dock_monitor.revision,
            language: strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            style: muelle_config::WeatherStyle::Glass,
        };
        if key.visible_bounds().is_none() {
            self.suspend_dock_monitor();
            return;
        }

        // Start sampling only once we know the card will be visible on screen.
        self.start_monitor_sampler();

        let key = Key {
            revision: self.dock_monitor.revision,
            ..key
        };

        if let Some(card) = &mut self.dock_monitor.card
            && card.key.same_surface(key)
        {
            if let Err(error) = card.reposition(key) {
                self.suspend_dock_monitor();
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("posición monitor del dock: {error:#}"));
            }
            return;
        }

        let face = MonitorFace(&self.dock_monitor.model);
        let result = match &mut self.dock_monitor.card {
            Some(card) => card.update(&self.gfx, key, &face),
            None => {
                Card::new(&self.gfx, key, &face).map(|card| self.dock_monitor.card = Some(card))
            }
        };
        if let Err(error) = result {
            self.suspend_dock_monitor();
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("tarjeta monitor del dock: {error:#}"));
            return;
        }
        self.queue_weather_graphics_trim();
    }

    pub(super) fn dock_monitor_tick(&mut self) -> Result<()> {
        if !self.config.dock_system_monitor
            || !self.cards_awake()
            || (self.dock_monitor.card.is_none() && !self.mirrors_show(DockWidget::Monitor))
        {
            self.dock_monitor.sampler = None;
            self.suspend_dock_monitor();
            return Ok(());
        }
        let Some(sampler) = &mut self.dock_monitor.sampler else {
            self.suspend_dock_monitor();
            return Ok(());
        };
        let reading = sampler.sample();
        // SAFETY: Our own window, on its owning UI thread.
        unsafe {
            SetTimer(Some(self.input), DOCK_MONITOR_TIMER, SAMPLE_EVERY_MS, None);
        }
        let next = MonitorModel::from_reading(reading, strings::language());
        if self.dock_monitor.model != next {
            self.dock_monitor.model = next;
            self.dock_monitor.revision = self.dock_monitor.revision.wrapping_add(1);
            self.sync_dock_monitor();
        }
        Ok(())
    }

    pub(super) fn suspend_dock_monitor(&mut self) {
        let released = self.dock_monitor.card.take().is_some();
        // Another display's card may still be reading.
        let reading = self.mirrors_show(DockWidget::Monitor);
        if !reading {
            self.dock_monitor.sampler = None;
        }
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Monitor);
        if !reading && std::mem::take(&mut self.dock_monitor.timer_armed) {
            // SAFETY: Our own window, on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(self.input), DOCK_MONITOR_TIMER);
            }
        }
        if released {
            self.queue_weather_graphics_trim();
        }
        if std::mem::take(&mut self.dock_monitor.hovering) && self.config.hides_automatically() {
            // SAFETY: Our own window, on its owning UI thread.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_monitor_after_menu(&mut self, pointer: HWND) {
        self.dock_monitor.hovering = self
            .dock_monitor
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_monitor_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_monitor.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    pub(super) fn dock_monitor_card_event(&mut self, event: usize) -> Result<Option<Outside>> {
        if event == event::WHEEL_UP || event == event::WHEEL_DOWN {
            return Ok(None);
        }
        if event <= event::ENTER {
            self.dock_monitor.hovering = event == event::ENTER;
            self.card_hover(event == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        if event == event::CLICK {
            return Ok(Some(Outside::Open("taskmgr.exe".into())));
        }
        let Some(card) = self.site_card(DockWidget::Monitor) else {
            return Ok(None);
        };
        let r = card.key.placement.bounds;
        let edge = self
            .site_stage()
            .map_or(DockEdge::Bottom, |stage| stage.frame.edge);
        let (anchor, placement) = match edge {
            DockEdge::Bottom => (
                POINT {
                    x: (r.left + r.right) / 2,
                    y: r.top,
                },
                menu::Placement::Above,
            ),
            DockEdge::Left => (
                POINT {
                    x: r.right,
                    y: (r.top + r.bottom) / 2,
                },
                menu::Placement::Right,
            ),
            DockEdge::Right => (
                POINT {
                    x: r.left,
                    y: (r.top + r.bottom) / 2,
                },
                menu::Placement::Left,
            ),
        };
        let text = strings::text();
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Monitor,
            items: vec![
                MenuItem::Header(self.dock_monitor.model.summary_header()),
                MenuItem::Separator,
                MenuItem::action(CMD_TASK_MANAGER, text.task_manager),
                MenuItem::action(CMD_SETTINGS, text.settings),
                MenuItem::Separator,
                MenuItem::action(CMD_HIDE, text.remove_from_dock),
            ],
            anchor,
            placement,
            look: card.key.look,
        })))
    }

    pub(super) fn dock_monitor_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        Ok(match command {
            CMD_TASK_MANAGER => Some(Outside::Open("taskmgr.exe".into())),
            CMD_SETTINGS => Some(Outside::OpenSettings {
                page: SettingsPage::Any,
                point,
            }),
            CMD_HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockSystemMonitor".to_owned(), false.into())]),
                )?;
                self.config.dock_system_monitor = false;
                self.suspend_dock_monitor();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }
}
