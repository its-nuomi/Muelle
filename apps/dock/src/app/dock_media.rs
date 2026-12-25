//! Shared media watcher and Dock Media Card lifecycle (issue #314).
//!
//! One `Arc<media::Watch>` serves both the Menu Bar's music island (when the
//! bar is enabled) and the Dock Media Card (whether the bar is on or off).
//! When neither is enabled, no watcher thread or GSMTC subscription runs.

use std::{sync::Arc, time::Instant};

use anyhow::Result;
use muelle_config::DockWidget;
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{GetCursorPos, KillTimer, SetTimer, WindowFromPoint},
};

use crate::{
    dock_media::{
        CardHit, MediaFace, ProgressSlot, hit_test,
        popup::{Context as PopupContext, MediaPopup, PopupEvent},
    },
    media::{self, Control as MediaControl, Track},
    menu,
    menubar::{TRACK_GAP, island::track_title},
    shell_work::SettingsPage,
    strings,
    weather::{Card, Key, event},
};

use super::{
    App, HIDE_DELAY_MS, HIDE_TIMER, MEDIA_CHANGED, MEDIA_GAP_TIMER, MEDIA_PROGRESS_TIMER, MenuItem,
    MenuRequest, MenuTarget, Outside,
};

const CMD_SETTINGS: u32 = 1;
const CMD_HIDE: u32 = 2;

#[derive(Default)]
pub(super) struct State {
    pub(super) watch: Option<Arc<media::Watch>>,
    local_configured: Option<(bool, Option<String>)>,
    last_track: Option<Track>,
    track_gone_since: Option<Instant>,
    pub(super) card: Option<Card>,
    progress_slot: Option<ProgressSlot>,
    pub(super) popup: Option<MediaPopup>,
    pub(super) hovering: bool,
    progress_timer: bool,
    revision: u64,
    drawn_track: Option<Track>,
}

pub(super) fn cursor_pos() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Plain read-only cursor query.
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

impl App {
    pub(super) fn dock_media_holds_open(&self) -> bool {
        self.dock_media.hovering || self.dock_media.popup.is_some()
    }

    /// Starts or stops the single shared `media::Watch` based on whether either
    /// the Menu Bar's music island or the Dock Media Card is enabled, and syncs
    /// local-music configuration without duplicating watchers.
    pub(super) fn sync_media_watch(&mut self) {
        let menu_wants = self.config.menu_bar && self.config.menu_bar_music;
        let dock_wants = self.config.dock_music;
        let wants = menu_wants || dock_wants;

        if wants && self.dock_media.watch.is_none() {
            self.dock_media.watch = media::Watch::start(self.input, MEDIA_CHANGED).map(Arc::new);
            self.dock_media.local_configured = None;
        } else if !wants && self.dock_media.watch.is_some() {
            self.dock_media.watch = None;
            self.dock_media.local_configured = None;
            self.dock_media.last_track = None;
            self.dock_media.track_gone_since = None;
            self.dock_media.drawn_track = None;
            self.suspend_dock_media();
            unsafe {
                let _ = KillTimer(Some(self.input), MEDIA_GAP_TIMER);
            }
        }

        if let Some(watch) = &self.dock_media.watch {
            let desired_local = (
                self.config.menu_bar_local_music,
                self.config.menu_bar_music_folder.clone(),
            );
            if self.dock_media.local_configured.as_ref() != Some(&desired_local) {
                watch.set_local_music(desired_local.0, desired_local.1.clone());
                self.dock_media.local_configured = Some(desired_local);
            }
            if dock_wants {
                if self.dock_media.last_track.is_none() {
                    self.dock_media.last_track = watch.snapshot();
                    if self.dock_media.last_track.is_some() {
                        self.dock_media.revision = self.dock_media.revision.wrapping_add(1);
                    }
                }
            } else if self.dock_media.card.is_some()
                || self.dock_media.popup.is_some()
                || self.dock_media.last_track.is_some()
            {
                self.dock_media.last_track = None;
                self.dock_media.track_gone_since = None;
                self.suspend_dock_media();
                unsafe {
                    let _ = KillTimer(Some(self.input), MEDIA_GAP_TIMER);
                }
            }
        }

        if let Some(bar) = &mut self.menubar {
            let bar_watch = menu_wants.then(|| self.dock_media.watch.clone()).flatten();
            if let Err(error) = bar.set_media_watch(&self.gfx, bar_watch) {
                muelle_shell::log::line(&format!("barra superior (multimedia): {error:#}"));
            }
            if let Err(error) = bar.set_local_music_state(
                &self.gfx,
                self.config.menu_bar_local_music,
                self.config.menu_bar_music_folder.as_deref(),
            ) {
                muelle_shell::log::line(&format!("barra superior (música local): {error:#}"));
            }
        }
    }

