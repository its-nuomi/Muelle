//! Regression harness: hidden test-owned HWNDs, no taskbar takeover or settings writes.
use super::super::{ASSETS_READY, App, HOVER_OMEGA, Press, PreviewOrder};
use crate::{assets::Visuals, gfx::Gfx, thumbnails::Thumbnails};
use anyhow::Result;
use muelle_config::Config;
use muelle_core::{attention::Attention, roster::Roster, spring::Spring};
use muelle_shell::{power, tracker::WindowTracker};
use std::{collections::HashMap, time::Instant};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DQTAT_COM_STA,
            DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
            WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::{Interface, w},
};

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
pub(in crate::app) struct Fixture {
    pub(in crate::app) app: App,
    _windows: [Window; 2],
}
impl Fixture {
    pub(in crate::app) fn new() -> Result<Self> {
        let create = || unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Muelle hiding regression"),
                WS_POPUP,
                -32000,
                -32000,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .map(Window)
        };
        let windows = [create()?, create()?];
        let visual = windows[0].0;
        let input = windows[1].0;
        let gfx = Gfx::new()?;
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(visual, true)?
        };
        let config = Config::default();
        let app = App {
            visual,
            owns_visual: false,
            input,
            gfx,
            target,
            appbar: None,
            dock_mirrors: Vec::new(),
            desktop_corner: None,
            taskbar_worker: None,
            taskbar_retry: false,
            taskbar_attempts: 0,
            taskbar_owned: false,
            taskbar_repaired: None,
            edge_free: false,
            fullscreen: false,
            behind_lock_screen: false,
            smart_hidden: false,
            peek_until: None,
            moving_since: None,
            roster: Roster::default(),
            tracker: WindowTracker::default(),
            windows: Vec::new(),
            display_apps: crate::app::display_apps::DisplayApps::default(),
            preview_order: PreviewOrder::default(),
            last_rects: HashMap::new(),
            entries: Vec::new(),
            icons: Visuals::new(visual, ASSETS_READY)?,
            downloads: None,
            bin_full: false,
            _bin_watch: None,
            _saver_watch: power::SaverWatch::new(input.0 as isize),
            pin_watch: None,
            badge_watch: None,
            attention: Attention::default(),
            attention_enabled: false,
            app_badges: None,
            quiet: None,
            badge_counts: HashMap::new(),
            assets: HashMap::new(),
            assets_for: None,
            tiles_for: None,
            glyphs: HashMap::new(),
            placeholder: None,
            remove_label: None,
            config,
            slide: Spring::at(0.0, 24.0),
            press: None,
            drag: None,
            incoming: Vec::new(),
            incoming_pin: None,
            incoming_folder: None,
            drag_over: false,
            spring: None,
            spring_opened_group: false,
            switching: false,
            switch_started: Instant::now(),
            switch_ended: None,
            launched: Instant::now(),
            update_tried: None,
            follow: None,
            pointed: false,
            pending_drop: None,
            pending_created: Vec::new(),
            bounces: HashMap::new(),
            minimized: Vec::new(),
            thumbnails: Thumbnails::new(visual),
            flights: Vec::new(),
            snapshots: Vec::new(),
            menubar: None,
            edge_watch: None,
            dock_display: None,
            display_ids: Vec::new(),
            followed_display: None,
            names: HashMap::new(),
            calmed: Vec::new(),
            started: false,
            stage: None,
            backdrop_startup: crate::app::backdrops::StartupRecovery::default(),
            recent_dedup: crate::app::recent_dedup::RecentDedup::default(),
            hovering: false,
            hovered: None,
            preview_candidate: None,
            preview: None,
            group_view: None,
            group_was_open: None,
            folder_stack: None,
            folder_stack_was_open: None,
            ghost: None,
            menu_open: false,
            start_open: false,
            win_key: None,
            mascot: None,
            companion: super::super::companion::State::default(),
            weather: super::super::weather::State::default(),
            clock: super::super::clock::State::default(),
            dock_media: super::super::dock_media::State::default(),
            dock_usage: super::super::dock_usage::State::default(),
            dock_monitor: super::super::dock_monitor::State::default(),
            dock_status: super::super::dock_status::State::default(),
            dock_shelf: super::super::dock_shelf::State::default(),
            dock_quote: super::super::dock_quote::State::default(),
            focus: None,
            dock_moments: super::super::dock_moments::State::default(),
            postcards: super::super::postcards::State::default(),
            popup_screen: None,
            // Initial registration notifications establish the baseline after
            // the queue starts, without playing a startup charging/saver act.
            power_seen: None,
            charging_shown: None,
            moments: crate::moments::Moments::default(),
            welcome_tries: 0,
            cursor: 0.0,
            amount: Spring::at(0.0, HOVER_OMEGA),
            last_frame: Instant::now(),
        };
        Ok(Self {
            app,
            _windows: windows,
        })
    }
}
pub(in crate::app) fn queue() -> windows::core::Result<windows::System::DispatcherQueueController> {
    unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })
    }
}

