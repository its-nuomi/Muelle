//! Window tracking, restore/minimize flights and Alt+Tab following.

use std::{collections::HashMap, sync::atomic::Ordering, time::Instant};

use anyhow::Result;
use muelle_core::{bounce, frame::DockEdge, layout::Rect, roster::Roster};
use muelle_shell::{
    launcher, power, status,
    system::{animations_enabled, monitor_at, set_window_transitions, window_screen},
    tracker::{self, TrackedWindow},
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU,
            VK_RIGHT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
        },
        WindowsAndMessaging::{GW_HWNDNEXT, GetWindow, IsIconic, KillTimer, SetTimer},
    },
};

use crate::flight::{Flight, Placement as FlightPlacement, stand_in};

use super::{
    App, Bounce, EXTERNAL_LAUNCH_HOPS, Entry, HIDE_DELAY_MS, HIDE_TIMER, LAST_FRONT,
    MAX_PENDING_CREATED, Outside, Role, STAND_IN_DELAY_MS, STAND_IN_TIMER, SWITCHER_APPEAR,
    SWITCHER_ECHO, SWITCHER_POLL_MS, SWITCHER_TIMER, SwitcherFollow,
    feedback::active_attention_window,
    preferences::{explorer_id, save_settings},
    window_id, window_of,
};

/// How long a dock that came out for a minimize stays after the genie has
/// landed, so the window is seen arriving in it.
const MINIMIZE_PEEK_HOLD: f32 = 0.8;

fn record_created_window(pending: &mut Vec<isize>, hwnd: isize) {
    if hwnd == 0 || pending.len() >= MAX_PENDING_CREATED || pending.contains(&hwnd) {
        return;
    }
    pending.push(hwnd);
}

/// Ends launching bounces at the current hop's landing once their app has a
/// window on screen: one in the notification area is running without any.
fn finish_launching_bounces(
    bounces: &mut HashMap<String, Bounce>,
    windows: &[TrackedWindow],
    now: Instant,
) {
    for (id, bounce) in bounces {
        if bounce.launching && windows.iter().any(|window| window.app_id == *id) {
            let elapsed = now.duration_since(bounce.start).as_secs_f32();
            let landing = bounce::end_of_hop(elapsed);
            bounce.until = Some(bounce.until.map_or(landing, |limit| limit.min(landing)));
        }
    }
}

/// Apps that opened their first window from outside the dock (Start menu,
/// File Explorer, Desktop, Search) in this `HSHELL_WINDOWCREATED` batch.
///
/// Virtual-desktop switches and minimized-window restores never emit
/// `HSHELL_WINDOWCREATED`, so they never enter this list. Secondary windows
/// of already-running apps, browser profile refinements, and apps already
/// bouncing from a dock click are filtered out.
fn newly_launched_apps(
    created_hwnds: &[isize],
    windows: &[TrackedWindow],
    roster: &Roster,
    bounces: &HashMap<String, Bounce>,
) -> Vec<String> {
    let mut launched = Vec::new();
    for window in windows {
        if !created_hwnds.contains(&window.hwnd) {
            continue;
        }
        let id = &window.app_id;
        if roster.is_running(id) || bounces.contains_key(id) {
            continue;
        }
        if let Some(profile) = muelle_shell::browser_profiles::Profile::parse(id)
            && profile.is_default()
            && (roster.is_running(&profile.executable) || bounces.contains_key(&profile.executable))
        {
            continue;
        }
        if !launched.iter().any(|seen| seen == id) {
            launched.push(id.clone());
        }
    }
    launched
}

/// Where the switcher's selection lands once the windows marked `false` in
/// `alive` close: it stays at the same place in the list (the next window
/// takes the closed one's place), or on the new last one. `None` if none is
/// left.
pub(super) fn selection_after_closing(index: usize, alive: &[bool]) -> Option<usize> {
    let left = alive.iter().filter(|&&on| on).count();
    if left == 0 {
        return None;
    }
    let closed_before = alive[..index.min(alive.len())]
        .iter()
        .filter(|&&on| !on)
        .count();
    Some((index - closed_before).min(left - 1))
}

fn rect_intersects(a: RECT, b: RECT) -> bool {
    a.left.max(b.left) < a.right.min(b.right) && a.top.max(b.top) < a.bottom.min(b.bottom)
}

fn rect_center(rect: RECT) -> POINT {
    POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    }
}

fn fit_slot(rect: Rect, aspect: f32) -> RECT {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let (width, height) = if aspect >= 1.0 {
        (rect.width, rect.width / aspect)
    } else {
        (rect.height * aspect, rect.height)
    };
    let left = rect.x + (rect.width - width) / 2.0;
    let top = rect.y + (rect.height - height) / 2.0;
    RECT {
        left: left as i32,
        top: top as i32,
        right: (left + width).round().max(left + 1.0) as i32,
        bottom: (top + height).round().max(top + 1.0) as i32,
    }
}

/// The windows a sync should fold into the Dock: minimized now, not already
/// minimized or flying, and on screen at the previous sync. A window that
/// comes back already minimized, as one does on returning to its virtual
/// desktop (Windows cloaks it while another desktop is shown, so it leaves the
/// tracked list), was never seen minimizing and must not replay the Genie.
fn newly_minimized_for_genie(
    minimized_after: &[isize],
    minimized_before: &[isize],
    visible_before: &[isize],
) -> Vec<isize> {
    minimized_after
        .iter()
        .copied()
        .filter(|hwnd| !minimized_before.contains(hwnd) && visible_before.contains(hwnd))
        .collect()
}

/// Picks the display that should host a Genie flight for a window rectangle.
/// Prefers the window's own display so cross-monitor minimizes and restores
/// animate on the monitor where the window actually lives instead of failing
/// an intersection test against another monitor's Dock.
fn resolve_flight_screen(
    window_monitor: Option<RECT>,
    rect_monitor: Option<RECT>,
    frame: RECT,
    primary: RECT,
) -> RECT {
    if let Some(screen) = window_monitor
        && rect_intersects(frame, screen)
    {
        return screen;
    }
    if let Some(screen) = rect_monitor
        && rect_intersects(frame, screen)
    {
        return screen;
    }
    primary
}

