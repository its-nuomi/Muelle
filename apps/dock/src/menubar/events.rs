//! System notifications (registry, audio, Bluetooth, tray, network, media,
//! performance monitor), clicks, and the look they produce.

use anyhow::Result;
use muelle_config::Language;
use muelle_shell::{
    launcher,
    status::{self, AudioWatch, Network, Volume},
    system,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT, SYSTEMTIME},
    System::SystemInformation::GetLocalTime,
    UI::{
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::{KillTimer, SetTimer},
    },
};

use crate::{
    appearance, bluetooth,
    gfx::Gfx,
    mascot,
    media::{self, Control as MediaControl, Track},
    strings, tray,
    usage::{ActiveProviders, Monitor as UsageMonitor, Snapshot},
};

use super::{
    Action, CLOCK_TIMER, HEIGHT, INPUT_EVERY_MS, INPUT_TIMER, Island, IslandAction, Look,
    MONITOR_EVERY_MS, MONITOR_FIRST_MS, MONITOR_TIMER, MenuBar, NETWORK_TIMER, OFFLINE_GRACE,
    Status, TRACK_GAP, TRACK_GAP_TIMER, accessory_readings,
    controls::same_volume_indicator,
    island::{available_panel, toggle_panel, usage_moment},
};

impl MenuBar {
    /// Privacy activity or the user's taskbar preferences changed.
    pub fn registry_changed(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(watch) = &mut self.privacy_watch {
            watch.arm();
        }
        if let Some(watch) = &mut self.settings_watch {
            watch.arm();
        }
        if let Some(watch) = &mut self.search_watch {
            watch.arm();
        }
        // Only reread registry-backed indicators. This event must not trigger
        // network/audio queries, provider scans or accessory discovery.
        self.status.buttons = status::taskbar_buttons();
        self.status.battery_percentage = status::battery_percentage_enabled();
        self.status.privacy = status::privacy();
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        look.status = self.status;
        self.apply_look(gfx, look)
    }

    pub fn tick(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(watch) = &mut self.airplane_watch {
            watch.arm();
        }
        self.update_status();
        self.watch_network();
        let audio_changed = self
            .audio
            .as_ref()
            .is_some_and(AudioWatch::take_default_changed);
        let retry_due = Instant::now() >= self.accessory_retry_at
            && self.accessories.as_ref().is_none_or(|monitor| {
                monitor.snapshot().state == muelle_shell::accessories::State::Unavailable
            });
        if self.accessories_enabled
            && audio_changed
            && let Some(monitor) = &self.accessories
        {
            monitor.audio_changed();
        }
        if self.accessories_enabled && retry_due {
            self.restart_accessories(gfx)?;
        }
        self.schedule_next_minute();
        self.refresh(gfx)
    }

    /// Ordinary audio notifications do not requery network, registry, providers
    /// or clock. Route changes rebind the optional peak meter and notify the
    /// accessory worker, preserving USB readings and discovery rate limits.
    pub fn audio_changed(&mut self, gfx: &Gfx) -> Result<()> {
        let volume = self.audio.as_mut().and_then(AudioWatch::volume);
        let route_changed = self
            .audio
            .as_ref()
            .is_some_and(AudioWatch::take_default_changed);
        if route_changed && let Some(meter) = &self.music_meter {
            meter.rebind();
        }
        if route_changed
            && self.accessories_enabled
            && let Some(monitor) = &self.accessories
        {
            monitor.audio_changed();
        }
        self.apply_volume_reading(gfx, volume)
    }

    pub(super) fn apply_volume_reading(&mut self, gfx: &Gfx, volume: Option<Volume>) -> Result<()> {
        self.status.volume = volume;
        if let Some(look) = &self.look
            && same_volume_indicator(look.status.volume, volume)
        {
            if let Some(volume) = volume
                && let Some(controls) = &mut self.volume_controls
            {
                controls.paint(gfx, self.volume_target.unwrap_or(volume.percent))?;
            }
            if let Some(look) = &mut self.look {
                look.status.volume = volume;
            }
            // Zero/nonzero can change within the same speaker-glyph step.
            // Copies must not keep the meter alive with an older precise level.
            for mirror in &mut self.mirrors {
                mirror.status.volume = volume;
                if let Some(look) = &mut mirror.look {
                    look.status.volume = volume;
                }
            }
            self.sync_music_meter();
            return Ok(());
        }
        // Availability, mute and speaker-glyph changes affect layout, but do
        // not justify a new provider/process or system-status scan either.
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        look.status.volume = volume;
        self.apply_look(gfx, look)
    }