#[test]
#[ignore = "Hidden test-owned HWND capture only; no pointer, foreground, taskbar or settings changes"]
fn native_dock_leave_cannot_leave_an_idle_capture_blocking_sibling_windows() -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture};
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = false;
    app.config.mascot = false;
    // A stale capture in the same UI thread routes sibling bar clicks back to
    // the Dock even though no press/drag is active. An outside app click releases it.
    app.hovering = true;
    unsafe { SetCapture(app.input) };
    assert_eq!(unsafe { GetCapture() }, app.input);
    app.on_mouse_leave()?;
    assert!(
        unsafe { GetCapture() }.is_invalid(),
        "leaving an idle Dock must release its capture"
    );

    // A real pending press still needs capture so releasing outside can cancel it.
    app.hovering = true;
    app.press = Some(Press {
        id: "fixture-app".into(),
        at: POINT::default(),
        draggable: true,
    });
    unsafe { SetCapture(app.input) };
    app.on_mouse_leave()?;
    assert_eq!(unsafe { GetCapture() }, app.input);
    app.press = None;
    app.on_mouse_leave()?;
    assert!(
        unsafe { GetCapture() }.is_invalid(),
        "cleanup also applies after a previously delivered leave"
    );

    // Native menus and OLE drops may use the input HWND without a Dock press.
    app.menu_open = true;
    unsafe { SetCapture(app.input) };
    app.on_mouse_leave()?;
    assert_eq!(unsafe { GetCapture() }, app.input);
    app.menu_open = false;
    app.drag_over = true;
    app.on_mouse_leave()?;
    assert_eq!(unsafe { GetCapture() }, app.input);
    app.drag_over = false;
    app.on_mouse_leave()?;
    assert!(unsafe { GetCapture() }.is_invalid());

    // Never take capture away from another Muelle popup or slider.
    unsafe { SetCapture(app.visual) };
    app.on_mouse_leave()?;
    assert_eq!(unsafe { GetCapture() }, app.visual);
    unsafe { ReleaseCapture()? };
    Ok(())
}

#[test]
#[ignore = "Hidden test-owned Dock only; no settings writes, taskbar or work-area changes"]
fn native_settings_size_preview_applies_every_step_without_starting_other_services() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    // Keep the test scene hidden even though its geometry uses the real DPI.
    app.fullscreen = true;
    app.config.menu_bar = false;
    app.config.mascot = false;
    app.config.weather = false;
    app.config.magnification = false;
    app.config.show_downloads = false;
    app.config.show_trash = false;
    app.config.pin_explorer = false;
    app.config.check_updates = false;
    app.config.auto_update = false;
    let started = Instant::now();
    for size in (24..=96).step_by(4).chain((24..96).step_by(4).rev()) {
        let next = Config {
            icon_size: size,
            ..app.config.clone()
        };
        app.apply_saved_config(next)?;
        let stage = app
            .stage
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing Dock preview stage"))?;
        assert_eq!(stage.key.icon_size, size);
        assert!((stage.icon - size as f32 * stage.scale).abs() < 0.01);
        assert!(app.menubar.is_none() && app.edge_watch.is_none());
        assert!(app.appbar.is_none() && app.app_badges.is_none());
    }
    eprintln!("37 native size previews: {:?}", started.elapsed());
    Ok(())
}