/// Synthetic landing slot flush against a display's Dock edge when the window
/// minimizes or restores on a monitor that currently has no Dock rendered on it.
fn edge_fallback_slot(screen: RECT, edge: DockEdge, icon_px: f32, aspect: f32) -> RECT {
    let side = icon_px.clamp(24.0, 128.0);
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let (width, height) = if aspect >= 1.0 {
        (side, (side / aspect).max(1.0))
    } else {
        ((side * aspect).max(1.0), side)
    };
    let w = width.round().max(1.0) as i32;
    let h = height.round().max(1.0) as i32;
    let cx = screen.left + (screen.right - screen.left) / 2;
    let cy = screen.top + (screen.bottom - screen.top) / 2;
    match edge {
        DockEdge::Bottom => {
            let left = cx - w / 2;
            RECT {
                left,
                top: screen.bottom - h,
                right: left + w,
                bottom: screen.bottom,
            }
        }
        DockEdge::Left => {
            let top = cy - h / 2;
            RECT {
                left: screen.left,
                top,
                right: screen.left + w,
                bottom: top + h,
            }
        }
        DockEdge::Right => {
            let top = cy - h / 2;
            RECT {
                left: screen.right - w,
                top,
                right: screen.right,
                bottom: top + h,
            }
        }
    }
}

#[derive(Clone, Copy)]
struct FlightTarget {
    slot: RECT,
    behind: Option<HWND>,
}

/// Returns whichever live window is lower in Z-order so full-screen overlays
/// inserted after it sit strictly below both the Dock and the top menu bar.
fn lowest_z_order(a: Option<HWND>, b: Option<HWND>) -> Option<HWND> {
    match (a, b) {
        (Some(first), Some(second)) if first != second => {
            let mut cur = first;
            for _ in 0..128 {
                // SAFETY: Read-only Z-order walk between live windows.
                let Ok(next) = (unsafe { GetWindow(cur, GW_HWNDNEXT) }) else {
                    break;
                };
                if next == second {
                    return Some(second);
                }
                cur = next;
            }
            Some(first)
        }
        (first, second) => first.or(second),
    }
}

impl App {
    fn stage_slot_for(
        stage: &super::Stage,
        entries: &[super::Entry],
        id: &str,
        aspect: f32,
    ) -> Option<RECT> {
        // An app in a group lives in its group's icon.
        let index = entries
            .iter()
            .position(|entry| entry.id.as_deref() == Some(id))
            .or_else(|| {
                entries
                    .iter()
                    .position(|entry| entry.members.iter().any(|member| member == id))
            })?;
        let rect = stage.frame.rect(stage.layout.slots.get(index)?.rect);
        Some(fit_slot(rect, aspect))
    }

    fn flight_app_id(&self, hwnd: isize, allow_thumbnail: bool) -> Option<String> {
        if allow_thumbnail && self.config.show_minimized {
            Some(window_id(hwnd))
        } else {
            self.windows
                .iter()
                .find(|window| window.hwnd == hwnd)
                .map(|window| window.app_id.clone())
        }
    }

    fn menubar_hwnd_for(&self, screen: RECT) -> Option<HWND> {
        self.menubar.as_ref().and_then(|bar| bar.window_on(screen))
    }

    fn flight_behind_for(&self, screen: RECT, allow_over_thumbnails: bool) -> Option<HWND> {
        let dock = if self
            .stage
            .as_ref()
            .is_some_and(|stage| stage.key.screen == screen)
        {
            (!(allow_over_thumbnails && self.config.show_minimized)).then_some(self.visual)
        } else {
            self.dock_mirrors
                .iter()
                .find(|mirror| mirror.screen == screen)
                .map(|mirror| mirror.visual)
        };
        lowest_z_order(dock, self.menubar_hwnd_for(screen))
    }

    fn screen_is_fullscreen(&self, screen: RECT) -> bool {
        if self
            .stage
            .as_ref()
            .is_some_and(|stage| stage.key.screen == screen)
        {
            return self.fullscreen;
        }
        if let Some(mirror) = self.dock_mirrors.iter().find(|m| m.screen == screen) {
            return mirror.fullscreen;
        }
        tracker::foreground_is_fullscreen(screen)
    }

    /// Screen rectangle, at rest and with the window's aspect ratio, where a
    /// minimized window flies on `screen`, plus the Dock window it should pass
    /// behind (if a Dock lives on `screen`).
    fn flight_target(&self, screen: RECT, hwnd: isize, aspect: f32) -> Option<FlightTarget> {
        let bar = self.menubar_hwnd_for(screen);
        if let Some(stage) = self
            .stage
            .as_ref()
            .filter(|stage| stage.key.screen == screen)
        {
            let id = self.flight_app_id(hwnd, true)?;
            let slot = Self::stage_slot_for(stage, &self.entries, &id, aspect)?;
            let dock = (!self.config.show_minimized).then_some(self.visual);
            return Some(FlightTarget {
                slot,
                behind: lowest_z_order(dock, bar),
            });
        }
        if let Some(mirror) = self.dock_mirrors.iter().find(|m| m.screen == screen)
            && let Some(stage) = &mirror.stage
            && let Some(id) = self.flight_app_id(hwnd, false)
            && let Some(slot) = Self::stage_slot_for(stage, &stage.key.entries, &id, aspect)
        {
            return Some(FlightTarget {
                slot,
                behind: lowest_z_order(Some(mirror.visual), bar),
            });
        }
        let scale = monitor_at(rect_center(screen)).map_or_else(
            || self.stage.as_ref().map_or(1.0, |stage| stage.scale),
            |monitor| monitor.scale,
        );
        let icon_px = self.config.effective_icon_size() as f32 * scale;
        Some(FlightTarget {
            slot: edge_fallback_slot(screen, self.position_on(screen), icon_px, aspect),
            behind: bar,
        })
    }

    /// A window is about to minimize and still on screen (`minimize_hook`):
    /// its program waits while this puts up the stand-in and lets it reach
    /// the screen, so the window is never missing from it. The rest waits
    /// for the minimize itself (`on_minimize_start`), which can still be
    /// called off.
    pub(super) fn on_pre_minimize(&mut self, hwnd: isize) -> Result<()> {
        if self.minimized.contains(&hwnd) || !self.windows.iter().any(|window| window.hwnd == hwnd)
        {
            return Ok(());
        }
        self.show_stand_ins(&[hwnd]);
        if self.flights.iter().any(|flight| flight.hwnd == hwnd) {
            // SAFETY: Waits for the next composition; returns at once on error.
            unsafe {
                let _ = windows::Win32::Graphics::Dwm::DwmFlush();
            }
        }
        Ok(())
    }

    /// A window starts minimizing: put it in the dock right away and fly it there.
    pub(super) fn on_minimize_start(&mut self, hwnd: isize) -> Result<()> {
        if self.minimized.contains(&hwnd) || !self.windows.iter().any(|window| window.hwnd == hwnd)
        {
            return Ok(());
        }
        // The window has already vanished (its system transition is off):
        // the stand-in goes up before anything else, or the desktop shows.
        self.show_stand_ins(&[hwnd]);
        self.minimized.push(hwnd);
        // The dock alone: a minimize changes nothing on the menu bar (its
        // app name follows the foreground change), and redrawing the bar
        // here held the genie on its stand-in (issue #120).
        // `refresh_dock` updates `self.entries` for this display and syncs
        // live thumbnails to match.
        self.refresh_dock()?;
        self.aim_flights();
        self.peek_for_minimize(hwnd)
    }