    pub fn bluetooth_changed(&mut self, gfx: &Gfx) -> Result<()> {
        let on = self
            .bluetooth
            .as_ref()
            .is_some_and(bluetooth::Monitor::is_on);
        self.status.bluetooth_on = on;
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        if look.status.bluetooth_on == on {
            return Ok(());
        }
        look.status.bluetooth_on = on;
        self.apply_look(gfx, look)
    }

    pub(super) fn update_status(&mut self) {
        self.status = Status {
            bluetooth_on: self
                .bluetooth
                .as_ref()
                .is_some_and(bluetooth::Monitor::is_on),
            network: status::network(),
            volume: self.audio.as_mut().and_then(AudioWatch::volume),
            buttons: status::taskbar_buttons(),
            privacy: status::privacy(),
            battery_percentage: status::battery_percentage_enabled(),
        };
    }

    /// One wake-up per minute, aligned to the minute, instead of polling.
    pub(super) fn schedule_next_minute(&self) {
        // SAFETY: Read-only query, then a timer on our own window (setting an
        // existing timer id replaces it).
        unsafe {
            let now: SYSTEMTIME = GetLocalTime();
            let elapsed = u32::from(now.wSecond) * 1000 + u32::from(now.wMilliseconds);
            SetTimer(
                Some(self.hwnd),
                CLOCK_TIMER,
                60_000 - elapsed.min(59_900) + 50,
                None,
            );
        }
    }

    pub fn tray_changed(&mut self, gfx: &Gfx, registry: bool) -> Result<()> {
        if registry {
            if let Some(watch) = &mut self.tray_registry {
                watch.arm();
            }
            if let Some(tray) = &self.tray {
                tray.refresh();
            }
            return Ok(());
        }
        if let Some(mut look) = self.look.clone() {
            look.tray = self
                .tray
                .as_ref()
                .map_or_else(tray::Snapshot::default, tray::Watch::snapshot);
            self.apply_look(gfx, look)?;
        }
        Ok(())
    }

    pub fn tray_context(&self, x: f32, y: f32) {
        if y < 0.0 || y >= HEIGHT * self.look.as_ref().map_or(1.0, |look| look.scale) {
            return;
        }
        if let Some((_, _, Action::TrayIcon(id))) = self
            .zones
            .iter()
            .find(|(left, right, _)| x >= *left && x < *right)
            && let Some(tray) = &self.tray_input
        {
            tray.invoke(*id, true, self.hwnd, self.tray_click_point(x, y));
        }
    }

    fn tray_click_point(&self, x: f32, y: f32) -> POINT {
        POINT {
            x: self.bounds.left + x as i32,
            y: self.bounds.top + y as i32,
        }
    }