#[test]
#[ignore = "Own hidden windows and edge observer only; no taskbar, focus or settings changes"]
fn native_fixed_display_is_retained_in_all_hiding_modes_and_rejects_other_edges() -> Result<()> {
    use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetForegroundWindow};
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    let foreground = unsafe { GetForegroundWindow() };
    let primary = RECT {
        left: -33000,
        top: -33000,
        right: -30000,
        bottom: -30000,
    };
    let chosen = RECT {
        left: -30000,
        right: -27000,
        ..primary
    };
    app.config.menu_bar = false;
    app.config.dock_monitor = Some("chosen-monitor".into());
    for (automatic, intelligent) in [(false, false), (true, false), (false, true)] {
        app.config.auto_hide = automatic;
        app.config.smart_hide = intelligent;
        app.dock_display = Some(chosen);
        app.configure_edge_watcher(vec![primary, chosen]);
        assert_eq!(app.dock_display, Some(chosen));
        app.reveal_dock(
            POINT {
                x: primary.left + 100,
                y: primary.bottom - 1,
            },
            primary,
        )?;
        assert_eq!(app.dock_display, Some(chosen));
        assert_eq!(app.edge_watch.is_some(), automatic || intelligent);
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    Ok(())
}

#[test]
#[ignore = "Own hidden windows and edge observer only; no taskbar, focus or settings changes"]
fn native_single_monitor_hiding_keeps_an_independent_reveal_observer() -> Result<()> {
    use muelle_config::DockPosition;
    use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetForegroundWindow};

    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    let foreground = unsafe { GetForegroundWindow() };
    // A single synthetic display keeps the test independent of the user's
    // connected displays and pointer. The input window receives no mouse events.
    let screen = RECT {
        left: -33000,
        top: -33000,
        right: -30000,
        bottom: -30000,
    };
    let second = RECT {
        left: -30000,
        right: -27000,
        ..screen
    };
    for position in [
        DockPosition::Bottom,
        DockPosition::Left,
        DockPosition::Right,
    ] {
        app.config.dock_position = position;
        for automatic in [true, false] {
            app.config.auto_hide = automatic;
            app.config.smart_hide = !automatic;
            // Keeping only one display after Windows+P must not remove the
            // independent observer either.
            for screens in [vec![screen, second], vec![screen]] {
                app.configure_edge_watcher(screens);
                assert!(
                    app.edge_watch.is_some(),
                    "a covered reveal strip must not disable recovery: {position:?}, automatic={automatic}"
                );
            }
            app.configure_edge_watcher(Vec::new());
            assert!(app.edge_watch.is_none(), "no displays need no observer");
            app.configure_edge_watcher(vec![screen]);
            app.config.auto_hide = false;
            app.config.smart_hide = false;
            app.configure_edge_watcher(vec![screen]);
            assert!(app.edge_watch.is_none(), "always-visible needs no observer");
        }
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    Ok(())
}

