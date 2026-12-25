//! Monitor edges, intelligent hiding, fullscreen and reveal behavior.

use std::time::Instant;

use anyhow::Result;
use muelle_config::DockPosition;
use muelle_core::{frame::DockEdge, layout::Rect, spring::Spring};
use muelle_shell::{
    appbar::ABN_FULLSCREENAPP,
    system::{Monitor, monitor_at, monitor_rects, primary_monitor},
    taskbar, tracker,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
            WindowsAndMessaging::{GetCursorPos, KillTimer, PostMessageW, SetTimer},
        },
    },
    core::BOOL,
};
use windows_future::AsyncActionCompletedHandler;

use crate::{
    edge_watch::{self, EdgeWatch, Reveal, Target as EdgeTarget},
    menubar::MenuBar,
};

use super::{
    App, DOCK_MOVED, EDGE_TIMER, FULLSCREEN_RECHECK_MS, FULLSCREEN_TIMER, HIDE_DELAY_MS,
    HIDE_TIMER, HOVER_OMEGA, millis,
};

/// Whether intelligent hiding keeps the dock away, from what is in front:
/// `Some(overlaps)` for an app the dock shows, which hides it when it reaches
/// into the dock, or for the desktop, when a window left on screen does (see
/// `desktop_overlap`). The desktop shows it otherwise. Anything else (Windows Search, the
/// notification center, quick settings, the notification area flyout, a
/// launcher such as Command Palette, mostly opened from the menu bar) comes
/// and goes over the app that stays, so it keeps the dock as it was instead
/// of bringing it up over that app.
fn smart_covered(app_overlap: Option<bool>, desktop: bool, was_hidden: bool) -> bool {
    match app_overlap {
        Some(overlaps) => overlaps,
        None if desktop => false,
        None => was_hidden,
    }
}

/// Whether the app in front, showing `front` of itself, keeps the `dock` on
/// `display` away: when it reaches into it, or when it is on another
/// display. Working there, the dock left here would only be in the way; it
/// comes to that display from its edge, like the automatically hidden dock.
fn app_overlap(display: RECT, dock: RECT, front: Option<RECT>) -> Option<bool> {
    match front {
        Some(rect) if !rects_overlap(display, rect) => Some(true),
        Some(rect) => Some(rects_overlap(dock, rect)),
        None => Some(false),
    }
}

/// With the desktop in front no app is followed: a Dock stays away while a
/// window still on screen, `shown`, reaches into it, as a maximized window on
/// its display does; clicking the desktop of another display brought it out
/// over that window (issue #295). After Win+D none is left, and all come out.
fn desktop_overlap(dock: RECT, shown: &[RECT]) -> bool {
    shown.iter().any(|&rect| rects_overlap(dock, rect))
}

/// Whether another display's Dock (`dockAllDisplays`) stays away: by the
/// main Dock's rules, judged on its own display (issue #235). Out while
/// `held`: the pointer, or a menu or Start opened from it, is on it.
fn mirror_hidden(auto_hide: bool, smart_hide: bool, covered: bool, held: bool) -> bool {
    !held && (auto_hide || (smart_hide && covered))
}

/// Whether a mouse button is down: the Dock does not come out mid-drag.
fn mouse_down() -> bool {
    // SAFETY: Read-only mouse button state.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 })
}

/// The display the dock was brought to, if it is still connected exactly as
/// it was. Unplugged, turned off by Windows+P ("PC screen only") or moved in
/// the arrangement, it is forgotten: the dock goes back to the primary display
/// instead of jumping to it again, or to whatever display now covers its old
/// place, when displays change.
pub(super) fn remembered_display(remembered: Option<RECT>, monitors: &[RECT]) -> Option<RECT> {
    remembered.filter(|screen| monitors.contains(screen))
}

/// Whether the menu bar on `display` is dimmed: the bar of a display other
/// than the one in use (`followed`), as on macOS.
fn menu_bar_dimmed_on(followed: Option<RECT>, display: RECT) -> bool {
    followed.is_some_and(|followed| followed != display)
}

pub(super) fn rects_overlap(a: RECT, b: RECT) -> bool {
    a.left < a.right
        && a.top < a.bottom
        && b.left < b.right
        && b.top < b.bottom
        && a.left < b.right
        && b.left < a.right
        && a.top < b.bottom
        && b.top < a.bottom
}