    pub fn click(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<()> {
        self.cancel_island_hover();
        self.cancel_panel_close();
        if let Some(action) = self
            .island_hits
            .iter()
            .find(|hit| hit.at(x, y))
            .map(|hit| hit.action)
        {
            match action {
                IslandAction::Toggle(island) => {
                    self.panel = toggle_panel(self.panel, island);
                    if self.panel.is_some() {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: self.hwnd,
                            dwHoverTime: 0,
                        };
                        // SAFETY: `track` describes our live window.
                        unsafe { TrackMouseEvent(&mut track)? };
                    }
                }
                IslandAction::Refresh => {
                    if let Some(usage) = &mut self.usage {
                        usage.refresh(true);
                    }
                }
                IslandAction::Media(control) => {
                    if matches!(control, MediaControl::Previous | MediaControl::Next) {
                        self.cancel_progress();
                    }
                    if let Some(media) = &self.media
                        && let Some(track) = self.look.as_ref().and_then(|look| look.track.as_ref())
                    {
                        media.send(track, control);
                    }
                    return self.progress_tick(gfx);
                }
                IslandAction::Player(id) => {
                    self.cancel_progress();
                    if let Some(media) = &self.media {
                        media.select(id);
                    }
                    return Ok(());
                }
                IslandAction::Volume(_) | IslandAction::Seek(_) => return Ok(()), // Handled on press/drag.
                IslandAction::Mute => {
                    if let Some(audio) = &mut self.audio {
                        audio.toggle_mute()?;
                    }
                    return self.audio_changed(gfx);
                }
                IslandAction::ScrollUsage(direction) => {
                    self.scroll_usage(f32::from(direction) * 72.0)?;
                    return Ok(());
                }
            }
            self.refresh(gfx)?;
            if matches!(action, IslandAction::Toggle(Island::Music)) && self.mirror.is_none() {
                self.focus_music();
            }
            return Ok(());
        }
        if y >= (self.bounds.bottom - self.bounds.top) as f32 {
            return Ok(());
        }
        // A second click on the speaker closes its slider, as macOS does.
        let volume_was_open = self.panel == Some(Island::Volume);
        self.dismiss_island(gfx)?;
        let hit = self
            .zones
            .iter()
            .find(|(left, right, _)| x >= *left && x < *right);
        // Where a flyout opened from this item should hang: under its centre.
        let anchor = hit.map_or((0, 0), |(left, right, _)| {
            (
                self.bounds.left + ((left + right) / 2.0) as i32,
                self.bounds.bottom,
            )
        });
        let origin = launcher::Origin {
            hwnd: self.hwnd.0 as isize,
            x: anchor.0,
            y: anchor.1,
        };
        match hit.map(|(_, _, action)| *action) {
            Some(Action::TrayIcon(id)) => {
                if let Some(tray) = &self.tray_input {
                    tray.invoke(id, false, self.hwnd, self.tray_click_point(x, y));
                }
            }
            Some(Action::AccessoryIndicator) => {}
            // The dock opens it: it knows the apps that are running.
            Some(Action::SystemMenu) => {}
            Some(Action::QuickSettings) => launcher::open_quick_settings_from(origin),
            Some(Action::Notifications) => launcher::open_notifications_from(origin),
            Some(Action::Clock) => match &self.clock_target {
                // A target that no longer opens (an uninstalled app) falls
                // back to what the clock always opened.
                Some(target) if launcher::open_from(target, origin).is_ok() => {}
                _ => launcher::open_notifications_from(origin),
            },
            Some(Action::Power) => {
                let _ = launcher::open_from("ms-settings:powersleep", origin);
            }
            Some(Action::Network) => launcher::open_network_list_from(origin),
            // Without an output device there is nothing to slide: Windows'
            // own sound page says why.
            Some(Action::Sound) if self.status.volume.is_none() => {
                launcher::open_sound_from(origin)
            }
            Some(Action::Sound) => {
                if !volume_was_open {
                    self.open_volume_panel(gfx)?;
                }
            }
            Some(Action::Search) => crate::search_worker::open(),
            Some(Action::TaskView) => launcher::open_task_view(),
            Some(Action::Widgets) => launcher::open_widgets(),
            Some(Action::Bluetooth) => {
                let _ = launcher::open_from("ms-settings:bluetooth", origin);
            }
            Some(Action::SystemMonitor) => {
                let _ = launcher::open_from("taskmgr.exe", origin);
            }
            Some(Action::HiddenIcons) => launcher::toggle_hidden_icons(anchor),
            Some(Action::InputLanguage) => {} // Opened outside the app borrow.
            // Windows' own pages list which apps use each device.
            Some(Action::Microphone) => {
                let _ = launcher::open_from("ms-settings:privacy-microphone", origin);
            }
            Some(Action::Camera) => {
                let _ = launcher::open_from("ms-settings:privacy-webcam", origin);
            }
            None => {}
        }
        Ok(())
    }

    /// The circle, on screen, if `x`, `y` (window pixels) are on it and it
    /// opens its menu.
    pub fn system_menu_button(&self, x: f32, y: f32) -> Option<RECT> {
        self.button_at(Action::SystemMenu, x, y)
    }

    /// The middle of the icon on screen, where its menu springs from.
    pub fn system_menu_origin(&self) -> Option<POINT> {
        self.icon_center.map(|(x, y)| POINT {
            x: self.bounds.left + x.round() as i32,
            y: self.bounds.top + y.round() as i32,
        })
    }