#[test]
#[ignore = "Native hiding regression; only hidden test-owned windows, no user settings writes"]
fn native_hiding_reconciles_all_modes_when_the_desktop_returns() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    for auto in [false, true] {
        for smart in [false, true] {
            for overlap in [false, true] {
                app.config.auto_hide = auto;
                app.config.smart_hide = smart;
                app.smart_hidden = !auto && smart && overlap;
                let hidden = auto || (smart && overlap);
                app.slide = Spring::at(if hidden { 0.0 } else { 1.0 }, 24.0);
                app.hide_if_unused()?;
                assert_eq!(
                    app.slide.target,
                    if hidden { 1.0 } else { 0.0 },
                    "auto={auto}, smart={smart}, overlap={overlap}"
                );
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "Native hiding regression; only hidden test-owned windows, no user settings writes"]
fn native_attention_brings_a_hidden_dock_out_until_its_bounce_ends() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    // Issue #120: a hidden dock showed an app's call for attention nowhere.
    app.config.auto_hide = true;
    app.slide = Spring::at(1.0, 24.0);
    app.peek_for_attention(2.0)?;
    assert_eq!(app.slide.target, 0.0, "a hidden dock comes out");
    app.hide_if_unused()?;
    assert_eq!(
        app.slide.target, 0.0,
        "an early hide timer waits for the bounce"
    );
    app.peek_until = Some(Instant::now() - std::time::Duration::from_millis(1));
    app.hide_if_unused()?;
    assert_eq!(app.slide.target, 1.0, "it hides again after the bounce");
    assert!(app.peek_until.is_none());
    // Never over a full-screen app, and nothing to do for a shown dock.
    app.fullscreen = true;
    app.peek_for_attention(2.0)?;
    assert_eq!(app.slide.target, 1.0, "no peek over a full-screen app");
    app.fullscreen = false;
    app.config.auto_hide = false;
    app.config.smart_hide = false;
    app.slide = Spring::at(0.0, 24.0);
    app.peek_for_attention(2.0)?;
    assert!(
        app.peek_until.is_none(),
        "a dock that does not hide stays as it is"
    );
    Ok(())
}

#[test]
#[ignore = "Native hiding regression; only hidden test-owned windows, no user settings writes"]
fn native_hiding_does_not_interrupt_a_pending_press_or_open_menu() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    for auto in [false, true] {
        app.config.auto_hide = auto;
        app.config.smart_hide = true;
        app.smart_hidden = !auto;
        app.slide = Spring::at(0.0, 24.0);
        app.press = Some(Press {
            id: "test-app".into(),
            at: POINT::default(),
            draggable: true,
        });
        app.hide_if_unused()?;
        assert_eq!(
            app.slide.target, 0.0,
            "a pending icon press must keep the dock visible"
        );
        app.press = None;
        app.menu_open = true;
        app.hide_if_unused()?;
        assert_eq!(
            app.slide.target, 0.0,
            "an open menu must keep the dock visible"
        );
        app.menu_open = false;
        app.start_open = true;
        app.hide_if_unused()?;
        assert_eq!(
            app.slide.target, 0.0,
            "Start in front must keep the dock visible"
        );
        app.start_open = false;
        app.hide_if_unused()?;
        assert_eq!(
            app.slide.target, 1.0,
            "hiding resumes once the interaction ends"
        );
        // A hide timeout can fire during the press. Releasing or cancelling
        // must rearm that same one-shot delay instead of leaving the dock up.
        app.slide = Spring::at(0.0, 24.0);
        app.press = Some(Press {
            id: "test-app".into(),
            at: POINT::default(),
            draggable: false,
        });
        assert!(app.on_release()?.is_none());
        assert!(unsafe {
            windows::Win32::UI::WindowsAndMessaging::KillTimer(
                Some(app.input),
                super::super::HIDE_TIMER,
            )
            .is_ok()
        });
        app.press = Some(Press {
            id: "test-app".into(),
            at: POINT::default(),
            draggable: false,
        });
        app.cancel_drag()?;
        assert!(unsafe {
            windows::Win32::UI::WindowsAndMessaging::KillTimer(
                Some(app.input),
                super::super::HIDE_TIMER,
            )
            .is_ok()
        });
    }
    Ok(())
}

#[test]
#[ignore = "Native hiding regression; only hidden test-owned windows, no user settings writes"]
fn native_hiding_clears_overlap_when_automatic_hiding_takes_precedence() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.auto_hide = true;
    app.config.smart_hide = true;
    app.smart_hidden = true; // Previous smart-only mode.
    app.slide = Spring::at(1.0, 24.0);
    app.update_smart_hiding()?;
    assert!(
        !app.smart_hidden,
        "automatic mode must not retain intelligent overlap state"
    );
    assert_eq!(
        app.slide.target, 1.0,
        "the desktop does not override automatic hiding"
    );
    app.config.auto_hide = false;
    app.hide_if_unused()?;
    assert_eq!(
        app.slide.target, 0.0,
        "smart-only mode shows an unobstructed desktop"
    );
    Ok(())
}

