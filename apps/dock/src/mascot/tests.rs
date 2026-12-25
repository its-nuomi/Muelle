//! The event mascot's and the sprites' tests.
use super::*;
use super::{
    art::{PET_MIRROR, PET_WIDTH, color},
    capybara::CAPYBARA,
    cat::CAT,
    crab::{BODY, LEGS, WIDTH},
    fox::FOX,
    girl::GIRL,
    mochi::MOCHI,
};
use muelle_core::frame::DockEdge;

#[test]
#[ignore = "creates hidden test-owned windows on the desktop"]
fn native_only_the_dock_mascot_is_left_out_of_screenshots() -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowDisplayAffinity;
    let rect = RECT {
        left: 0,
        top: 0,
        right: 40,
        bottom: 40,
    };
    let affinity = |place| -> Result<u32> {
        let hwnd = create_window(rect, None, place)?;
        let mut affinity = 0;
        // SAFETY: Our own window, destroyed at once.
        unsafe {
            let read = GetWindowDisplayAffinity(hwnd, &mut affinity);
            let _ = DestroyWindow(hwnd);
            read?;
        }
        Ok(affinity)
    };
    let dock = Place::Along {
        left: 0,
        right: 40,
        top: 40,
        edge: DockEdge::Bottom,
    };
    assert_eq!(affinity(dock)?, WDA_EXCLUDEFROMCAPTURE.0);
    assert_eq!(affinity(Place::Under { x: 20, top: 0 })?, 0);
    let bar = Place::Bar {
        left: 0,
        right: 40,
        top: 0,
        bottom: 30,
    };
    assert_eq!(affinity(bar)?, 0);
    Ok(())
}

#[test]
fn sprites_should_be_rectangular_and_faces_inside_the_body() {
    for row in BODY.iter().chain(LEGS.iter().flatten()) {
        assert!(row.len() <= WIDTH + 1, "{row}");
    }
    for face in Face::ALL {
        for &(row, column, _) in face.marks() {
            assert!(row < BODY.len() && column < WIDTH, "{face:?}");
            assert_ne!(BODY[row].as_bytes()[column], b'.', "{face:?} off the body");
        }
    }
}

#[test]
fn pets_are_symmetric_and_their_faces_stay_on_their_faces() {
    for (name, pet) in [
        ("cat", &CAT),
        ("fox", &FOX),
        ("capybara", &CAPYBARA),
        ("mochi", &MOCHI),
        ("girl", &GIRL),
        ("santa", &santa::SANTA),
    ] {
        for half in pet.half {
            // Exactly the left half (columns 0 to 11 of 0 to 23), or a
            // whole row.
            assert!(
                half.len() == PET_MIRROR.div_ceil(2) || half.len() == PET_WIDTH,
                "{name}: {half}"
            );
        }
        for face in Face::ALL {
            let bare = pet.body(face, false);
            assert!(bare.iter().all(|row| row.len() == PET_WIDTH), "{name}");
            for (row, column, cell) in pet.marks(face) {
                assert!(color(cell).is_some(), "{name} {face:?}");
                // On fur, never on the outline or outside it.
                assert!(
                    !matches!(bare[row][column], b'.' | b'k'),
                    "{name} {face:?} at {row},{column}"
                );
            }
            for step in [false, true] {
                let grid = pet.grid(face, step);
                assert!(
                    grid.iter()
                        .flatten()
                        .all(|&cell| cell == b'.' || color(cell).is_some()),
                    "{name}"
                );
            }
            // Mid-step, something moves: a paw or a hand.
            let changed = bare
                .iter()
                .flatten()
                .zip(pet.body(face, true).iter().flatten())
                .filter(|(a, b)| a != b)
                .count();
            assert!(changed > 0, "{name} {face:?}");
        }
    }
}

#[test]
fn every_act_stays_in_its_scene_and_shows_its_emote_in_time() {
    for act in Act::ALL {
        let script = Script::new(act, 1000.0, 44.0);
        assert!(script.seconds > 0.0, "{act:?}");
        for &(time, x) in &script.path {
            assert!((0.0..=script.seconds).contains(&time), "{act:?}");
            assert!((0.0..=1000.0 - 44.0).contains(&x), "{act:?}");
        }
        for &(start, _) in &script.hops {
            assert!(start + HOP <= script.seconds, "{act:?}");
        }
        if let Some((_, from, to)) = script.emote {
            assert!(from < to && to <= script.seconds, "{act:?}");
        }
    }
}

#[test]
fn script_should_place_the_crab_along_its_path() {
    let script = Script::new(Act::Charging, 1000.0, 44.0);
    assert_eq!(script.x_at(0.0), 0.0);
    assert!((script.x_at(script.seconds) - (1000.0 - 44.0)).abs() < 0.01);
    assert_eq!(script.face_at(2.5), Face::Love);
    assert!(!script.step_at(2.5), "it stands still while hopping");
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn compositor_accepts_every_act_and_the_independent_pointer_reaction() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    // SAFETY: The test owns the dispatcher for this thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    for act in Act::ALL {
        for character in [
            Character::Crab,
            Character::Cat,
            Character::Fox,
            Character::Capybara,
            Character::Mochi,
            Character::Girl,
            Character::Santa,
        ] {
            let script = Script::new(act, 800.0, 44.0);
            let (_root, reaction, heart) =
                choreograph(&gfx, character, &script, (44.0, 30.0), 28.0, 2.0)?;
            react(&gfx, &reaction, &heart, 2.0, 28.0)?;
        }
    }
    Ok(())
}
