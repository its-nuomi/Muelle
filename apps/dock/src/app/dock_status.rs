//! Event-driven lifecycle for the Dock System Status Card (issue #314).
//!
//! Starts OS-native watchers (audio, network, privacy/settings registry,
//! Bluetooth) ONLY while `config.dock_status` is enabled, so turning it off
//! leaves zero handles, zero timers, and 0 % CPU usage. Works completely
//! autonomously whether the Menu Bar is enabled or hidden.

use std::time::{Duration, Instant};

use anyhow::Result;
use muelle_config::DockWidget;
use muelle_core::frame::DockEdge;
use muelle_shell::{
    accessories::State as AccessoryState,
    app_badges::has_unread_toasts,
    launcher,
    status::{self, AudioWatch, NetworkWatch},
    system,
    watch::RegistryWatch,
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::WindowsAndMessaging::{GetCursorPos, KillTimer, SetTimer},
};

use crate::{
    accessories, bluetooth,
    dock_status::{
        Cell, StatusAction, StatusFace, StatusSnapshot, columns, hit_test,
        volume_popup::{Context as VolumeContext, VolumePopup, VolumePopupEvent},
    },
    menu,
    menubar::{StatusMenu, accessory_readings},
    shell_work::SettingsPage,
    strings,
    weather::{Card, Key, event},
};

use super::{
    App, DOCK_ACCESSORIES_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget,
    Outside, STATUS_ACCESSORIES_CHANGED, STATUS_AUDIO_CHANGED, STATUS_BLUETOOTH_CHANGED,
    STATUS_NETWORK_CHANGED, STATUS_REGISTRY_CHANGED,
};

const CMD_SETTINGS: u32 = 1;
const CMD_HIDE: u32 = 2;
/// How long after the accessories' reader failed to try again.
const ACCESSORIES_RETRY_MS: u32 = 60_000;

#[derive(Default)]
pub(super) struct State {
    pub(super) card: Option<Card>,
    pub(super) volume_popup: Option<VolumePopup>,
    pub(super) hovering: bool,
    watchers_active: bool,
    audio: Option<AudioWatch>,
    network: Option<NetworkWatch>,
    privacy_watch: Option<RegistryWatch>,
    settings_watch: Option<RegistryWatch>,
    bluetooth: Option<bluetooth::Monitor>,
    /// Only without a menu bar, which has its own.
    accessories: Option<accessories::Monitor>,
    snapshot: StatusSnapshot,
    notifications_seen: i64,
    revision: u64,
    wheel_level: Option<(Instant, u8)>,
}

fn cursor_pos() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Plain read-only cursor query.
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

impl App {
    pub(super) fn dock_status_holds_open(&self) -> bool {
        self.dock_status.hovering || self.dock_status.volume_popup.is_some()
    }

    pub(super) fn dock_status_model(&self) -> (u64, &StatusSnapshot) {
        (self.dock_status.revision, &self.dock_status.snapshot)
    }

    /// How long the card is on a Dock at `edge` (`weather::Sizes`).
    pub(super) fn dock_status_columns(&self, edge: DockEdge) -> u8 {
        columns(&self.dock_status.snapshot, edge.is_vertical())
    }

    /// The snapshot changed: draws it, after making room if it takes more.
    fn dock_status_updated(&mut self) {
        self.dock_status.revision = self.dock_status.revision.wrapping_add(1);
        let resized = self.stage.as_ref().is_some_and(|stage| {
            stage.key.card_sizes.status_columns != self.dock_status_columns(stage.frame.edge)
        });
        if resized {
            // The run of cards changes length; a drag holds it as it was.
            self.clock.drag = None;
            if let Err(error) = self.refresh_dock() {
                muelle_shell::log::line(&format!("tarjeta de estado del dock: {error:#}"));
            }
        } else {
            self.sync_dock_status();
        }
    }