    /// As on macOS, a hidden dock comes out to take in a window minimized on
    /// its display, then hides again once the genie has landed.
    fn peek_for_minimize(&mut self, hwnd: isize) -> Result<()> {
        let flight = self.flights.iter().find(|flight| flight.hwnd == hwnd);
        let screen = flight.map(Flight::screen).or_else(|| window_screen(hwnd));
        let on_dock_display = self
            .stage
            .as_ref()
            .is_some_and(|stage| Some(stage.key.screen) == screen);
        if !on_dock_display {
            return Ok(());
        }
        let landing = if flight.is_some() {
            self.config.genie_speed.seconds()
        } else {
            0.0
        };
        self.peek_for_attention(landing + MINIMIZE_PEEK_HOLD)
    }

    /// Live thumbnails exist only for minimized windows currently shown on this
    /// dock's display: none while they hide in their app's icon or live on
    /// another display, so DWM draws nothing extra and never leaves orphaned
    /// thumbnails behind when the dock switches monitors (issue #264).
    pub(super) fn sync_thumbnails(&mut self) {
        let shown =
            shown_thumbnail_windows(self.config.show_minimized, &self.entries, &self.minimized);
        self.thumbnails.sync(&shown);
    }

    /// Turns off the system's transitions for every tracked window. Windows
    /// starts its own minimize animation before the dock hears about the
    /// minimize, and it cannot be cancelled afterwards, so it has to be off in
    /// advance for the genie to be the only animation. Re-asserted on sync
    /// because some apps (such as Firefox's `nsWindow`) reset
    /// `DWMWA_TRANSITIONS_FORCEDISABLED` back to `FALSE` during frame or state
    /// changes (issue #253).
    pub(super) fn calm_windows(&mut self) {
        if !self.config.genie || !animations_enabled() {
            stand_in::release();
            crate::minimize_hook::stop();
            return;
        }
        crate::minimize_hook::follow(self.windows.iter().map(|window| window.hwnd));
        self.schedule_stand_in();
        let windows = &self.windows;
        self.calmed
            .retain(|hwnd| windows.iter().any(|window| window.hwnd == *hwnd));
        for window in windows {
            set_window_transitions(window.hwnd, false);
            if !self.calmed.contains(&window.hwnd) {
                self.calmed.push(window.hwnd);
            }
        }
    }

    /// Readies the stand-in for the next minimize shortly, once the focus
    /// has settled (see `STAND_IN_TIMER`).
    pub(super) fn schedule_stand_in(&self) {
        // SAFETY: Timer on our own window.
        unsafe { SetTimer(Some(self.input), STAND_IN_TIMER, STAND_IN_DELAY_MS, None) };
    }

    /// The stand-in host waits on the dock's display with the window at the
    /// front armed in it, so a minimize shows its stand-in within a refresh
    /// (#249). Not while an app is full screen there, where nothing flies.
    pub(super) fn ready_stand_in(&mut self) -> Result<()> {
        if !self.config.genie || !animations_enabled() {
            stand_in::release();
            return Ok(());
        }
        let Some(screen) = self.stage.as_ref().map(|stage| stage.key.screen) else {
            stand_in::stand_down();
            return Ok(());
        };
        if self.fullscreen {
            stand_in::stand_down();
            return Ok(());
        }
        let front = tracker::foreground_window();
        // SAFETY: Read-only state of a window that may have closed.
        let armed = (self.windows.iter().any(|window| window.hwnd == front)
            && !unsafe { IsIconic(HWND(front as *mut _)) }.as_bool()
            && window_screen(front) == Some(screen))
        .then_some(front);
        stand_in::stand_by(screen, armed, self.flight_behind_for(screen, false));
        Ok(())
    }

    /// Re-disables DWM transitions on one tracked window (e.g. right after it
    /// gains focus or before a genie restore flight hands back to the real
    /// window, issue #253).
    pub(super) fn calm_window(&mut self, hwnd: isize) {
        if !self.config.genie
            || !animations_enabled()
            || !self.windows.iter().any(|window| window.hwnd == hwnd)
        {
            return;
        }
        set_window_transitions(hwnd, false);
        if !self.calmed.contains(&hwnd) {
            self.calmed.push(hwnd);
        }
    }

    pub(super) fn restore_transitions(&mut self) {
        for hwnd in self.calmed.drain(..) {
            set_window_transitions(hwnd, true);
        }
    }

    /// Brings windows to the front. A minimized one flies out of the dock if
    /// it flew in; otherwise it gets its system transitions back first, so it
    /// returns with the system's restore animation (the next `sync` turns
    /// them off again).
    pub(crate) fn activating(&mut self, windows: Vec<isize>) -> Option<Outside> {
        if self.start_restore_flight(&windows) {
            // `tick` restores the window when the genie reaches full size.
            return None;
        }
        for hwnd in &windows {
            if self.minimized.contains(hwnd) {
                set_window_transitions(*hwnd, true);
                self.calmed.retain(|calmed| calmed != hwnd);
            }
        }
        Some(Outside::Activate(windows))
    }

    /// Flies out of the dock the window that activating `windows` would
    /// restore. `false` if the genie does not apply and the caller must
    /// restore it directly.
    pub(super) fn start_restore_flight(&mut self, windows: &[isize]) -> bool {
        if !self.config.genie
            || !animations_enabled()
            || self.flights.iter().any(|flight| !flight.is_settling())
        {
            return false;
        }
        if !self.flights.is_empty() {
            self.flights.clear();
        }
        // Activation restores a window only when all of them are minimized,
        // and then only the first.
        let Some(&hwnd) = windows.first() else {
            return false;
        };
        // The tracker can lag behind a rapid restore/minimize. Never play an
        // old snapshot over a window that is already visible again.
        if !windows.iter().all(|window| unsafe {
            windows::Win32::UI::WindowsAndMessaging::IsIconic(HWND(*window as *mut _)).as_bool()
        }) {
            return false;
        }
        let Some(position) = self.snapshots.iter().position(|(owner, _)| *owner == hwnd) else {
            return false;
        };
        let Some(primary_screen) = self.stage.as_ref().map(|stage| stage.key.screen) else {
            return false;
        };
        let flight = self.snapshots.get(position).and_then(|(_, snapshot)| {
            let saved = snapshot.window();
            // Require a live monitor containing the saved rectangle; if that
            // display was unplugged, `Flight::restore` cleanly falls back.
            let screen = monitor_at(rect_center(saved))
                .map(|monitor| monitor.screen)
                .filter(|&screen| rect_intersects(saved, screen))
                .unwrap_or(primary_screen);
            if self.screen_is_fullscreen(screen) {
                return None;
            }
            let FlightTarget { slot, behind } =
                self.flight_target(screen, hwnd, snapshot.aspect())?;
            Flight::restore(
                &self.gfx,
                hwnd,
                snapshot,
                slot,
                FlightPlacement {
                    screen,
                    edge: self.position_on(screen),
                    behind,
                },
                self.config.genie_speed.seconds(),
            )
        });
        let Some(flight) = flight else {
            return false;
        };
        self.snapshots.remove(position);
        self.flights.push(flight);
        self.last_frame = Instant::now();
        true
    }