impl App {
    pub(super) fn hide_if_unused(&mut self) -> Result<()> {
        // The other displays' Docks decide alone: what holds this one out
        // (a menu, a drag, the weather) does not hold them.
        self.hide_unused_dock_mirrors();
        // One decision for timer, settings and overlap changes. Automatic
        // hiding wins; intelligent hiding matters only in its absence.
        let hidden = self.config.auto_hide || (self.config.smart_hide && self.smart_hidden);
        if hidden && let Some(until) = self.peek_until {
            // Out for an app asking for attention: hide once its bounce is
            // over. Other paths can re-arm the timer sooner; it waits again.
            let left = until.saturating_duration_since(Instant::now());
            if !left.is_zero() {
                // SAFETY: Existing hide timer on the dock input window.
                unsafe {
                    SetTimer(
                        Some(self.input),
                        HIDE_TIMER,
                        millis(left) + HIDE_DELAY_MS,
                        None,
                    );
                }
                return Ok(());
            }
            self.peek_until = None;
        }
        if hidden
            && (self.mascot.is_some()
                || self.weather_holds_open()
                || self.clock_holds_open()
                || self.dock_media_holds_open()
                || self.dock_usage_holds_open()
                || self.dock_monitor_holds_open()
                || self.dock_shelf_holds_open()
                || self.dock_quote.hovering
                || self.dock_status_holds_open()
                || self.menu_open
                || self.start_open
                || self.press.is_some()
                || self.drag_over
                || self.hovering
                || self.drag.is_some()
                || self.switching
                || self.preview.is_some()
                || self.group_view.is_some()
                || self.folder_stack.is_some())
        {
            return Ok(());
        }
        if !hidden {
            // A queued hide must not survive returning to the desktop or
            // disabling a policy. Other interactions keep their own timers.
            unsafe {
                let _ = KillTimer(Some(self.input), HIDE_TIMER);
            }
        }
        let target = if hidden { 1.0 } else { 0.0 };
        if self.slide.target == target {
            return Ok(());
        }
        self.slide.target = target;
        self.last_frame = Instant::now();
        self.place_windows()
    }

    /// Slides each other display's Dock away or back (issue #235). They
    /// reserve no strip when the Dock hides, so one left out covered the
    /// windows under it. No timer of its own: the main Dock's hide delay,
    /// overlap and settings changes call it. One window query, and none
    /// without such Docks.
    pub(super) fn hide_unused_dock_mirrors(&mut self) {
        if self.dock_mirrors.is_empty() {
            return;
        }
        let (auto_hide, smart_hide) = (self.config.auto_hide, self.config.smart_hide);
        // The app in front, as intelligent hiding judges it for the main Dock.
        let front = tracker::foreground_window();
        let judged = smart_hide && !auto_hide;
        let front_rect = (judged && self.windows.iter().any(|window| window.hwnd == front))
            .then(|| tracker::visible_rect(front));
        let desktop = judged && tracker::is_wallpaper(HWND(front as *mut _));
        let launcher = judged && tracker::is_launcher(HWND(front as *mut _));
        let shown = if desktop {
            self.shown_windows()
        } else {
            Vec::new()
        };
        let menus = self.menu_open || self.start_open;
        let (popup_open, popup_screen) = (self.card_popup_open(), self.popup_screen);
        let omega = self.config.dock_auto_hide_speed.omega();
        let mut changed = false;
        for mirror in &mut self.dock_mirrors {
            let Some(stage) = &mirror.stage else {
                continue;
            };
            let dock = stage.screen_rect(Rect {
                x: 0.0,
                y: 0.0,
                width: stage.layout.width,
                height: stage.layout.height,
            });
            let overlap = if desktop {
                Some(desktop_overlap(dock, &shown))
            } else {
                front_rect.and_then(|rect| app_overlap(mirror.screen, dock, rect))
            };
            let away = mirror.slide.target == 1.0;
            let covered = !launcher && smart_covered(overlap, desktop, away);
            let hidden = mirror_hidden(
                auto_hide,
                smart_hide,
                covered,
                mirror.hovering
                    || mirror.card_hover
                    || menus
                    || (popup_open && popup_screen == Some(mirror.screen)),
            );
            mirror.slide.omega = omega;
            let target = if hidden { 1.0 } else { 0.0 };
            if mirror.slide.target != target {
                mirror.slide.target = target;
                changed = true;
                if let Err(error) = mirror.place_windows() {
                    crate::recovery::graphics_error(&error);
                }
            }
        }
        if changed {
            // The message loop animates it from here.
            self.last_frame = Instant::now();
        }
    }