    /// Reads the accessories' charge: from the menu bar's reader if there is
    /// a bar, else from its own.
    pub(super) fn sync_dock_accessories(&mut self) {
        let wanted = self.config.dock_status && self.config.accessory_battery;
        let shown = self.dock_status_shows();
        let readings = if let Some(bar) = &mut self.menubar {
            self.dock_status.accessories = None;
            bar.share_accessories(wanted && shown)
        } else if wanted {
            if self.dock_status.accessories.is_none() {
                self.dock_status.accessories = accessories::Monitor::new(
                    self.input.0 as isize,
                    STATUS_ACCESSORIES_CHANGED,
                    shown,
                )
                .inspect_err(|error| {
                    muelle_shell::log::line(&format!("estado del dock (accesorios): {error:#}"));
                })
                .ok();
            }
            self.dock_status
                .accessories
                .as_ref()
                .map_or([None; 3], |monitor| {
                    let snapshot = monitor.snapshot();
                    if snapshot.state == AccessoryState::Unavailable {
                        // SAFETY: A one-shot timer on our own window.
                        unsafe {
                            SetTimer(
                                Some(self.input),
                                DOCK_ACCESSORIES_TIMER,
                                ACCESSORIES_RETRY_MS,
                                None,
                            );
                        }
                    }
                    accessory_readings(&snapshot)
                })
        } else {
            self.dock_status.accessories = None;
            [None; 3]
        };
        // One without a figure has nothing to say.
        let next = readings.map(|reading| {
            reading
                .filter(|_| wanted)
                .and_then(|reading| Some((reading.kind, reading.percent?)))
        });
        if self.dock_status.snapshot.accessories != next {
            self.dock_status.snapshot.accessories = next;
            self.dock_status_updated();
        }
    }

    /// Starts its reader again: it failed, or the computer slept.
    pub(super) fn restart_dock_accessories(&mut self) -> Result<()> {
        // SAFETY: A timer on our own window.
        unsafe {
            let _ = KillTimer(Some(self.input), DOCK_ACCESSORIES_TIMER);
        }
        if self.dock_status.accessories.take().is_some() {
            self.sync_dock_accessories();
        }
        Ok(())
    }

    fn dock_status_shows(&self) -> bool {
        self.dock_status.card.is_some() || self.mirrors_show(DockWidget::Status)
    }

    /// Starts or stops the Dock Status Card's event-driven OS watchers to
    /// match `config.dock_status`. Zero handles or callbacks while disabled.
    pub(super) fn sync_dock_status_watchers(&mut self) {
        let wanted = self.config.dock_status;
        if wanted == self.dock_status.watchers_active {
            if wanted {
                self.refresh_dock_status_snapshot();
            }
            return;
        }
        self.dock_status.watchers_active = wanted;
        if wanted {
            let hwnd = self.input.0 as isize;
            self.dock_status.audio = AudioWatch::new(hwnd, STATUS_AUDIO_CHANGED);
            self.dock_status.network = NetworkWatch::new(hwnd, STATUS_NETWORK_CHANGED);
            self.dock_status.privacy_watch = status::watch_privacy(hwnd, STATUS_REGISTRY_CHANGED);
            self.dock_status.settings_watch =
                status::watch_taskbar_settings(hwnd, STATUS_REGISTRY_CHANGED);
            self.dock_status.bluetooth = bluetooth::Monitor::new(hwnd, STATUS_BLUETOOTH_CHANGED)
                .inspect_err(|error| {
                    muelle_shell::log::line(&format!("estado del dock (bluetooth): {error:#}"));
                })
                .ok();
            self.refresh_dock_status_snapshot();
        } else {
            self.dock_status.audio = None;
            self.dock_status.network = None;
            self.dock_status.privacy_watch = None;
            self.dock_status.settings_watch = None;
            self.dock_status.bluetooth = None;
            self.suspend_dock_status();
        }
    }

    pub(super) fn refresh_dock_status_snapshot(&mut self) {
        if !self.config.dock_status {
            return;
        }
        let toasts = self
            .app_badges
            .as_ref()
            .map_or_else(Default::default, muelle_shell::app_badges::Watch::toasts);
        if toasts.count == 0 {
            self.dock_status.notifications_seen = 0;
        }
        let next = StatusSnapshot {
            edge: self
                .stage
                .as_ref()
                .map_or(DockEdge::Bottom, |stage| stage.frame.edge),
            network: status::network(),
            volume: self.dock_status.audio.as_mut().and_then(AudioWatch::volume),
            battery: system::battery(),
            battery_percentage: status::battery_percentage_enabled(),
            input: system::input_language(),
            bluetooth_on: self
                .dock_status
                .bluetooth
                .as_ref()
                .is_some_and(bluetooth::Monitor::is_on),
            privacy: status::privacy(),
            notifications_enabled: self.config.menu_bar_notifications,
            unread_notifications: has_unread_toasts(toasts, self.dock_status.notifications_seen),
            notifications_silenced: self.notifications_silenced(),
            volume_open: self.dock_status.volume_popup.is_some(),
            accessories: self.dock_status.snapshot.accessories,
        };
        if self.dock_status.snapshot != next {
            self.dock_status.snapshot = next;
            self.dock_status_updated();
        }
    }

