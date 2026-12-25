use super::*;

#[test]
#[ignore = "Native Composition objects only; no visible window, player commands or audio capture"]
fn native_music_levels_update_existing_bars_without_rebuilding() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for light in [false, true] {
            let root = gfx.compositor.CreateContainerVisual()?;
            let layers = root.Children()?;
            let bars = island::draw_music_visualizer(
                &gfx,
                &layers,
                IslandGeometry {
                    left: 0.0,
                    top: 0.0,
                    width: 214.0 * scale,
                    scale,
                    light,
                },
                10.0,
                28.0 * scale,
                true,
            )?;
            assert_eq!(layers.Count()?, 4);
            for _ in 0..100 {
                music_visualizer::paint_levels(&bars, [0, 8, 16, 32])?;
                for (bar, expected) in bars.iter().zip([0.2, 0.4, 0.6, 1.0]) {
                    assert!((bar.Scale()?.Y - expected).abs() < 0.0001);
                }
                music_visualizer::paint_levels(&bars, [0; 4])?;
            }
            assert_eq!(layers.Count()?, 4, "level events must not add visuals");
            for bar in &bars {
                assert_eq!(bar.Scale()?.Y, 0.2);
            }
        }
    }
    Ok(())
}

use anyhow::Result;
use muelle_config::{IslandStyle, Language};
use muelle_shell::{
    accessories::{Kind as AccessoryKind, Snapshot as AccessorySnapshot},
    status::{self, Network, TaskbarButtons, Volume},
    system::{self, Battery},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    UI::Composition::ContainerVisual,
    Win32::{
        Foundation::{POINT, RECT},
        UI::WindowsAndMessaging::WM_TIMER,
    },
    core::Interface,
};

use crate::{
    appearance::{self, Material},
    gfx::{Gfx, Ink},
    mascot,
    media::{self, Track},
    scene::Theme,
    strings,
    usage::{self, ActiveProviders, Provider, ProviderUsage, State},
};

use super::{
    controls::{media_time, same_volume_indicator, volume_percent, volume_popover_layout},
    island::{
        IslandGeometry, available_panel, bubble_panel_span, bubble_trigger_layout,
        draw_compact_usage, island_providers, panel_span, popup_surface, toggle_panel,
        trigger_layout,
    },
    paint::{draw_usage_row, rgba},
    window::{HitZones, hit_zones, set_hit_zones},
};

#[test]
#[ignore = "Hidden compositor fixture; reads current tray icons without invoking them"]
fn native_tray_icons_build_their_own_click_zones() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    let start = Instant::now();
    while bar
        .tray
        .as_ref()
        .is_none_or(|t| t.snapshot().icons().is_empty())
        && start.elapsed() < Duration::from_secs(8)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let snapshot = bar.tray.as_ref().context("tray worker")?.snapshot();
    anyhow::ensure!(
        !snapshot.icons().is_empty(),
        "no Windows-visible tray icons on this desktop"
    );
    let mut look = bar.look.clone().context("initial menu bar look")?;
    look.tray = snapshot.clone();
    for light in [false, true] {
        look.light = light;
        bar.apply_look(&gfx, look.clone())?;
        for icon in snapshot.icons() {
            let zones: Vec<_> = bar
                .zones
                .iter()
                .filter(|(_, _, a)| *a == Action::TrayIcon(icon.id))
                .collect();
            assert_eq!(zones.len(), 1);
            assert!(zones[0].1 > zones[0].0);
        }
        assert!(bar.zones.iter().any(|(_, _, a)| *a == Action::HiddenIcons));
        assert!(!bar.visible);
    }
    Ok(())
}

#[test]
fn each_bar_keeps_its_own_popup_clicks() {
    let laptop = HitZones {
        bar_top: 0,
        bar_bottom: 35,
        triggers: (700, 1200),
        usage: (0, 0),
        panel: (650, 1250),
        panel_bottom: 400,
        speaker: (0, 0),
        shelf: (1206, 1260),
    };
    let monitor = HitZones {
        bar_top: 0,
        bar_bottom: 28,
        triggers: (2650, 3050),
        usage: (0, 0),
        panel: (2600, 3100),
        panel_bottom: 330,
        speaker: (3600, 3620),
        shelf: (0, 0),
    };
    set_hit_zones(1, Some(laptop));
    set_hit_zones(2, Some(monitor));
    let at = |x, y| POINT { x, y };
    // In each bar's island, popup or speaker; not in the other's.
    assert!(hit_zones(1).keeps(at(900, 10)));
    assert!(hit_zones(1).keeps(at(900, 200)));
    assert!(!hit_zones(1).keeps(at(2800, 10)));
    assert!(hit_zones(2).keeps(at(2800, 200)));
    assert!(hit_zones(2).keeps(at(3610, 10)));
    assert!(!hit_zones(2).keeps(at(2800, 340)));
    // Below a bar and beside its popup, the pointer goes through.
    assert!(hit_zones(2).passes(2000, 30));
    assert!(!hit_zones(2).passes(2800, 30));
    assert!(!hit_zones(1).passes(500, 30));
    // The shelf's capsule beside the island keeps the popup; past it, no.
    assert!(hit_zones(1).keeps(at(1230, 10)));
    assert!(!hit_zones(1).keeps(at(1300, 10)));
    assert!(!hit_zones(2).keeps(at(1230, 10)));
    set_hit_zones(2, None);
    assert!(!hit_zones(2).keeps(at(2800, 10)));
    set_hit_zones(1, None);
}

#[test]
fn progress_coordinates_clamp_outside_the_track_and_ignore_invalid_input() {
    let span = Span {
        left: 20.0,
        right: 220.0,
    };
    assert_eq!(span.fraction(20.0), Some(0.0));
    assert_eq!(span.fraction(120.0), Some(0.5));
    assert_eq!(span.fraction(220.0), Some(1.0));
    assert_eq!(span.fraction(-100.0), Some(0.0));
    assert_eq!(span.fraction(500.0), Some(1.0));
    assert_eq!(span.fraction(f32::NAN), None);
    assert_eq!(Span::default().fraction(0.0), None);
}