    pub(super) fn pause_local_music(&self) {
        if let Some(watch) = &self.dock_media.watch {
            watch.pause_local();
        }
    }

    pub(super) fn save_local_music(&self) {
        if let Some(watch) = &self.dock_media.watch {
            watch.save_local();
        }
    }

    pub(super) fn stop_local_music(&self) {
        if let Some(watch) = &self.dock_media.watch {
            watch.stop_local();
        }
    }

    pub(super) fn resume_local_music(&self) {
        if self.config.menu_bar_local_music
            && let Some(watch) = &self.dock_media.watch
            && watch.library().songs.is_empty()
        {
            watch.refresh_library();
        }
    }

    /// Reads the current track for the Dock Media Card, preserving the previous
    /// track across brief inter-track gaps (`TRACK_GAP`) so switching songs
    /// never flickers the Dock width.
    fn current_dock_track(&mut self) -> Option<Track> {
        if !self.config.dock_music {
            self.dock_media.last_track = None;
            self.dock_media.track_gone_since = None;
            return None;
        }
        let live = self
            .dock_media
            .watch
            .as_deref()
            .and_then(media::Watch::snapshot);
        if let Some(track) = live {
            if self.dock_media.track_gone_since.take().is_some() {
                unsafe {
                    let _ = KillTimer(Some(self.input), MEDIA_GAP_TIMER);
                }
            }
            self.dock_media.last_track = Some(track.clone());
            return Some(track);
        }
        if let Some(last) = self.dock_media.last_track.clone()
            && self.dock_media.watch.is_some()
        {
            let since = *self
                .dock_media
                .track_gone_since
                .get_or_insert_with(Instant::now);
            if let Some(left) = TRACK_GAP
                .checked_sub(since.elapsed())
                .filter(|left| !left.is_zero())
            {
                unsafe {
                    SetTimer(
                        Some(self.input),
                        MEDIA_GAP_TIMER,
                        left.as_millis() as u32 + 1,
                        None,
                    );
                }
                return Some(last);
            }
        }
        if self.dock_media.track_gone_since.take().is_some() {
            unsafe {
                let _ = KillTimer(Some(self.input), MEDIA_GAP_TIMER);
            }
        }
        self.dock_media.last_track = None;
        None
    }

    /// Whether the Dock Media Card currently has a track to display (auto-hides
    /// when nothing is playing unless local music keeps an idle player active).
    pub(super) fn dock_media_active(&self) -> bool {
        self.config.dock_music && self.dock_media.last_track.is_some()
    }

    /// Shared notification handler when `media::Watch` posts `MEDIA_CHANGED`
    /// (or when `MEDIA_GAP_TIMER` expires). Updates both the Menu Bar and the
    /// Dock Media Card / Popup cleanly.
    pub(super) fn media_changed(&mut self) -> Result<()> {
        if let Some(bar) = &mut self.menubar
            && let Err(error) = bar.media_changed(&self.gfx)
        {
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("barra superior (media): {error:#}"));
        }