    pub(super) fn dock_status_audio_changed(&mut self) -> Result<()> {
        if !self.config.dock_status {
            return Ok(());
        }
        let volume = self.dock_status.audio.as_mut().and_then(AudioWatch::volume);
        // Another output may be another headset.
        if let Some(monitor) = &self.dock_status.accessories
            && self
                .dock_status
                .audio
                .as_ref()
                .is_some_and(AudioWatch::take_default_changed)
        {
            monitor.audio_changed();
        }
        if self.dock_status.snapshot.volume != volume {
            self.dock_status.snapshot.volume = volume;
            self.dock_status_updated();
        }
        Ok(())
    }

    pub(super) fn dock_status_network_changed(&mut self) -> Result<()> {
        self.watch_dock_network();
        if !self.config.dock_status {
            return Ok(());
        }
        let network = status::network();
        if self.dock_status.snapshot.network != network {
            self.dock_status.snapshot.network = network;
            self.dock_status_updated();
        }
        Ok(())
    }

    pub(super) fn dock_status_registry_changed(&mut self) -> Result<()> {
        if let Some(watch) = &mut self.dock_status.privacy_watch {
            watch.arm();
        }
        if let Some(watch) = &mut self.dock_status.settings_watch {
            watch.arm();
        }
        if !self.config.dock_status {
            return Ok(());
        }
        let privacy = status::privacy();
        let battery_percentage = status::battery_percentage_enabled();
        if self.dock_status.snapshot.privacy != privacy
            || self.dock_status.snapshot.battery_percentage != battery_percentage
        {
            self.dock_status.snapshot.privacy = privacy;
            self.dock_status.snapshot.battery_percentage = battery_percentage;
            self.dock_status_updated();
        }
        Ok(())
    }

    pub(super) fn dock_status_bluetooth_changed(&mut self) -> Result<()> {
        if !self.config.dock_status {
            return Ok(());
        }
        let on = self
            .dock_status
            .bluetooth
            .as_ref()
            .is_some_and(bluetooth::Monitor::is_on);
        if self.dock_status.snapshot.bluetooth_on != on {
            self.dock_status.snapshot.bluetooth_on = on;
            self.dock_status_updated();
        }
        Ok(())
    }

    pub(super) fn dock_status_power_changed(&mut self) {
        if !self.config.dock_status {
            return;
        }
        let battery = system::battery();
        if self.dock_status.snapshot.battery != battery {
            self.dock_status.snapshot.battery = battery;
            self.dock_status_updated();
        }
    }

    pub(super) fn dock_status_input_changed(&mut self) {
        if !self.config.dock_status {
            return;
        }
        let input = system::input_language();
        if self.dock_status.snapshot.input != input {
            self.dock_status.snapshot.input = input;
            self.dock_status_updated();
        }
    }

    pub(super) fn sync_dock_status(&mut self) {
        let before = self.dock_status_shows();
        self.sync_main_status();
        self.sync_mirror_card(DockWidget::Status);
        let shown = self.dock_status_shows();
        if shown != before {
            // Read only while someone can see them.
            if let Some(monitor) = &self.dock_status.accessories {
                monitor.set_visible(shown);
            } else if let Some(bar) = &mut self.menubar {
                bar.share_accessories(shown && self.config.accessory_battery);
            }
        }
        // Keep the open volume popup by the speaker if the Dock moved.
        if self.dock_status.volume_popup.is_none() {
            return;
        }
        let Some(context) = self.dock_status_volume_context(None) else {
            self.dock_status.volume_popup = None;
            return;
        };
        if let Some(popup) = &mut self.dock_status.volume_popup
            && let Err(error) = popup.update_context(&self.gfx, context)
        {
            muelle_shell::log::line(&format!("popup volumen del dock: {error:#}"));
            self.dock_status.volume_popup = None;
        }
    }

