use super::{
    GREEN, Model, UsageFace, grid, level,
    popup::{Context, Outcome, PopupEvent, Reading, UsagePopup},
    time_left,
};
use crate::{
    appearance::{Glass, Look, Material},
    gfx::Gfx,
    usage::{ActiveProviders, Provider, Snapshot, State, Window},
    weather::{Card, Key, Placement, Sizes, card_spans},
};
use anyhow::Result;
use chrono::{Duration, Utc};
use muelle_config::DockWidget;
use muelle_core::frame::DockEdge;
use windows::Win32::{
    Foundation::RECT,
    System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
    UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW},
};

/// Left of any monitor.
const OFF_SCREEN: i32 = -20_000;

/// The first `count` AIs running, each with a session and a weekly limit.
fn running(count: usize) -> (Snapshot, ActiveProviders) {
    let now = Utc::now();
    let (mut usage, mut active) = (Snapshot::default(), ActiveProviders::default());
    let window = |minutes, used_percent, left| Window {
        label: None,
        minutes,
        used_percent,
        resets_at: Some(now + left),
    };
    for index in 0..count {
        active.0[index] = true;
        usage.providers[index].state = State::Ready;
        usage.providers[index].windows = vec![
            window(300, [41, 78, 100, 5, 63][index], Duration::minutes(134)),
            window(10_080, 37, Duration::hours(123)),
        ];
    }
    (usage, active)
}

#[test]
fn one_ai_shows_its_limits_and_several_only_the_current_one() {
    let now = Utc::now();
    let model = |count| {
        let (usage, active) = running(count);
        Model::new(&usage, active, now)
    };
    assert!(model(0).is_none());
    for (count, lines) in [(1, 2), (2, 1), (3, 1), (5, 1)] {
        let Some(Model(entries)) = model(count) else {
            panic!("{count} AIs should have a card");
        };
        assert_eq!(entries.len(), count);
        assert!(entries.iter().all(|entry| entry.lines.len() == lines));
        // Times only where they are drawn: a grid stays still as they pass.
        assert_eq!(entries[0].lines[0].left.is_some(), count <= 2);
    }
}

#[test]
fn an_ai_without_a_reading_or_not_running_has_no_place() {
    let now = Utc::now();
    let (mut usage, mut active) = running(2);
    usage.providers[0].windows.clear();
    let shown = Model::new(&usage, active, now).map(|model| model.0);
    assert!(shown.is_some_and(|e| e.len() == 1 && e[0].provider == Provider::Codex));
    active.0[Provider::Codex as usize] = false;
    assert!(Model::new(&usage, active, now).is_none());
}

#[test]
fn a_held_antigravity_snapshot_drops_each_limit_at_reset() {
    let (mut usage, mut active) = running(1);
    let gemini = Provider::Gemini as usize;
    usage.providers.swap(0, gemini);
    active.0.swap(0, gemini);
    let now = Utc::now();
    let quota = &mut usage.providers[gemini];
    quota.antigravity = true;
    quota.windows[0].resets_at = Some(now + Duration::minutes(2));
    quota.windows[1].resets_at = Some(now + Duration::minutes(1));
    let at = |minutes| Model::new(&usage, active, now + Duration::minutes(minutes));
    assert!(at(0).is_some_and(|model| model.0[0].lines.len() == 2));
    assert!(at(1).is_some_and(|model| model.0[0].lines.len() == 1));
    assert!(at(2).is_none());
}

#[test]
fn a_grid_is_not_redrawn_every_minute_but_the_times_are() {
    let now = Utc::now();
    let later = now + Duration::minutes(1);
    for (count, still) in [(1, false), (2, false), (3, true), (5, true)] {
        let (usage, active) = running(count);
        let same = Model::new(&usage, active, now) == Model::new(&usage, active, later);
        assert_eq!(same, still, "{count} AIs");
    }
}

#[test]
fn time_left_is_short_and_ends_with_the_reset() {
    let now = Utc::now();
    let left = |duration| time_left(now + duration, now);
    assert_eq!(left(Duration::seconds(30)).as_deref(), Some("1m"));
    assert_eq!(left(Duration::minutes(85)).as_deref(), Some("1h 25m"));
    assert_eq!(left(Duration::hours(2)).as_deref(), Some("2h"));
    assert_eq!(left(Duration::hours(123)).as_deref(), Some("5d 3h"));
    assert_eq!(left(Duration::days(7)).as_deref(), Some("7d"));
    assert_eq!(left(Duration::zero()), None);
    assert_eq!(left(Duration::minutes(-5)), None);
}