#[test]
#[ignore = "Hidden test-owned Dock; without its guard the worker never touches the taskbar"]
fn native_a_taskbar_showing_again_is_hidden_once_per_retry_delay() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    let join = |app: &mut App| {
        let finished = app.taskbar_worker.take().map(std::thread::JoinHandle::join);
        assert!(
            !matches!(finished, Some(Err(_))),
            "the taskbar worker panicked"
        );
    };
    // Retries exhausted, as after a slow sign-in (#230).
    app.taskbar_attempts = super::super::TASKBAR_MAX_ATTEMPTS;
    app.repair_taskbar()?;
    assert!(
        app.taskbar_worker.is_some(),
        "a taskbar showing asks again at once"
    );
    assert_eq!(app.taskbar_attempts, 1, "with a new set of retries");
    join(app);
    // The moves of one slide make no further requests.
    app.repair_taskbar()?;
    assert!(app.taskbar_worker.is_none());
    let delay = std::time::Duration::from_millis(super::super::TASKBAR_DELAY_MS.into());
    app.taskbar_repaired = app.taskbar_repaired.and_then(|at| at.checked_sub(delay));
    app.repair_taskbar()?;
    assert!(
        app.taskbar_worker.is_some(),
        "after the retry delay it asks again"
    );
    join(app);
    Ok(())
}

/// A hidden test dock that starts no service of its own (menu bar, mascot,
/// weather, updates): those leave the test process unable to exit.
fn quiet_dock(app: &mut App) {
    app.fullscreen = true;
    app.config.menu_bar = false;
    app.config.mascot = false;
    app.config.weather = false;
    app.config.show_downloads = false;
    app.config.show_trash = false;
    app.config.pin_explorer = false;
    app.config.check_updates = false;
    app.config.auto_update = false;
}

#[test]
#[ignore = "Hidden test-owned Dock without an AppBar; no taskbar or work-area changes"]
fn native_the_dock_reserves_no_space_while_the_taskbar_still_holds_the_edge() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    quiet_dock(app);
    app.refresh()?;
    assert!(
        !app.edge_free,
        "beside a taskbar still showing, the strips stack (#292)"
    );
    // Not hidden yet, with retries left: still waiting.
    app.taskbar_taken(false, false)?;
    assert!(!app.edge_free);
    // The last retry failed: beside the taskbar, then.
    app.taskbar_attempts = super::super::TASKBAR_MAX_ATTEMPTS;
    app.taskbar_taken(false, false)?;
    assert!(app.edge_free);
    assert!(app.stage.is_some(), "and the dock is laid out again");
    Ok(())
}

#[test]
#[ignore = "Hidden test-owned Dock only; Start is never opened"]
fn native_a_clicked_start_opens_beside_the_dock_at_rest_not_the_magnified_icon() -> Result<()> {
    use super::super::{Role, menus::rested_start_anchor};
    use anyhow::Context;
    use muelle_core::magnify::magnify;
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    quiet_dock(app);
    app.config.show_start = true;
    app.config.magnification = true;
    app.refresh()?;
    let stage = app.stage.as_ref().context("a laid-out dock")?;
    let index = stage
        .key
        .entries
        .iter()
        .position(|entry| entry.role == Role::Start)
        .context("a Start icon")?;
    let rest = rested_start_anchor(stage, index).context("its place at rest")?;
    let rect = magnify(&stage.layout, 0.0, 0.0, &stage.magnifier).rects[index];
    // The pointer on Start, the dock fully magnified around it (#293).
    app.cursor = rect.x + rect.width / 2.0;
    app.amount.value = 1.0;
    app.hovered = Some(index);
    let stage = app.stage.as_ref().context("a laid-out dock")?;
    let magnified = magnify(&stage.layout, app.cursor, 1.0, &stage.magnifier).rects[index];
    assert!(magnified.height > rect.height, "the icon is magnified");
    assert_eq!(app.start_anchor(), Some(rest));
    Ok(())
}

#[test]
fn only_the_menu_bars_of_other_displays_dim() {
    use super::menu_bar_dimmed_on;
    use windows::Win32::Foundation::RECT;
    let left = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };
    let right = RECT {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
    };
    // Not following, or nothing focused yet: every bar shows.
    assert!(!menu_bar_dimmed_on(None, left));
    assert!(!menu_bar_dimmed_on(None, right));
    assert!(!menu_bar_dimmed_on(Some(right), right));
    assert!(menu_bar_dimmed_on(Some(right), left));
}