    fn sync_main_status(&mut self) {
        let shown = self.config.dock_status && self.cards_allowed();
        let Some(stage) = self.stage.as_ref().filter(|_| shown) else {
            self.suspend_dock_status();
            return;
        };
        let Some(placement) = stage.places.get(DockWidget::Status) else {
            self.suspend_dock_status();
            return;
        };

        if self.dock_status.snapshot.edge != stage.frame.edge
            || self.dock_status.snapshot.notifications_enabled != self.config.menu_bar_notifications
            || self.dock_status.snapshot.volume_open != self.dock_status.volume_popup.is_some()
        {
            self.dock_status.snapshot.edge = stage.frame.edge;
            self.dock_status.snapshot.notifications_enabled = self.config.menu_bar_notifications;
            self.dock_status.snapshot.volume_open = self.dock_status.volume_popup.is_some();
            self.dock_status.revision = self.dock_status.revision.wrapping_add(1);
        }

        let key = Key {
            placement,
            screen: stage.key.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision: self.dock_status.revision,
            language: strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            style: muelle_config::WeatherStyle::Glass,
        };
        if key.visible_bounds().is_none() {
            self.suspend_dock_status();
            return;
        }

        if let Some(card) = &mut self.dock_status.card
            && card.key.same_surface(key)
        {
            if let Err(error) = card.reposition(key) {
                self.suspend_dock_status();
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("posición tarjeta de estado: {error:#}"));
            }
        } else {
            let face = StatusFace::new(&self.dock_status.snapshot);
            let result = match &mut self.dock_status.card {
                Some(card) => card.update(&self.gfx, key, &face),
                None => {
                    Card::new(&self.gfx, key, &face).map(|card| self.dock_status.card = Some(card))
                }
            };
            if let Err(error) = result {
                self.suspend_dock_status();
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("tarjeta de estado del dock: {error:#}"));
                return;
            }
            self.queue_weather_graphics_trim();
        }
    }

    pub(super) fn suspend_dock_status(&mut self) {
        let card = self.dock_status.card.take();
        let popup = self
            .popup_screen
            .is_none()
            .then(|| self.dock_status.volume_popup.take())
            .flatten();
        let released = card.is_some() || popup.is_some();
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Status);
        if released {
            self.queue_weather_graphics_trim();
        }
        if std::mem::take(&mut self.dock_status.hovering) && self.config.hides_automatically() {
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_status_after_menu(&mut self, pointer: HWND) {
        self.dock_status.hovering = self
            .dock_status
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_status_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_status.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        if let Some(popup) = &self.dock_status.volume_popup {
            popup.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    fn cell_screen_rect(&self, cell: Cell) -> Option<RECT> {
        let bounds = self.site_card(DockWidget::Status)?.key.placement.bounds;
        Some(RECT {
            left: bounds.left + cell.x.round() as i32,
            top: bounds.top + cell.y.round() as i32,
            right: bounds.left + (cell.x + cell.width).round() as i32,
            bottom: bounds.top + (cell.y + cell.height).round() as i32,
        })
    }

    fn cell_anchor(&self, cell: Cell) -> Option<(POINT, menu::Placement)> {
        let stage = self.site_stage()?;
        let r = self.cell_screen_rect(cell)?;
        let gap = (6.0 * stage.scale).round() as i32;
        let anchor = match stage.frame.edge {
            DockEdge::Bottom => POINT {
                x: (r.left + r.right) / 2,
                y: r.top - gap,
            },
            DockEdge::Left => POINT {
                x: r.right + gap,
                y: (r.top + r.bottom) / 2,
            },
            DockEdge::Right => POINT {
                x: r.left - gap,
                y: (r.top + r.bottom) / 2,
            },
        };
        Some((anchor, stage.menu_placement()))
    }

    fn dock_status_volume_context(&self, clicked: Option<Cell>) -> Option<VolumeContext> {
        let stage = self.site_stage()?;
        let card = self.site_card(DockWidget::Status)?;
        let bounds = card.key.placement.bounds;
        let anchor = if let Some(cell) = clicked {
            self.cell_screen_rect(cell)?
        } else {
            let w = (bounds.right - bounds.left) as f32;
            let h = (bounds.bottom - bounds.top) as f32;
            crate::dock_status::compute_cells(
                &self.dock_status.snapshot,
                w,
                h,
                card.key.placement.compact,
            )
            .into_iter()
            .find(|cell| cell.action == StatusAction::Sound)
            .and_then(|cell| self.cell_screen_rect(cell))
            .unwrap_or(bounds)
        };
        Some(VolumeContext {
            anchor,
            screen: stage.key.screen,
            edge: stage.frame.edge,
            scale: stage.scale,
            look: stage.key.look,
        })
    }

    fn toggle_dock_volume_popup(&mut self, cell: Cell) -> Result<()> {
        if self.dock_status.volume_popup.is_some() {
            self.close_dock_volume_popup();
            self.hide_if_unused()?;
            return Ok(());
        }
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        self.close_card_popups();
        let Some(context) = self.dock_status_volume_context(Some(cell)) else {
            return Ok(());
        };
        match VolumePopup::open(&self.gfx, context, self.dock_status.snapshot.volume) {
            Ok(popup) => {
                self.dock_status.volume_popup = Some(popup);
                self.sync_dock_status();
            }
            Err(error) => {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("abrir volumen del dock: {error:#}"));
            }
        }
        Ok(())
    }

    pub(super) fn close_dock_volume_popup(&mut self) {
        if self.dock_status.volume_popup.take().is_some() {
            self.queue_weather_graphics_trim();
            self.sync_dock_status();
        }
    }

    pub(super) fn handle_dock_status_volume_event(
        &mut self,
        hwnd: HWND,
        event: VolumePopupEvent,
    ) -> Result<()> {
        let matches = self
            .dock_status
            .volume_popup
            .as_ref()
            .is_some_and(|popup| popup.hwnd() == hwnd);
        if !matches {
            return Ok(());
        }
        let close = match &mut self.dock_status.volume_popup {
            Some(popup) => popup.handle_event(&self.gfx, event)?,
            None => false,
        };
        if close {
            self.dock_status.volume_popup = None;
            self.sync_dock_status();
            self.hide_if_unused()?;
        }
        Ok(())
    }

    fn step_volume_from_wheel(&mut self, step: i32) {
        let Some(volume) = self.dock_status.snapshot.volume else {
            return;
        };
        let now = Instant::now();
        let from = self
            .dock_status
            .wheel_level
            .filter(|(at, _)| now.saturating_duration_since(*at) < Duration::from_millis(600))
            .map_or(volume.percent, |(_, level)| level);
        let next = (i32::from(from) + step).clamp(0, 100) as u8;
        self.dock_status.wheel_level = Some((now, next));
        if let Some(audio) = &mut self.dock_status.audio {
            let _ = audio.set_percent(next);
        }
    }

    pub(super) fn dock_status_card_event(&mut self, ev: usize) -> Result<Option<Outside>> {
        let Some(card) = self.site_card(DockWidget::Status) else {
            return Ok(None);
        };
        let source = card.hwnd();
        if ev <= event::ENTER {
            self.dock_status.hovering = ev == event::ENTER;
            self.card_hover(ev == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }

        let bounds = card.key.placement.bounds;
        let compact = card.key.placement.compact;
        let look = card.key.look;
        let pt = cursor_pos();
        let local_x = (pt.x - bounds.left) as f32;
        let local_y = (pt.y - bounds.top) as f32;
        let width = (bounds.right - bounds.left) as f32;
        let height = (bounds.bottom - bounds.top) as f32;
        let hit = hit_test(
            &self.dock_status.snapshot,
            local_x,
            local_y,
            width,
            height,
            compact,
        );

        if ev == event::WHEEL_UP || ev == event::WHEEL_DOWN {
            if hit.is_some_and(|cell| cell.action == StatusAction::Sound)
                || self.dock_status.volume_popup.is_some()
            {
                let step = if ev == event::WHEEL_UP { 4 } else { -4 };
                self.step_volume_from_wheel(step);
            }
            return Ok(None);
        }

        if ev == event::CLICK {
            let Some(cell) = hit else {
                return Ok(None);
            };
            if cell.action != StatusAction::HiddenIcons {
                launcher::close_hidden_icons();
            }
            let Some((anchor, placement)) = self.cell_anchor(cell) else {
                return Ok(None);
            };
            let origin = launcher::Origin {
                hwnd: source.0 as isize,
                x: anchor.x,
                y: anchor.y,
            };
            match cell.action {
                StatusAction::Network => {
                    self.dock_status.volume_popup = None;
                    launcher::open_network_list_from(origin);
                }
                StatusAction::Sound => {
                    if self.dock_status.snapshot.volume.is_none() {
                        launcher::open_sound_from(origin);
                    } else {
                        self.toggle_dock_volume_popup(cell)?;
                    }
                }
                StatusAction::QuickSettings => {
                    self.dock_status.volume_popup = None;
                    launcher::open_quick_settings_from(origin);
                }
                StatusAction::HiddenIcons => {
                    self.dock_status.volume_popup = None;
                    launcher::toggle_hidden_icons((anchor.x, anchor.y));
                }
                StatusAction::InputLanguage => {
                    self.dock_status.volume_popup = None;
                    return Ok(Some(Outside::InputMenu {
                        gfx: self.gfx.clone(),
                        anchor,
                        look,
                        placement,
                    }));
                }
                StatusAction::Power => {
                    self.dock_status.volume_popup = None;
                    if super::status_menus::battery_has_menu() {
                        return Ok(Some(Outside::StatusMenu {
                            gfx: self.gfx.clone(),
                            anchor,
                            look,
                            kind: StatusMenu::Power,
                            placement,
                        }));
                    }
                    let _ = launcher::open_from("ms-settings:powersleep", origin);
                }
                // Where Windows lists them with their charge.
                StatusAction::Bluetooth | StatusAction::Accessory(_) => {
                    self.dock_status.volume_popup = None;
                    let _ = launcher::open_from("ms-settings:bluetooth", origin);
                }
                StatusAction::Notifications => {
                    self.dock_status.volume_popup = None;
                    if let Some(badges) = &self.app_badges {
                        self.dock_status.notifications_seen = self
                            .dock_status
                            .notifications_seen
                            .max(badges.toasts().latest_id);
                        self.refresh_dock_status_snapshot();
                    }
                    launcher::open_notifications_from(origin);
                }
                StatusAction::Microphone => {
                    self.dock_status.volume_popup = None;
                    let _ = launcher::open_from("ms-settings:privacy-microphone", origin);
                }
                StatusAction::Camera => {
                    self.dock_status.volume_popup = None;
                    let _ = launcher::open_from("ms-settings:privacy-webcam", origin);
                }
            }
            return Ok(None);
        }

        // Right-click handling: speaker opens audio devices menu, battery opens
        // power modes menu, other tiles open the card's context menu.
        self.dock_status.volume_popup = None;
        if let Some(cell) = hit
            && let Some((anchor, placement)) = self.cell_anchor(cell)
        {
            match cell.action {
                StatusAction::Sound => {
                    return Ok(Some(Outside::StatusMenu {
                        gfx: self.gfx.clone(),
                        anchor,
                        look,
                        kind: StatusMenu::Sound,
                        placement,
                    }));
                }
                StatusAction::Power if super::status_menus::battery_has_menu() => {
                    return Ok(Some(Outside::StatusMenu {
                        gfx: self.gfx.clone(),
                        anchor,
                        look,
                        kind: StatusMenu::Power,
                        placement,
                    }));
                }
                _ => {}
            }
        }

        let text = strings::text();
        let anchor = POINT {
            x: (bounds.left + bounds.right) / 2,
            y: bounds.top,
        };
        let placement = self
            .site_stage()
            .map_or(menu::Placement::Above, super::Stage::menu_placement);
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Status,
            items: vec![
                MenuItem::action(CMD_SETTINGS, text.settings),
                MenuItem::Separator,
                MenuItem::action(CMD_HIDE, text.remove_from_dock),
            ],
            anchor,
            placement,
            look,
        })))
    }

    pub(super) fn dock_status_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        Ok(match command {
            CMD_SETTINGS => Some(Outside::OpenSettings {
                page: SettingsPage::Any,
                point,
            }),
            CMD_HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockStatus".to_owned(), false.into())]),
                )?;
                self.config.dock_status = false;
                self.sync_dock_status_watchers();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }
}