    pub(super) fn start_flights(&mut self, windows: &[isize]) {
        self.show_stand_ins(windows);
        self.aim_flights();
    }

    /// Gives each new minimize flight its slot, now that the dock shows it.
    pub(super) fn aim_flights(&mut self) {
        let targets: Vec<(usize, Option<FlightTarget>)> = self
            .flights
            .iter()
            .enumerate()
            .filter(|(_, flight)| flight.needs_aim())
            .map(|(index, flight)| {
                (
                    index,
                    self.flight_target(flight.screen(), flight.hwnd, flight.aspect()),
                )
            })
            .collect();
        for (index, target) in targets {
            if let (Some(FlightTarget { slot, behind }), Some(flight)) =
                (target, self.flights.get_mut(index))
            {
                flight.aim(&self.gfx, slot);
                if let Some(dock) = behind {
                    flight.tuck_under(dock);
                }
            }
        }
    }

    pub(super) fn show_stand_ins(&mut self, windows: &[isize]) {
        // Respect "Animation effects" being turned off in Windows settings.
        // One genie at a time: minimizing everything at once (Win+D) would
        // otherwise take a screen snapshot per window.
        if windows.is_empty()
            || !self.config.genie
            || !animations_enabled()
            || self.flights.iter().any(|flight| !flight.is_settling())
        {
            return;
        }
        let Some(primary_screen) = self.stage.as_ref().map(|stage| stage.key.screen) else {
            return;
        };
        // `on_minimize_start` arrives while the idle message loop is still in
        // EcoQoS. Boost immediately so the stand-in beats the next DWM VSync,
        // and restore efficiency mode if no animation actually starts.
        let boosted = !self.is_animating();
        if boosted {
            power::set_thread_efficiency(false);
        }
        for &hwnd in windows {
            let last_seen = self.last_rects.get(&hwnd).copied();
            let Some((from, frame)) = tracker::rect_before_minimize(hwnd, last_seen) else {
                continue;
            };
            let screen = resolve_flight_screen(
                window_screen(hwnd),
                monitor_at(rect_center(frame)).map(|monitor| monitor.screen),
                frame,
                primary_screen,
            );
            if self.screen_is_fullscreen(screen) {
                continue;
            }
            let behind = self.flight_behind_for(screen, false);
            if let Some(flight) = Flight::start(
                &self.gfx,
                hwnd,
                from,
                frame,
                FlightPlacement {
                    screen,
                    edge: self.position_on(screen),
                    behind,
                },
                self.config.genie_speed.seconds(),
            ) {
                self.flights.retain(|existing| !existing.is_settling());
                self.flights.push(flight);
                self.last_frame = Instant::now();
                break;
            }
        }
        if boosted && !self.is_animating() {
            power::set_thread_efficiency(true);
        }
    }