    /// Reads the user's picture for the icon; `None`, or a file that is no
    /// longer acceptable, leaves the ring.
    pub fn set_picture(&mut self, gfx: &Gfx, file: Option<&str>) -> Result<()> {
        for mirror in &mut self.mirrors {
            mirror.set_picture(gfx, file)?;
        }
        if self.picture.as_ref().map(|(file, _)| file.as_str()) == file {
            return Ok(());
        }
        self.picture = file.and_then(|file| {
            muelle_shell::menu_icon::load(std::path::Path::new(file), super::PICTURE_PIXELS)
                .inspect_err(|problem| {
                    muelle_shell::log::line(&format!("icono de la barra: {problem:?}"));
                })
                .ok()
                .map(|image| (file.to_owned(), image))
        });
        self.refresh(gfx)
    }

    /// Shows the circle pressed while its menu is open.
    pub fn set_system_menu(&mut self, gfx: &Gfx, open: bool) -> Result<()> {
        self.hold(gfx, Action::SystemMenu, open)
    }

    fn button_at(&self, wanted: Action, x: f32, y: f32) -> Option<RECT> {
        if y < 0.0 || y >= (self.bounds.bottom - self.bounds.top) as f32 {
            return None;
        }
        self.zones
            .iter()
            .find(|(left, right, action)| x >= *left && x < *right && *action == wanted)
            .map(|(left, right, _)| RECT {
                left: self.bounds.left + *left as i32,
                right: self.bounds.left + right.ceil() as i32,
                ..self.bounds
            })
    }

    fn hold(&mut self, gfx: &Gfx, button: Action, open: bool) -> Result<()> {
        let held = match self.held {
            _ if open => Some(button),
            Some(held) if held == button => None,
            other => other,
        };
        if self.held == held {
            return Ok(());
        }
        self.held = held;
        self.refresh(gfx)?;
        if !open && self.auto_hide && self.revealed {
            // The pointer may have left while the bar was being held.
            self.check_pointer(gfx)?;
        }
        Ok(())
    }

    pub fn input_switcher_anchor(&self, x: f32, y: f32) -> Option<POINT> {
        if y < 0.0 || y >= (self.bounds.bottom - self.bounds.top) as f32 {
            return None;
        }
        self.zones
            .iter()
            .find(|(left, right, action)| {
                x >= *left && x < *right && matches!(action, Action::InputLanguage)
            })
            .map(|(left, right, _)| POINT {
                x: self.bounds.left + ((left + right) * 0.5) as i32,
                y: self.bounds.bottom + 6,
            })
    }