#[test]
fn another_displays_dock_hides_by_the_main_docks_rules() {
    use super::{app_overlap, mirror_hidden};
    use windows::Win32::Foundation::RECT;
    // Never hiding: always out, with its strip reserved.
    assert!(!mirror_hidden(false, false, true, false));
    // Automatic: away unless the pointer or a menu holds it.
    assert!(mirror_hidden(true, false, false, false));
    assert!(!mirror_hidden(true, false, false, true));
    // Intelligent: away while the app in front covers it (#235).
    assert!(mirror_hidden(false, true, true, false));
    assert!(!mirror_hidden(false, true, false, false));
    assert!(!mirror_hidden(false, true, true, true));
    // The report's layout: a Dock on the right edge of the second display,
    // and an app maximized there under the menu bar.
    let display = RECT {
        left: 1920,
        top: 0,
        right: 3840,
        bottom: 1080,
    };
    let dock = RECT {
        left: 3772,
        top: 150,
        right: 3832,
        bottom: 930,
    };
    let maximized = RECT { top: 36, ..display };
    let beside = RECT {
        right: 3700,
        ..maximized
    };
    let elsewhere = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    assert_eq!(app_overlap(display, dock, Some(maximized)), Some(true));
    assert_eq!(app_overlap(display, dock, Some(beside)), Some(false));
    assert_eq!(app_overlap(display, dock, Some(elsewhere)), Some(true));
}

#[test]
fn flyouts_keep_the_dock_as_it_was_and_the_desktop_shows_it() {
    use super::smart_covered;
    for was_hidden in [false, true] {
        // An app the dock shows decides by itself.
        assert!(smart_covered(Some(true), false, was_hidden));
        assert!(!smart_covered(Some(false), false, was_hidden));
        // The desktop in front shows the dock.
        assert!(!smart_covered(None, true, was_hidden));
        // A flyout or a launcher's popup (from the menu bar) changes nothing.
        assert_eq!(smart_covered(None, false, was_hidden), was_hidden);
    }
}

#[test]
#[ignore = "Offscreen weather input only; no network, location or live Dock changes"]
fn native_weather_hover_keeps_the_dock_open_and_disabling_releases_it() -> Result<()> {
    use crate::{
        appearance::{Look, Material},
        gfx::WeatherGlyph,
        weather::{Card, Key, Model, Placement},
    };
    use windows::Win32::Foundation::RECT;
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    app.config.auto_hide = true;
    app.config.smart_hide = false;
    app.slide = Spring::at(0.0, 24.0);
    let key = Key {
        placement: Placement {
            bounds: RECT {
                left: -32000,
                top: -32000,
                right: -31760,
                bottom: -31942,
            },
            compact: false,
        },
        screen: RECT {
            left: -33000,
            top: -33000,
            right: -30000,
            bottom: -30000,
        },
        look: Look {
            material: Material::Standard,
            light: false,
            glass: crate::appearance::Glass::Solid,
        },
        scale: 1.0,
        revision: 0,
        language: muelle_config::Language::En,
        temperature_unit: Default::default(),
        style: Default::default(),
    };
    let make_card = |gfx: &Gfx| {
        Card::new(
            gfx,
            key,
            &Model {
                degrees: "17°".into(),
                title: "Partly cloudy".into(),
                subtitle: "Current location".into(),
                glyph: WeatherGlyph::PartlyCloudy,
            },
        )
    };
    app.weather.card = Some(make_card(&app.gfx)?);
    let source = app
        .weather
        .card
        .as_ref()
        .map(Card::hwnd)
        .unwrap_or_default();
    app.card_event(app.input, 1)?;
    assert!(
        !app.weather_holds_open(),
        "ignore an event from a stale/foreign input window"
    );
    app.hovering = true;
    app.amount.target = 1.0;
    app.card_event(source, 1)?;
    assert!(!app.hovering);
    assert_eq!(
        app.amount.target, 0.0,
        "weather stops app magnification without losing its reveal hold"
    );
    // This fixture deliberately owns no Stage. Rendering the hover exit must
    // discard its orphaned card rather than retain an invisible reveal hold.
    assert!(app.weather.card.is_none());
    assert!(!app.weather_holds_open());
    app.weather.card = Some(make_card(&app.gfx)?);
    let source = app
        .weather
        .card
        .as_ref()
        .map(Card::hwnd)
        .unwrap_or_default();
    app.card_event(source, 1)?;
    app.hide_if_unused()?;
    assert!(app.weather_holds_open());
    assert_eq!(app.slide.target, 0.0);
    app.weather_after_menu(source);
    assert!(
        app.weather_holds_open(),
        "restore tracking when a menu releases capture"
    );
    app.weather_after_menu(app.input);
    assert!(
        !app.weather_holds_open(),
        "moving to another window must release the weather hold"
    );
    app.card_event(source, 0)?;
    app.hide_if_unused()?;
    assert!(!app.weather_holds_open());
    assert_eq!(app.slide.target, 1.0);
    app.config.weather = false;
    app.sync_weather();
    assert!(app.weather.card.is_none());
    assert!(!app.weather_holds_open());
    Ok(())
}