    /// Another display's Dock comes out at its edge, as the main one does.
    fn reveal_dock_mirror(&mut self, index: usize, point: POINT) -> Result<()> {
        let hides = self.config.hides_automatically();
        let mirror = &mut self.dock_mirrors[index];
        if !hides
            || mirror.fullscreen
            || mirror.slide.target == 0.0
            || mouse_down()
            || monitor_at(point).is_none_or(|monitor| monitor.screen != mirror.screen)
        {
            return Ok(());
        }
        mirror.slide.target = 0.0;
        mirror.place_windows()?;
        self.last_frame = Instant::now();
        // Away again unless the pointer goes on into it.
        // SAFETY: Timer on the main Dock's window, see `hide_if_unused`.
        unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        Ok(())
    }

    /// Brings a hidden dock out for `seconds`, while an app's icon bounces
    /// for attention or a window minimizes into it, then lets it hide again. Not over a full-screen app or
    /// during Alt+Tab, and only on its own display: it does not move.
    pub(super) fn peek_for_attention(&mut self, seconds: f32) -> Result<()> {
        let shows = self.slide.target == 0.0;
        if !self.config.hides_automatically() || shows || self.fullscreen || self.switching {
            return Ok(());
        }
        let peek = std::time::Duration::from_secs_f32(seconds);
        self.peek_until = Some(Instant::now() + peek);
        self.slide.target = 0.0;
        self.last_frame = Instant::now();
        // SAFETY: Existing hide timer on the dock input window.
        unsafe {
            SetTimer(
                Some(self.input),
                HIDE_TIMER,
                millis(peek) + HIDE_DELAY_MS,
                None,
            );
        }
        self.place_windows()?;
        self.render()
    }

    /// The global default screen edge chosen in Settings.
    pub(super) fn position(&self) -> DockEdge {
        dock_edge(self.config.dock_position)
    }

    /// The effective screen edge for `screen`, honoring per-display overrides
    /// when `dockAllDisplays` is enabled (issue #194).
    pub(super) fn position_on(&self, screen: RECT) -> DockEdge {
        if !self.config.dock_all_displays || self.config.dock_position_by_display.is_empty() {
            return self.position();
        }
        let id = self
            .display_ids
            .iter()
            .find(|(rect, _)| *rect == screen)
            .map(|(_, id)| id.as_str());
        dock_edge(self.config.dock_position_for(id))
    }

    pub(super) fn refresh_display_ids(&mut self) {
        let displays = muelle_shell::system::displays::connected();
        self.display_ids = displays
            .into_iter()
            .map(|display| (display.monitor.screen, display.id))
            .collect();
    }

    /// How much of `screen`'s top the menu bar keeps, for a dock on a side
    /// edge to start below it. Zero on the bottom edge (not needed there),
    /// when the bar is off or hides itself, and on other displays (the bar
    /// is on the primary one).
    pub(super) fn menu_bar_inset(&self, screen: RECT, edge: DockEdge) -> i32 {
        if !edge.is_vertical() {
            return 0;
        }
        // From the settings, not the live bar: at startup the dock is placed
        // before the bar exists, and it must not move once the bar appears.
        if !self.config.menu_bar || self.config.menu_bar_auto_hide {
            return 0;
        }
        // With a copy of the bar on every display, each display has one.
        let display = if self.config.menu_bar_all_displays {
            monitor_at(POINT {
                x: screen.left + (screen.right - screen.left) / 2,
                y: screen.top + (screen.bottom - screen.top) / 2,
            })
        } else {
            primary_monitor()
        };
        display
            .filter(|display| display.screen == screen)
            .map_or(0, |display| MenuBar::strip_height(display.scale))
    }

    pub(super) fn dock_monitor(&self) -> Option<Monitor> {
        self.dock_display
            .filter(|_| self.config.hides_automatically() || self.config.dock_monitor.is_some())
            .and_then(|screen| {
                monitor_at(POINT {
                    x: screen.left + (screen.right - screen.left) / 2,
                    y: screen.top + (screen.bottom - screen.top) / 2,
                })
            })
            // The same display, not another one now at its place.
            .filter(|monitor| Some(monitor.screen) == self.dock_display)
            .or_else(primary_monitor)
    }

