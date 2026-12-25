//! Replay the pointer path against owned offscreen Dock windows, without
//! moving the user's pointer, querying location or starting forecast work.
use super::super::visibility::tests::{Fixture, queue};
use super::super::{App, Stage, StageKey};
use crate::{
    appearance::{Look, Material},
    scene::{Scene, SceneInput, SlotContent, Theme},
};
use anyhow::Result;
use muelle_core::{
    frame::{DockEdge, Frame},
    layout::{ItemKind, Metrics, layout},
    magnify::{Magnifier, magnify},
    spring::Spring,
};
use windows::Win32::{
    Foundation::{POINT, RECT},
    UI::WindowsAndMessaging::GetForegroundWindow,
};

fn mount(app: &mut App, edge: DockEdge) -> Result<(POINT, POINT)> {
    let metrics = Metrics::DEFAULT;
    let mut layout = layout(&[ItemKind::Icon; 2], &metrics);
    crate::weather::reserve(&mut layout, &metrics, edge);
    let frame = Frame::new(edge, (-32000.0, -32000.0), layout.height);
    let local = Frame::new(edge, (80.0, 80.0), layout.height);
    let look = Look {
        material: Material::Frosted,
        light: false,
        glass: crate::appearance::Glass::Solid,
    };
    let scene = Scene::build(
        &app.gfx,
        &SceneInput {
            layout: &layout,
            contents: &[SlotContent::default(); 2],
            theme: Theme::new(look),
            scale: 1.0,
            frame: local,
            shimmer_enabled: true,
            remove_label: None,
        },
    )?;
    app.target.SetRoot(&scene.root)?;
    let screen = RECT {
        left: -33000,
        top: -33000,
        right: -30000,
        bottom: -30000,
    };
    let zone = RECT {
        left: -32080,
        top: -32080,
        right: -31480,
        bottom: -31480,
    };
    let magnifier = Magnifier {
        range: 210.0,
        max_scale: 1.6,
    };
    let state = magnify(&layout, 0.0, 0.0, &magnifier);
    let weather = crate::weather::place(frame, &layout, metrics.icon, state.right, 0.0)
        .ok_or_else(|| anyhow::anyhow!("missing weather placement"))?;
    let along = (layout.elastic_width + layout.width) / 2.0;
    let point = |u, v| {
        let (x, y) = frame.point(u, v);
        POINT {
            x: x.round() as i32,
            y: y.round() as i32,
        }
    };
    let weather_point = point(along, layout.height + 19.0);
    let first_icon = layout.slots[0].rect;
    let icon_point = point(first_icon.x + first_icon.width / 2.0, layout.height / 2.0);
    app.stage = Some(Stage {
        key: StageKey {
            edge_gap: 8,
            window_gap: 8,
            screen,
            edge,
            top_inset: 0,
            scale: 1.0,
            look,
            bin_full: false,
            auto_hide: app.config.auto_hide,
            smart_hide: app.config.smart_hide,
            icon_size: 48,
            density: app.config.dock_density,
            max_scale: 1.6,
            indicators: false,
            widgets: vec![muelle_config::DockWidget::Weather],
            card_sizes: crate::weather::Sizes::default(),
            tiles: None,
            explorer_icon: muelle_config::ExplorerIcon::Native,
            start_icon: muelle_config::StartIcon::Logo,
            entries: Vec::new(),
        },
        window_zone: zone,
        scene,
        reorder: None,
        places: {
            let mut places = crate::app::clock::CardPlaces::default();
            places.set(muelle_config::DockWidget::Weather, Some(weather));
            places
        },
        sizes: crate::weather::Sizes::default(),
        magnifier,
        icon: metrics.icon,
        gap: metrics.gap,
        scale: 1.0,
        frame,
        window_frame: local,
        rest_zone: zone,
        hover_zone: zone,
        edge_zone: zone,
        slide_distance: layout.height + 40.0,
        layout,
    });
    // No native network subscription or location: this replay only needs input.
    app.weather.configured = Some((true, app.config.weather_location_mode, None, None));
    Ok((weather_point, icon_point))
}