#[test]
fn accepted_seek_keeps_its_preview_until_the_player_updates_its_timeline() {
    let track = Track::test_fixture();
    let gesture = SeekGesture {
        span: Span {
            left: 0.0,
            right: 100.0,
        },
        track: track.clone(),
        fraction: 0.8,
        pending: None,
    };
    assert!(!gesture.settled(Some(&track), None, Instant::now()));
    assert!(!gesture.settled(Some(&track), Some(true), Instant::now()));
    assert!(gesture.settled(Some(&track), Some(false), Instant::now()));
    let mut confirmed = track;
    confirmed.timeline = confirmed.timeline.map(|timeline| timeline.preview(0.8));
    assert!(gesture.settled(Some(&confirmed), Some(true), Instant::now()));
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic media, no player commands or capture"]
fn native_progress_gesture_previews_commits_and_cancels_without_player_io() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.audio = None;
    let track = Track::test_fixture();
    bar.media = Some(std::sync::Arc::new(media::Watch::test_snapshot(
        track.clone(),
    )));
    let mut look = bar.look.clone().context("look")?;
    look.panel = Some(Island::Music);
    look.track = Some(track.clone());
    bar.build(&gfx, &look)?;
    bar.look = Some(look);
    bar.panel = Some(Island::Music);
    let span = bar
        .island_hits
        .iter()
        .find_map(|hit| match hit.action {
            IslandAction::Seek(span) => Some(span),
            _ => None,
        })
        .context("seek hit area")?;
    // Inject only test state; never capture the user's mouse or contact a player.
    bar.seek_gesture = Some(SeekGesture {
        span,
        track: track.clone(),
        fraction: 0.0,
        pending: None,
    });
    bar.move_progress(span.left + span.width() / 2.0);
    bar.progress_tick(&gfx)?;
    assert_eq!(
        bar.progress_controls
            .as_ref()
            .context("progress")?
            .elapsed_seconds,
        Some(120)
    );
    assert!(bar.release_progress(Some(span.right)));
    assert!(
        bar.seek_gesture
            .as_ref()
            .is_some_and(|gesture| gesture.pending.is_some())
    );
    bar.progress_tick(&gfx)?;
    assert_eq!(
        bar.progress_controls
            .as_ref()
            .context("progress")?
            .elapsed_seconds,
        Some(240)
    );
    // A pending result cannot leave a stuck preview, including on pause/rejection.
    if let Some(gesture) = &mut bar.seek_gesture {
        gesture.pending = Some((1, Instant::now()));
    }
    bar.progress_tick(&gfx)?;
    assert!(bar.seek_gesture.is_none());
    bar.seek_gesture = Some(SeekGesture {
        span,
        track,
        fraction: 0.7,
        pending: None,
    });
    assert!(bar.release_progress(None)); // Lost capture / Escape never commits.
    assert!(bar.seek_gesture.is_none());
    assert!(bar.release_progress(Some(span.left))); // Consume late mouse-up.
    assert!(!bar.release_progress(Some(span.left)));
    bar.set_visible(false)?;
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic preferences, no Windows settings writes"]
fn native_status_items_follow_windows_preferences_without_overrides() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    look.battery = Some(Battery {
        percent: 75,
        charging: false,
        saver: false,
    });
    look.accessories = [None, None, None];
    look.status.bluetooth_on = false;
    let mut battery_width = [0.0; 2];
    for mask in 0..16 {
        look.status.buttons = TaskbarButtons {
            search: mask & 1 != 0,
            task_view: mask & 2 != 0,
            widgets: mask & 4 != 0,
        };
        look.status.battery_percentage = mask & 8 != 0;
        bar.apply_look(&gfx, look.clone())?;
        for (action, on) in [
            (Action::Search, look.status.buttons.search),
            (Action::TaskView, look.status.buttons.task_view),
            (Action::Widgets, look.status.buttons.widgets),
        ] {
            assert_eq!(
                bar.zones.iter().filter(|(_, _, a)| *a == action).count(),
                usize::from(on)
            );
        }
        // The battery is the one Power zone. Its percentage must add
        // label width, without introducing another clickable control.
        let mut power = bar.zones.iter().filter(|(_, _, a)| *a == Action::Power);
        let battery = power.next().context("battery zone")?;
        assert!(power.next().is_none());
        battery_width[usize::from(look.status.battery_percentage)] = battery.1 - battery.0;
    }
    assert!(battery_width[1] > battery_width[0]);
    // No phantom battery or percentage on a desktop without a battery.
    look.battery = None;
    bar.apply_look(&gfx, look)?;
    let count = |action: Action| bar.zones.iter().filter(|(_, _, a)| *a == action).count();
    // Only the control center opens all of quick settings; the network
    // icon has its own list (issue #55).
    assert_eq!(count(Action::QuickSettings), 1);
    assert_eq!(count(Action::Network), 1);
    assert_eq!(count(Action::Power), 0);

    // The native registry handler reads the real Windows values without
    // replacing the media/provider snapshot or resetting the clock timer.
    bar.registry_changed(&gfx)?;
    let current = bar.look.as_ref().context("updated look")?;
    assert!(current.status.buttons == status::taskbar_buttons());
    assert_eq!(
        current.status.battery_percentage,
        status::battery_percentage_enabled()
    );
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic preferences, nothing is opened"]
fn native_notification_bell_takes_the_right_end_only_when_chosen() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    for notifications in [false, true, false] {
        look.widgets.notifications = notifications;
        bar.apply_look(&gfx, look.clone())?;
        // Zones are pushed from the right edge inward.
        let order: Vec<Action> = bar.zones.iter().map(|(_, _, a)| *a).collect();
        let expected: &[Action] = if notifications {
            &[Action::Notifications, Action::Clock, Action::QuickSettings]
        } else {
            &[Action::Clock, Action::QuickSettings]
        };
        assert_eq!(order.get(..expected.len()), Some(expected));
        assert_eq!(
            order
                .iter()
                .filter(|a| **a == Action::Notifications)
                .count(),
            usize::from(notifications)
        );
    }
    // The clock target is not drawn: choosing one keeps the same look.
    let drawn = bar.look.clone();
    bar.set_clock_target(Some("ms-clock:"));
    assert_eq!(bar.clock_target.as_deref(), Some("ms-clock:"));
    assert!(bar.look == drawn);
    bar.set_clock_target(None);
    assert_eq!(bar.clock_target, None);
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic network states"]
fn native_network_moments_wait_out_brief_drops_and_tell_once() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.cue = None;
    bar.online = None;
    let act = |bar: &mut MenuBar| bar.cue.take().map(|(act, _)| act);
    // The first reading is only the starting point.
    bar.status.network = Network::Ethernet;
    bar.watch_network();
    assert_eq!(act(&mut bar), None);
    // A brief drop says nothing.
    bar.status.network = Network::Offline;
    bar.watch_network();
    assert_eq!(act(&mut bar), None);
    bar.status.network = Network::Ethernet;
    bar.watch_network();
    assert_eq!(act(&mut bar), None);
    // Down for the grace period: told once.
    bar.status.network = Network::Offline;
    bar.watch_network();
    bar.offline_since = Some(Instant::now() - OFFLINE_GRACE);
    bar.watch_network();
    assert_eq!(act(&mut bar), Some(mascot::Act::Offline));
    bar.watch_network();
    assert_eq!(act(&mut bar), None);
    // Back: relief, also once.
    bar.status.network = Network::Ethernet;
    bar.watch_network();
    assert_eq!(act(&mut bar), Some(mascot::Act::Online));
    bar.watch_network();
    assert_eq!(act(&mut bar), None);
    // Airplane mode has no connection either: it is offline, not online.
    bar.status.network = Network::Airplane;
    bar.watch_network();
    assert_eq!(bar.online, Some(false));
    bar.status.network = Network::Ethernet;
    bar.watch_network();
    // A hidden bar hands the moment over without a point (the dock's).
    bar.cue = Some((mascot::Act::Online, 10));
    assert!(bar.take_cue().is_some_and(|(_, point)| point.is_none()));
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic coverage changes"]
fn native_intelligent_bar_hides_only_while_covered_and_reserves_nothing() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.set_visible(true)?;
    assert!(bar.reserved_strip().is_some());
    bar.set_smart_hide(true)?;
    // Intelligent: shown, but maximized windows get the whole screen.
    assert!(!bar.auto_hide && bar.reserved_strip().is_none());
    bar.set_covered(&gfx, true)?;
    assert!(bar.auto_hide);
    bar.set_covered(&gfx, false)?;
    assert!(!bar.auto_hide && !bar.revealed && bar.hide_until.is_none());
    // Automatically hide wins: coverage changes nothing.
    bar.set_auto_hide(true)?;
    bar.set_covered(&gfx, true)?;
    assert!(bar.auto_hide);
    bar.set_covered(&gfx, false)?;
    assert!(bar.auto_hide);
    // Back to intelligent while covered: hidden at once.
    bar.set_covered(&gfx, true)?;
    bar.set_auto_hide(false)?;
    assert!(bar.auto_hide);
    // Always visible: reserves its strip again and shows.
    bar.set_smart_hide(false)?;
    assert!(!bar.auto_hide && bar.reserved_strip().is_some());
    bar.set_visible(false)?;
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic monitor readings"]
fn native_system_monitor_sits_beside_the_app_name_and_samples_only_while_shown() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let widgets = MenuBarWidgets {
        system_monitor: true,
        ..MenuBarWidgets::default()
    };
    let mut bar = MenuBar::create(&gfx, false, false, widgets)?;
    bar.set_visible(false)?;
    // Hidden, nothing is sampled.
    assert!(bar.monitor.is_none());
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    look.scale = 1.0;
    look.app_name = "Explorador de Windows".into();
    let title = gfx.text_brush_fitted(
        &look.app_name,
        look.scale,
        13.0,
        true,
        if look.light { Ink::Dark } else { Ink::Light },
        220.0_f32.min(1920.0 * 0.22),
    )?;
    let app_name_end = SIDE_MARGIN + title.width;
    let lines = |cpu: &str, down: &str| {
        [
            format!("CPU {cpu}"),
            "RAM 48%".to_owned(),
            "↑ 12 KB/s".to_owned(),
            format!("↓ {down}"),
        ]
    };
    let zone = |bar: &MenuBar| {
        bar.zones
            .iter()
            .find(|(_, _, action)| *action == Action::SystemMonitor)
            .map(|(left, right, _)| (*left, *right))
    };
    look.monitor = None;
    bar.apply_look(&gfx, look.clone())?;
    assert_eq!(zone(&bar), None);
    look.monitor = Some(lines("5%", "0 KB/s"));
    bar.apply_look(&gfx, look.clone())?;
    let narrow = zone(&bar).context("monitor zone")?;
    assert!(narrow.0 > app_name_end);
    assert!(narrow.1 < 1920.0 / 2.0);
    look.monitor = Some(lines("100%", "35,5 MB/s"));
    bar.apply_look(&gfx, look.clone())?;
    let wide = zone(&bar).context("monitor zone")?;
    assert!(wide.0 == narrow.0 && wide.1 > narrow.1);
    // Narrower digits again: the columns keep their widest size, so the
    // app title and island do not shift back and forth.
    look.monitor = Some(lines("5%", "0 KB/s"));
    bar.apply_look(&gfx, look)?;
    assert_eq!(zone(&bar), Some(wide));
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic volume, no audio writes"]
fn native_volume_slider_hangs_under_the_speaker_while_there_is_an_output() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: All composition objects stay on this test's STA thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.audio = None;
    let volume = Volume {
        muted: false,
        level: 2,
        percent: 40,
    };
    bar.status.volume = Some(volume);
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    look.track = None;
    look.status.volume = Some(volume);
    look.panel = Some(Island::Volume);
    bar.apply_look(&gfx, look.clone())?;
    assert_eq!(bar.panel, Some(Island::Volume));
    let (speaker_left, speaker_right, _) = *bar
        .zones
        .iter()
        .find(|(_, _, action)| *action == Action::Sound)
        .context("speaker zone")?;
    // The capsule hangs centred under the speaker, with its slider and mute.
    let center = (bar.panel_span.left + bar.panel_span.right) / 2.0;
    assert!(bar.panel_span.width() > 0.0);
    assert!(center > speaker_left && center < speaker_right);
    assert!(
        bar.island_hits
            .iter()
            .any(|hit| matches!(hit.action, IslandAction::Volume(_)))
    );
    assert!(
        bar.island_hits
            .iter()
            .any(|hit| matches!(hit.action, IslandAction::Mute))
    );
    assert!(bar.volume_controls.is_some());
    // Without an output there is nothing to slide: the panel closes.
    look.status.volume = None;
    bar.apply_look(&gfx, look.clone())?;
    assert_eq!(bar.panel, None);
    assert_eq!(bar.panel_span.width(), 0.0);

    // Through a real click on the speaker: it opens, a second one closes.
    // Clicks redraw from the real screen, so lay the bar out from it too.
    bar.status.volume = Some(volume);
    bar.refresh(&gfx)?;
    let (left, right, _) = *bar
        .zones
        .iter()
        .find(|(_, _, action)| *action == Action::Sound)
        .context("speaker zone")?;
    let x = (left + right) / 2.0;
    bar.click(&gfx, x, 10.0)?;
    assert_eq!(bar.panel, Some(Island::Volume));
    assert!(bar.panel_span.width() > 0.0);
    // Windows follows a click with a move: resting on the speaker, or
    // going down to the slider, keeps it open.
    bar.pointer_moved(&gfx, x, 10.0)?;
    let below = (bar.bounds.bottom - bar.bounds.top) as f32 + 4.0;
    bar.pointer_moved(&gfx, x, below)?;
    assert_eq!(bar.panel, Some(Island::Volume));
    bar.click(&gfx, x, 10.0)?;
    assert_eq!(bar.panel, None);
    // Moving away along the bar closes it, as the island's panels close.
    bar.click(&gfx, x, 10.0)?;
    assert_eq!(bar.panel, Some(Island::Volume));
    bar.pointer_moved(&gfx, (x - 300.0).max(0.0), 10.0)?;
    assert_eq!(bar.panel, None);
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; synthetic Bluetooth states, no hardware changes"]
fn native_bluetooth_indicator_appears_only_for_an_enabled_system_radio() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.bluetooth = None;
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    for on in [false, true, false] {
        look.status.bluetooth_on = on;
        bar.status.bluetooth_on = on;
        bar.apply_look(&gfx, look.clone())?;
        assert_eq!(
            bar.zones
                .iter()
                .filter(|(_, _, action)| *action == Action::Bluetooth)
                .count(),
            usize::from(on)
        );
    }
    // The native event handler updates the cached Look instead of running
    // provider/process scans or re-reading unrelated Windows preferences.
    look.status.bluetooth_on = true;
    bar.apply_look(&gfx, look)?;
    bar.bluetooth_changed(&gfx)?;
    assert!(
        !bar.zones
            .iter()
            .any(|(_, _, action)| *action == Action::Bluetooth)
    );
    Ok(())
}