    /// Runs after a settings change and after the displays change (Windows+P,
    /// a monitor plugged in or out, a new arrangement).
    pub(super) fn apply_edge_settings(&mut self) {
        let displays = muelle_shell::system::displays::connected();
        self.display_ids = displays
            .iter()
            .map(|display| (display.monitor.screen, display.id.clone()))
            .collect();
        if let Some(id) = &self.config.dock_monitor {
            self.dock_display = muelle_shell::system::displays::selected(&displays, id)
                .or_else(primary_monitor)
                .map(|monitor| monitor.screen);
        }
        self.configure_edge_watcher(monitor_rects());
    }

    fn configure_edge_watcher(&mut self, monitors: Vec<RECT>) {
        // A display that is gone is no longer the one in use.
        self.followed_display = remembered_display(self.followed_display, &monitors);
        let remembered = remembered_display(self.dock_display, &monitors);
        if remembered != self.dock_display {
            muelle_shell::log::line(&format!(
                "pantallas: {}; el dock vuelve a la pantalla principal",
                monitors.len()
            ));
        }
        self.dock_display = remembered
            .filter(|_| self.config.hides_automatically() || self.config.dock_monitor.is_some());
        let screens = if self.config.hides_automatically() && !self.config.dock_all_displays {
            monitors
                .into_iter()
                .filter(|screen| {
                    self.config.dock_monitor.is_none() || Some(*screen) == self.dock_display
                })
                .collect()
        } else if self.config.hides_automatically() {
            // A Dock on each display, each brought out at its own edge (#235).
            monitors
        } else {
            Vec::new()
        };
        // Even one display needs a reveal path independent of WM_MOUSEMOVE:
        // the desktop can cover the input strip. Reuse the shared edge observer
        // to raise our own windows on dwell, without activating another window.
        let watched: Vec<(RECT, DockEdge)> = screens
            .into_iter()
            .map(|screen| (screen, self.position_on(screen)))
            .collect();
        let watch_dock = !watched.is_empty();
        edge_watch::set_dock_monitors(watched);
        // Both hiding modes of the menu bar reveal it at the top edge; the
        // intelligent one while a window covers it (issue #61).
        let enabled = watch_dock
            || (self.menubar.is_some()
                && (self.config.menu_bar_auto_hide || self.config.menu_bar_smart_hide));
        if enabled && self.edge_watch.is_none() {
            self.edge_watch = EdgeWatch::start(self.input)
                .inspect_err(|error| {
                    muelle_shell::log::line(&format!("bordes de pantalla: {error:#}"))
                })
                .ok();
        } else if !enabled && self.edge_watch.take().is_some() {
            // SAFETY: This timer belongs to our UI thread.
            unsafe {
                let _ = KillTimer(Some(self.input), EDGE_TIMER);
            }
        }
    }