#[test]
#[ignore = "Offscreen cached-weather replay only; no live app, settings writes, location or HTTP"]
fn temperature_change_repaints_cached_weather_without_restarting_requests_or_other_ui() -> Result<()>
{
    use muelle_config::{
        WeatherLocation,
        WeatherTemperatureUnit::{Celsius, Fahrenheit},
    };
    use muelle_weather::{Coordinates, Demand};
    use std::time::Instant;
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    mount(app, DockEdge::Bottom)?;
    app.config.weather_location = WeatherLocation::from_degrees(-12.05, -77.04, 1);
    app.weather.configured = Some((
        true,
        app.config.weather_location_mode,
        app.config.weather_location,
        None,
    ));
    let now = Instant::now();
    app.weather
        .service
        .configure(true, Some(Coordinates::new(-12.05, -77.04)?));
    let ticket = app
        .weather
        .service
        .begin(
            now,
            Demand {
                visible: true,
                online: true,
                energy_saver: false,
            },
        )
        .ok_or_else(|| anyhow::anyhow!("seed forecast"))?;
    let mut forecast = muelle_weather::decode(include_bytes!(
        "../../../../../crates/muelle-weather/tests/forecast.json"
    ))?;
    forecast.current.temperature_c = 20.3;
    assert!(app.weather.service.finish(ticket, Ok(forecast), now));
    app.sync_weather();
    let card = app
        .weather
        .card
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("card"))?
        .hwnd();
    let due = app.weather.due;
    let context = app
        .weather_popup_context()
        .ok_or_else(|| anyhow::anyhow!("context"))?;
    let before = app.weather_popup_data(context);
    let popup = crate::weather::popup::Popup::new(&app.gfx, context, &before)?;
    let selection = popup.selection();
    let popup_hwnd = popup.hwnd();
    app.weather.popup = Some(popup); // No show/capture/focus on the user's desktop.
    for unit in [Fahrenheit, Celsius, Fahrenheit] {
        let mut config = app.config.clone();
        config.weather_temperature_unit = unit;
        app.apply_saved_config(config)?;
        assert!(
            muelle_shell::tracker::title(card.0 as isize).contains(if unit == Fahrenheit {
                "69°F"
            } else {
                "20°C"
            })
        );
        assert_eq!(
            app.weather.card.as_ref().map(crate::weather::Card::hwnd),
            Some(card)
        );
        assert_eq!(
            app.weather
                .popup
                .as_ref()
                .map(crate::weather::popup::Popup::hwnd),
            Some(popup_hwnd)
        );
        assert_eq!(
            app.weather
                .popup
                .as_ref()
                .map(crate::weather::popup::Popup::selection),
            Some(selection)
        );
        let context = app
            .weather_popup_context()
            .ok_or_else(|| anyhow::anyhow!("updated context"))?;
        let data = app.weather_popup_data(context);
        assert_eq!(data.degrees, if unit == Fahrenheit { "69°" } else { "20°" });
        assert!(data.title.contains(unit.symbol()));
        assert!(app.weather.pending.is_none());
        assert!(
            app.weather
                .router
                .lock()
                .map_err(|_| anyhow::anyhow!("router"))?
                .is_none()
        );
        assert_eq!(
            app.weather
                .service
                .cached(Instant::now())
                .ok_or_else(|| anyhow::anyhow!("cache"))?
                .forecast
                .current
                .temperature_c,
            20.3
        );
    }
    // Opening the popup adds only its existing hour deadline; changing units
    // must preserve the forecast's normal refresh window.
    assert_eq!(
        app.weather.due,
        due.min(app.weather.popup_hour.map(|(_, deadline)| deadline))
    );
    app.weather.popup = None;
    Ok(())
}

#[test]
#[ignore = "Offscreen pointer replay only; no live Dock, focus, mouse, location or HTTP changes"]
fn native_weather_without_location_routes_to_settings_without_opening_an_empty_forecast()
-> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    app.config.weather_location = None;
    app.config.weather_city = None;
    let foreground = unsafe { GetForegroundWindow() };
    for mode in [
        muelle_config::WeatherLocationMode::Auto,
        muelle_config::WeatherLocationMode::City,
    ] {
        app.config.weather_location_mode = mode;
        mount(app, DockEdge::Bottom)?;
        app.weather.configured = None;
        app.render()?;
        let card = app
            .weather
            .card
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing offscreen card"))?
            .hwnd();
        assert!(matches!(
            app.card_event(card, 2)?,
            Some(super::Outside::OpenSettings {
                page: crate::shell_work::SettingsPage::Weather,
                ..
            })
        ));
        assert!(app.weather.popup.is_none());
        assert!(app.weather.pending.is_none() && app.weather.network.is_none());
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    Ok(())
}

