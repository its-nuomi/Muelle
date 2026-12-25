//! Weather lifecycle: event-driven OS state, one deadline, one bounded worker.
//! Render only keys retained visuals/arms work; it never performs HTTP or parses.
use super::{
    App, HIDE_DELAY_MS, HIDE_TIMER, MAIN_WINDOW, MenuItem, MenuRequest, MenuTarget, Outside,
};
use crate::{
    gfx::WeatherGlyph,
    menu,
    weather::{self, Card, Key, Model, glyph},
};
use anyhow::Result;
use muelle_config::{DockWidget, WeatherCity, WeatherLocation, WeatherLocationMode};
use muelle_shell::{power, status};
use muelle_weather::{Coordinates, Demand, Forecast, Refresh, Ticket};
use std::{
    cell::Cell,
    sync::{Arc, Mutex, atomic::Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP},
};

pub(super) const READY: u32 = WM_APP + 110;
pub(super) const EVENT: u32 = WM_APP + 111;
pub(super) const NETWORK: u32 = WM_APP + 112;
pub(super) const POPUP_EVENT: u32 = WM_APP + 113;
pub(super) const LOCATED: u32 = WM_APP + 114;
pub(super) const TIMER: usize = super::WEATHER_TIMER;
const SOURCE: u32 = 1;
const SETTINGS: u32 = 2;
const DISABLE: u32 = 3;
const MET_SOURCE: u32 = 4;

fn windows_weather_timezone() -> Option<String> {
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    // SAFETY: Initialize only this worker's apartment and balance success on
    // every path. The Calendar never leaves the worker or accesses location.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).ok()?;
    }
    let zone = windows::Globalization::Calendar::new()
        .and_then(|c| c.GetTimeZone())
        .ok()
        .map(|z| z.to_string());
    unsafe {
        RoUninitialize();
    }
    zone
}

fn disable_weather(path: &std::path::Path) -> Result<()> {
    muelle_config::update_preferences(
        path,
        serde_json::Map::from_iter([("weather".to_owned(), serde_json::Value::Bool(false))]),
    )?;
    Ok(())
}
type Mailbox = Arc<Mutex<Option<(Ticket, std::result::Result<Forecast, muelle_weather::Error>)>>>;
type LocationMailbox = Arc<
    Mutex<
        Option<(
            u64,
            std::result::Result<locate::LocatedFix, locate::LocateError>,
        )>,
    >,
>;
struct Pending {
    ticket: Ticket,
    deadline: Option<Instant>,
}

#[derive(Default)]
pub(super) struct State {
    service: Refresh,
    configured: Option<(
        bool,
        WeatherLocationMode,
        Option<WeatherLocation>,
        Option<WeatherCity>,
    )>,
    mailbox: Mailbox,
    location_mailbox: LocationMailbox,
    location_generation: u64,
    location_pending: bool,
    location_attempted: bool,
    // Lazy circuit/cache survives toggles; only the single bounded
    // worker locks it. Rendering never waits on network or disk.
    router: Arc<Mutex<Option<muelle_weather::Router>>>,
    pub(super) card: Option<Card>,
    pub(super) popup: Option<weather::popup::Popup>,
    network: Option<status::NetworkWatch>,
    online: bool,
    network_known: bool,
    hovering: bool,
    locked: bool,
    sleeping: bool,
    failed: bool,
    revision: u64,
    due: Option<Instant>,
    view_retry: Option<Instant>,
    pending: Option<Pending>,
    network_retry: Option<Instant>,
    popup_hour: Option<(u64, Instant)>,
    drawings_dirty: Cell<bool>,
}

pub(crate) fn signal(source: HWND, event: usize) {
    // Post rather than re-enter App from CreateWindow/SetWindowPos callbacks.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(MAIN_WINDOW.load(Ordering::Relaxed) as *mut _)),
            EVENT,
            WPARAM(event),
            LPARAM(source.0 as isize),
        );
    }
}