#[test]
#[ignore = "Hidden owned forecast popup: no focus, capture, network request or live Dock changes"]
fn native_forecast_popup_holds_autohide_ignores_foreign_events_and_closes() -> Result<()> {
    use crate::{
        appearance::{Look, Material},
        weather::popup::{CLOSE, Context, Popup, data::Data},
    };
    use muelle_core::frame::DockEdge;
    use windows::Win32::Foundation::RECT;
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.auto_hide = true;
    app.config.smart_hide = false;
    let context = Context {
        anchor: RECT {
            left: -32000,
            top: -31000,
            right: -31780,
            bottom: -30952,
        },
        screen: RECT {
            left: -33000,
            top: -33000,
            right: -30000,
            bottom: -30000,
        },
        edge: DockEdge::Bottom,
        scale: 1.0,
        look: Look {
            material: Material::Frosted,
            light: false,
            glass: crate::appearance::Glass::Solid,
        },
        language: muelle_config::Language::Es,
        temperature_unit: Default::default(),
        revision: 0,
        hour: 0,
        has_data: false,
    };
    let data = Data::new(None, context.language, 0, Default::default());
    let popup = Popup::new(&app.gfx, context, &data)?;
    let source = popup.hwnd();
    app.weather.popup = Some(popup);
    app.hide_if_unused()?;
    assert_eq!(
        app.slide.target, 0.0,
        "an open forecast must keep the Dock visible"
    );
    app.weather_popup_event(app.input, CLOSE)?;
    assert!(
        app.weather.popup.is_some(),
        "a foreign or obsolete popup event is ignored"
    );
    app.weather_popup_event(source, CLOSE)?;
    assert!(app.weather.popup.is_none());
    app.hide_if_unused()?;
    assert_eq!(
        app.slide.target, 1.0,
        "closing the forecast releases the autohide hold"
    );
    Ok(())
}

#[test]
fn an_app_on_another_display_hides_the_intelligent_dock() {
    use super::{app_overlap, smart_covered};
    use windows::Win32::Foundation::RECT;
    let first = RECT {
        left: 0,
        top: 0,
        right: 3840,
        bottom: 2160,
    };
    let dock = RECT {
        left: 1100,
        top: 2020,
        right: 2740,
        bottom: 2160,
    };
    let maximized_here = RECT {
        left: 0,
        top: 49,
        right: 3840,
        bottom: 2160,
    };
    let small_here = RECT {
        left: 700,
        top: 200,
        right: 2000,
        bottom: 1200,
    };
    let on_second = RECT {
        left: 3840,
        top: 49,
        right: 7680,
        bottom: 2160,
    };
    assert_eq!(app_overlap(first, dock, Some(maximized_here)), Some(true));
    assert_eq!(app_overlap(first, dock, Some(small_here)), Some(false));
    assert_eq!(app_overlap(first, dock, Some(on_second)), Some(true));
    assert_eq!(app_overlap(first, dock, None), Some(false));
    // Working on the second display, the dock left on the first goes away.
    for was_hidden in [false, true] {
        assert!(smart_covered(
            app_overlap(first, dock, Some(on_second)),
            false,
            was_hidden
        ));
    }
}