#[test]
#[ignore = "Offscreen pointer replay only; no live Dock, focus, mouse, location or HTTP changes"]
fn native_weather_tail_reveals_both_hiding_modes_on_every_dock_edge() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    let foreground = unsafe { GetForegroundWindow() };
    for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
        for auto in [false, true] {
            app.config.auto_hide = auto;
            app.config.smart_hide = !auto;
            app.smart_hidden = !auto;
            let (weather_point, icon_point) = mount(app, edge)?;
            for hidden in [1.0, 0.55] {
                app.hovering = false;
                app.weather.hovering = false;
                app.amount = Spring::at(0.0, 24.0);
                app.slide = Spring::at(hidden, 24.0);
                app.slide.target = 1.0;
                app.move_pointer(weather_point)?;
                assert!(
                    app.hovering,
                    "weather strip must reveal: {edge:?}, auto={auto}"
                );
                assert_eq!(app.slide.target, 0.0);
                assert_eq!(app.amount.target, 0.0);
                assert!(app.hovered.is_none());
                app.hide_if_unused()?;
                assert_eq!(app.slide.target, 0.0, "input strip keeps the reveal open");

                // The native card receives input before the reveal has finished.
                app.slide = Spring::at(0.55, 24.0);
                app.render()?;
                let card = app
                    .weather
                    .card
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing offscreen card"))?
                    .hwnd();
                app.slide.target = 1.0;
                app.card_event(card, 1)?;
                assert!(app.weather_holds_open());
                assert!(!app.hovering);
                assert_eq!(app.slide.target, 0.0, "card entry reverses a pending hide");
                app.hide_if_unused()?;
                assert_eq!(app.slide.target, 0.0);

                app.card_event(card, 0)?;
                app.move_pointer(icon_point)?;
                assert_eq!(
                    app.amount.target, 1.0,
                    "apps still magnify after weather entry"
                );
                assert_eq!(app.slide.target, 0.0);
                app.on_mouse_leave()?;
                app.hide_if_unused()?;
                assert_eq!(app.slide.target, 1.0, "leaving releases both hover holds");
            }
        }
    }
    assert!(app.weather.pending.is_none() && app.weather.network.is_none());
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    Ok(())
}

#[test]
#[ignore = "Offscreen Alt+Tab render replay only; no live Dock, focus, input, location or HTTP changes"]
fn native_alt_tab_retains_the_weather_card_and_pauses_only_forecast_demand() -> Result<()> {
    use windows::Win32::{
        UI::Input::KeyboardAndMouse::GetCapture,
        UI::WindowsAndMessaging::{IsWindow, IsWindowVisible},
    };
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    app.config.weather_location = None;
    app.config.weather_city = None;
    app.config.mascot = false;
    let foreground = unsafe { GetForegroundWindow() };
    let capture = unsafe { GetCapture() };
    for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
        for (automatic, intelligent) in [(false, false), (true, false), (false, true)] {
            app.config.auto_hide = automatic;
            app.config.smart_hide = intelligent;
            app.smart_hidden = intelligent;
            app.slide = Spring::at(0.0, 24.0);
            mount(app, edge)?;
            app.render()?;
            let card = app
                .weather
                .card
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("weather fixture"))?
                .hwnd();
            assert!(app.weather_demand().visible);
            // The same render path used while Alt+Tab selects apps, including
            // hover magnification and repeated shell notifications.
            app.switching = true;
            for cursor in [0.0, 60.0, 120.0, 0.0] {
                app.cursor = cursor;
                app.render()?;
                assert_eq!(
                    app.weather.card.as_ref().map(crate::weather::Card::hwnd),
                    Some(card),
                    "Alt+Tab must retain the existing tile: {edge:?}, auto={automatic}, smart={intelligent}"
                );
                assert!(unsafe { IsWindow(Some(card)) }.as_bool());
                assert!(unsafe { IsWindowVisible(card) }.as_bool());
                assert!(
                    !app.weather_demand().visible,
                    "the switcher must not start forecast work"
                );
            }
            app.switching = false;
            app.render()?;
            assert_eq!(
                app.weather.card.as_ref().map(crate::weather::Card::hwnd),
                Some(card)
            );
            assert!(
                app.weather_demand().visible,
                "forecast demand resumes after Alt+Tab"
            );
        }
    }
    assert!(app.weather.pending.is_none() && app.weather.network.is_none());
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    assert_eq!(unsafe { GetCapture() }, capture);
    Ok(())
}