pub(crate) fn popup_signal(source: HWND, action: isize) {
    unsafe {
        let _ = PostMessageW(
            Some(HWND(MAIN_WINDOW.load(Ordering::Relaxed) as *mut _)),
            POPUP_EVENT,
            WPARAM(source.0 as usize),
            LPARAM(action),
        );
    }
}

impl App {
    pub(super) fn weather_holds_open(&self) -> bool {
        self.weather.hovering || self.weather.popup.is_some()
    }
    pub(super) fn weather_locked(&mut self, locked: bool) {
        self.weather.locked = locked;
        self.sync_weather();
    }
    pub(super) fn suspend_weather_view(&mut self) {
        // A popup over another display's Dock hangs from the card there.
        let own_popup = self.popup_screen.is_none();
        let released = self.weather.card.is_some() || (own_popup && self.weather.popup.is_some());
        if own_popup {
            self.weather.popup = None;
            self.weather.popup_hour = None;
        }
        let hovered = std::mem::take(&mut self.weather.hovering);
        self.weather.card = None;
        if released {
            self.queue_weather_graphics_trim();
        }
        self.arm_weather(None);
        if hovered && self.config.hides_automatically() {
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }
    fn weather_visible(&self) -> bool {
        self.config.weather && self.cards_allowed()
    }
    /// Whether the Dock's cards may show at all, whichever is on.
    pub(super) fn cards_allowed(&self) -> bool {
        self.cards_unlocked() && !self.fullscreen && self.slide.value < 1.0
    }
    /// Whether the session is in use and the Docks are settled.
    pub(super) fn cards_unlocked(&self) -> bool {
        !self.weather.locked && !self.weather.sleeping && self.moving_since.is_none()
    }

    fn weather_demand(&self) -> Demand {
        Demand {
            // Transient interactions, including Alt+Tab, retain the permanent
            // card. Pause network demand, avoiding empty slots and rebuilds.
            visible: ((self.weather_visible() && self.weather.card.is_some())
                || self.mirrors_show(DockWidget::Weather))
                && !self.switching
                && !self.menu_open
                && self.preview.is_none()
                && self.group_view.is_none()
                && self.folder_stack.is_none()
                && self.drag.is_none()
                && !self.drag_over,
            online: self.weather.online,
            energy_saver: self.power_seen.is_some_and(|(_, saver)| saver),
        }
    }

    pub(super) fn sync_weather(&mut self) {
        // The other cards show and hide at the same moments.
        self.sync_clock();
        self.sync_dock_media();
        self.sync_dock_usage();
        self.sync_dock_monitor();
        self.sync_dock_shelf();
        self.sync_dock_quote();
        self.sync_dock_status();
        // Compare borrowed labels on the render path; clone only on a setting change.
        let changed = self
            .weather
            .configured
            .as_ref()
            .is_none_or(|(enabled, mode, fix, city)| {
                *enabled != self.config.weather
                    || *mode != self.config.weather_location_mode
                    || *fix != self.config.weather_location
                    || city.as_ref() != self.config.display_weather_city()
            });
        if changed {
            let mode_or_enabled_changed =
                self.weather
                    .configured
                    .as_ref()
                    .is_none_or(|(enabled, mode, _, _)| {
                        *enabled != self.config.weather
                            || *mode != self.config.weather_location_mode
                    });
            let coordinates = self.config.weather_coordinates().and_then(|(lat, lon)| {
                Coordinates::new(f64::from(lat) / 100.0, f64::from(lon) / 100.0).ok()
            });
            self.weather
                .service
                .configure(self.config.weather, coordinates);
            self.weather.configured = Some((
                self.config.weather,
                self.config.weather_location_mode,
                self.config.weather_location,
                self.config.display_weather_city().cloned(),
            ));
            self.weather.failed = false;
            self.weather.view_retry = None;
            self.weather.revision = self.weather.revision.wrapping_add(1);
            if mode_or_enabled_changed || coordinates.is_some() {
                self.weather.location_generation = self.weather.location_generation.wrapping_add(1);
                self.weather.location_pending = false;
                if mode_or_enabled_changed {
                    self.weather.location_attempted = false;
                }
            }
            if self.config.weather
                && self.config.weather_location_mode == WeatherLocationMode::Auto
                && coordinates.is_none()
                && !self.weather.location_attempted
                && !self.weather.location_pending
            {
                self.start_weather_location();
            }
            let needs_network = self.config.weather && coordinates.is_some();
            if needs_network && self.weather.network.is_none() {
                self.subscribe_weather_network();
                unsafe {
                    let _ = PostMessageW(Some(self.input), NETWORK, WPARAM(0), LPARAM(0));
                }
            } else if !needs_network {
                self.weather.network = None;
                self.weather.online = false;
                self.weather.network_known = false;
                self.weather.network_retry = None;
            }
        }
        let main = self.sync_main_weather();
        self.sync_mirror_card(DockWidget::Weather);
        if !main && !self.mirrors_show(DockWidget::Weather) {
            return;
        }
        let now = Instant::now();
        let mut due = self
            .weather
            .service
            .next_deadline(now, self.weather_demand());
        if let Some(work) = &self.weather.pending
            && let Some(deadline) = work.deadline
        {
            due = Some(due.map_or(deadline, |d| d.min(deadline)));
        }
        // Local freshness/expiry also advances while offline, without a request
        // or a permanent UI clock. Hidden cards have no deadline at all.
        if let Some(cache) = self.weather.service.cached(now) {
            due = Some(due.map_or(cache.next_change, |d| d.min(cache.next_change)));
        }
        for deadline in [self.weather.view_retry, self.weather.network_retry]
            .into_iter()
            .flatten()
        {
            due = Some(due.map_or(deadline, |d| d.min(deadline)));
        }
        // One local wake at the next hour only while the forecast is open:
        // remove elapsed columns/date labels without a minute clock or HTTP.
        if self.weather.popup.is_some() {
            let unix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |t| t.as_secs());
            let deadline = match self.weather.popup_hour {
                Some((hour, deadline)) if hour == unix / 3600 => deadline,
                _ => {
                    let deadline = now + Duration::from_secs(3600 - unix % 3600);
                    self.weather.popup_hour = Some((unix / 3600, deadline));
                    deadline
                }
            };
            due = Some(due.map_or(deadline, |d| d.min(deadline)));
        } else {
            self.weather.popup_hour = None;
        }
        self.arm_weather(due);
        self.sync_weather_popup();
    }