    /// Renew the host sample without rebuilding an open island or its controls.
    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        gfx.refresh_window_backdrops(self.hwnd, &self.surface)?;
        for mirror in &self.mirrors {
            mirror.refresh_backdrops(gfx)?;
        }
        Ok(())
    }

    /// Redraws the bar if anything it shows has changed.
    pub fn refresh(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(mirror) = &self.mirror {
            return match mirror.source.clone() {
                Some(mut look) => {
                    look.panel = self.panel;
                    // And its own pressed button.
                    look.held = self.held;
                    self.apply_look(gfx, look)
                }
                None => Ok(()),
            };
        }
        let Some(monitor) = system::primary_monitor() else {
            return Ok(());
        };
        // From the last scan of the running clients: scanning walks every
        // process and runs on a worker (see `UsageMonitor::active`).
        let active_providers = self
            .usage
            .as_ref()
            .map_or_else(ActiveProviders::default, UsageMonitor::active_providers);
        let track = self.current_track();
        self.panel = available_panel(
            self.panel,
            track.is_some(),
            active_providers.any(),
            self.status.volume.is_some(),
        );
        if !active_providers.any() {
            if let Some(usage) = &mut self.usage {
                usage.mark_inactive();
            }
        } else if self.visible
            && (!self.auto_hide || self.revealed)
            && let Some(usage) = &mut self.usage
        {
            usage.refresh(false);
        }
        let appearance = appearance::menu_bar();
        let input = system::input_language();
        self.sync_input_timer(input.is_some());
        let look = Look {
            tray: self
                .tray
                .as_ref()
                .map_or_else(tray::Snapshot::default, tray::Watch::snapshot),
            accessories: self.accessories.as_ref().map_or([None, None], |monitor| {
                accessory_readings(&monitor.snapshot())
            }),
            monitor: self.monitor_lines(),
            language: strings::language(),
            screen: monitor.screen,
            scale: monitor.scale,
            material: appearance.material,
            light: appearance.light,
            glass: appearance.glass,
            app_name: self.app_name.clone(),
            dim_app: !self.mirrors.is_empty()
                && self
                    .active_display
                    .is_some_and(|display| display != monitor.screen),
            clock: super::clock::text(),
            input,
            battery: system::battery(),
            status: self.status,
            widgets: self.widgets,
            usage: self
                .usage
                .as_ref()
                .map_or_else(Snapshot::default, UsageMonitor::snapshot),
            usage_enabled: self.usage.is_some() && active_providers.any(),
            active_providers,
            panel: self.panel,
            usage_refreshing: self.usage.as_ref().is_some_and(UsageMonitor::is_refreshing),
            track,
            held: self.held,
            picture: self.picture.as_ref().map(|(file, _)| file.clone()),
        };
        self.apply_look(gfx, look)
    }

    /// Samples only while the monitor is on and the bar shows; a hidden or
    /// auto-hidden bar costs nothing (issue #64).
    pub(super) fn sync_monitor(&mut self, shown: bool) {
        // A copy shows the primary bar's readings.
        let wanted = self.widgets.system_monitor && shown && self.mirror.is_none();
        if wanted == self.monitor.is_some() {
            return;
        }
        if wanted {
            let mut sampler = muelle_shell::monitor::Sampler::default();
            // Memory reads at once; CPU and network keep their last values
            // until the first sample, half a second later.
            self.monitor_reading.memory = sampler.sample().memory;
            self.monitor = Some(sampler);
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(Some(self.hwnd), MONITOR_TIMER, MONITOR_FIRST_MS, None);
            }
        } else {
            self.monitor = None;
            // SAFETY: A timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), MONITOR_TIMER);
            }
        }
    }

    fn sync_input_timer(&self, wanted: bool) {
        // SetTimer resets the deadline of an existing timer. Other status
        // refreshes must not postpone the input check.
        if wanted == self.look.as_ref().is_some_and(|look| look.input.is_some()) {
            return;
        }
        // SAFETY: Timer owned by this window.
        unsafe {
            if wanted {
                SetTimer(Some(self.hwnd), INPUT_TIMER, INPUT_EVERY_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), INPUT_TIMER);
            }
        }
    }

    /// Redraws when the foreground layout or IME mode changes.
    pub fn input_tick(&mut self, gfx: &Gfx) -> Result<()> {
        let Some(look) = &self.look else {
            return self.refresh(gfx);
        };
        let input = system::input_language();
        if input == look.input {
            return Ok(());
        }
        let mut look = look.clone();
        self.sync_input_timer(input.is_some());
        look.input = input;
        self.apply_look(gfx, look)
    }

    /// A new sample of the system monitor; redraws if what it shows changed.
    pub fn monitor_tick(&mut self, gfx: &Gfx) -> Result<()> {
        let Some(sampler) = &mut self.monitor else {
            return Ok(());
        };
        self.monitor_reading = sampler.sample();
        // SAFETY: A timer on our own window; after the first sample, the
        // regular interval.
        unsafe {
            SetTimer(Some(self.hwnd), MONITOR_TIMER, MONITOR_EVERY_MS, None);
        }
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        look.monitor = self.monitor_lines();
        self.apply_look(gfx, look)
    }

    /// CPU and memory, then upload and download, as the bar shows them.
    pub(super) fn monitor_lines(&self) -> Option<[String; 4]> {
        if !self.widgets.system_monitor {
            return None;
        }
        let reading = self.monitor_reading;
        let comma = matches!(
            strings::language(),
            Language::Es | Language::Fr | Language::Pt | Language::Ru
        );
        let share = |label: &str, value: Option<u8>| {
            value.map_or_else(|| format!("{label} —"), |value| format!("{label} {value}%"))
        };
        let speed = |arrow: char, value: Option<u64>| {
            value.map_or_else(
                || format!("{arrow} —"),
                |value| {
                    format!(
                        "{arrow} {}",
                        muelle_shell::monitor::format_rate(value, comma)
                    )
                },
            )
        };
        Some([
            share("CPU", reading.cpu),
            share("RAM", reading.memory),
            speed('↑', reading.up),
            speed('↓', reading.down),
        ])
    }

    /// Track changes only need to update the contents of the island.
    pub fn media_changed(&mut self, gfx: &Gfx) -> Result<()> {
        let Some(mut look) = self.look.clone() else {
            return self.refresh(gfx);
        };
        let track = self.current_track();
        let timeline_only = look
            .track
            .as_ref()
            .zip(track.as_ref())
            .is_some_and(|(old, new)| {
                old.same_content(new) && old.timeline.is_some() == new.timeline.is_some()
            });
        look.track = track;
        if timeline_only {
            self.look = Some(look);
            return self.progress_tick(gfx);
        }
        self.panel = available_panel(
            self.panel,
            look.track.is_some(),
            look.usage_enabled,
            look.status.volume.is_some(),
        );
        look.panel = self.panel;
        self.apply_look(gfx, look)
    }

    /// The player's track, or the bar's last one while the player is between
    /// tracks for at most `TRACK_GAP`.
    fn current_track(&mut self) -> Option<Track> {
        let track = self.media.as_ref().and_then(media::Watch::snapshot);
        let last = self.look.as_ref().and_then(|look| look.track.clone());
        if track.is_none()
            && self.media.is_some()
            && let Some(last) = last
        {
            let since = *self.track_gone_since.get_or_insert_with(Instant::now);
            if let Some(left) = track_gap_left(since.elapsed()) {
                // Reads the player again when the gap would end.
                // SAFETY: A timer on our own window; replaces a pending one.
                unsafe {
                    SetTimer(
                        Some(self.hwnd),
                        TRACK_GAP_TIMER,
                        left.as_millis() as u32 + 1,
                        None,
                    );
                }
                return Some(last);
            }
        }
        if self.track_gone_since.take().is_some() {
            // SAFETY: A timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TRACK_GAP_TIMER);
            }
        }
        track
    }

    pub(super) fn apply_look(&mut self, gfx: &Gfx, mut look: Look) -> Result<()> {
        look.active_providers = look.usage.visible_providers(look.active_providers);
        look.usage_enabled &= look.active_providers.any();
        self.panel = available_panel(
            look.panel,
            look.track.is_some(),
            look.usage_enabled,
            look.status.volume.is_some(),
        );
        look.panel = self.panel;
        if look.panel != Some(Island::Usage) {
            self.usage_scroll = 0.0;
        }
        let moved = self
            .look
            .as_ref()
            .is_some_and(|old| old.screen != look.screen || old.scale != look.scale);
        if !matches!(look.panel, Some(Island::Music | Island::Volume)) || moved {
            self.release_volume(None)?;
        }
        if look.panel != Some(Island::Music)
            || moved
            || self.seek_gesture.as_ref().is_some_and(|gesture| {
                look.track
                    .as_ref()
                    .is_none_or(|track| !track.same_seek_target(&gesture.track))
            })
        {
            self.cancel_progress();
        }
        if self.look.as_ref() == Some(&look) {
            self.sync_mirrors(gfx);
            self.sync_music_meter();
            return Ok(());
        }
        let moment = self
            .look
            .as_ref()
            .and_then(|old| usage_moment(&old.usage, &look.usage, &look.active_providers));
        self.build(gfx, &look)?;
        // A crowded bar can have no room even for a compact trigger. Do not
        // keep a ghost popup that reappears by itself when space returns.
        if look.panel.is_some() && self.panel_span.width() <= 0.0 {
            self.panel = None;
            look.panel = None;
            self.build(gfx, &look)?;
        }
        self.look = Some(look);
        self.sync_mirrors(gfx);
        self.sync_music_meter();
        self.progress_tick(gfx)?;
        if let Some((provider, act)) = moment
            && let Some(&(_, x)) = self.usage_anchors.iter().find(|(p, _)| *p == provider)
        {
            self.cue = Some((act, x));
        }
        Ok(())
    }

    /// A moment worth the crab, found by the last update: the act and the
    /// screen x of the provider in the island. Taken once.
    /// The moment waiting for the mascot, with the point under the bar
    /// where it happens, or `None` when the bar does not show now.
    pub fn take_cue(&mut self) -> Option<(mascot::Act, Option<POINT>)> {
        let (act, x) = self.cue.take()?;
        Some((
            act,
            self.shown().then_some(POINT {
                x,
                y: self.bounds.bottom,
            }),
        ))
    }

    /// Whether the bar is on screen now.
    /// Where the mascot can walk in the bar now, with the bar's scale: the
    /// primary bar's free stretch while it shows, with no popup open.
    pub fn walkway(&self) -> Option<(RECT, f32)> {
        let look = self.look.as_ref()?;
        (self.mirror.is_none()
            && self.shown()
            && self.hide_until.is_none()
            && self.panel.is_none()
            && self.walk_span.width() > 0.0)
            .then(|| {
                (
                    RECT {
                        left: self.bounds.left + self.walk_span.left as i32,
                        top: self.bounds.top,
                        right: self.bounds.left + self.walk_span.right as i32,
                        bottom: self.bounds.bottom,
                    },
                    look.scale,
                )
            })
    }

    /// The bar's window: what keeps the mascot above it while it walks there.
    pub fn window(&self) -> HWND {
        self.hwnd
    }

    pub(super) fn shown(&self) -> bool {
        self.visible && (!self.auto_hide || self.revealed)
    }

    /// The point under a status icon, while the bar shows: its centre and
    /// the bar's bottom edge, in screen pixels.
    pub(super) fn anchor(&self, item: Action) -> Option<POINT> {
        if !self.shown() {
            return None;
        }
        let (left, right, _) = self.zones.iter().find(|(_, _, action)| *action == item)?;
        Some(POINT {
            x: self.bounds.left + ((left + right) / 2.0) as i32,
            y: self.bounds.bottom,
        })
    }

    /// Under the battery icon, for the battery's moments.
    pub fn battery_anchor(&self) -> Option<POINT> {
        self.anchor(Action::Power)
    }

    /// The network lost for a few seconds, or back after that: a moment
    /// under the network icon (see `take_cue`). Brief drops say nothing;
    /// the first reading is only the starting point.
    pub(super) fn watch_network(&mut self) {
        let online = !matches!(self.status.network, Network::Offline | Network::Airplane);
        let before = self.online.replace(online);
        if online {
            if self.offline_told {
                self.network_cue(mascot::Act::Online);
            }
            self.offline_since = None;
            self.offline_told = false;
            // SAFETY: A timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), NETWORK_TIMER);
            }
            return;
        }
        if before == Some(true) {
            self.offline_since = Some(Instant::now());
            // Fires a tick, which reads the network again.
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(
                    Some(self.hwnd),
                    NETWORK_TIMER,
                    OFFLINE_GRACE.as_millis() as u32,
                    None,
                );
            }
        } else if !self.offline_told
            && self
                .offline_since
                .is_some_and(|since| since.elapsed() + Duration::from_millis(250) >= OFFLINE_GRACE)
        {
            self.offline_told = true;
            // SAFETY: A timer on our own window.
            unsafe {
                let _ = KillTimer(Some(self.hwnd), NETWORK_TIMER);
            }
            self.network_cue(mascot::Act::Offline);
        }
    }

    pub(super) fn network_cue(&mut self, act: mascot::Act) {
        let x = self
            .zones
            .iter()
            .find(|(_, _, action)| *action == Action::Network)
            .map_or(
                self.bounds.left + (self.bounds.right - self.bounds.left) / 2,
                |(left, right, _)| self.bounds.left + ((left + right) / 2.0) as i32,
            );
        self.cue = Some((act, x));
    }
}

/// How much longer a track its player no longer reports stays shown, after
/// `gone_for` without one; `None` once the gap has lasted `TRACK_GAP`.
pub(super) fn track_gap_left(gone_for: Duration) -> Option<Duration> {
    TRACK_GAP
        .checked_sub(gone_for)
        .filter(|left| !left.is_zero())
}