#[test]
#[ignore = "Native popup layout/input regression; hidden window, no audio writes"]
fn native_popup_overflow_and_layout_changes_keep_input_in_sync() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: All composition objects stay on this test's STA thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.audio = None;
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: -1920,
        top: -768,
        right: 0,
        bottom: 0,
    };
    look.track = None;
    look.panel = Some(Island::Usage);
    look.usage_enabled = true;
    look.active_providers.0.fill(true);
    for provider in Provider::ALL {
        look.usage.providers[provider as usize] = ProviderUsage {
            state: State::Ready,
            windows: [300, 10_080]
                .into_iter()
                .map(|minutes| usage::Window {
                    label: None,
                    minutes,
                    used_percent: 30,
                    resets_at: None,
                })
                .collect(),
            fetched_at: Some(std::time::SystemTime::now()),
            ..Default::default()
        };
    }
    let opencode = &mut look.usage.providers[Provider::OpenCode as usize];
    opencode.windows.push(usage::Window {
        label: None,
        minutes: 43_200,
        used_percent: 10,
        resets_at: None,
    });
    for style in [IslandStyle::Notch, IslandStyle::Bubble] {
        look.widgets.island_style = style;
        for scale in [1.0, 1.5, 2.0] {
            look.scale = scale;
            for light in [false, true] {
                look.light = light;
                bar.usage_scroll = 0.0;
                bar.build(&gfx, &look)?;
                assert!(bar.visual_height <= 769, "popup must fit a 768 px display");
                if scale == 1.0 {
                    assert!(bar.usage_viewport.is_none());
                    continue;
                }
                let viewport = bar
                    .usage_viewport
                    .as_ref()
                    .context("overflow needs a viewport")?;
                let bounds = viewport.bounds;
                let maximum = viewport.maximum;
                assert!(maximum > 0.0);
                let body = viewport.content.clone();
                let down = viewport.down.clone();
                let root = bar.surface.Children()?.First()?.Current()?;
                for _ in 0..20 {
                    assert!(bar.scroll_usage(48.0)?);
                }
                assert_eq!(bar.surface.Children()?.First()?.Current()?, root);
                assert_eq!(bar.usage_scroll, maximum);
                assert_eq!(body.Offset()?.Y, -(maximum * scale).round());
                assert_eq!(down.Opacity()?, 0.22);
                let up = bar
                    .island_hits
                    .iter()
                    .find(|hit| matches!(hit.action, IslandAction::ScrollUsage(-1)))
                    .context("scroll up button")?;
                let (left, top, right, bottom) = up.bounds;
                assert!(
                    left >= bounds.0 && top >= bounds.1 && right <= bounds.2 && bottom <= bounds.3
                );
                bar.click(&gfx, (left + right) / 2.0, (top + bottom) / 2.0)?;
                assert!(bar.usage_scroll < maximum);
                assert_eq!(bar.surface.Children()?.First()?.Current()?, root);
                assert!(bar.scroll_usage(-10_000.0)?);
                assert_eq!(bar.usage_scroll, 0.0);
            }
        }
    }
    // A busy refresh is not another active input target.
    look.usage_refreshing = true;
    bar.build(&gfx, &look)?;
    assert!(
        !bar.island_hits
            .iter()
            .any(|hit| matches!(hit.action, IslandAction::Refresh))
    );
    look.usage_refreshing = false;
    bar.scroll_usage(10_000.0)?;
    look.active_providers.0.fill(false);
    look.active_providers.0[Provider::Codex as usize] = true;
    bar.build(&gfx, &look)?;
    assert_eq!(bar.usage_scroll, 0.0); // A refresh that removes rows clamps the offset.
    assert!(bar.usage_viewport.is_none());

    look.panel = Some(Island::Music);
    look.track = Some(Track::test_fixture());
    bar.panel = look.panel;
    bar.status.volume = Some(Volume {
        level: 2,
        muted: false,
        percent: 50,
    });
    look.status = bar.status;
    bar.apply_look(&gfx, look.clone())?;
    bar.apply_volume_reading(
        &gfx,
        Some(Volume {
            level: 0,
            muted: true,
            percent: 0,
        }),
    )?;
    // Mute/glyph changes render the current snapshot; a full refresh would
    // replace this monitor and scan live processes/system status again.
    assert!(
        bar.look
            .as_ref()
            .is_some_and(|current| current.screen == look.screen
                && current.status.volume.is_some_and(|volume| volume.muted))
    );
    let span = bar
        .island_hits
        .iter()
        .find_map(|hit| match hit.action {
            IslandAction::Volume(span) => Some(span),
            _ => None,
        })
        .context("slider")?;
    bar.volume_drag = Some(span); // Never capture the user's mouse in a test.
    bar.queue_volume(span, 0.0, span.end);
    look.scale = 1.5;
    bar.apply_look(&gfx, look.clone())?;
    assert!(
        bar.volume_drag.is_none() && bar.pending_volume.is_none() && bar.volume_target.is_none()
    );
    assert!(bar.release_volume(Some((0.0, span.start)))?); // Late up must not activate another button.
    let span = bar
        .island_hits
        .iter()
        .find_map(|hit| match hit.action {
            IslandAction::Volume(span) => Some(span),
            _ => None,
        })
        .context("new slider")?;
    bar.volume_drag = Some(span);
    bar.queue_volume(span, 0.0, span.start);
    // Move the capsule by changing its anchor style, without changing the
    // monitor/DPI. A provider count can now leave the capsule in place.
    look.widgets.island_style = IslandStyle::Notch;
    bar.apply_look(&gfx, look.clone())?;
    assert!(bar.volume_drag.is_none() && bar.pending_volume.is_none());

    // A trigger that cannot fit must not leave a latent open popup.
    look.screen.right = look.screen.left + 160;
    bar.apply_look(&gfx, look.clone())?;
    assert!(bar.panel.is_none() && bar.look.as_ref().is_some_and(|look| look.panel.is_none()));
    let mut wide = bar.look.clone().context("crowded look")?;
    wide.screen.right = wide.screen.left + 1920;
    bar.apply_look(&gfx, wide)?;
    assert!(bar.panel_span.width() <= 0.0 && bar.usage_viewport.is_none());
    Ok(())
}

#[test]
fn vertical_volume_coordinates_increase_upwards_and_clamp_at_both_ends() {
    let span = VolumeTrack {
        start: 300.0,
        end: 100.0,
        across: 200.0,
        horizontal: false,
    };
    for (y, expected) in [
        (-100.0, 100),
        (100.0, 100),
        (200.0, 50),
        (299.0, 1),
        (300.0, 0),
        (500.0, 0),
        (f32::NAN, 0),
        (f32::INFINITY, 0),
    ] {
        assert_eq!(volume_percent(span, 0.0, y), expected);
    }
    assert_eq!(volume_percent(VolumeTrack::default(), 1.0, 1.0), 0);
}

#[test]
fn horizontal_volume_reads_x_left_to_right_and_ignores_y() {
    let span = VolumeTrack {
        start: 100.0,
        end: 300.0,
        across: 40.0,
        horizontal: true,
    };
    for (x, expected) in [
        (0.0, 0),
        (100.0, 0),
        (150.0, 25),
        (300.0, 100),
        (900.0, 100),
        (f32::NAN, 0),
    ] {
        assert_eq!(volume_percent(span, x, -500.0), expected);
    }
}

#[test]
fn volume_capsule_stays_beside_the_player_and_inside_each_screen_edge() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for (left, right, width) in [
            (12.0, 372.0, 800.0),
            (428.0, 788.0, 800.0),
            (220.0, 580.0, 800.0),
            (12.0, 380.0, 392.0),
        ] {
            let (music, capsule) = volume_popover_layout(
                Span {
                    left: left * scale,
                    right: right * scale,
                },
                width * scale,
                scale,
            );
            assert!(music.left >= 0.0 && capsule.left >= 0.0);
            assert!(music.right <= width * scale && capsule.right <= width * scale);
            assert!(
                music.right < capsule.left || capsule.right < music.left,
                "never cover playback controls"
            );
            assert!(music.width() > capsule.width());
        }
    }
    let panel = Span {
        left: 428.0,
        right: 788.0,
    };
    let (music, capsule) = volume_popover_layout(panel, 800.0, 1.0);
    assert!(music == panel && capsule.right < music.left);
}

#[test]
fn playback_timestamps_include_hours_without_affecting_short_tracks() {
    for (seconds, expected) in [
        (0, "0:00"),
        (65, "1:05"),
        (3599, "59:59"),
        (3600, "1:00:00"),
        (3661, "1:01:01"),
    ] {
        assert_eq!(media_time(seconds), expected);
    }
}

#[test]
fn percentage_changes_keep_the_same_indicator_but_mute_and_device_changes_do_not() {
    let volume = Volume {
        level: 2,
        muted: false,
        percent: 40,
    };
    assert!(same_volume_indicator(
        Some(volume),
        Some(Volume {
            percent: 60,
            ..volume
        })
    ));
    assert!(!same_volume_indicator(
        Some(volume),
        Some(Volume {
            muted: true,
            ..volume
        })
    ));
    assert!(!same_volume_indicator(
        Some(volume),
        Some(Volume { level: 3, ..volume })
    ));
    assert!(!same_volume_indicator(Some(volume), None));
    assert!(!same_volume_indicator(None, Some(volume)));
}