    /// What the card says changes with this.
    pub(super) fn weather_revision(&self) -> u64 {
        let cache_kind = self
            .weather
            .service
            .cached(Instant::now())
            .map_or(0, |cache| if cache.stale { 2 } else { 1 });
        self.weather
            .revision
            .wrapping_mul(4)
            .wrapping_add(cache_kind)
    }

    /// Draws, moves or removes the main Dock's card; whether it shows.
    fn sync_main_weather(&mut self) -> bool {
        let Some(stage) = self.stage.as_ref().filter(|_| self.weather_visible()) else {
            self.suspend_weather_view();
            return false;
        };
        let Some(placement) = stage.places.get(DockWidget::Weather) else {
            self.suspend_weather_view();
            return false;
        };
        let now = Instant::now();
        let key = Key {
            placement,
            screen: stage.key.screen,
            look: stage.key.look,
            scale: stage.scale,
            revision: self.weather_revision(),
            language: crate::strings::language(),
            temperature_unit: self.config.weather_temperature_unit,
            style: self.config.weather_style,
        };
        if key.visible_bounds().is_none() {
            self.suspend_weather_view();
            return false;
        }
        // Position-only spring/magnification frames do not format strings,
        // rasterize art or replace the Composition root.
        if let Some(view) = &mut self.weather.card
            && view.key.same_surface(key)
            && let Err(error) = view.reposition(key)
        {
            self.suspend_weather_view();
            self.weather.view_retry = Some(now + Duration::from_secs(60));
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("posición del clima: {error:#}"));
            self.arm_weather(self.weather.view_retry);
            return false;
        }
        let redraw = self
            .weather
            .card
            .as_ref()
            .is_none_or(|view| view.key != key);
        if redraw && self.weather.view_retry.is_none_or(|after| now >= after) {
            let model = self.weather_model(key);
            let result = if let Some(view) = &mut self.weather.card {
                view.update(&self.gfx, key, &model)
            } else {
                Card::new(&self.gfx, key, &model).map(|view| self.weather.card = Some(view))
            };
            if let Err(error) = result {
                self.suspend_weather_view();
                self.weather.view_retry = Some(now + Duration::from_secs(60));
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("tarjeta del clima: {error:#}"));
                self.arm_weather(self.weather.view_retry);
                return false;
            }
            self.weather.view_retry = None;
            self.queue_weather_graphics_trim();
        }
        true
    }

    pub(super) fn weather_model(&self, key: Key) -> Model {
        let cached = self.weather.service.cached(Instant::now());
        let text = weather::text::text(key.language);
        let saved = self.config.weather_location_mode == WeatherLocationMode::Auto
            && self.config.weather_location.is_some_and(|loc| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .is_ok_and(|now| now.as_secs().saturating_sub(loc.updated_at) > 6 * 3600)
            });
        let (degrees, title, glyph) = match cached.as_ref() {
            Some(c) => (
                weather::degrees(c.forecast.current.temperature_c, key.temperature_unit),
                text.condition(c.forecast.current.condition),
                glyph(c.forecast.current.condition, c.forecast.current.is_day),
            ),
            None => (
                ("—").into(),
                if self.config.weather_coordinates().is_none() {
                    if self.weather.location_pending {
                        text.loading
                    } else {
                        text.location_needed
                    }
                } else if self.weather.failed
                    || (self.weather.network_known && !self.weather.online)
                {
                    text.unavailable
                } else {
                    text.loading
                },
                WeatherGlyph::Unknown,
            ),
        };
        let subtitle = if let Some(city) = self.config.display_weather_city() {
            city.label.as_str()
        } else if self.config.weather_coordinates().is_none() {
            if self.weather.location_pending {
                text.current_location
            } else {
                text.settings
            }
        } else if cached.as_ref().is_some_and(|c| c.stale) {
            text.stale
        } else if saved {
            text.saved_location
        } else {
            text.current_location
        };
        Model {
            degrees,
            title: title.to_owned(),
            subtitle: subtitle.to_owned(),
            glyph,
        }
    }

    fn arm_weather(&mut self, due: Option<Instant>) {
        let now = Instant::now();
        if self.weather.due == due
            || (due.is_some_and(|d| d <= now) && self.weather.due.is_some_and(|old| old <= now))
        {
            return;
        }
        self.weather.due = due;
        unsafe {
            let _ = KillTimer(Some(self.input), TIMER);
            if let Some(due) = due {
                let delay = due
                    .saturating_duration_since(now)
                    .as_millis()
                    .clamp(10, u32::MAX as u128) as u32;
                if SetTimer(Some(self.input), TIMER, delay, None) == 0 {
                    self.weather.due = None;
                }
            }
        }
    }

    pub(super) fn weather_tick(&mut self) -> Result<()> {
        self.arm_weather(None);
        self.take_weather_result();
        if self.weather_visible()
            && self
                .weather
                .network_retry
                .is_some_and(|due| Instant::now() >= due)
        {
            self.subscribe_weather_network();
            self.weather_network()?;
        }
        if let Some(work) = &mut self.weather.pending
            && work
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            // One local watchdog, not polling: recover a completed result even
            // if PostMessage failed, or show unavailable without spawning a
            // second worker while the original still owns its request.
            work.deadline = None;
            muelle_shell::log::line(
                "clima: respuesta pendiente tras 15 s; se conserva un único trabajador",
            );
            self.weather.failed = true;
            self.weather.revision = self.weather.revision.wrapping_add(1);
        }
        if let Some(ticket) = self
            .weather
            .service
            .begin(Instant::now(), self.weather_demand())
        {
            self.weather.pending = Some(Pending {
                ticket,
                deadline: Some(Instant::now() + Duration::from_secs(15)),
            });
            let mailbox = self.weather.mailbox.clone();
            let router = self.weather.router.clone();
            let timezone = self
                .config
                .display_weather_city()
                .and_then(|c| c.timezone.clone());
            let automatic = self.config.weather_location_mode == WeatherLocationMode::Auto;
            let target = self.input.0 as isize;
            let spawned = thread::Builder::new()
                .name("muelle-weather".into())
                .spawn(move || {
                    power::set_thread_efficiency(true);
                    // Client, DNS, TLS, body validation and parsing all stay here.
                    let started = Instant::now();
                    let result = (|| {
                        let mut slot = router
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if slot.is_none() {
                            let cache = std::env::var_os("LOCALAPPDATA").map(|dir| {
                                std::path::PathBuf::from(dir)
                                    .join("Muelle")
                                    .join("weather-providers.json")
                            });
                            *slot = Some(muelle_weather::Router::new(cache));
                        }
                        // Automatic mode follows Windows' configured zone.
                        // Manual cities must use their own zone, never the PC's.
                        let timezone =
                            timezone.or_else(|| automatic.then(windows_weather_timezone).flatten());
                        slot.as_mut()
                            .ok_or(muelle_weather::Error::Payload("weather router unavailable"))?
                            .fetch(ticket.coordinates(), timezone.as_deref(), |diagnostic| {
                                if diagnostic.code != "ready" || diagnostic.provider != "open_meteo"
                                {
                                    muelle_shell::log::line(&format!(
                                        "clima: proveedor={} estado={} http={}",
                                        diagnostic.provider,
                                        diagnostic.code,
                                        diagnostic
                                            .status
                                            .map_or_else(|| "—".into(), |s| s.to_string())
                                    ));
                                }
                            })
                    })();
                    if let Err(error) = &result {
                        muelle_shell::log::line(&format!(
                            "clima: consulta fallida ({}, {} ms)",
                            error.diagnostic_code(),
                            started.elapsed().as_millis()
                        ));
                    }
                    *mailbox
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) =
                        Some((ticket, result));
                    unsafe {
                        let _ =
                            PostMessageW(Some(HWND(target as *mut _)), READY, WPARAM(0), LPARAM(0));
                    }
                });
            if spawned.is_err() {
                muelle_shell::log::line("clima: no se pudo iniciar el trabajador");
                self.weather.pending = None;
                self.weather.service.finish(
                    ticket,
                    Err(muelle_weather::Error::Payload("worker unavailable")),
                    Instant::now(),
                );
                self.weather.failed = true;
                self.weather.revision = self.weather.revision.wrapping_add(1);
            }
        }
        self.sync_weather();
        Ok(())
    }
    pub(super) fn start_weather_location(&mut self) {
        if self.weather.location_pending {
            return;
        }
        self.weather.location_generation = self.weather.location_generation.wrapping_add(1);
        let generation = self.weather.location_generation;
        self.weather.location_pending = true;
        self.weather.location_attempted = true;
        self.weather.revision = self.weather.revision.wrapping_add(1);
        let mailbox = self.weather.location_mailbox.clone();
        let language = crate::strings::language();
        let target = self.input.0 as isize;
        let spawned = thread::Builder::new()
            .name("muelle-weather-locate".into())
            .spawn(move || {
                power::set_thread_efficiency(true);
                let result = locate::detect_windows_location(language);
                *mailbox
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some((generation, result));
                // SAFETY: Posts a scalar notification to the Dock's live UI HWND.
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(target as *mut _)), LOCATED, WPARAM(0), LPARAM(0));
                }
            });
        if spawned.is_err() {
            self.weather.location_pending = false;
            muelle_shell::log::line("clima: no se pudo iniciar la detección de ubicación");
        }
    }

    pub(super) fn weather_located(&mut self) -> Result<()> {
        let result = self
            .weather
            .location_mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let Some((generation, outcome)) = result else {
            return Ok(());
        };
        if generation != self.weather.location_generation {
            return Ok(());
        }
        self.weather.location_pending = false;
        self.weather.location_attempted = true;
        match outcome {
            Ok(fix) => {
                if !self.config.weather
                    || self.config.weather_location_mode != WeatherLocationMode::Auto
                    || self.config.weather_coordinates().is_some()
                {
                    return Ok(());
                }
                self.config.weather_location = Some(fix.location);
                self.config.weather_auto_city = fix.city.clone();
                if let Err(error) = locate::save_auto_location(&muelle_config::default_path(), &fix)
                {
                    muelle_shell::log::line(&format!(
                        "clima: no se pudo guardar la ubicación automática: {error:#}"
                    ));
                }
                self.sync_weather();
            }
            Err(error) => {
                muelle_shell::log::line(&format!(
                    "clima: ubicación automática no disponible ({})",
                    error.code()
                ));
                self.weather.revision = self.weather.revision.wrapping_add(1);
                self.sync_weather();
            }
        }
        Ok(())
    }

    pub(super) fn weather_ready(&mut self) -> Result<()> {
        self.take_weather_result();
        self.sync_weather();
        Ok(())
    }
    fn take_weather_result(&mut self) {
        let result = self
            .weather
            .mailbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some((ticket, result)) = result {
            if self
                .weather
                .pending
                .as_ref()
                .is_some_and(|work| work.ticket == ticket)
            {
                self.weather.pending = None;
            }
            let failed = result.is_err();
            if self.weather.service.finish(ticket, result, Instant::now()) {
                self.weather.failed = failed;
                self.weather.revision = self.weather.revision.wrapping_add(1);
            }
        }
    }
    pub(super) fn weather_network(&mut self) -> Result<()> {
        if self.config.weather && self.config.weather_coordinates().is_some() {
            let online = matches!(
                status::network(),
                status::Network::Ethernet
                    | status::Network::Wifi {
                        has_internet: true,
                        ..
                    }
            );
            if !self.weather.network_known || self.weather.online != online {
                self.weather.online = online;
                self.weather.network_known = true;
                self.weather.revision = self.weather.revision.wrapping_add(1);
                self.sync_weather();
            }
        }
        Ok(())
    }
    pub(super) fn weather_event(&mut self, event: usize) -> Result<Option<Outside>> {
        let Some(card) = self.site_card(DockWidget::Weather) else {
            return Ok(None);
        };
        if event < 2 {
            self.weather.hovering = event == 1;
            self.card_hover(event == 1)?;
            return Ok(None);
        }
        // Reordering, OLE drops and Alt+Tab own their interaction. Retain the
        // tile, but never let queued releases open another UI over them.
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        let key = card.key;
        self.weather_action(key, event)
    }

    /// The pointer entered or left one of the Dock's cards.
    pub(super) fn card_hover(&mut self, entered: bool) -> Result<()> {
        let event = usize::from(entered);
        {
            // Reordering, OLE drag and Alt+Tab keep their own hover controller.
            if self.drag.is_some() || self.drag_over || self.switching {
                return Ok(());
            }
            if event == 1
                && (self.hovering
                    || self.pointed
                    || self.amount.target != 0.0
                    || self.slide.target != 0.0
                    || self.preview.is_some())
            {
                // The card can intercept input while the Dock is still sliding.
                // Finish revealing it and transfer the hold without a hide pulse.
                self.hovering = false;
                self.pointed = false;
                self.hovered = None;
                self.amount.target = 0.0;
                self.slide.target = 0.0;
                self.last_frame = Instant::now();
                self.close_preview();
                self.place_windows()?;
                self.render()?;
            }
            if event == 1 {
                // Closing an app preview can arm this timer: cancel it after
                // the transfer, with the weather hold already established.
                unsafe {
                    let _ = KillTimer(Some(self.input), HIDE_TIMER);
                }
            }
            if event == 0 && self.config.hides_automatically() {
                unsafe {
                    SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
                }
            }
            Ok(())
        }
    }

    fn weather_action(&mut self, key: Key, event: usize) -> Result<Option<Outside>> {
        if event == 2 && self.config.weather_coordinates().is_none() {
            let rect = key.placement.bounds;
            return Ok(Some(Outside::OpenSettings {
                page: crate::shell_work::SettingsPage::Weather,
                point: POINT {
                    x: rect.left + (rect.right - rect.left) / 2,
                    y: rect.top,
                },
            }));
        }
        if event == 2 && menu::needs_native_menu() {
            return self.accessible_weather_menu();
        }
        if event == 2 {
            self.toggle_weather_popup()?;
            return Ok(None);
        }
        let r = key.placement.bounds;
        let text = weather::text::text(key.language);
        let mut items = vec![MenuItem::Header(text.title.to_owned())];
        if let Some(cache) = self.weather.service.cached(Instant::now()) {
            let degrees =
                weather::degrees(cache.forecast.current.temperature_c, key.temperature_unit);
            items.push(MenuItem::Header(format!(
                "{}{} · {}",
                degrees.trim_end_matches('°'),
                key.temperature_unit.symbol(),
                text.condition(cache.forecast.current.condition)
            )));
        }
        items.extend([
            MenuItem::Separator,
            MenuItem::action(SETTINGS, text.settings),
            MenuItem::action(SOURCE, muelle_weather::ATTRIBUTION),
            MenuItem::action(MET_SOURCE, muelle_weather::MET_ATTRIBUTION),
            MenuItem::Separator,
            MenuItem::action(DISABLE, text.disable),
        ]);
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Weather,
            items,
            anchor: POINT {
                x: (r.left + r.right) / 2,
                y: r.top,
            },
            placement: self
                .site_stage()
                .map_or(menu::Placement::Above, super::Stage::menu_placement),
            look: key.look,
        })))
    }
    pub(super) fn weather_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        Ok(match command {
            SOURCE => Some(Outside::Open(muelle_weather::ATTRIBUTION_URL.into())),
            MET_SOURCE => Some(Outside::Open(muelle_weather::MET_ATTRIBUTION_URL.into())),
            SETTINGS => Some(Outside::OpenSettings {
                page: crate::shell_work::SettingsPage::Weather,
                point,
            }),
            DISABLE => {
                disable_weather(&muelle_config::default_path())?;
                self.config.weather = false;
                self.sync_weather();
                self.refresh_dock()?;
                self.hide_if_unused()?;
                None
            }
            _ => None,
        })
    }
    pub(super) fn weather_after_menu(&mut self, pointer: HWND) {
        self.clock_after_menu(pointer);
        self.dock_media_after_menu(pointer);
        self.dock_usage_after_menu(pointer);
        self.dock_monitor_after_menu(pointer);
        self.dock_shelf_after_menu(pointer);
        self.dock_quote_after_menu(pointer);
        self.mirror_cards_after_menu(pointer);
        self.dock_status_after_menu(pointer);
        self.weather.hovering = self
            .weather
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }
}

#[path = "weather/locate.rs"]
mod locate;

#[path = "weather/popup.rs"]
mod popup;

#[path = "weather/recovery.rs"]
mod recovery;

#[path = "weather/accessibility.rs"]
mod accessibility;

#[cfg(test)]
#[path = "weather/input_tests.rs"]
mod input_tests;