        let was_active = self.dock_media_active();
        let track = self.current_dock_track();
        let is_active = track.is_some();

        if let Some(track) = &track {
            let content_changed = self
                .dock_media
                .drawn_track
                .as_ref()
                .is_none_or(|drawn| !drawn.same_content(track));
            if content_changed {
                self.dock_media.revision = self.dock_media.revision.wrapping_add(1);
            } else if let Some(timeline) = track.timeline {
                let now = Instant::now();
                for slot in self
                    .dock_media
                    .progress_slot
                    .iter()
                    .chain(self.mirror_progress())
                {
                    let _ = slot.update(timeline, now);
                }
            }
            if let Some(popup) = &mut self.dock_media.popup
                && let Err(error) = popup.update_track(&self.gfx, track.clone())
            {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("popup multimedia del dock: {error:#}"));
                self.dock_media.popup = None;
            }
        } else {
            self.close_dock_media_popup();
        }

        if was_active != is_active {
            // Card appeared or vanished: recompose the Dock width/slot run. A
            // drag holds the run as it was, so it ends here.
            self.clock.drag = None;
            self.refresh_dock()?;
        } else if is_active {
            self.sync_dock_media();
        }
        Ok(())
    }

    pub(super) fn sync_dock_media(&mut self) {
        self.sync_main_media();
        self.sync_mirror_card(DockWidget::Media);
        if self.menu_open || self.drag.is_some() || self.drag_over {
            self.close_dock_media_popup();
        }
        // Keep the open popup aligned with its card, theme and monitor.
        if self.dock_media.popup.is_some() {
            match self.dock_media_popup_context() {
                Some(context) => {
                    if let Some(popup) = &mut self.dock_media.popup
                        && let Err(error) = popup.update_context(&self.gfx, context)
                    {
                        muelle_shell::log::line(&format!("actualizar popup multimedia: {error:#}"));
                        self.dock_media.popup = None;
                    }
                }
                None => self.close_dock_media_popup(),
            }
        }
        self.sync_dock_media_progress();
    }

    pub(super) fn dock_media_track(&self) -> Option<(u64, &Track)> {
        let state = &self.dock_media;
        Some((state.revision, state.last_track.as_ref()?))
    }

    fn sync_main_media(&mut self) {
        let shown = self.dock_media_active() && self.cards_allowed();
        let Some(stage) = self.stage.as_ref().filter(|_| shown) else {
            self.suspend_dock_media();
            return;
        };
        let Some(placement) = stage.places.get(DockWidget::Media) else {
            self.suspend_dock_media();
            return;
        };
        let Some(track) = self.dock_media.last_track.clone() else {
            self.suspend_dock_media();
            return;
        };

        let key = Key {
            placement,
            screen: stage.key.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision: self.dock_media.revision,
            language: strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            style: muelle_config::WeatherStyle::Glass,
        };
        if key.visible_bounds().is_none() {
            self.suspend_dock_media();
            return;
        }

        if let Some(card) = &mut self.dock_media.card
            && card.key.same_surface(key)
        {
            if let Err(error) = card.reposition(key) {
                self.suspend_dock_media();
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("posición tarjeta multimedia: {error:#}"));
            }
        } else {
            let face = MediaFace::new(&track);
            let result = match &mut self.dock_media.card {
                Some(card) => card.update(&self.gfx, key, &face),
                None => {
                    Card::new(&self.gfx, key, &face).map(|card| self.dock_media.card = Some(card))
                }
            };
            if let Err(error) = result {
                self.suspend_dock_media();
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("tarjeta multimedia del dock: {error:#}"));
                return;
            }
            self.dock_media.progress_slot = face.take_progress_slot();
            self.dock_media.drawn_track = Some(track.clone());
            self.queue_weather_graphics_trim();
        }
    }

    fn sync_dock_media_progress(&mut self) {
        let shown = self.dock_media.card.is_some() || self.mirrors_show(DockWidget::Media);
        let visible = shown || self.dock_media.popup.is_some();
        if let Some(watch) = &self.dock_media.watch {
            watch.show_progress_for(media::PROGRESS_DOCK, visible);
        }
        let ticking = shown
            && (self.dock_media.progress_slot.is_some() || self.mirror_progress().next().is_some())
            && self
                .dock_media
                .last_track
                .as_ref()
                .and_then(|track| track.timeline)
                .is_some_and(|timeline| timeline.advancing(Instant::now()));
        if ticking != self.dock_media.progress_timer {
            unsafe {
                self.dock_media.progress_timer = if ticking {
                    SetTimer(Some(self.input), MEDIA_PROGRESS_TIMER, 1000, None) != 0
                } else {
                    let _ = KillTimer(Some(self.input), MEDIA_PROGRESS_TIMER);
                    false
                };
            }
        }
    }

    pub(super) fn dock_media_progress_tick(&mut self) -> Result<()> {
        if let Some(timeline) = self
            .dock_media
            .last_track
            .as_ref()
            .and_then(|track| track.timeline)
        {
            let now = Instant::now();
            for slot in self
                .dock_media
                .progress_slot
                .iter()
                .chain(self.mirror_progress())
            {
                let _ = slot.update(timeline, now);
            }
        }
        self.sync_dock_media_progress();
        Ok(())
    }

    pub(super) fn suspend_dock_media(&mut self) {
        // Both go: the popup hangs from the card.
        let card = self.dock_media.card.take();
        let popup = self
            .popup_screen
            .is_none()
            .then(|| self.dock_media.popup.take())
            .flatten();
        let released = card.is_some() || popup.is_some();
        drop((popup, card));
        self.dock_media.progress_slot = None;
        self.dock_media.drawn_track = None;
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Media);
        if self.dock_media.progress_timer {
            self.dock_media.progress_timer = false;
            unsafe {
                let _ = KillTimer(Some(self.input), MEDIA_PROGRESS_TIMER);
            }
        }
        if let Some(watch) = &self.dock_media.watch {
            watch.show_progress_for(media::PROGRESS_DOCK, false);
        }
        if released {
            self.queue_weather_graphics_trim();
        }
        if std::mem::take(&mut self.dock_media.hovering) && self.config.hides_automatically() {
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_media_after_menu(&mut self, pointer: HWND) {
        self.dock_media.hovering = self
            .dock_media
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_media_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_media.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        if let Some(popup) = &self.dock_media.popup {
            popup.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    fn dock_media_popup_context(&self) -> Option<PopupContext> {
        let stage = self.site_stage()?;
        let card = self.site_card(DockWidget::Media)?;
        Some(PopupContext {
            anchor: card.key.placement.bounds,
            screen: stage.key.screen,
            edge: stage.frame.edge,
            scale: stage.scale,
            look: stage.key.look,
            player_style: self.config.menu_bar_player_style,
            dark_popup: self.config.menu_bar_island_dark_popups,
            local_music_enabled: self.config.menu_bar_local_music,
        })
    }

    fn toggle_dock_media_popup(&mut self) -> Result<()> {
        if self.dock_media.popup.is_some() {
            self.close_dock_media_popup();
            return self.render();
        }
        let Some(context) = self.dock_media_popup_context() else {
            return Ok(());
        };
        let Some(watch) = self.dock_media.watch.clone() else {
            return Ok(());
        };
        let Some(track) = self.dock_media.last_track.clone() else {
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
        match MediaPopup::open(&self.gfx, context, watch, track) {
            Ok(popup) => {
                self.dock_media.popup = Some(popup);
                self.sync_dock_media_progress();
            }
            Err(error) => {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("abrir popup multimedia del dock: {error:#}"));
            }
        }
        self.render()
    }

    /// Closes the popup, if open, and lets an auto-hiding Dock leave again.
    pub(super) fn close_dock_media_popup(&mut self) {
        if self.dock_media.popup.take().is_none() {
            return;
        }
        self.queue_weather_graphics_trim();
        self.sync_dock_media_progress();
        // SAFETY: Reads the window under the pointer.
        let pointer = unsafe { WindowFromPoint(cursor_pos()) };
        self.dock_media_after_menu(pointer);
        if self.config.hides_automatically() {
            // SAFETY: A one-shot timer on our own window.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn handle_dock_media_popup_event(
        &mut self,
        hwnd: HWND,
        event: PopupEvent,
    ) -> Result<()> {
        let matches = self
            .dock_media
            .popup
            .as_ref()
            .is_some_and(|popup| popup.hwnd() == hwnd);
        if !matches {
            return Ok(());
        }
        let close = match &mut self.dock_media.popup {
            Some(popup) => popup.handle_event(&self.gfx, event)?,
            None => false,
        };
        if close {
            self.close_dock_media_popup();
            return self.render();
        }
        Ok(())
    }

    pub(super) fn dock_media_card_event(&mut self, ev: usize) -> Result<Option<Outside>> {
        let Some(card) = self.site_card(DockWidget::Media) else {
            return Ok(None);
        };
        if ev <= event::ENTER {
            self.dock_media.hovering = ev == event::ENTER;
            self.card_hover(ev == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        let bounds = card.key.placement.bounds;
        let compact = card.key.placement.compact;
        let look = card.key.look;

        if ev == event::CLICK {
            let pt = cursor_pos();
            let local_x = (pt.x - bounds.left) as f32;
            let local_y = (pt.y - bounds.top) as f32;
            let width = (bounds.right - bounds.left) as f32;
            let height = (bounds.bottom - bounds.top) as f32;
            match hit_test(local_x, local_y, width, height, compact) {
                CardHit::PlayPause => {
                    if let Some(watch) = &self.dock_media.watch
                        && let Some(track) = &self.dock_media.last_track
                        && track.toggle
                    {
                        watch.send(track, MediaControl::PlayPause);
                    }
                    return Ok(None);
                }
                CardHit::Previous => {
                    if let Some(watch) = &self.dock_media.watch
                        && let Some(track) = &self.dock_media.last_track
                        && track.previous
                    {
                        watch.send(track, MediaControl::Previous);
                    }
                    return Ok(None);
                }
                CardHit::Next => {
                    if let Some(watch) = &self.dock_media.watch
                        && let Some(track) = &self.dock_media.last_track
                        && track.next
                    {
                        watch.send(track, MediaControl::Next);
                    }
                    return Ok(None);
                }
                CardHit::Body => {
                    self.toggle_dock_media_popup()?;
                    return Ok(None);
                }
            }
        }

        // Right-click context menu on the Dock Media Card.
        self.dock_media.popup = None;
        let text = strings::text();
        let header = self
            .dock_media
            .last_track
            .as_ref()
            .map(|track| track_title(track).to_owned())
            .unwrap_or_else(|| text.media_title.to_owned());
        let anchor = POINT {
            x: (bounds.left + bounds.right) / 2,
            y: bounds.top,
        };
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Media,
            items: vec![
                MenuItem::Header(header),
                MenuItem::Separator,
                MenuItem::action(CMD_SETTINGS, text.settings),
                MenuItem::Separator,
                MenuItem::action(CMD_HIDE, text.island_hide_player),
            ],
            anchor,
            placement: self
                .site_stage()
                .map_or(menu::Placement::Above, super::Stage::menu_placement),
            look,
        })))
    }

    pub(super) fn dock_media_command(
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
                    serde_json::Map::from_iter([("dockMusic".to_owned(), false.into())]),
                )?;
                self.config.dock_music = false;
                self.sync_media_watch();
                self.suspend_dock_media();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }
}