#[test]
#[ignore = "Native compositor coverage; hidden test window, no audio writes"]
fn native_music_artwork_and_volume_fit_both_styles_and_release_drag_state() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.audio = None; // This fixture can never change the user's audio.
    bar.status.volume = Some(Volume {
        level: 2,
        muted: false,
        percent: 42,
    });
    let mut look = bar.look.clone().context("initial look")?;
    look.status = bar.status;
    look.panel = Some(Island::Music);
    look.track = Some(Track::test_fixture());
    let track = look.track.as_mut().context("player selector fixture")?;
    track.player = 1;
    track.players = vec![
        media::Player {
            id: 1,
            name: "A very long player name · مشغل الموسيقى".into(),
            playing: true,
        },
        media::Player {
            id: 2,
            name: "Browser".into(),
            playing: false,
        },
        media::Player {
            id: 3,
            name: "Video".into(),
            playing: true,
        },
    ];
    for style in [IslandStyle::Notch, IslandStyle::Bubble] {
        look.widgets.island_style = style;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            look.scale = scale;
            for (material, light, glass) in Material::ALL.into_iter().flat_map(|material| {
                [true, false].into_iter().flat_map(move |light| {
                    Glass::ALL
                        .into_iter()
                        .map(move |glass| (material, light, glass))
                })
            }) {
                look.material = material;
                look.light = light;
                look.glass = glass;
                bar.build(&gfx, &look)?;
                let selector: Vec<_> = bar
                    .island_hits
                    .iter()
                    .filter_map(|hit| {
                        if let IslandAction::Player(id) = hit.action {
                            Some((id, hit.bounds))
                        } else {
                            None
                        }
                    })
                    .collect();
                assert_eq!(
                    selector.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                    [3, 2]
                );
                for (_, (left, top, right, bottom)) in selector {
                    assert!(left >= bar.panel_span.left && right <= bar.panel_span.right);
                    assert!(
                        top >= (HEIGHT + PANEL_GAP) * scale
                            && bottom < (HEIGHT + PANEL_GAP + 46.0) * scale
                    );
                    assert!(!bar.island_hits.iter().any(|hit| {
                        matches!(hit.action, IslandAction::Media(_))
                            && hit.at((left + right) / 2.0, (top + bottom) / 2.0)
                    }));
                }
                assert!(bar.cover.is_some());
                assert!(bar.progress_controls.is_some());
                let transport: Vec<_> = bar
                    .island_hits
                    .iter()
                    .filter_map(|hit| match hit.action {
                        IslandAction::Media(control) => Some((control, hit.bounds)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    transport
                        .iter()
                        .map(|(control, _)| *control)
                        .collect::<Vec<_>>(),
                    [
                        MediaControl::Shuffle,
                        MediaControl::Previous,
                        MediaControl::PlayPause,
                        MediaControl::Next,
                        MediaControl::Repeat,
                    ]
                );
                for pair in transport.windows(2) {
                    assert!(pair[0].1.2 < pair[1].1.0);
                }
                let capsule = bar
                    .volume_controls
                    .as_ref()
                    .context("volume capsule should be visible with the player")?
                    .geometry;
                let progress = bar.progress_controls.as_ref().context("progress")?;
                assert_eq!(
                    progress.width,
                    progress.geometry.width - progress.geometry.px(52.0),
                    "the progress track keeps only a balanced right inset"
                );
                assert!(
                    progress.geometry.left + progress.geometry.width <= capsule.left
                        || progress.geometry.left >= capsule.left + capsule.width,
                    "the volume capsule stays beside the player"
                );
                let brush = bar.cover.as_ref().context("missing cover")?.1.clone();
                bar.build(&gfx, &look)?;
                assert_eq!(bar.cover.as_ref().context("cached cover")?.1, brush);
                let volume = bar
                    .island_hits
                    .iter()
                    .find(|hit| matches!(hit.action, IslandAction::Volume(_)))
                    .context("missing volume hit")?;
                let (left, top, right, bottom) = volume.bounds;
                assert!(left >= bar.panel_span.left && right <= bar.panel_span.right);
                assert!(
                    top >= HEIGHT * scale
                        && bottom <= (HEIGHT + PANEL_GAP + look.panel_height()) * scale + 1.0
                );
                let geometry = bar
                    .volume_controls
                    .as_ref()
                    .context("volume controls")?
                    .geometry;
                // Click the visible speaker's centre, not merely somewhere
                // inside an independently specified hit rectangle.
                let speaker = bar
                    .island_hits
                    .iter()
                    .find(|hit| {
                        hit.at(
                            geometry.left + geometry.width / 2.0,
                            geometry.top + geometry.px(155.0),
                        )
                    })
                    .context("speaker has no hit target")?;
                assert!(matches!(speaker.action, IslandAction::Mute));
                let slider = bar
                    .island_hits
                    .iter()
                    .find(|hit| hit.at((left + right) / 2.0, geometry.top + geometry.px(82.0)))
                    .context("slider has no hit target")?;
                assert!(matches!(slider.action, IslandAction::Volume(_)));
            }
        }
    }
    // Commit the synthetic player to input/cache state after the layout
    // matrix. build() alone does not update the open panel or cached Look.
    bar.apply_look(&gfx, look.clone())?;
    let image = Arc::new(muelle_shell::icons::IconImage {
        width: 8,
        height: 8,
        bgra: [20, 40, 80, 255].repeat(64),
    });
    look.track.as_mut().context("track")?.artwork = Some(image.clone());
    bar.build(&gfx, &look)?;
    assert!(bar.cover.as_ref().is_some_and(|(source, _)| match source {
        CoverKey::Artwork(source) => Arc::ptr_eq(source, &image),
        CoverKey::Gradient { .. } => false,
    }));
    // Compare the old full redraw path with retained updates without ever
    // writing the real audio endpoint. Tree identity is the regression
    // assertion; timings are informational, not a flaky speed threshold.
    let started = Instant::now();
    for step in 0..64 {
        bar.status.volume = Some(Volume {
            level: 2,
            muted: false,
            percent: 40 + step % 20,
        });
        look.status = bar.status;
        bar.build(&gfx, &look)?;
    }
    let full_redraw = started.elapsed();
    bar.look = Some(look.clone());
    let root = bar.surface.Children()?.First()?.Current()?;
    let mut update = look.track.clone().context("track for progress update")?;
    update.timeline = Track::test_fixture().timeline;
    bar.media = Some(std::sync::Arc::new(media::Watch::test_snapshot(update)));
    bar.media_changed(&gfx)?;
    assert_eq!(
        bar.surface.Children()?.First()?.Current()?,
        root,
        "position events retain the visual tree"
    );
    bar.visible = true; // The native window stays hidden throughout the fixture.
    bar.revealed = true;
    bar.sync_progress_watch();
    assert!(bar.progress_timer);
    bar.visible = false;
    bar.sync_progress_watch();
    assert!(
        !bar.progress_timer,
        "hidden popups must have no progress timer"
    );
    let started = Instant::now();
    for step in 0..64 {
        bar.apply_volume_reading(
            &gfx,
            Some(Volume {
                level: 2,
                muted: false,
                percent: 40 + step % 20,
            }),
        )?;
        assert_eq!(bar.surface.Children()?.First()?.Current()?, root);
        assert_eq!(
            bar.volume_controls
                .as_ref()
                .context("retained volume")?
                .label_percent,
            40 + step % 20
        );
    }
    eprintln!(
        "64 volume updates: full redraw {:?}, retained {:?} (no audio writes)",
        full_redraw,
        started.elapsed()
    );
    let span = VolumeTrack {
        start: 300.0,
        end: 100.0,
        across: 200.0,
        horizontal: false,
    };
    bar.volume_drag = Some(span); // No SetCapture in a test.
    bar.queue_volume(span, 0.0, 260.0);
    bar.pointer_moved(&gfx, 999.0, 140.0)?;
    let player = bar.surface.Children()?.First()?.Current()?;
    bar.refresh_backdrops(&gfx)?;
    assert_eq!(bar.surface.Children()?.First()?.Current()?, player);
    assert!(bar.volume_drag.is_some());
    assert_eq!(bar.pending_volume, Some(80));
    assert_eq!(
        bar.volume_controls
            .as_ref()
            .context("immediate percentage")?
            .label_percent,
        80
    );
    assert_eq!(
        bar.volume_controls
            .as_ref()
            .context("immediate fill")?
            .position_percent,
        Some(80)
    );
    let controls = bar.volume_controls.as_ref().context("vertical fill")?;
    assert!((controls.fill.Size()?.Y - controls.length * 0.8).abs() < 0.01);
    assert!(
        (controls.fill.Offset()?.Y + controls.fill.Size()?.Y - controls.length).abs() < 0.01,
        "fill stays attached to the bottom"
    );
    let value = controls.value.as_ref().context("capsule percentage")?;
    let label = value.Size()?;
    assert!((value.Offset()?.X + label.X / 2.0 - controls.geometry.width / 2.0).abs() < 0.01);
    // An endpoint acknowledgement must not drag the fill backwards while
    // a newer pointer target is still waiting for its coalesced write.
    bar.apply_volume_reading(
        &gfx,
        Some(Volume {
            level: 2,
            muted: false,
            percent: 50,
        }),
    )?;
    assert_eq!(
        bar.volume_controls
            .as_ref()
            .context("optimistic fill")?
            .position_percent,
        Some(80)
    );
    assert_eq!(bar.surface.Children()?.First()?.Current()?, root);
    assert!(bar.release_volume(Some((0.0, 300.0)))?);
    assert!(bar.pending_volume.is_none() && bar.volume_drag.is_none());
    assert!(!bar.release_volume(None)?);
    assert!(bar.release_volume(Some((0.0, 200.0)))?); // Late up after capture loss/timer.
    assert!(!bar.release_volume(Some((0.0, 200.0)))?);
    bar.status.volume = None;
    look.status = bar.status;
    // Wallpaper/DWM changes renew only the host sample. Cached content and
    // the open music popup remain intact when the theme itself is unchanged.
    bar.look = Some(look.clone());
    let previous_material = bar.surface.Children()?.First()?.Current()?;
    bar.refresh_backdrops(&gfx)?;
    assert!(bar.look.as_ref() == Some(&look));
    bar.apply_look(&gfx, look.clone())?;
    assert_eq!(
        bar.surface.Children()?.First()?.Current()?,
        previous_material
    );
    bar.build(&gfx, &look)?;
    assert!(
        !bar.island_hits
            .iter()
            .any(|hit| matches!(hit.action, IslandAction::Volume(_) | IslandAction::Mute))
    );
    let track = look.track.as_mut().context("track")?;
    track.timeline = None;
    track.players.truncate(1);
    bar.apply_look(&gfx, look)?;
    assert!(bar.progress_controls.is_none() && !bar.progress_timer);
    assert!(
        !bar.island_hits
            .iter()
            .any(|hit| matches!(hit.action, IslandAction::Player(_)))
    );
    Ok(())
}