    /// Alt+Tab (or Task View) opened: an auto-hidden dock comes up to show
    /// the open apps until the switcher closes. It cannot follow the
    /// selection: Windows 11's switcher reports it to no one (no accessible
    /// focus, selection or name on its items; checked with MSAA and UIA).
    pub(super) fn task_switcher_opened(&mut self) -> Result<()> {
        // Only Alt+Tab (and Ctrl+Alt+Tab). Task View shares the switcher's
        // window, and on Windows 11 its virtual desktops sit along the
        // bottom edge, where the dock would cover them.
        // SAFETY: Read-only keyboard state query.
        let alt = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) < 0 };
        // After it closes, Windows sometimes hands the focus back to the
        // switcher's hidden window for a moment: not a new Alt+Tab.
        let echo = self
            .switch_ended
            .is_some_and(|ended| ended.elapsed() < SWITCHER_ECHO)
            && tracker::task_switcher_state() != Some(true);
        if self.switching || !alt || echo {
            return Ok(());
        }
        self.switching = true;
        self.sync_companion();
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        self.flights.clear();
        self.switch_started = Instant::now();
        // SAFETY: Timers on our own window.
        unsafe {
            SetTimer(Some(self.input), SWITCHER_TIMER, SWITCHER_POLL_MS, None);
            let _ = KillTimer(Some(self.input), HIDE_TIMER);
        }
        if self.config.hides_automatically() && !self.fullscreen {
            self.slide.target = 0.0;
            self.last_frame = Instant::now();
            self.place_windows()?;
            self.render()?;
        } else {
            // An always-visible Dock may not redraw when the switcher opens.
            self.sync_weather();
        }
        if let Err(error) = self.start_following() {
            eprintln!("muelle: Alt+Tab: {error:#}");
        }
        Ok(())
    }

    pub(super) fn check_task_switcher(&mut self) -> Result<()> {
        let open = match tracker::task_switcher_state() {
            Some(shown) => shown || self.switch_started.elapsed() < SWITCHER_APPEAR,
            None => false,
        };
        if open {
            return self.follow_selection();
        }
        self.switching = false;
        self.switch_ended = Some(Instant::now());
        // SAFETY: Our own timer.
        unsafe {
            let _ = KillTimer(Some(self.input), SWITCHER_TIMER);
        }
        let result = self
            .stop_following()
            .and_then(|()| {
                // Alt+Tab may end on a window of another display.
                if self.config.menu_bar_dim_inactive {
                    self.follow_focus();
                    self.update_fullscreen()?;
                }
                Ok(())
            })
            .and_then(|()| self.hide_if_unused());
        // No followed selection means stop_following can skip rendering.
        // Resume retained clocks even if another surface failed to update.
        self.sync_weather();
        self.sync_companion();
        result
    }

    /// Starts following the switcher's selection, when it can be known:
    /// opened with Alt+Tab, and listing exactly this desktop's windows.
    ///
    /// Windows does not say which item is selected, so it is worked out the
    /// way the switcher moves: it lists the windows from the most recently
    /// used, starts on the second (the last with Alt+Shift+Tab), and each Tab
    /// moves one ahead, Shift+Tab one back.
    pub(super) fn start_following(&mut self) -> Result<()> {
        // SAFETY: Read-only keyboard state queries.
        let (alt, win, shift) = unsafe {
            (
                GetAsyncKeyState(i32::from(VK_MENU.0)) < 0,
                GetAsyncKeyState(i32::from(VK_LWIN.0)) < 0
                    || GetAsyncKeyState(i32::from(VK_RWIN.0)) < 0,
                GetAsyncKeyState(i32::from(VK_SHIFT.0)) < 0,
            )
        };
        if !alt || win {
            return Ok(());
        }
        // Topmost first, which is the order of last use.
        let order: Vec<isize> = self
            .tracker
            .list()
            .iter()
            .map(|window| window.hwnd)
            .collect();
        let edge_open = self.windows.iter().any(|window| {
            muelle_shell::browser_profiles::program(&window.app_id)
                .is_some_and(|program| program.ends_with("\\msedge.exe"))
        });
        if order.len() < 2 || status::alt_tab_lists_more_than_windows(edge_open) {
            return Ok(());
        }
        // Opened from the desktop or another unlisted window, the switcher
        // starts on the first window rather than the second.
        let from_listed = order.first() == Some(&LAST_FRONT.load(Ordering::Relaxed));
        let index = match (shift, from_listed) {
            (true, _) => order.len() - 1,
            (false, true) => 1,
            (false, false) => 0,
        };
        self.follow = Some(SwitcherFollow {
            order,
            index,
            // The Tab that opened the switcher is still down: not a new press.
            tab_down: true,
        });
        self.point_at_selection()
    }

    /// Moves the selection with each Tab press. Arrow keys can change it in
    /// ways that cannot be followed: the highlight then goes away rather
    /// than point at the wrong app.
    pub(super) fn follow_selection(&mut self) -> Result<()> {
        let Some(follow) = &mut self.follow else {
            return Ok(());
        };
        let down = |key: VIRTUAL_KEY| {
            // SAFETY: Read-only keyboard state query.
            unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
        };
        // Only these move the selection in ways that cannot be followed. A
        // click on an item switches to it and closes the switcher; a click
        // anywhere else, or moving the pointer, leaves the selection alone.
        let lost = [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END]
            .into_iter()
            .any(down);
        if lost {
            return self.stop_following();
        }
        // A window closed from the switcher (its "x", or Delete) leaves the
        // list, and the switcher keeps the selection on the same place.
        let before = follow.order.len();
        let index = follow.index;
        let alive: Vec<bool> = follow
            .order
            .iter()
            .map(|&hwnd| {
                let window = HWND(hwnd as *mut _);
                // SAFETY: Read-only queries; a closed window simply fails them.
                unsafe {
                    windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)).as_bool()
                        && windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window)
                            .as_bool()
                }
            })
            .collect();
        let mut position = 0;
        follow.order.retain(|_| {
            position += 1;
            alive[position - 1]
        });
        let closed = follow.order.len() != before;
        let Some(selected) = selection_after_closing(index, &alive) else {
            return self.stop_following();
        };
        follow.index = selected;
        let tab = down(VK_TAB);
        let pressed = tab && !follow.tab_down;
        follow.tab_down = tab;
        if !pressed {
            return if closed {
                self.point_at_selection()
            } else {
                Ok(())
            };
        }
        let count = follow.order.len();
        follow.index = if down(VK_SHIFT) {
            (follow.index + count - 1) % count
        } else {
            (follow.index + 1) % count
        };
        self.point_at_selection()
    }

    /// Magnifies the dock icon of the selected window, as if the pointer
    /// rested on it, and shows its name.
    pub(super) fn point_at_selection(&mut self) -> Result<()> {
        let Some(follow) = &self.follow else {
            return Ok(());
        };
        let selected = follow.order[follow.index];
        let window_entry = window_id(selected);
        let app = self
            .windows
            .iter()
            .find(|window| window.hwnd == selected)
            .map(|window| window.app_id.clone());
        let index = self
            .entries
            .iter()
            .position(|entry| entry.id.as_deref() == Some(window_entry.as_str()))
            .or_else(|| {
                let app = app?;
                self.entries
                    .iter()
                    .position(|entry| entry.role == Role::App && entry.id.as_ref() == Some(&app))
                    .or_else(|| {
                        self.entries
                            .iter()
                            .position(|entry| entry.members.contains(&app))
                    })
            });
        let (Some(index), Some(stage)) = (index, &self.stage) else {
            return self.stop_following();
        };
        let Some(slot) = stage.layout.slots.get(index) else {
            return self.stop_following();
        };
        if self.hovering {
            return Ok(());
        }
        self.cursor = slot.rect.x + slot.rect.width / 2.0;
        self.pointed = true;
        self.amount.target = 1.0;
        self.last_frame = Instant::now();
        self.render()
    }

    pub(super) fn stop_following(&mut self) -> Result<()> {
        self.follow = None;
        if !self.pointed {
            return Ok(());
        }
        self.pointed = false;
        if !self.hovering {
            self.amount.target = 0.0;
            self.last_frame = Instant::now();
        }
        self.render()
    }

    pub(super) fn windows_of(&self, id: &str) -> Vec<isize> {
        self.windows_of_on(id, self.app_display())
    }

    pub(super) fn note_window_created(&mut self, hwnd: isize) {
        if self.started && self.config.bounce_on_open {
            record_created_window(&mut self.pending_created, hwnd);
        }
    }

    pub(super) fn note_window_destroyed(&mut self, hwnd: isize) {
        if !self.pending_created.is_empty() {
            self.pending_created.retain(|&pending| pending != hwnd);
        }
    }

    /// Refreshes open windows and recomposes the dock if anything changed.
    pub(super) fn sync(&mut self) -> Result<()> {
        let created = std::mem::take(&mut self.pending_created);
        let visible_before: Vec<isize> = self
            .windows
            .iter()
            .filter(|window| !window.minimized)
            .map(|window| window.hwnd)
            .collect();
        let attention_changed = self.read_windows();
        let displays_changed = self.sync_display_apps();
        self.sync_preview()?;
        let windows = &self.windows;
        self.last_rects
            .retain(|hwnd, _| windows.iter().any(|window| window.hwnd == *hwnd));
        let tracked: Vec<isize> = self.windows.iter().map(|window| window.hwnd).collect();
        for hwnd in tracked {
            self.remember_rect(hwnd);
        }
        self.calm_windows();
        let external_bounces = if !created.is_empty()
            && self.started
            && self.config.bounce_on_open
            && animations_enabled()
        {
            newly_launched_apps(&created, &self.windows, &self.roster, &self.bounces)
        } else {
            Vec::new()
        };
        let recent_before = self.roster.recent().to_vec();
        let mut refined = false;
        for window in &self.windows {
            if let Some(profile) = muelle_shell::browser_profiles::Profile::parse(&window.app_id)
                && profile.is_default()
            {
                refined |= self.roster.refine_pin(&profile.executable, &window.app_id);
            }
        }
        let now = Instant::now();
        self.recent_dedup.observe(
            self.windows.iter().map(|window| window.app_id.as_str()),
            now,
        );
        let explorer = explorer_id();
        let pin_explorer = self.config.pin_explorer;
        let icons = &self.icons;
        let names = &self.names;
        // An app that only hid its window is still open: it keeps its icon
        // and its dot.
        let hidden = self.tracker.hidden_apps();
        let mut changed = refined
            | self.roster.sync_with_recent(
                self.windows
                    .iter()
                    .map(|window| window.app_id.as_str())
                    .chain(hidden.iter().map(String::as_str)),
                |closed_id| {
                    if !pin_explorer && closed_id == explorer {
                        return false;
                    }
                    let name = icons
                        .peek(closed_id, "")
                        .map(|visual| visual.name.as_str())
                        .or_else(|| names.get(closed_id).map(String::as_str));
                    super::recent_dedup::should_remember_recent(closed_id, name)
                },
            );
        // A window first seen before its profile properties were ready must
        // not leave a second, generic browser icon in the recent-app section.
        for window in &self.windows {
            if let Some(profile) = muelle_shell::browser_profiles::Profile::parse(&window.app_id) {
                changed |= self.roster.forget_recent(&profile.executable);
            }
        }
        changed |= self.prune_duplicate_recent(now);
        if !self.config.pin_explorer {
            changed |= self.roster.forget_recent(&explorer);
        }
        if refined || self.roster.recent() != recent_before.as_slice() {
            save_settings(&self.roster, &self.config);
        }

        // The launching app has opened a window, so finish its current bounce.
        finish_launching_bounces(&mut self.bounces, &self.windows, now);

        let minimized_before = self.minimized.clone();
        let now_minimized: Vec<isize> = self
            .windows
            .iter()
            .filter(|window| window.minimized)
            .map(|window| window.hwnd)
            .collect();
        // A window still flying in was added at minimize start and may not
        // report as minimized yet.
        let flights = &self.flights;
        self.minimized.retain(|hwnd| {
            now_minimized.contains(hwnd) || flights.iter().any(|flight| flight.hwnd == *hwnd)
        });
        for hwnd in now_minimized {
            if !self.minimized.contains(&hwnd) {
                self.minimized.push(hwnd);
            }
        }
        let minimized = &self.minimized;
        self.snapshots.retain(|(hwnd, _)| minimized.contains(hwnd));

        if changed || displays_changed || self.minimized != minimized_before {
            self.refresh()?;
        }
        // Always revalidate shown thumbnail source sizes (and handle the case
        // where `refresh` hit its unchanged-stage early return).
        self.sync_thumbnails();
        let newly_minimized =
            newly_minimized_for_genie(&self.minimized, &minimized_before, &visible_before);
        if self.started {
            self.start_flights(&newly_minimized);
        }
        self.started = true;
        if attention_changed {
            self.sync_badge_visuals()?;
            self.render()?;
        }
        // A foreground-window change may mean an app entered or exited full-screen mode.
        self.update_fullscreen()?;
        // Bounce externally launched apps only when the dock is visible and
        // actually displays their icon, so we never spin frames off-screen.
        if !external_bounces.is_empty() && !self.fullscreen && self.slide.target < 1.0 {
            for id in external_bounces {
                if self.entries.iter().any(|entry| {
                    entry.id.as_deref() == Some(id.as_str()) || entry.members.contains(&id)
                }) {
                    self.start_bounce(id, Some(EXTERNAL_LAUNCH_HOPS * bounce::HOP_SECONDS));
                }
            }
        }
        Ok(())
    }

    pub(super) fn on_foreground_changed(&mut self) -> Result<()> {
        self.close_preview();
        let foreground = tracker::foreground_window();
        let identity_changed = self.tracker.refresh_browser(foreground);
        self.flights.retain(|flight| flight.is_current(foreground));
        if identity_changed {
            // A late browser/PWA identity changes grouping, not only z-order.
            // Reuse normal roster reconciliation instead of waiting for a new window.
            return self.sync();
        }
        // The app roster can stay identical while its windows change z-order.
        // Refresh their order so the next dock activation selects the actual
        // most recently used window rather than a stale group leader.
        let attention_changed = self.read_windows();
        self.calm_window(foreground);
        #[cfg(feature = "recover-browser-z-order")]
        tracker::recover_browser_z_order(&self.windows, foreground);
        self.follow_focus();
        self.update_fullscreen()?;
        self.schedule_stand_in();
        if attention_changed {
            self.sync_badge_visuals()?;
            self.render()?;
        }
        Ok(())
    }

    /// Start's window was shown or hidden. An auto-hiding dock comes out with
    /// Start, on Start's display, as the Windows taskbar does; it stays out
    /// while Start is open and goes once Start closes, after the usual delay
    /// unless the pointer is on it.
    pub(super) fn start_shown(&mut self, open: bool) -> Result<()> {
        if open == self.start_open {
            return Ok(());
        }
        self.start_open = open;
        if open
            && self.config.hides_automatically()
            && let Some(point) = launcher::start_point()
            && let Some(monitor) = monitor_at(point)
        {
            self.reveal_dock(point, monitor.screen)?;
        }
        if !open && !self.hovering && self.config.hides_automatically() {
            // SAFETY: Timer on our own window.
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
        Ok(())
    }

    /// Start's hide event can be missed: dropped while the dock was busy, or
    /// never sent when Start's host restarted while open. Checked before the
    /// dock hides, so it does not stay out for a Start that is gone.
    pub(super) fn forget_hidden_start(&mut self) {
        if self.start_open && !launcher::start_is_shown() {
            self.start_open = false;
        }
    }

    /// The hidden taskbar got the focus (see `taskbar::is_hidden`): it goes
    /// to the window in front instead, or to the desktop when none is left,
    /// so that no tooltip of the invisible taskbar shows (issue #48).
    pub(super) fn leave_hidden_taskbar(&mut self) -> Result<()> {
        // WinEvent delivery is asynchronous; a newer app activation wins.
        if !muelle_shell::taskbar::is_hidden(HWND(tracker::foreground_window() as *mut _))
            || launcher::opening_hidden_icons()
        {
            return Ok(());
        }
        muelle_shell::taskbar::dismiss_hidden_tooltips();
        self.on_foreground_changed()?;
        let windows: Vec<isize> = self.windows.iter().map(|window| window.hwnd).collect();
        launcher::focus_front_or_desktop(&windows);
        Ok(())
    }

    pub(super) fn read_windows(&mut self) -> bool {
        self.windows = self
            .tracker
            .list_with_workspaces(self.config.show_other_workspaces);
        let changed = muelle_shell::browser_profiles::take_changed();
        for id in &changed {
            self.icons.invalidate(id);
            let _ = self.icons.get(id, "");
        }
        self.preview_order.update(&self.windows);
        let pruned = self
            .attention
            .retain(|hwnd| self.windows.iter().any(|window| window.hwnd == hwnd));
        self.attention.acknowledge(active_attention_window(
            &self.windows,
            tracker::foreground_window(),
        )) || pruned
    }

    /// Notes where `hwnd` is on screen. A maximized window forgets it: its
    /// rectangle then comes from the work area, and a stale one from before
    /// could be taken after it is un-maximized.
    pub(super) fn remember_rect(&mut self, hwnd: isize) {
        match tracker::screen_rect(hwnd) {
            Some((rect, false)) => {
                self.last_rects.insert(hwnd, rect);
            }
            Some((_, true)) => {
                self.last_rects.remove(&hwnd);
            }
            None => {}
        }
    }
}