#[test]
#[ignore = "Offscreen queued-input replay only; no live Dock, focus, input, location or HTTP changes"]
fn native_weather_queued_clicks_cannot_open_ui_while_alt_tab_owns_input() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    app.config.weather_location = None;
    app.config.weather_city = None;
    app.config.mascot = false;
    mount(app, DockEdge::Bottom)?;
    app.render()?;
    let card = app
        .weather
        .card
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("weather fixture"))?
        .hwnd();
    app.switching = true;
    app.hovering = true;
    app.amount.target = 1.0;
    app.card_event(card, 1)?;
    assert!(
        app.hovering && app.amount.target == 1.0,
        "card hover must not override the switcher"
    );
    for event in [2, 3] {
        assert!(
            app.card_event(card, event)?.is_none(),
            "a queued click must not open Settings, forecast or context menus"
        );
    }
    assert!(app.weather.popup.is_none());
    app.switching = false;
    assert!(matches!(
        app.card_event(card, 2)?,
        Some(super::Outside::OpenSettings {
            page: crate::shell_work::SettingsPage::Weather,
            ..
        })
    ));
    Ok(())
}

#[test]
#[ignore = "Offscreen visibility replay only; no live Dock, focus, input, location or HTTP changes"]
fn native_alt_tab_does_not_override_weather_hiding_or_session_suspension() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    app.config.weather_location = None;
    app.config.weather_city = None;
    app.config.mascot = false;
    mount(app, DockEdge::Bottom)?;
    app.switching = true;
    for hidden_by in [
        "fullscreen",
        "hidden Dock",
        "lock",
        "sleep",
        "moving Dock",
        "disabled",
    ] {
        app.render()?;
        assert!(app.weather.card.is_some());
        match hidden_by {
            "fullscreen" => app.fullscreen = true,
            "hidden Dock" => app.slide = Spring::at(1.0, 24.0),
            "lock" => app.weather_locked(true),
            "sleep" => app.weather_suspended(true),
            "moving Dock" => app.moving_since = Some(std::time::Instant::now()),
            "disabled" => app.config.weather = false,
            _ => unreachable!(),
        }
        app.render()?;
        assert!(
            app.weather.card.is_none(),
            "Alt+Tab must respect {hidden_by}"
        );
        assert!(!app.weather_demand().visible);
        app.fullscreen = false;
        app.slide = Spring::at(0.0, 24.0);
        app.weather.locked = false;
        app.weather.sleeping = false;
        app.moving_since = None;
        app.config.weather = true;
    }
    assert!(app.weather.pending.is_none() && app.weather.network.is_none());
    Ok(())
}

#[test]
#[ignore = "Owned offscreen windows and read-only switcher state; no focus, keyboard, location or HTTP changes"]
fn native_alt_tab_without_a_followed_window_resumes_weather_refresh() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.weather = true;
    app.config.mascot = false;
    app.config.auto_hide = false;
    app.config.smart_hide = false;
    app.config.weather_location_mode = muelle_config::WeatherLocationMode::Auto;
    app.config.weather_city = None;
    app.config.weather_location = Some(muelle_config::WeatherLocation {
        latitude_e2: 0,
        longitude_e2: 0,
        updated_at: 1,
    });
    mount(app, DockEdge::Bottom)?;
    // A configured, online fixture without subscribing to the live network.
    app.weather.configured = Some((
        true,
        app.config.weather_location_mode,
        app.config.weather_location,
        None,
    ));
    app.weather
        .service
        .configure(true, Some(muelle_weather::Coordinates::new(0.0, 0.0)?));
    app.weather.online = true;
    app.render()?;
    assert!(app.weather.due.is_some());
    app.switching = true;
    app.switch_started = std::time::Instant::now() - std::time::Duration::from_secs(2);
    app.pointed = false;
    app.follow = None;
    app.render()?;
    assert!(app.weather.due.is_none());
    app.check_task_switcher()?;
    assert!(
        !app.switching,
        "the native switcher must be closed for this replay"
    );
    assert!(
        app.weather.due.is_some(),
        "closing Alt+Tab must resume the existing weather deadline even without a followed app or redraw"
    );
    assert!(app.weather.pending.is_none() && app.weather.network.is_none());
    Ok(())
}
