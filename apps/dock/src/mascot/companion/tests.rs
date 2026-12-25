//! The companion's rounds, and its native windows offscreen.
use super::*;
use anyhow::Context;
use muelle_core::frame::DockEdge;
use windows::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect};

#[test]
fn every_dock_round_is_mostly_rest_and_returns_home() {
    for trip in [false, true] {
        let acts = dock_cycle(trip);
        let walks: Vec<_> = acts
            .iter()
            .filter_map(|act| match act {
                Act::Walk(spot) => Some(*spot),
                _ => None,
            })
            .collect();
        assert_eq!(walks, [Stop::Away, Stop::Home]);
        let rest: f32 = acts
            .iter()
            .map(|act| match act {
                Act::Rest(time) => time.as_secs_f32(),
                _ => 0.0,
            })
            .sum();
        assert!(rest >= 20.0, "{rest}");
        assert_eq!(acts.last() == Some(&Act::Travel), trip);
    }
}

#[test]
fn a_bar_visit_crosses_and_comes_back_then_travels() {
    let acts = bar_cycle();
    let walks: Vec<_> = acts
        .iter()
        .filter(|act| matches!(act, Act::Walk(_)))
        .collect();
    assert_eq!(walks, [&Act::Walk(Stop::Away), &Act::Walk(Stop::Home)]);
    assert_eq!(&acts[acts.len() - 2..], [Act::Leave, Act::Travel]);
    assert_eq!(acts.iter().filter(|act| **act == Act::Workout).count(), 1);
}

#[test]
fn each_dock_cycle_includes_one_complete_workout() {
    for trip in [false, true] {
        assert_eq!(
            dock_cycle(trip)
                .iter()
                .filter(|act| **act == Act::Workout)
                .count(),
            1
        );
    }
}

#[test]
fn the_dock_and_each_bar_visit_put_the_sunglasses_on_once() {
    for acts in [dock_cycle(false), dock_cycle(true), bar_cycle()] {
        assert_eq!(acts.iter().filter(|act| **act == Act::Groove).count(), 1);
        // Never straight after the workout: a rest in between.
        for pair in acts.windows(2) {
            assert!(!matches!(
                pair,
                [Act::Workout, Act::Groove] | [Act::Groove, Act::Workout]
            ));
        }
    }
}

#[test]
fn no_rest_leaves_it_still_more_than_five_seconds() {
    for act in dock_cycle(true).into_iter().chain(bar_cycle()) {
        if let Act::Rest(time) = act {
            assert!(time <= Duration::from_secs(5), "{time:?}");
        }
    }
}

#[test]
fn walking_stays_inside_tiny_and_large_docks_at_every_scale() {
    for width in [40.0, 120.0, 400.0, 1600.0] {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let body = 22.0 * 1.6 * scale;
            let (left, home) = stops(width, body, scale);
            assert!(left >= 0.0 && left <= home, "{width} {scale}");
            assert!(home + body <= width.max(body), "{width} {scale}");
            assert!(home - left <= 200.0 * scale + 0.5, "{width} {scale}");
        }
    }
}