#[test]
fn bars_warn_near_the_limit() {
    assert_eq!(level(74, GREEN), GREEN);
    assert_ne!(level(75, GREEN), GREEN);
    assert_ne!(level(90, GREEN), level(89, GREEN));
}

#[test]
fn the_grid_has_a_cell_for_every_ai_there_can_be() {
    for count in 3..=Provider::COUNT {
        let (rows, columns) = grid(count);
        assert!(rows * columns >= count && rows * (columns - 1) < count);
    }
}

/// Builds every layout, wide and narrow, dark and light, and the panel, with
/// the real renderer on windows off the screen. With `MUELLE_USAGE_SHOT` set
/// they stay a moment to be captured.
#[test]
#[ignore = "native: creates windows"]
fn native_usage_cards_and_panel_draw_every_layout() -> Result<()> {
    // SAFETY: The queue is this test thread's own.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let icon = 72.0;
    let screen = RECT {
        left: OFF_SCREEN,
        top: 0,
        right: OFF_SCREEN + 4000,
        bottom: 1400,
    };
    let mut cards = Vec::new();
    for (column, light) in [false, true].into_iter().enumerate() {
        for count in 1..=Provider::COUNT {
            let (usage, active) = running(count);
            let model = Model::new(&usage, active, Utc::now());
            let model = model.ok_or_else(|| anyhow::anyhow!("no model"))?;
            for (edge, compact, tight) in [
                (DockEdge::Bottom, false, 0),
                (DockEdge::Left, true, 0),
                (DockEdge::Bottom, false, Sizes::TIGHTEST),
            ] {
                let sizes = Sizes {
                    tight,
                    ..Sizes::default()
                };
                let length = card_spans(&[DockWidget::Usage], icon, edge, sizes)
                    .map(|(_, _, length)| length)
                    .sum::<f32>();
                let (width, height) = if compact {
                    (icon, length)
                } else {
                    (length, icon)
                };
                let left = OFF_SCREEN
                    + if tight > 0 {
                        3200 + column as i32 * 240
                    } else {
                        40 + column as i32 * 480 + if compact { 380 } else { 0 }
                    };
                let top = 40 + (count as i32 - 1) * 140;
                let key = Key {
                    placement: Placement {
                        bounds: RECT {
                            left,
                            top,
                            right: left + width as i32,
                            bottom: top + height as i32,
                        },
                        compact,
                    },
                    screen,
                    look: Look {
                        material: Material::Standard,
                        light,
                        glass: Glass::Blurred,
                    },
                    scale: 1.5,
                    revision: 0,
                    language: muelle_config::Language::Es,
                    temperature_unit: Default::default(),
                    style: Default::default(),
                };
                cards.push(Card::new(&gfx, key, &UsageFace(&model))?);
            }
        }
    }
    assert_eq!(cards.len(), 30);

    let (usage, active) = running(Provider::COUNT);
    let context = Context {
        anchor: RECT {
            left: OFF_SCREEN + 1500,
            top: 500,
            right: OFF_SCREEN + 1860,
            bottom: 572,
        },
        screen,
        edge: DockEdge::Bottom,
        scale: 1.5,
        look: cards[0].key.look,
        dark: true,
    };
    let reading = Reading {
        usage,
        active,
        refreshing: false,
    };
    let mut popup = UsagePopup::show(&gfx, context, reading.clone())?;
    // Five AIs do not fit in 480 px over the card: the rows scroll.
    assert_eq!(popup.handle_event(PopupEvent::Key(0x28))?, Outcome::Stay);
    assert_eq!(popup.handle_event(PopupEvent::Key(0x26))?, Outcome::Stay);
    assert_eq!(popup.handle_event(PopupEvent::Key(0x74))?, Outcome::Refresh);
    assert_eq!(popup.handle_event(PopupEvent::Key(0x1b))?, Outcome::Close);
    popup.update(&gfx, context, &reading)?;

    if std::env::var_os("MUELLE_USAGE_SHOT").is_some() {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while std::time::Instant::now() < until {
            let mut msg = MSG::default();
            // SAFETY: Pumps this thread's own queue; the compositor commits on it.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }
    Ok(())
}