/// Minimized windows whose live DWM thumbnails belong on the primary Dock's
/// `visual` window right now: only windows actually present in `entries` when
/// `show_minimized` is enabled. Filtering out windows from other displays
/// prevents DWM from keeping orphaned thumbnails frozen on the wrong monitor
/// after the Dock moves displays or filters per display (issue #264).
pub(super) fn shown_thumbnail_windows(
    show_minimized: bool,
    entries: &[Entry],
    minimized: &[isize],
) -> Vec<isize> {
    if !show_minimized {
        return Vec::new();
    }
    entries
        .iter()
        .filter_map(|entry| entry.id.as_deref().and_then(window_of))
        .filter(|hwnd| minimized.contains(hwnd))
        .collect()
}

#[cfg(test)]
mod thumbnail_sync_tests {
    use muelle_core::layout::ItemKind;

    use super::{Entry, Role, shown_thumbnail_windows, window_id};

    fn app_entry(id: &str) -> Entry {
        Entry {
            kind: ItemKind::Icon,
            id: Some(id.into()),
            role: Role::App,
            running: true,
            members: Vec::new(),
        }
    }

    fn minimized_entry(hwnd: isize) -> Entry {
        Entry {
            kind: ItemKind::Icon,
            id: Some(window_id(hwnd)),
            role: Role::Window,
            running: true,
            members: Vec::new(),
        }
    }