#[test]
#[ignore = "Requires Windows composition; hidden window and no provider requests"]
fn opencode_only_measured_go_appears_in_both_island_styles() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: The dispatcher and hidden composition objects belong to this thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    let mut look = bar.look.clone().context("initial look")?;
    look.track = None;
    look.active_providers = ActiveProviders::default();
    look.active_providers.0[Provider::OpenCode as usize] = true;
    // Yesterday's saved quota is not evidence that Codex is running now.
    look.usage.providers[Provider::Codex as usize] = ProviderUsage {
        state: State::Ready,
        windows: vec![usage::Window {
            label: None,
            minutes: 300,
            used_percent: 42,
            resets_at: None,
        }],
        fetched_at: Some(std::time::SystemTime::now() - Duration::from_secs(24 * 60 * 60)),
        ..Default::default()
    };
    let quota: Vec<_> = [300, 10_080, 43_200]
        .into_iter()
        .map(|minutes| usage::Window {
            label: None,
            minutes,
            used_percent: 15,
            resets_at: Some(chrono::Utc::now() + chrono::Duration::hours(2)),
        })
        .collect();
    for style in [IslandStyle::Notch, IslandStyle::Bubble] {
        look.widgets.island_style = style;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            look.scale = scale;
            for (light, glass) in [true, false]
                .into_iter()
                .flat_map(|light| Glass::ALL.into_iter().map(move |glass| (light, glass)))
            {
                look.light = light;
                look.glass = glass;
                look.panel = Some(Island::Usage);
                look.usage_enabled = true;
                look.usage.providers[Provider::OpenCode as usize] = ProviderUsage::default();
                bar.apply_look(&gfx, look.clone())?;
                assert!(bar.island_hits.is_empty() && bar.panel.is_none());
                assert_eq!(bar.triggers_span.width(), 0.0);
                look.usage.providers[Provider::OpenCode as usize] = ProviderUsage {
                    state: State::Ready,
                    windows: quota.clone(),
                    fetched_at: Some(std::time::SystemTime::now()),
                    ..Default::default()
                };
                bar.apply_look(&gfx, look.clone())?;
                let current = bar.look.as_ref().context("rendered Go")?;
                let providers = island_providers(current);
                assert_eq!(providers.len(), 1);
                assert!(providers.iter().all(|entry| entry.0 == Provider::OpenCode));
                assert_eq!(
                    current.panel_content_height(),
                    74.0 + ISLAND_ROW_HEIGHT + 14.0 + 40.0
                );
                assert!(bar.panel_span.width() > 0.0);
                assert!(
                    bar.island_hits
                        .iter()
                        .any(|hit| matches!(hit.action, IslandAction::Toggle(Island::Usage)))
                );
                assert!(
                    bar.island_hits
                        .iter()
                        .any(|hit| matches!(hit.action, IslandAction::Refresh))
                );
            }
        }
    }
    // Removing Go credentials/quota closes its open popup and removes the trigger.
    look.usage.providers[Provider::OpenCode as usize] = ProviderUsage {
        state: State::SignIn,
        ..ProviderUsage::default()
    };
    bar.apply_look(&gfx, look)?;
    assert!(bar.panel.is_none() && bar.panel_span.width() == 0.0);
    assert!(bar.island_hits.is_empty() && bar.usage_viewport.is_none());
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition; keeps the bar hidden"]
fn accessory_opt_out_blocks_startup_resume_and_retry() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, true, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    assert!(!bar.accessories_enabled && bar.accessories.is_none());
    bar.restart_accessories(&gfx)?;
    bar.tick(&gfx)?;
    assert!(bar.accessories.is_none());
    bar.set_accessories_enabled(&gfx, true)?;
    assert!(bar.accessories.is_some());
    bar.set_accessories_enabled(&gfx, false)?;
    bar.accessory_retry_at = Instant::now() - Duration::from_secs(1);
    bar.restart_accessories(&gfx)?;
    bar.tick(&gfx)?;
    assert!(!bar.accessories_enabled && bar.accessories.is_none());
    assert!(
        bar.look
            .as_ref()
            .is_some_and(|look| look.accessories == [None, None, None])
    );
    Ok(())
}

#[test]
fn accessory_status_ignores_hidden_metadata_and_hides_incomplete_readings() {
    use muelle_shell::accessories::{Device, State};
    let mut snapshot = AccessorySnapshot {
        state: State::Ready,
        ..Default::default()
    };
    assert_eq!(accessory_readings(&snapshot), [None, None, None]);
    snapshot.devices = vec![
        Device {
            id: "mouse".into(),
            name: "Mouse".into(),
            kind: AccessoryKind::Mouse,
            percent: Some(0),
            conflicting: false,
            active_audio: false,
        },
        Device {
            id: "headset".into(),
            name: "Headset".into(),
            kind: AccessoryKind::Headset,
            percent: None,
            conflicting: false,
            active_audio: true,
        },
        Device {
            id: "keyboard".into(),
            name: "Keyboard".into(),
            kind: AccessoryKind::Keyboard,
            percent: Some(84),
            conflicting: false,
            active_audio: false,
        },
    ];
    let before = accessory_readings(&snapshot);
    assert!(before[0].is_some_and(|reading| reading.percent == Some(0)));
    assert!(before[1].is_some_and(|reading| reading.percent.is_none()));
    assert!(before[2].is_some_and(|reading| reading.percent == Some(84)));
    snapshot.devices[0].name = "New name".into();
    assert!(accessory_readings(&snapshot) == before);
    for state in [State::Loading, State::Unavailable] {
        snapshot.state = state;
        assert_eq!(accessory_readings(&snapshot), [None, None, None]);
    }
}