    pub(super) fn edge_changed(&mut self) -> Result<()> {
        // Explorer can recreate a secondary taskbar while the dock is running.
        // Check on monitor entry so it is transparent before the edge dwell.
        if self.config.hides_automatically() && taskbar::needs_visibility_repair() {
            self.repair_taskbar()?;
        }
        let (target, wait) = edge_watch::pending();
        let on_dock_edge = matches!(target, Some(EdgeTarget::Dock(screen))
            if self.stage.as_ref().is_some_and(|stage| stage.key.screen == screen));
        self.arm_edge_timer(wait);
        if !on_dock_edge
            && self.config.hides_automatically()
            && !self.hovering
            && self.slide.target == 0.0
        {
            // SAFETY: Existing hide timer on the dock input window.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
        Ok(())
    }

    pub(super) fn arm_edge_timer(&self, wait: Option<std::time::Duration>) {
        // SAFETY: One-shot timer on the window receiving edge notifications.
        unsafe {
            let _ = KillTimer(Some(self.input), EDGE_TIMER);
            if let Some(wait) = wait {
                SetTimer(Some(self.input), EDGE_TIMER, millis(wait).max(1), None);
            }
        }
    }

    pub(super) fn edge_rested(&mut self) -> Result<()> {
        self.arm_edge_timer(None);
        if self.edge_watch.is_none() {
            return Ok(());
        }
        let mut point = POINT::default();
        // SAFETY: Valid output for this call.
        unsafe { GetCursorPos(&mut point)? };
        match edge_watch::poll(point) {
            Reveal::Wait(wait) => self.arm_edge_timer(Some(wait)),
            Reveal::Ready(EdgeTarget::MenuBar(id)) => {
                if let Some(bar) = self.menubar.as_mut().and_then(|bar| bar.bar_mut(id)) {
                    bar.edge_rested(&self.gfx, point)?;
                }
                if let Some(bar) = &mut self.menubar {
                    bar.sync_music_meter();
                }
            }
            Reveal::Ready(EdgeTarget::Dock(screen)) => self.reveal_dock(point, screen)?,
            Reveal::Idle => self.edge_changed()?,
        }
        Ok(())
    }

    pub(super) fn reveal_dock(&mut self, point: POINT, screen: RECT) -> Result<()> {
        // With a Dock on every display, each comes out on its own: the main
        // one never moves to another display.
        if self.config.dock_all_displays
            && self
                .stage
                .as_ref()
                .is_some_and(|stage| stage.key.screen != screen)
        {
            return match self.dock_mirrors.iter().position(|m| m.screen == screen) {
                Some(index) => self.reveal_dock_mirror(index, point),
                None => Ok(()),
            };
        }
        let mouse_down = mouse_down();
        // Why the dock stays away, if it does.
        let refused = if self.config.dock_monitor.is_some() && self.dock_display != Some(screen) {
            Some("pantalla no seleccionada")
        } else if !self.config.hides_automatically() {
            Some("no se oculta")
        } else if self.hovering {
            Some("puntero sobre el dock")
        } else if self.menu_open || self.press.is_some() || self.drag_over || self.drag.is_some() {
            Some("menú o arrastre en curso")
        } else if self.switching {
            Some("Alt+Tab")
        } else if !self.flights.is_empty() {
            Some("animación de ventana")
        } else if mouse_down {
            Some("botón del ratón pulsado")
        } else if monitor_at(point).is_none_or(|monitor| monitor.screen != screen) {
            Some("el puntero ya no está en esa pantalla")
        } else if tracker::foreground_is_fullscreen(screen) {
            Some("pantalla completa")
        } else {
            None
        };
        if let Some(reason) = refused {
            // Only for another display, where nothing else shows why the
            // dock did not come: one line per rest of the pointer.
            if self
                .stage
                .as_ref()
                .is_some_and(|stage| stage.key.screen != screen)
            {
                muelle_shell::log::line(&format!(
                    "el dock no pasa a la pantalla {},{}: {reason} (al frente: {})",
                    screen.left,
                    screen.top,
                    tracker::foreground_class()
                ));
            }
            return Ok(());
        }
        let switched = self
            .stage
            .as_ref()
            .is_none_or(|stage| stage.key.screen != screen);
        if switched {
            // Everything tied to the display it leaves. Windows tells the
            // dock of the new scale during the move, while it is busy here.
            self.close_preview();
            self.stop_mascot();
            self.weather_environment_changed(true);
            self.dock_display = Some(screen);
            muelle_shell::log::line(&format!(
                "el dock pasa a la pantalla {},{} {}x{}",
                screen.left,
                screen.top,
                screen.right - screen.left,
                screen.bottom - screen.top
            ));
            self.amount = Spring::at(0.0, HOVER_OMEGA);
            self.slide = Spring::at(1.0, self.config.dock_auto_hide_speed.omega());
            self.fullscreen = false;
            // Windows moves the window at once but shows its new content a
            // few frames later: meanwhile the old dock, at the other
            // display's scale, flashed at the new place before sliding in.
            // Keep the window out of view until the new content is there.
            self.set_moving(true);
            if let Err(error) = self
                .refresh_dock()
                .and_then(|()| self.on_commit(DOCK_MOVED))
            {
                self.set_moving(false);
                return Err(error);
            }
            // Intelligent hiding now judges the app in front from here.
            self.update_smart_hiding()?;
        }
        if self
            .stage
            .as_ref()
            .is_some_and(|stage| stage.spans_reveal(point))
        {
            return self.on_mouse_move();
        }
        self.slide.target = 0.0;
        self.last_frame = Instant::now();
        // SAFETY: Leaving the edge or entering the dock re-arms the hide
        // delay. Cancel any delay left over from the previous monitor.
        unsafe {
            let _ = KillTimer(Some(self.input), HIDE_TIMER);
        }
        self.place_windows()?;
        self.render()
    }

    /// The display of the window in front, when it is one of the user's.
    fn focused_display(&self) -> Option<RECT> {
        let front = tracker::foreground_window();
        self.windows
            .iter()
            .any(|window| window.hwnd == front)
            .then(|| tracker::visible_rect(front))
            .flatten()
            .and_then(|rect| {
                monitor_at(POINT {
                    x: rect.left + (rect.right - rect.left) / 2,
                    y: rect.top + (rect.bottom - rect.top) / 2,
                })
            })
            .map(|monitor| monitor.screen)
    }

    /// With "dim the menu bar on other displays": notes the display of the
    /// window in front; `update_fullscreen` dims the bars of the others. The
    /// desktop or a tool window in front keeps the last one.
    pub(super) fn follow_focus(&mut self) {
        self.followed_display = if self.config.menu_bar_dim_inactive {
            self.focused_display().or(self.followed_display)
        } else {
            None
        };
    }

    /// Keeps the dock's window out of view, or shows it again. Cloaking
    /// leaves the window where it is and still taking the pointer.
    pub(super) fn set_moving(&mut self, moving: bool) {
        if self.moving_since.is_some() == moving {
            return;
        }
        self.moving_since = moving.then(Instant::now);
        let cloak = BOOL::from(moving);
        // SAFETY: Our own window; the value outlives the call.
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.visual,
                DWMWA_CLOAK,
                (&raw const cloak).cast(),
                size_of::<BOOL>() as u32,
            );
        }
    }

    /// Posts `message` to the dock once the compositor has taken everything
    /// changed so far.
    pub(super) fn on_commit(&self, message: u32) -> Result<()> {
        let input = self.input.0 as isize;
        self.gfx.compositor.RequestCommitAsync()?.SetCompleted(
            &AsyncActionCompletedHandler::new(move |_, _| {
                // SAFETY: Only a message with no data is posted to our window.
                unsafe {
                    let _ =
                        PostMessageW(Some(HWND(input as *mut _)), message, WPARAM(0), LPARAM(0));
                }
                Ok(())
            }),
        )?;
        Ok(())
    }

    /// What shows of the app windows on screen in this virtual desktop:
    /// none minimized or on another desktop. Asked only with the desktop
    /// in front (see `desktop_overlap`).
    fn shown_windows(&self) -> Vec<RECT> {
        self.windows
            .iter()
            .filter(|window| !window.minimized && !tracker::is_cloaked(HWND(window.hwnd as *mut _)))
            .filter_map(|window| tracker::visible_rect(window.hwnd))
            .collect()
    }

    pub(super) fn update_smart_hiding(&mut self) -> Result<()> {
        // Paused under automatic hiding: no competing overlap controller and
        // no native geometry query for a policy that cannot affect visibility.
        let covered = !self.config.auto_hide
            && self.config.smart_hide
            && self.stage.as_ref().is_some_and(|stage| {
                let front = tracker::foreground_window();
                let dock = stage.screen_rect(Rect {
                    x: 0.0,
                    y: 0.0,
                    width: stage.layout.width,
                    height: stage.layout.height,
                });
                // What shows of it: its invisible resize borders reaching
                // into the dock must not hide it.
                let desktop = tracker::is_wallpaper(HWND(front as *mut _));
                let app_overlap = if desktop {
                    Some(desktop_overlap(dock, &self.shown_windows()))
                } else {
                    self.windows
                        .iter()
                        .any(|window| window.hwnd == front)
                        .then(|| app_overlap(stage.key.screen, dock, tracker::visible_rect(front)))
                        .flatten()
                };
                // The launcher shows the dock, whatever is behind it.
                !tracker::is_launcher(HWND(front as *mut _))
                    && smart_covered(app_overlap, desktop, self.smart_hidden)
            });
        if covered != self.smart_hidden {
            self.smart_hidden = covered;
            self.hide_if_unused()?;
            self.render()?;
        } else {
            // The app in front may cover another display's Dock alone.
            self.hide_unused_dock_mirrors();
        }
        Ok(())
    }

    pub(super) fn update_fullscreen(&mut self) -> Result<()> {
        if self.flush_display_apps() {
            self.refresh()?;
            self.sync_preview()?;
        }
        // The window in front is where the user works: note where it is now.
        let front = tracker::foreground_window();
        if self.windows.iter().any(|window| window.hwnd == front) {
            self.remember_rect(front);
        }
        let Some(monitor) = primary_monitor() else {
            return Ok(());
        };
        let bar_fullscreen = tracker::foreground_is_fullscreen(monitor.screen);
        // The bar follows what its display shows, not only the window in
        // front: a game or video stays full screen while the user works on
        // another display.
        let bar_display_fullscreen =
            bar_fullscreen || tracker::display_is_fullscreen(monitor.screen);
        self.sync_desktop_corner_state(monitor, !bar_display_fullscreen);
        let mut mirror_fullscreen = self.update_dock_mirrors_fullscreen()?;
        let fullscreen = self.dock_monitor().map_or(bar_fullscreen, |dock| {
            if dock.screen == monitor.screen {
                bar_fullscreen
            } else {
                tracker::foreground_is_fullscreen(dock.screen)
            }
        });
        if let Some(bar) = &mut self.menubar {
            // A lone bar has no other display's bar to tell it from.
            let followed = self
                .followed_display
                .filter(|_| bar.mirrors_mut().next().is_some());
            // An auxiliary bar failure must not strand a hidden dock.
            if let Err(error) = bar
                .set_dimmed(menu_bar_dimmed_on(followed, monitor.screen))
                .and_then(|()| bar.set_visible(!bar_display_fullscreen))
            {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("visibilidad de la barra superior: {error:#}"));
            }
            // Runs when a window comes to the front and once it stops moving:
            // its title bar must not open, or be dropped, under the bar.
            for strip in bar.reserved_strips() {
                tracker::keep_below(front, strip);
            }
            // Intelligent hiding (issue #61): the same test as the dock's,
            // against the bar's strip.
            let covered = self.config.menu_bar_smart_hide
                && self.windows.iter().any(|window| window.hwnd == front)
                && tracker::visible_rect(front)
                    .is_some_and(|rect| rects_overlap(bar.bounds(), rect));
            if let Err(error) = bar.set_covered(&self.gfx, covered) {
                muelle_shell::log::line(&format!("ocultación inteligente de la barra: {error:#}"));
            }
            // The copies on the other displays, each for its own display.
            let front_rect = (self.config.menu_bar_smart_hide
                && self.windows.iter().any(|window| window.hwnd == front))
            .then(|| tracker::visible_rect(front))
            .flatten();
            for (display, mirror) in bar.mirrors_mut() {
                let full = tracker::display_is_fullscreen(display);
                mirror_fullscreen |= full;
                let result = mirror
                    .set_dimmed(menu_bar_dimmed_on(followed, display))
                    .and_then(|()| mirror.set_visible(!full))
                    .and_then(|()| {
                        mirror.set_covered(
                            &self.gfx,
                            front_rect.is_some_and(|rect| rects_overlap(mirror.bounds(), rect)),
                        )
                    });
                if let Err(error) = result {
                    muelle_shell::log::line(&format!("barra superior en otra pantalla: {error:#}"));
                }
            }
            bar.sync_music_meter();
        }
        // Windows sometimes omits the shell event when a full-screen app
        // closes or switches desktops. Poll only while our UI is hidden.
        // SAFETY: `self.input` is a live window on this UI thread.
        unsafe {
            if fullscreen
                || (bar_display_fullscreen && self.desktop_corner.is_some())
                || ((bar_display_fullscreen || mirror_fullscreen) && self.menubar.is_some())
            {
                SetTimer(
                    Some(self.input),
                    FULLSCREEN_TIMER,
                    FULLSCREEN_RECHECK_MS,
                    None,
                );
            }
        }
        if fullscreen != self.fullscreen {
            muelle_shell::log::line(&format!(
                "{} por pantalla completa (al frente: {})",
                if fullscreen { "se oculta" } else { "vuelve" },
                tracker::foreground_class()
            ));
            let previous = self.fullscreen;
            self.fullscreen = fullscreen;
            if fullscreen {
                // Nothing of the dock's stays over a full-screen app.
                crate::flight::stand_in::stand_down();
                self.stop_mascot();
                self.close_preview();
                self.close_group_view();
                self.close_folder_stack();
                self.hovering = false;
                self.amount = Spring::at(0.0, HOVER_OMEGA);
                self.press = None;
                self.drag = None;
                self.ghost = None;
                self.stop_drag_input();
            }
            if let Err(error) = self.place_windows() {
                self.fullscreen = previous;
                return Err(error);
            }
            if !fullscreen {
                self.schedule_stand_in();
            }
            // The desktop is back after the lock screen: sample it again.
            if fullscreen {
                self.behind_lock_screen = tracker::foreground_is_lock_screen();
            } else if std::mem::take(&mut self.behind_lock_screen) {
                super::events::queue_backdrop_recovery(self.input);
            }
            // Windows only moved here: stop or resume the dock shimmer now, since an idle dock
            // may not draw another frame.
            if let Some(stage) = &self.stage {
                stage.scene.set_shimmer_visible(self.dock_on_screen())?;
            }
        }
        if !fullscreen
            && (!bar_display_fullscreen || self.desktop_corner.is_none())
            && (!bar_fullscreen || self.menubar.is_none())
        {
            // SAFETY: This UI thread owns the timer.
            unsafe {
                let _ = KillTimer(Some(self.input), FULLSCREEN_TIMER);
            }
        }
        self.update_smart_hiding()?;
        // Updating an app name can fail transiently; it must never prevent
        // the dock or bar from returning after full-screen mode.
        if let Err(error) = self.update_menu_bar_app() {
            eprintln!("muelle: nombre de la barra superior: {error:#}");
        }
        self.sync_companion();
        self.sync_weather();
        self.schedule_bar_tint();
        Ok(())
    }

    pub(super) fn sync_desktop_corner(&mut self) {
        let Some(monitor) = primary_monitor() else {
            return;
        };
        let fullscreen = tracker::foreground_is_fullscreen(monitor.screen)
            || tracker::display_is_fullscreen(monitor.screen);
        self.sync_desktop_corner_state(monitor, !fullscreen);
    }

    pub(super) fn sync_desktop_corner_state(&mut self, monitor: Monitor, visible: bool) {
        if self.desktop_corner.is_none() {
            match crate::desktop_corner::DesktopCorner::create() {
                Ok(corner) => self.desktop_corner = Some(corner),
                Err(error) => {
                    muelle_shell::log::line(&format!("esquina mostrar escritorio: {error:#}"));
                    return;
                }
            }
        }
        if let Some(corner) = &mut self.desktop_corner
            && let Err(error) = corner.sync(monitor.screen, monitor.scale, visible)
        {
            muelle_shell::log::line(&format!("esquina mostrar escritorio: {error:#}"));
        }
    }

    pub(super) fn on_appbar_notice(&mut self, notice: usize) -> Result<()> {
        match notice {
            // Windows notifications may be missing or unreliable, so use them
            // only as a signal to recheck the state.
            ABN_FULLSCREENAPP => self.update_fullscreen(),
            // The dock's own reservation can trigger this. The strip changes
            // only with the screen or dock size, already handled by `refresh`.
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
pub(in crate::app) mod tests;

fn dock_edge(position: DockPosition) -> DockEdge {
    match position {
        DockPosition::Bottom => DockEdge::Bottom,
        DockPosition::Left => DockEdge::Left,
        DockPosition::Right => DockEdge::Right,
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn a_display_that_is_gone_or_moved_is_forgotten() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let laptop = rect(0, 0, 1920, 1080);
        let external = rect(1920, 0, 4480, 1440);
        // Still connected: the dock stays on it.
        assert_eq!(
            remembered_display(Some(external), &[laptop, external]),
            Some(external)
        );
        // Windows+P "PC screen only", or unplugged: back to the primary.
        assert_eq!(remembered_display(Some(external), &[laptop]), None);
        // Extended again later: the dock does not jump back by itself.
        // Rearranged to the left of the laptop: another place, forgotten.
        assert_eq!(
            remembered_display(Some(external), &[laptop, rect(-2560, 0, 0, 1440)]),
            None
        );
        assert_eq!(remembered_display(None, &[laptop, external]), None);
    }

    #[test]
    fn with_the_desktop_in_front_each_dock_stays_away_while_a_window_covers_it() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        // A Dock along the bottom of a second display.
        let dock = rect(2400, 1000, 3360, 1080);
        let maximized = rect(1920, 0, 3840, 1040);
        let small = rect(2000, 100, 2600, 500);
        let elsewhere = rect(0, 0, 1920, 1040);
        // The desktop clicked on the first display: the maximized window on
        // the second still covers its Dock (#295).
        assert!(smart_covered(
            Some(desktop_overlap(dock, &[elsewhere, maximized])),
            true,
            false
        ));
        // A window that leaves it room, or none at all after Win+D.
        assert!(!desktop_overlap(dock, &[small, elsewhere]));
        assert!(!smart_covered(Some(desktop_overlap(dock, &[])), true, true));
    }
}