    #[test]
    fn live_thumbnails_include_only_minimized_windows_shown_on_this_display() {
        let minimized = [101, 202, 303];
        // Display A shows windows 101 and 303; window 202 belongs to Display B.
        let display_a = [
            app_entry("browser"),
            minimized_entry(101),
            minimized_entry(303),
            minimized_entry(999), // stale entry not in `minimized`
        ];
        assert_eq!(
            shown_thumbnail_windows(true, &display_a, &minimized),
            vec![101, 303]
        );
        // Switching to Display B drops Display A's thumbnails immediately so
        // DWM never leaves orphaned thumbnails floating on Display B (#264).
        let display_b = [app_entry("browser"), minimized_entry(202)];
        assert_eq!(
            shown_thumbnail_windows(true, &display_b, &minimized),
            vec![202]
        );
        // Display C has no minimized windows of its own.
        let display_c = [app_entry("browser")];
        assert!(shown_thumbnail_windows(true, &display_c, &minimized).is_empty());
        // Turning `show_minimized` off drops every live thumbnail.
        assert!(shown_thumbnail_windows(false, &display_a, &minimized).is_empty());
    }
}

#[cfg(test)]
mod switcher_tests {
    use super::selection_after_closing;

    #[test]
    fn selection_after_closing_should_keep_its_place_in_the_list() {
        // Nothing closed.
        assert_eq!(selection_after_closing(1, &[true, true, true]), Some(1));
        // A window before the selection closes: the selection moves up one.
        assert_eq!(selection_after_closing(2, &[true, false, true]), Some(1));
        // A window after it closes: nothing moves.
        assert_eq!(selection_after_closing(0, &[true, true, false]), Some(0));
        // The selected window closes: the next one takes its place.
        assert_eq!(selection_after_closing(1, &[true, false, true]), Some(1));
        // The selected window was the last: the new last one.
        assert_eq!(selection_after_closing(2, &[true, true, false]), Some(1));
        // Everything closed.
        assert_eq!(selection_after_closing(0, &[false, false]), None);
    }
}

#[cfg(test)]
mod external_launch_tests {
    use std::{collections::HashMap, time::Instant};

    use muelle_core::{bounce, roster::Roster};
    use muelle_shell::tracker::TrackedWindow;

    use super::{
        MAX_PENDING_CREATED, finish_launching_bounces, newly_launched_apps, record_created_window,
    };
    use crate::app::Bounce;

    fn win(hwnd: isize, app_id: &str) -> TrackedWindow {
        TrackedWindow {
            hwnd,
            app_id: app_id.into(),
            minimized: false,
        }
    }

    #[test]
    fn external_launches_bounce_only_newly_opened_apps_once() {
        let mut roster = Roster::new(
            vec!["c:\\apps\\brave.exe".into(), "c:\\apps\\code.exe".into()],
            Vec::new(),
        );
        // Code is already running; Brave is pinned but closed; Notepad is unpinned and closed.
        roster.sync(["c:\\apps\\code.exe"]);

        let mut bounces = HashMap::new();
        bounces.insert(
            "c:\\apps\\dock-clicked.exe".into(),
            Bounce {
                start: Instant::now(),
                until: None,
                launching: true,
            },
        );

        let windows = vec![
            // Already running: opening a second window must not bounce.
            win(10, "c:\\apps\\code.exe"),
            win(11, "c:\\apps\\code.exe"),
            // Pinned app launched from Start/Desktop with two burst windows: bounce once.
            win(20, "c:\\apps\\brave.exe"),
            win(21, "c:\\apps\\brave.exe"),
            // Unpinned app launched from File Explorer: bounce once.
            win(30, "c:\\windows\\notepad.exe"),
            // Clicked in the dock: already bouncing, keep its dock-launch bounce.
            win(40, "c:\\apps\\dock-clicked.exe"),
            // Uncloaked from another virtual desktop (not in created_hwnds): never bounce.
            win(50, "c:\\apps\\spotify.exe"),
        ];

        let launched = newly_launched_apps(&[11, 20, 21, 30, 40], &windows, &roster, &bounces);
        assert_eq!(
            launched,
            vec![
                "c:\\apps\\brave.exe".to_owned(),
                "c:\\windows\\notepad.exe".to_owned(),
            ]
        );
    }

