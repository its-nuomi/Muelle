//! Real compositor contracts; offscreen owned windows, no focus or input changes.
use super::*;
use windows::{
    System::DispatcherQueueController,
    Win32::{
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, IsWindowVisible},
    },
};

fn queue() -> Result<DispatcherQueueController> {
    Ok(unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    })
}

fn place(scale: f32) -> Place {
    Place::Bar {
        left: -32000,
        right: -31500,
        top: -32000,
        bottom: -32000 + (28.0 * scale) as i32,
    }
}

const CHARACTERS: [Character; 7] = [
    Character::Crab,
    Character::Cat,
    Character::Fox,
    Character::Capybara,
    Character::Mochi,
    Character::Girl,
    Character::Santa,
];

#[test]
#[ignore = "Offscreen owned compositor windows; no focus, pointer, settings or real Dock changes"]
fn native_alt_tab_retains_clocks_poses_workouts_and_windows_for_every_mascot() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for character in CHARACTERS {
        for scale in [1.0, 1.5, 2.0] {
            let mut view =
                Companion::new(&gfx, character, place(scale), scale, Entrance::Quiet, None)?;
            let hwnd = view.hwnd;
            let art = view.neutral.Brush()?;
            view.set_motion(true)?;
            for act in [
                Act::Walk(Stop::Away),
                Act::Hop(2),
                Act::Workout,
                Act::Rest(Duration::from_secs(3)),
            ] {
                view.script = VecDeque::from([act, Act::Smile]);
                view.advance(&gfx)?;
                let script = view.script.clone();
                let x = view.x;
                let still = view.still;
                let workout = view.workout.as_ref().map(|view| view.root.clone());
                view.pause()?;
                assert_ne!(unsafe { GetForegroundWindow() }, view.hwnd);
                let clocks = view
                    .playback
                    .paused
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("paused clocks"))?
                    .clone();
                assert!(view.is_paused());
                assert!(!unsafe { IsWindowVisible(view.hwnd) }.as_bool());
                for clock in &clocks {
                    clock.SetProgress(0.37)?;
                }
                assert_eq!(view.react(&gfx, Poke::Click)?, None);
                view.pause()?;
                assert_eq!(view.playback.paused.as_ref(), Some(&clocks));
                assert_eq!(view.script, script);
                assert!(view.reflow_bar(place(scale))?);
                view.resume()?;
                let foreground = unsafe { GetForegroundWindow() };
                assert_ne!(foreground, view.hwnd);
                assert_ne!(foreground, view.hit);
                assert!(!view.is_paused());
                assert!(unsafe { IsWindowVisible(view.hwnd) }.as_bool());
                for clock in clocks {
                    assert!(
                        (clock.Progress()? - 0.37).abs() < 0.04,
                        "the clock must not restart"
                    );
                }
                assert_eq!(view.hwnd, hwnd);
                assert_eq!(view.neutral.Brush()?, art);
                assert_eq!(
                    view.workout.as_ref().map(|view| &view.root),
                    workout.as_ref()
                );
                assert_eq!(view.script, script);
                assert_eq!(view.x, x);
                assert_eq!(view.still, still);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "Offscreen owned compositor windows; only their geometry and clocks are changed"]
fn native_resumed_bar_motion_preserves_position_and_clamps_only_when_needed() -> Result<()> {
    let _queue = queue()?;
    let gfx = Gfx::new()?;
    for character in CHARACTERS {
        let scale = 1.5;
        let original = place(scale);
        let mut view = Companion::new(&gfx, character, original, scale, Entrance::Quiet, None)?;
        view.set_motion(true)?;
        view.script = VecDeque::from([Act::Walk(Stop::Away), Act::Workout]);
        view.advance(&gfx)?;
        let clock = view.path.TryGetAnimationController(h!("Offset"))?;
        view.pause()?;
        clock.SetProgress(0.5)?;
        // Sample the WHOLE trajectory, not a guessed live progress. A reflow
        // must preserve each possible compositor position unless it no longer fits.
        let samples: Vec<_> = (0..=100)
            .map(|i| view.home + (view.away - view.home) * i as f32 / 100.0)
            .collect();
        let screen_positions = |view: &Companion| -> Vec<f32> {
            samples
                .iter()
                .map(|x| view.origin.0 as f32 + view.playback.fit_x(*x))
                .collect()
        };
        let mut previous = screen_positions(&view);
        let moved = Place::Bar {
            left: -31960,
            right: -31500,
            top: -32000,
            bottom: -31958,
        };
        assert!(view.reflow_bar(moved)?);
        let check_clamp = |view: &Companion, previous: &[f32]| -> Result<Vec<f32>> {
            let fit = view
                .playback
                .fit
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("bar fit"))?;
            let Place::Bar { left, right, .. } = view.place else {
                unreachable!()
            };
            let minimum = left as f32 + fit.insets.0;
            let maximum = right as f32 - view.size.0 - fit.insets.1;
            let current = screen_positions(view);
            for (old, new) in previous.iter().zip(&current) {
                assert!((old.clamp(minimum, maximum) - new).abs() < 0.01);
            }
            Ok(current)
        };
        previous = check_clamp(&view, &previous)?;
        let fit = view
            .playback
            .fit
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("bar fit"))?;
        let width = (view.size.0 + fit.insets.0 + fit.insets.1 + 20.0).ceil() as i32;
        let narrow = Place::Bar {
            left: -31990,
            right: -31990 + width,
            top: -32000,
            bottom: -31958,
        };
        assert!(view.reflow_bar(narrow)?);
        previous = check_clamp(&view, &previous)?;
        assert!(view.reflow_bar(original)?);
        let expanded = check_clamp(&view, &previous)?;
        assert_eq!(expanded, previous, "growing the gap must not teleport back");
        assert!(!view.reflow_bar(Place::Bar {
            left: -32000,
            right: -31999,
            top: -32000,
            bottom: -31958
        })?);
        assert!(view.is_paused());
        assert_eq!(clock, view.path.TryGetAnimationController(h!("Offset"))?);
        assert_eq!(clock.Progress()?, 0.5);
        view.resume()?;
        assert_eq!(view.script, VecDeque::from([Act::Workout]));
        let endpoint = view.playback.fit_x(view.x);
        view.advance(&gfx)?;
        assert!(
            (view.x - endpoint).abs() < 0.01,
            "act boundary must preserve its fitted endpoint"
        );
        assert_eq!(view.playback.fit.as_ref().map(|fit| fit.shift), Some(0.0));
    }
    Ok(())
}