#[test]
#[ignore = "Offscreen test-owned companion windows only; no input or system setting changes"]
fn native_companions_greet_walk_visit_the_bar_and_release_their_windows() -> Result<()> {
    use windows::Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow},
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let foreground = unsafe { GetForegroundWindow() };
    for character in [
        Character::Crab,
        Character::Cat,
        Character::Fox,
        Character::Capybara,
        Character::Mochi,
        Character::Girl,
        Character::Santa,
    ] {
        for scale in [1.0, 1.25, 2.0] {
            let places = [
                Place::Along {
                    left: -32000,
                    right: -31200,
                    top: -32000,
                    edge: DockEdge::Bottom,
                },
                Place::Along {
                    left: -32000,
                    right: -31200,
                    top: -32000,
                    edge: DockEdge::Left,
                },
                Place::Bar {
                    left: -32000,
                    right: -31500,
                    top: -32000,
                    bottom: -32000 + (28.0 * scale) as i32,
                },
                Place::Along {
                    left: -32000,
                    right: -31200,
                    top: -32000,
                    edge: DockEdge::Right,
                },
            ];
            for place in places {
                let mut view =
                    Companion::new(&gfx, character, place, scale, Entrance::Greet, None)?;
                view.set_trip_due(true);
                let hwnd = view.hwnd;
                let poses = view.path.Children()?;
                assert_eq!(poses.Count()?, 5);
                let retained = view.neutral.Brush()?;
                assert_eq!(view.set_motion(false)?, None);
                assert_eq!(view.advance(&gfx)?, Next::Wait(Duration::MAX));
                // Turned on: hello at once, two hops.
                assert_eq!(view.set_motion(true)?, Some(AT_ONCE));
                assert_eq!(view.advance(&gfx)?, Next::Wait(HOP * 2));
                // Then its round, out and back home, ending in a trip
                // (the first round of a greeted one).
                let mut traveled = false;
                for _ in 0..20 {
                    if view.advance(&gfx)? == Next::Travel {
                        traveled = true;
                        break;
                    }
                }
                assert!(traveled, "{character:?} {place:?}");
                {
                    let workout = view
                        .workout
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("missing cached workout"))?;
                    let cached = workout.root.clone();
                    let body = cached
                        .Children()?
                        .First()?
                        .Current()?
                        .cast::<ContainerVisual>()?;
                    for face in body.Children()? {
                        assert_eq!(face.Size()?, Vector2::new(view.size.0, view.size.1));
                    }
                    // An interrupted lift must leave neither equipment nor
                    // moving limbs behind when reduced motion takes over.
                    view.set_motion(false)?;
                    assert_eq!(cached.Opacity()?, 0.0);
                    assert_eq!(view.neutral.Opacity()?, 1.0);
                    assert!(view.set_motion(true)?.is_some());
                    view.script = VecDeque::from([Act::Workout]);
                    assert_eq!(view.advance(&gfx)?, Next::Wait(workout::DURATION));
                    assert!(!view.still);
                    assert_eq!(view.workout.as_ref().map(|w| &w.root), Some(&cached));
                    assert_eq!(cached.Opacity()?, 1.0);
                    assert_eq!(view.set_motion(false)?, None);
                    assert_eq!(cached.Opacity()?, 0.0);
                    assert_eq!(view.neutral.Opacity()?, 1.0);
                }
                // At its laptop it stays put; put away, nothing is left.
                assert!(view.set_motion(true)?.is_some());
                let poses = view.path.Children()?.Count()?;
                let stood = view.x;
                view.work(&gfx, true)?;
                assert_eq!(view.path.Children()?.Count()?, poses + 1);
                assert_eq!(view.advance(&gfx)?, Next::Wait(desk::TYPING));
                assert!(view.still && view.x == stood);
                view.work(&gfx, false)?;
                assert_eq!(view.neutral.Offset()?, Vector3::new(0.0, 0.0, 0.0));
                assert_eq!(view.path.Children()?.Count()?, poses);
                assert_eq!(view.set_motion(false)?, None);
                // In style: made once, then reused; interrupted, it takes
                // the prop off and stands upright.
                assert!(view.set_motion(true)?.is_some());
                for _ in 0..2 {
                    view.script = VecDeque::from([Act::Groove]);
                    assert_eq!(view.advance(&gfx)?, Next::Wait(groove::DURATION));
                    assert!(!view.still);
                }
                let poses = view.path.Children()?.Count()?;
                view.script = VecDeque::from([Act::Groove]);
                view.advance(&gfx)?;
                assert_eq!(view.path.Children()?.Count()?, poses);
                assert_eq!(view.set_motion(false)?, None);
                let groove = view
                    .groove
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing cached groove"))?;
                assert_eq!(groove.root.Opacity()?, 0.0);
                assert_eq!(view.path.RotationAngleInDegrees()?, 0.0);
                assert_eq!(view.neutral.Opacity()?, 1.0);
                assert_eq!(view.happy.Opacity()?, 0.0);
                assert_eq!(view.blink.Opacity()?, 0.0);
                assert_eq!(view.x, view.home);
                assert_eq!(
                    view.neutral.Brush()?,
                    retained,
                    "acts must not regenerate sprite textures"
                );
                drop(view);
                assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
            }
            // An arrival starts unseen and appears at once.
            let mut view =
                Companion::new(&gfx, character, places[2], scale, Entrance::Arrive, None)?;
            assert_eq!(view.set_motion(true)?, Some(AT_ONCE));
            assert_eq!(view.path.Opacity()?, 0.0);
            assert_eq!(view.advance(&gfx)?, Next::Wait(APPEAR));
            assert!(view.on_bar());
        }
    }
    // The postcard is handed over from where it stands, on every side.
    for (edge, toward) in [
        (DockEdge::Bottom, Toward::Up),
        (DockEdge::Left, Toward::Right),
        (DockEdge::Right, Toward::Left),
    ] {
        let place = Place::Along {
            left: -32000,
            right: -31200,
            top: -32000,
            edge,
        };
        let mut view = Companion::new(&gfx, Character::Fox, place, 1.0, Entrance::Quiet, None)?;
        view.set_motion(true)?;
        assert!(view.hands_over().is_none(), "nothing to hand over");
        view.carry(&gfx, true)?;
        let spot = view.hands_over().context("it carries its postcard")?;
        assert_eq!(spot.toward, toward);
        let mut hit = RECT::default();
        // SAFETY: Our own window.
        unsafe { GetWindowRect(view.hit, &mut hit)? };
        assert!((hit.left..=hit.right).contains(&spot.at.x), "{hit:?}");
        assert!((hit.top..=hit.bottom).contains(&spot.at.y), "{hit:?}");
        // As the picture with its envelope, turned with it.
        let (width, height) = (hit.right - hit.left, hit.bottom - hit.top);
        let along = if edge.is_vertical() { height } else { width };
        assert!((along as f32 - view.reach()).abs() <= 1.0 && view.reach() > view.size.0);
        view.carry(&gfx, false)?;
        assert!(view.hands_over().is_none());
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground);
    Ok(())
}

#[test]
fn the_envelope_stays_inside_the_window_at_the_end_of_the_menu_bar() {
    let over = mail_image(1.0, false).width as f32 - HELD_OVER;
    for character in [
        Character::Crab,
        Character::Cat,
        Character::Fox,
        Character::Capybara,
        Character::Mochi,
        Character::Girl,
        Character::Santa,
    ] {
        let (columns, rows) = cells(character);
        let (_, room) = insets(character, (columns as f32, rows as f32));
        assert!(room >= over, "{character:?}: {room} < {over}");
    }
}

#[test]
fn at_work_it_never_wanders_and_leaves_the_bar_in_the_end() {
    let dock = desk_cycle(false);
    assert!(dock.contains(&Act::Type));
    assert!(!dock.iter().any(|act| matches!(
        act,
        Act::Walk(_) | Act::Workout | Act::Groove | Act::Leave | Act::Travel
    )));
    assert!(desk_cycle(true).ends_with(&[Act::Leave, Act::Travel]));
}