    #[test]
    fn browser_profile_refinement_for_running_or_bouncing_browser_does_not_retrigger() {
        let hex = |text: &str| {
            let mut out = String::with_capacity(text.len() * 2);
            for byte in text.as_bytes() {
                use std::fmt::Write;
                let _ = write!(&mut out, "{byte:02x}");
            }
            out
        };
        let profile_id = |exe: &str, dir: &str| {
            format!(
                "muelle:browser-profile:{}/{}/{}/",
                hex(exe),
                hex("Chrome"),
                hex(dir)
            )
        };
        let chrome = "c:\\program files\\google\\chrome\\application\\chrome.exe";
        let default_profile = profile_id(chrome, "Default");
        let work_profile = profile_id(chrome, "Profile 1");
        assert!(
            muelle_shell::browser_profiles::Profile::parse(&default_profile)
                .is_some_and(|profile| profile.is_default())
        );
        assert!(
            muelle_shell::browser_profiles::Profile::parse(&work_profile)
                .is_some_and(|profile| !profile.is_default())
        );

        let mut roster = Roster::new(vec![chrome.into()], Vec::new());
        roster.sync([chrome]);

        let windows = vec![win(1, &default_profile), win(2, &work_profile)];
        let launched = newly_launched_apps(&[1, 2], &windows, &roster, &HashMap::new());
        assert_eq!(launched, vec![work_profile]);

        // Also skip when the generic browser pin is already bouncing from a dock click.
        let closed_roster = Roster::new(vec![chrome.into()], Vec::new());
        let mut bounces = HashMap::new();
        bounces.insert(
            chrome.into(),
            Bounce {
                start: Instant::now(),
                until: None,
                launching: true,
            },
        );
        let launched =
            newly_launched_apps(&[1], &[win(1, &default_profile)], &closed_roster, &bounces);
        assert!(launched.is_empty());
    }

    #[test]
    fn finish_launching_bounces_stops_early_for_running_launch_only() {
        let start = Instant::now();
        let opened_at = start + std::time::Duration::from_millis(100);
        let explorer = "c:\\windows\\explorer.exe";
        let tray = "c:\\apps\\tray.exe";
        let attention = "c:\\apps\\discord.exe";
        let cold = "c:\\apps\\chrome.exe";
        // The one in the notification area has no window on screen.
        let windows = [win(1, explorer), win(2, attention), win(3, cold)];

        let mut bounces = HashMap::from([
            // Already-running process (e.g. explorer.exe) with pre-set 2-hop cap
            // stops at the first landing once its window appears.
            (
                explorer.to_owned(),
                Bounce {
                    start,
                    until: Some(2.0 * bounce::HOP_SECONDS),
                    launching: true,
                },
            ),
            // Already-running tray app with no window keeps its 2-hop cap.
            (
                tray.to_owned(),
                Bounce {
                    start,
                    until: Some(2.0 * bounce::HOP_SECONDS),
                    launching: true,
                },
            ),
            // Attention request keeps its full 3-hop bounce even while running.
            (
                attention.to_owned(),
                Bounce {
                    start,
                    until: Some(3.0 * bounce::HOP_SECONDS),
                    launching: false,
                },
            ),
            // Cold launch stops at the current hop's landing once its window opens.
            (
                cold.to_owned(),
                Bounce {
                    start,
                    until: None,
                    launching: true,
                },
            ),
        ]);

        finish_launching_bounces(&mut bounces, &windows, opened_at);

        assert_eq!(bounces[explorer].until, Some(bounce::HOP_SECONDS));
        assert_eq!(bounces[tray].until, Some(2.0 * bounce::HOP_SECONDS));
        assert_eq!(bounces[attention].until, Some(3.0 * bounce::HOP_SECONDS));
        assert_eq!(bounces[cold].until, Some(bounce::HOP_SECONDS));
    }

    #[test]
    fn pending_created_windows_ignore_zero_deduplicate_and_stay_bounded() {
        let mut pending = Vec::new();
        record_created_window(&mut pending, 0);
        assert!(pending.is_empty());

        record_created_window(&mut pending, 42);
        record_created_window(&mut pending, 42);
        assert_eq!(pending, vec![42]);

        for hwnd in 1..=(MAX_PENDING_CREATED as isize + 10) {
            record_created_window(&mut pending, hwnd);
        }
        assert_eq!(pending.len(), MAX_PENDING_CREATED);
    }
}

#[cfg(test)]
mod multi_monitor_genie_tests {
    use muelle_core::frame::DockEdge;
    use windows::Win32::Foundation::RECT;

    use super::{
        edge_fallback_slot, newly_minimized_for_genie, rect_intersects, resolve_flight_screen,
    };

    #[test]
    fn resolve_flight_screen_prefers_window_monitor_over_dock_monitor() {
        let display_a = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1600,
        };
        let display_b = RECT {
            left: -3072,
            top: 0,
            right: 0,
            bottom: 1728,
        };
        let window_on_b = RECT {
            left: -2600,
            top: 120,
            right: -800,
            bottom: 1300,
        };

        assert_eq!(
            resolve_flight_screen(Some(display_b), None, window_on_b, display_a),
            display_b
        );
        assert_eq!(
            resolve_flight_screen(None, Some(display_b), window_on_b, display_a),
            display_b
        );
        // Stale window monitor that does not intersect the frame falls back to rect monitor.
        assert_eq!(
            resolve_flight_screen(Some(display_a), Some(display_b), window_on_b, display_a),
            display_b
        );
        // Disconnected/unknown monitor falls back to primary.
        assert_eq!(
            resolve_flight_screen(None, None, window_on_b, display_a),
            display_a
        );
    }

    #[test]
    fn edge_fallback_slot_sits_flush_against_every_dock_edge_and_stays_in_bounds() {
        let screens = [
            RECT {
                left: 0,
                top: 0,
                right: 2560,
                bottom: 1600,
            },
            RECT {
                left: -3072,
                top: -200,
                right: 0,
                bottom: 1528,
            },
        ];
        for screen in screens {
            for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                for aspect in [16.0 / 9.0, 1.0, 0.5, 0.0, f32::NAN] {
                    let slot = edge_fallback_slot(screen, edge, 72.0, aspect);
                    assert!(slot.right > slot.left && slot.bottom > slot.top);
                    assert!(rect_intersects(slot, screen));
                    assert!(slot.left >= screen.left && slot.right <= screen.right);
                    assert!(slot.top >= screen.top && slot.bottom <= screen.bottom);
                    match edge {
                        DockEdge::Bottom => assert_eq!(slot.bottom, screen.bottom),
                        DockEdge::Left => assert_eq!(slot.left, screen.left),
                        DockEdge::Right => assert_eq!(slot.right, screen.right),
                    }
                }
            }
        }
    }

    #[test]
    fn newly_minimized_for_genie_skips_windows_uncloaked_already_minimized() {
        // Window 20 was previously visible and is now minimized -> animate.
        // Window 30 was not visible before (e.g. uncloaked from another virtual
        // desktop already minimized) -> do not replay genie.
        // Window 10 was already minimized before -> do not replay genie.
        // Window 50 is still flying in from its minimize start: it reported as
        // visible at the last sync but is already in the minimized list.
        assert_eq!(
            newly_minimized_for_genie(&[10, 20, 30, 50], &[10, 50], &[20, 40, 50]),
            vec![20]
        );
    }
}