#[test]
#[ignore = "Requires Windows desktop composition; keeps the test bar hidden"]
fn accessory_indicators_render_without_controls_or_popups() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, true, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.accessories = None;
    let mut look = bar.look.clone().context("missing initial menu bar")?;
    look.track = None;
    for (scale, material) in [1.0, 1.25, 1.5, 2.0].into_iter().zip(Material::ALL) {
        for light in [true, false] {
            for glass in Glass::ALL {
                look.scale = scale;
                look.material = material;
                look.light = light;
                look.glass = glass;
                look.accessories = [None, None, None];
                bar.build(&gfx, &look)?;
                let root: ContainerVisual = bar.surface.Children()?.First()?.Current()?.cast()?;
                let empty_visuals = root.Children()?.Count()?;
                let controls = bar.zones.len();
                look.accessories = [
                    Some(AccessoryReading {
                        kind: AccessoryKind::Mouse,
                        percent: Some(76),
                    }),
                    Some(AccessoryReading {
                        kind: AccessoryKind::Headset,
                        percent: Some(58),
                    }),
                    Some(AccessoryReading {
                        kind: AccessoryKind::Keyboard,
                        percent: Some(91),
                    }),
                ];
                bar.build(&gfx, &look)?;
                let root: ContainerVisual = bar.surface.Children()?.First()?.Current()?.cast()?;
                assert_eq!(root.Children()?.Count()?, empty_visuals + 6);
                assert_eq!(bar.zones.len(), controls);
                assert!(bar.island_hits.is_empty());
                assert!(bar.outside_click_hook.is_none());
                assert_eq!(bar.panel, None);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn changing_ui_language_redraws_unchanged_menu_bar_content() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    struct RestoreLanguage(Language);
    impl Drop for RestoreLanguage {
        fn drop(&mut self) {
            strings::set_language(self.0);
        }
    }
    let _restore = RestoreLanguage(strings::language());
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    strings::set_language(Language::Es);
    let mut bar = MenuBar::create(&gfx, true, true, MenuBarWidgets::default())?;
    assert!(
        bar.look
            .as_ref()
            .is_some_and(|look| look.language == Language::Es)
    );
    for language in [
        Language::En,
        Language::Fr,
        Language::De,
        Language::Zh,
        Language::ZhTw,
        Language::Hi,
        Language::Ar,
        Language::Bn,
        Language::Pt,
        Language::Ru,
        Language::Tr,
        Language::Es,
    ] {
        let previous = bar.surface.Children()?.First()?.Current()?;
        strings::set_language(language);
        bar.refresh(&gfx)?;
        assert_ne!(
            previous,
            bar.surface.Children()?.First()?.Current()?,
            "translation-only changes must rebuild the content"
        );
        assert!(
            bar.look
                .as_ref()
                .is_some_and(|look| look.language == language)
        );
        // Exercise Windows shaping/font fallback and compact surface bounds,
        // including mixed Arabic + Latin text and Hindi/Bengali conjuncts.
        for text in [
            strings::text().usage_title,
            strings::text().media_title,
            strings::text().media_idle,
            strings::text().usage_claude_sign_in,
        ] {
            let label = gfx.text_brush_fitted(text, 1.0, 13.0, false, Ink::Dark, 160.0)?;
            assert!(label.width > 0.0 && label.width <= 160.0);
            assert!(label.height > 0.0 && label.height < 100.0);
        }
        // Desktop-only users need both lines, within the existing row,
        // including translated scripts and high-DPI displays.
        for scale in [1.0, 2.0] {
            for usage in [
                ProviderUsage {
                    state: State::SignIn,
                    ..Default::default()
                },
                ProviderUsage {
                    state: State::Ready,
                    windows: vec![usage::Window {
                        label: None,
                        minutes: 300,
                        used_percent: 30,
                        resets_at: None,
                    }],
                    fetched_at: Some(std::time::SystemTime::now() - Duration::from_secs(300)),
                    local_account: Some(serde_json::from_value(
                        serde_json::json!({"account":"test-account", "organization":"test-org"}),
                    )?),
                    ..Default::default()
                },
            ] {
                let root = gfx.compositor.CreateContainerVisual()?;
                let layers = root.Children()?;
                draw_usage_row(
                    &gfx,
                    &layers,
                    Provider::Claude,
                    &usage,
                    rgba(225, 123, 82, 255),
                    scale,
                    false,
                    480.0 * scale,
                    0.0,
                )?;
                assert!(layers.Count()? >= 5);
                let visuals = layers.First()?;
                while visuals.HasCurrent()? {
                    let visual = visuals.Current()?;
                    let position = visual.Offset()?;
                    let size = visual.Size()?;
                    assert!(position.X + size.X <= 457.0 * scale + 1.0);
                    assert!(position.Y + size.Y <= ISLAND_ROW_HEIGHT * scale);
                    visuals.MoveNext()?;
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn auto_hidden_bar_can_reveal_and_hide_repeatedly() -> Result<()> {
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::IsWindowVisible,
    };
    // SAFETY: The dispatcher and bar belong to this test thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, true, true, MenuBarWidgets::default())?;
    assert!(
        !unsafe { IsWindowVisible(bar.hwnd) }.as_bool(),
        "auto-hide must apply before the first frame"
    );
    bar.set_auto_hide(true)?;
    for _ in 0..3 {
        assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        assert_eq!(
            bar.surface.Opacity()?,
            0.0,
            "hidden content must stay transparent"
        );
        let point = POINT {
            x: (bar.bounds.left + bar.bounds.right) / 2,
            y: bar.bounds.top,
        };
        bar.edge_rested(&gfx, point)?;
        assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        // A queued leave from before the reveal must not hide it while
        // the pointer is still at the edge, including its first pixel.
        bar.pointer_left_at(&gfx, point)?;
        assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        let surface = bar.surface.clone();
        bar.set_app_name(&gfx, "Muelle regression test")?;
        assert_eq!(
            bar.surface, surface,
            "redraws must preserve the animation parent"
        );
        let outside = POINT {
            y: bar.bounds.bottom,
            ..point
        };
        bar.pointer_left_at(&gfx, outside)?;
        if bar.hide_until.is_some() {
            // Returning during the exit cancels it. Its already queued
            // completion must not close the bar after that reversal.
            bar.pointer_left_at(&gfx, point)?;
            let old_epoch = bar.animation_epoch;
            bar.finish_hide_at(
                &gfx,
                Instant::now() + Duration::from_secs(1),
                outside,
                Some(old_epoch.wrapping_sub(1)),
            )?;
            assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
            bar.pointer_left_at(&gfx, outside)?;
            // An old completion must also be ignored during a newer exit.
            bar.finish_hide_at(
                &gfx,
                Instant::now() + Duration::from_secs(1),
                outside,
                Some(old_epoch),
            )?;
            assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
            let epoch = bar.animation_epoch;
            bar.finish_hide_at(&gfx, Instant::now(), outside, None)?;
            assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
            bar.finish_hide_at(&gfx, Instant::now(), outside, Some(epoch))?;
        }
    }
    assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    bar.set_auto_hide(false)?;
    assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    bar.set_auto_hide(true)?;
    assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    bar.edge_rested(
        &gfx,
        POINT {
            x: bar.bounds.right / 2,
            y: bar.bounds.top,
        },
    )?;
    bar.set_visible(false)?;
    assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    assert!(bar.hide_until.is_none());
    bar.set_visible(true)?;
    assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition; runs visible transitions"]
fn compositor_completion_hides_only_the_current_exit() -> Result<()> {
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{
            DispatchMessageW, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW,
        },
    };
    // SAFETY: The dispatcher, queue, window and compositor are test-owned.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, true, true, MenuBarWidgets::default())?;
    bar.set_app_name(&gfx, "Muelle animation test")?;
    bar.set_auto_hide(true)?;
    let inside = POINT {
        x: bar.bounds.left + 100,
        y: bar.bounds.top,
    };
    let outside = POINT {
        y: bar.bounds.bottom + 50,
        ..inside
    };
    let pump = |bar: &mut MenuBar, duration: Duration, point: POINT| -> Result<usize> {
        let until = Instant::now() + duration;
        let mut completions = 0;
        let mut msg = MSG::default();
        while Instant::now() < until {
            // Pump the dispatcher so real compositor completion events run.
            // Pointer state is deterministic; no mouse input is injected.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.hwnd == bar.hwnd && msg.message == HIDE_ANIMATION_DONE {
                    completions += 1;
                    bar.finish_hide_at(&gfx, Instant::now(), point, Some(msg.wParam.0))?;
                } else if msg.hwnd == bar.hwnd
                    && msg.message == WM_TIMER
                    && msg.wParam.0 == HIDE_ANIMATION_TIMER
                {
                    bar.finish_hide_at(&gfx, Instant::now(), point, None)?;
                } else {
                    unsafe { DispatchMessageW(&msg) };
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(completions)
    };
    pump(&mut bar, Duration::from_millis(300), outside)?;
    for _ in 0..3 {
        bar.hover(&gfx, true)?;
        pump(&mut bar, Duration::from_millis(500), inside)?;
        assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        bar.hover(&gfx, false)?;
        if system::animations_enabled() {
            assert!(unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        }
        let completions = pump(&mut bar, Duration::from_millis(500), outside)?;
        if system::animations_enabled() {
            assert_eq!(completions, 1, "exit must complete through the compositor");
        }
        assert!(!unsafe { IsWindowVisible(bar.hwnd) }.as_bool());
        assert_eq!(bar.surface.Opacity()?, 0.0);
    }
    Ok(())
}

#[test]
fn clicking_usage_replaces_music_and_clicking_again_closes_it() {
    let open = toggle_panel(Some(Island::Music), Island::Usage);
    assert_eq!(open, Some(Island::Usage));
    assert_eq!(toggle_panel(open, Island::Usage), None);
}

#[test]
fn usage_panel_covers_the_last_provider_even_when_the_trigger_is_wide() {
    let screen = 1920.0;
    let triggers = trigger_layout(
        Span {
            left: 210.0,
            right: 1540.0,
        },
        screen / 2.0,
        1.25,
        true,
        5,
    );
    let Some(usage) = triggers[1].1 else {
        panic!("Usage trigger should fit");
    };
    let panel = panel_span(usage, screen, 550.0);
    assert!(panel.left <= usage.left && panel.right >= usage.right);
}

#[test]
fn narrow_bar_still_gives_each_trigger_its_own_clickable_span() {
    let bounds = Span {
        left: 200.0,
        right: 390.0,
    };
    let [(_, Some(music)), (_, Some(usage))] = trigger_layout(bounds, 300.0, 1.5, true, 3) else {
        panic!("Both triggers should fit");
    };
    assert!(music.left >= bounds.left && music.right < usage.left && usage.right <= bounds.right);
}

#[test]
fn bubble_layout_aligns_to_right_status_edge_and_stays_compact() {
    let bounds = Span {
        left: 210.0,
        right: 1420.0,
    };
    let [(_, Some(short_music)), (_, Some(short_usage))] =
        bubble_trigger_layout(bounds, 1.0, Some(92.0), 2)
    else {
        panic!("Both bubble segments should fit");
    };
    let [(_, Some(long_music)), (_, Some(long_usage))] =
        bubble_trigger_layout(bounds, 1.0, Some(240.0), 2)
    else {
        panic!("Both bubble segments should fit");
    };
    assert_eq!(short_usage.right, bounds.right);
    assert_eq!(long_usage.right, bounds.right);
    assert!(short_music.width() < long_music.width());
    assert_eq!(long_music.width(), BUBBLE_MUSIC_WIDTH);
    assert!(short_music.left >= bounds.left && short_music.right < short_usage.left);

    let short_bubble = Span {
        left: short_music.left,
        right: short_usage.right,
    };
    let long_bubble = Span {
        left: long_music.left,
        right: long_usage.right,
    };
    let short_panel = bubble_panel_span(short_bubble, 1920.0, 360.0);
    let long_panel = bubble_panel_span(long_bubble, 1920.0, 360.0);
    assert_eq!(short_panel.left, long_panel.left);
    assert_eq!(short_panel.right, long_panel.right);
}

#[test]
fn bubble_visualizer_room_fits_in_bubble_and_drops_when_squeezed() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let px = |v: f32| (v * scale).round();
        let side = px(18.0);
        let room = px(22.0);
        assert_eq!(
            island::bubble_visualizer_room(px(BUBBLE_MUSIC_WIDTH), side, scale, 0.0),
            0.0,
            "disabled visualizer reserves no room"
        );
        assert_eq!(
            island::bubble_visualizer_room(px(BUBBLE_MUSIC_WIDTH), side, scale, room),
            room,
            "normal bubble pill keeps visualizer room at scale {scale}"
        );
        assert_eq!(
            island::bubble_visualizer_room(px(36.0), side, scale, room),
            0.0,
            "narrow squeezed pill drops bars before overlapping the cover at scale {scale}"
        );
    }
}

#[test]
#[ignore = "Native Composition objects only; verifies bubble music visualizer bars"]
fn native_bubble_player_draws_visualizer_bars_only_when_enabled() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut track = Track::default();
    track.title = "Acoustic Curves".into();
    track.playing = true;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let px = |v: f32| (v * scale).round();
        for enabled in [false, true] {
            let label =
                gfx.text_brush_fitted(&track.title, scale, 11.5, true, Ink::Light, px(100.0))?;
            let prepared = island::BubbleMusic {
                artwork_size: px(18.0),
                label,
                width: px(BUBBLE_MUSIC_WIDTH),
                visualizer_room: if enabled { px(22.0) } else { 0.0 },
            };
            let root = gfx.compositor.CreateContainerVisual()?;
            let layers = root.Children()?;
            let geometry = IslandGeometry {
                left: 0.0,
                top: 0.0,
                width: prepared.width,
                scale,
                light: false,
            };
            let bars = island::draw_bubble_player(
                &gfx,
                &layers,
                geometry,
                px(22.0),
                &track,
                &prepared,
                None,
            )?;
            assert_eq!(bars.len(), if enabled { 4 } else { 0 });
            if enabled {
                music_visualizer::paint_levels(&bars, [4, 16, 24, 32])?;
                assert!((bars[3].Scale()?.Y - 1.0).abs() < 0.0001);
            }
        }
    }
    Ok(())
}

#[test]
fn losing_a_session_closes_its_panel_without_opening_the_other() {
    assert_eq!(
        available_panel(Some(Island::Music), false, true, true),
        None
    );
    assert_eq!(
        available_panel(Some(Island::Usage), true, false, true),
        None
    );
    // The volume slider closes when there is no output to set.
    assert_eq!(
        available_panel(Some(Island::Volume), true, true, false),
        None
    );
    assert_eq!(
        available_panel(Some(Island::Volume), false, false, true),
        Some(Island::Volume)
    );
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn popup_surface_builds_in_both_themes_with_and_without_transparency() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };

    // SAFETY: The controller initializes the test thread's own queue.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    for (light, glass) in [true, false]
        .into_iter()
        .flat_map(|light| Glass::ALL.into_iter().map(move |glass| (light, glass)))
    {
        let root = gfx.compositor.CreateContainerVisual()?;
        let theme = Theme::for_popup_look(appearance::Look {
            material: Material::Standard,
            light,
            glass,
        });
        let geometry = IslandGeometry {
            left: 90.0,
            top: HEIGHT + PANEL_GAP,
            width: 360.0,
            scale: 1.0,
            light,
        };
        popup_surface(
            &gfx,
            theme,
            &root.Children()?,
            geometry,
            136.0,
            geometry.px(PANEL_RADIUS),
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "Requires Windows composition; no windows, credentials or HTTP"]
fn compact_usage_rings_require_a_measured_quota_including_real_zero() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: The dispatcher and off-screen visual tree belong to this thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    for light in [false, true] {
        for scale in [1.0, 1.5, 2.0] {
            let geometry = IslandGeometry {
                left: 0.0,
                top: 0.0,
                width: 150.0 * scale,
                scale,
                light,
            };
            for state in [State::Loading, State::SignIn, State::Unavailable] {
                let usage = ProviderUsage {
                    state,
                    ..Default::default()
                };
                let root = gfx.compositor.CreateContainerVisual()?;
                let layers = root.Children()?;
                draw_compact_usage(
                    &gfx,
                    &layers,
                    geometry,
                    HEIGHT * scale,
                    &[(Provider::Claude, &usage, rgba(225, 123, 82, 255))],
                )?;
                assert_eq!(
                    layers.Count()?,
                    2,
                    "unknown quota must only show its logo and dash"
                );
            }
            for percent in [0, 93, 100] {
                let usage = ProviderUsage {
                    state: State::Ready,
                    windows: vec![usage::Window {
                        label: None,
                        minutes: 300,
                        used_percent: percent,
                        resets_at: None,
                    }],
                    fetched_at: None,
                    ..Default::default()
                };
                let root = gfx.compositor.CreateContainerVisual()?;
                let layers = root.Children()?;
                draw_compact_usage(
                    &gfx,
                    &layers,
                    geometry,
                    HEIGHT * scale,
                    &[(Provider::Claude, &usage, rgba(225, 123, 82, 255))],
                )?;
                assert_eq!(
                    layers.Count()?,
                    3,
                    "real quota must keep its ring, even at zero"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_track_between_videos_stays_shown_only_for_the_gap() {
    use super::{TRACK_GAP, events::track_gap_left};
    // Just gone: shown for the whole gap.
    assert_eq!(track_gap_left(Duration::ZERO), Some(TRACK_GAP));
    // YouTube took about 2.5 s between videos.
    assert_eq!(
        track_gap_left(Duration::from_millis(2_500)),
        Some(TRACK_GAP - Duration::from_millis(2_500))
    );
    // A player that is really gone stops being shown.
    assert_eq!(track_gap_left(TRACK_GAP), None);
    assert_eq!(track_gap_left(TRACK_GAP * 2), None);
}

#[test]
#[ignore = "Hidden menu bar window; drags blank tray icons without the pointer"]
fn native_tray_icons_follow_a_drag_and_go_back_if_it_is_cancelled() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.tray = None;
    let show = |bar: &mut MenuBar| -> Result<Vec<(u64, f32)>> {
        let mut look = bar.look.clone().unwrap_or_else(|| unreachable!());
        look.tray = tray::Snapshot::fixture(&[1, 2, 3]).arranged(&bar.tray_order);
        bar.apply_look(&gfx, look)?;
        let mut icons: Vec<_> = bar
            .zones
            .iter()
            .filter_map(|(left, right, action)| match action {
                Action::TrayIcon(id) => Some((*id, (left + right) / 2.0)),
                _ => None,
            })
            .collect();
        icons.sort_by(|a, b| a.1.total_cmp(&b.1));
        Ok(icons)
    };
    let ids = |icons: &[(u64, f32)]| icons.iter().map(|(id, _)| *id).collect::<Vec<_>>();
    let icons = show(&mut bar)?;
    assert_eq!(ids(&icons), [1, 2, 3]);
    let (first, last) = (icons[0].1, icons[2].1);

    // A press that hardly moves is a click.
    bar.press_tray(first, 5.0);
    assert!(!bar.drag_tray(first + 1.0, true));
    assert!(!bar.release_tray(true) && bar.tray_order.is_empty());

    // Cancelled: back to Windows' order.
    bar.press_tray(first, 5.0);
    assert!(bar.drag_tray(last + 2.0, true));
    assert_eq!(ids(&show(&mut bar)?), [2, 3, 1]);
    assert!(bar.release_tray(false));
    assert_eq!(ids(&show(&mut bar)?), [1, 2, 3]);

    // Dropped, from right to left, and only then handed over to be saved.
    bar.press_tray(last, 5.0);
    assert!(bar.drag_tray(first - 2.0, true));
    let window = bar.window().0 as isize;
    assert_eq!(bar.share_tray_order(&gfx, window)?, None);
    assert!(bar.release_tray(true));
    assert_eq!(bar.share_tray_order(&gfx, window)?, Some(vec![3, 1, 2]));
    assert_eq!(bar.share_tray_order(&gfx, window)?, None);
    assert_eq!(ids(&show(&mut bar)?), [3, 1, 2]);
    Ok(())
}

#[test]
#[ignore = "Hidden compositor fixture; exercises island hover-expand without clicking"]
fn hover_expand_arms_only_when_enabled_and_opens_when_pointer_stays_on_trigger() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.bounds = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 28,
    };
    bar.mirror = Some(super::Mirror {
        display: bar.bounds,
        source: None,
    });
    bar.island_hits = vec![IslandHit {
        bounds: (860.0, 0.0, 1060.0, 28.0),
        action: IslandAction::Toggle(Island::Music),
    }];

    // A copy draws its own music list and search, not the primary bar's.
    let mut look = bar.look.clone().unwrap_or_else(|| unreachable!());
    bar.library_open = true;
    bar.library_search.insert("abc");
    bar.library_search_focused = true;
    bar.keep_own(&mut look);
    assert!(look.library_open && look.library_search_focused);
    assert_eq!(look.library_search.text(), "abc");
    bar.library_open = false;

    // Disabled by default: hovering over the trigger does not arm expansion.
    bar.pointer_moved(&gfx, 960.0, 14.0)?;
    assert_eq!(bar.hover_island, None);
    assert_eq!(bar.panel, None);

    // Enable hover-to-expand.
    bar.widgets.island_hover_expand = true;
    bar.pointer_moved(&gfx, 960.0, 14.0)?;
    assert_eq!(bar.hover_island, Some(Island::Music));

    // Moving off the trigger cancels the pending hover timer.
    bar.pointer_moved(&gfx, 200.0, 14.0)?;
    assert_eq!(bar.hover_island, None);

    // Dwelling on the trigger and firing at the same point opens the panel.
    bar.pointer_moved(&gfx, 960.0, 14.0)?;
    assert_eq!(bar.hover_island, Some(Island::Music));
    bar.island_hover_expand_at(&gfx, Island::Music, POINT { x: 200, y: 14 })?;
    assert_eq!(bar.panel, None, "must not open if cursor left before tick");
    bar.island_hover_expand_at(&gfx, Island::Music, POINT { x: 960, y: 14 })?;
    assert_eq!(bar.panel, Some(Island::Music));
    Ok(())
}

#[test]
#[ignore = "Creates the real menu bar window"]
fn native_the_icon_builds_in_every_look_and_opens_its_menu() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: The controller initializes the test thread's own queue.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, false, MenuBarWidgets::default())?;
    bar.picture = Some((
        "picture".into(),
        muelle_shell::icons::IconImage {
            width: 1,
            height: 1,
            bgra: vec![255; 4],
        },
    ));
    for icon in [
        MenuBarIcon::Ring,
        MenuBarIcon::Windows,
        MenuBarIcon::Macos,
        MenuBarIcon::Custom,
    ] {
        bar.set_widgets(
            &gfx,
            MenuBarWidgets {
                icon,
                ..MenuBarWidgets::default()
            },
        )?;
        for open in [true, false] {
            bar.set_system_menu(&gfx, open)?;
        }
        let (_, right, _) = bar
            .zones
            .iter()
            .find(|(_, _, action)| *action == Action::SystemMenu)
            .context("the icon opens its menu")?;
        assert!(*right >= ICON_MARGIN + icon_side(icon));
        assert!(bar.system_menu_origin().is_some());
    }
    Ok(())
}

#[test]
fn menu_bar_icon_spacing_clears_pressed_pill_before_app_name() {
    const {
        assert!(ICON_MARGIN > SIDE_MARGIN);
        assert!(ICON_MARGIN > ICON_PRESSED_INSET);
        assert!(CIRCLE_GAP > ICON_PRESSED_INSET);
    }
    for icon in [
        MenuBarIcon::Ring,
        MenuBarIcon::Windows,
        MenuBarIcon::Macos,
        MenuBarIcon::Custom,
    ] {
        let icon_left = ICON_MARGIN;
        let icon_right = icon_left + icon_side(icon);
        let pill_left = icon_left - ICON_PRESSED_INSET;
        let pill_right = icon_right + ICON_PRESSED_INSET;
        let app_name_left = icon_right + CIRCLE_GAP;
        assert!(pill_left > 0.0, "pressed pill must stay inside the bar");
        assert!(
            app_name_left > pill_right,
            "app name must sit clear of the icon's pressed highlight"
        );
    }
}

#[test]
#[ignore = "Native compositor coverage; hidden test window, no audio writes"]
fn native_card_player_has_every_control_and_opens_the_library_under_itself() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    bar.audio = None; // This fixture can never change the user's audio.
    bar.status.volume = Some(Volume {
        level: 2,
        muted: false,
        percent: 40,
    });
    let mut look = bar.look.clone().context("initial look")?;
    look.status = bar.status;
    look.panel = Some(Island::Music);
    look.track = Some(Track::test_fixture());
    look.widgets.player_style = PlayerStyle::Card;
    for style in [IslandStyle::Notch, IslandStyle::Bubble] {
        look.widgets.island_style = style;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            look.scale = scale;
            for library_open in [false, true] {
                look.library_open = library_open;
                bar.build(&gfx, &look)?;
                let px = |value: f32| value * scale;
                // Under the bar, with or without the gap of a separate popup.
                let panel_top = px(HEIGHT);
                let card_bottom = px(HEIGHT + PANEL_GAP + PLAYER_CARD_HEIGHT);
                let hit = |wanted: fn(&IslandAction) -> bool| {
                    bar.island_hits
                        .iter()
                        .filter(|hit| wanted(&hit.action))
                        .map(|hit| hit.bounds)
                        .collect::<Vec<_>>()
                };
                let media: Vec<_> = bar
                    .island_hits
                    .iter()
                    .filter_map(|hit| match hit.action {
                        IslandAction::Media(control) => Some(control),
                        _ => None,
                    })
                    .collect();
                for control in [
                    MediaControl::Previous,
                    MediaControl::PlayPause,
                    MediaControl::Next,
                    MediaControl::Shuffle,
                    MediaControl::Repeat,
                ] {
                    assert!(media.contains(&control), "{control:?} at {scale}");
                }
                let library = hit(|action| matches!(action, IslandAction::ToggleLibrary));
                let mute = hit(|action| matches!(action, IslandAction::Mute));
                let volume = hit(|action| matches!(action, IslandAction::Volume(_)));
                assert_eq!((library.len(), mute.len(), volume.len()), (1, 1, 1));
                // Every control of the card stays on the card, and none overlap.
                let mut controls: Vec<_> = bar
                    .island_hits
                    .iter()
                    .filter(|hit| {
                        matches!(
                            hit.action,
                            IslandAction::Media(_)
                                | IslandAction::ToggleLibrary
                                | IslandAction::Mute
                                | IslandAction::Volume(_)
                        )
                    })
                    .map(|hit| hit.bounds)
                    .collect();
                for &(left, top, right, bottom) in &controls {
                    assert!(left >= bar.panel_span.left && right <= bar.panel_span.right);
                    assert!(top >= panel_top - 0.5 && bottom <= card_bottom + 0.5);
                }
                controls.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (index, a) in controls.iter().enumerate() {
                    for b in &controls[index + 1..] {
                        let apart = a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
                        assert!(apart, "{a:?} overlaps {b:?} at {scale}");
                    }
                }
                // A right click on the player's part of the bar offers its
                // menu; one on the open card does not.
                let (left, top, right, bottom) = bar
                    .island_hits
                    .iter()
                    .find(|hit| matches!(hit.action, IslandAction::Toggle(Island::Music)))
                    .context("the player's part of the island")?
                    .bounds;
                let (section, anchor) = bar
                    .island_section_at((left + right) / 2.0, (top + bottom) / 2.0)
                    .context("the player's menu")?;
                assert_eq!(section, IslandSection::Player);
                assert!(anchor.y > bar.bounds.top);
                let (left, top, right, bottom) = library[0];
                assert!(
                    bar.island_section_at((left + right) / 2.0, (top + bottom) / 2.0)
                        .is_none()
                );
                let slider = bar.volume_controls.as_ref().context("card volume")?;
                assert!(slider.horizontal && slider.value.is_none());
                assert_eq!(slider.position_percent, Some(40));
                // The drawer opens under the card; the card stays a card.
                assert_eq!(
                    look.panel_height(),
                    PLAYER_CARD_HEIGHT + if library_open { LIBRARY_HEIGHT } else { 0.0 }
                );
                let search = hit(|action| matches!(action, IslandAction::FocusSearch));
                assert_eq!(search.len(), usize::from(library_open));
                for (_, top, _, bottom) in search {
                    assert!(top >= px(HEIGHT + PLAYER_CARD_HEIGHT));
                    assert!(bottom <= px(HEIGHT + PANEL_GAP + look.panel_height()) + 0.5);
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "Creates real offscreen menu bar HWND; verifies GetWindowRect height (issue #250)"]
fn native_menu_bar_hwnd_height_matches_visible_strip_when_idle() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::GetWindowRect,
    };
    // SAFETY: All composition objects stay on this test's STA thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.audio = None;
    bar.appbar = None;
    bar.auto_hide = false;
    bar.hide_setting = false;
    bar.visible = true;
    bar.placed_window = None;
    let mut look = bar.look.clone().context("initial look")?;
    look.screen = RECT {
        left: -32_000,
        top: -32_000,
        right: -30_080,
        bottom: -30_920,
    };
    look.scale = 1.5;
    look.track = Some(Track::test_fixture());
    look.panel = None;
    let expected_bar_height = (HEIGHT * look.scale).round() as i32;

    // 1. Idle (no popup): HWND height must equal the ~28 logical px strip, not 620 px.
    bar.build(&gfx, &look)?;
    let mut rect = RECT::default();
    unsafe { GetWindowRect(bar.hwnd, &mut rect)? };
    assert_eq!(
        rect.bottom - rect.top,
        expected_bar_height,
        "idle menu bar HWND must match its visible strip height"
    );

    // 2. Open popup: HWND expands synchronously to fit the popup.
    look.panel = Some(Island::Music);
    bar.build(&gfx, &look)?;
    unsafe { GetWindowRect(bar.hwnd, &mut rect)? };
    let open_height = rect.bottom - rect.top;
    assert_eq!(open_height, bar.visual_height);
    assert!(open_height > expected_bar_height);

    // 3. Close popup: shrink is deferred until after Compositor commit, then restores strip height.
    look.panel = None;
    bar.build(&gfx, &look)?;
    assert!(
        bar.pending_shrink,
        "closing a popup should queue deferred shrink"
    );
    bar.finish_window_shrink()?;
    assert!(!bar.pending_shrink);
    unsafe { GetWindowRect(bar.hwnd, &mut rect)? };
    assert_eq!(
        rect.bottom - rect.top,
        expected_bar_height,
        "closed popup must shrink HWND back to the visible bar strip"
    );

    bar.set_visible(false)?;
    Ok(())
}

#[test]
fn dark_island_popup_theme_matches_island_obsidian_surface_in_glass_and_solid() {
    let glass = Theme::for_island_dark(appearance::Glass::Blurred);
    assert!(!glass.light);
    assert_eq!(glass.popup_fill(), rgba(7, 9, 13, 242));
    assert_eq!(glass.popup_border(), rgba(255, 255, 255, 36));
    assert!(glass.has_backdrop());

    let solid = Theme::for_island_dark(appearance::Glass::Solid);
    assert!(!solid.light);
    assert_eq!(solid.popup_fill(), rgba(10, 12, 17, 255));
    assert!(!solid.has_backdrop());
}

#[test]
#[ignore = "Hidden compositor fixture; no live bar"]
fn native_quote_keeps_clear_of_the_island_and_the_icons() -> Result<()> {
    use anyhow::Context;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let mut bar = MenuBar::create(&gfx, false, true, MenuBarWidgets::default())?;
    bar.set_visible(false)?;
    let mut look = bar.look.clone().context("initial look")?;
    look.usage_enabled = false;
    for (width, position) in [
        (1920, IslandPosition::Auto),
        (1920, IslandPosition::Right),
        (1920, IslandPosition::Left),
        (1100, IslandPosition::Auto),
        (300, IslandPosition::Auto),
    ] {
        look.screen = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 1080,
        };
        look.widgets.island_position = position;
        for quote in ["You got this!", &"long ".repeat(16)] {
            look.quote = Some(quote.to_owned());
            bar.apply_look(&gfx, look.clone())?;
            let zone = |quote| {
                let found = move |a: &Action| (*a == Action::Quote) == quote;
                bar.zones.iter().copied().filter(move |z| found(&z.2))
            };
            let Some((left, right, _)) = zone(true).next() else {
                assert_eq!(width, 300, "{position:?} {quote}");
                continue;
            };
            assert!(right > left && left >= 0.0);
            for (other_left, other_right, action) in zone(false) {
                assert!(
                    right <= other_left + 0.5 || left >= other_right - 0.5,
                    "{width} {position:?} {action:?}"
                );
            }
            for span in [bar.triggers_span, bar.usage_span, bar.shelf_span] {
                assert!(
                    span.width() <= 0.0 || right <= span.left || left >= span.right,
                    "{width} {position:?} over the island"
                );
            }
        }
    }
    look.quote = None;
    bar.apply_look(&gfx, look)?;
    assert!(bar.zones.iter().all(|zone| zone.2 != Action::Quote));
    Ok(())
}
