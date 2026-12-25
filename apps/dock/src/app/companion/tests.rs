//! Replay the Alt+Tab lifecycle without driving the real switcher or Dock.
use super::*;
use crate::{
    app::visibility::tests::{Fixture, queue},
    mascot::companion::Companion,
};
use anyhow::Result;

fn mount(fixture: &mut Fixture) -> Result<Place> {
    let app = &mut fixture.app;
    app.config.mascot = true;
    app.config.mascot_always_visible = true;
    let place = Place::Bar {
        left: -32000,
        right: -31500,
        top: -32000,
        bottom: -31972,
    };
    let mut view = Companion::new(
        &app.gfx,
        app.config.mascot_character,
        place,
        1.0,
        Entrance::Quiet,
        None,
    )?;
    view.set_motion(true)?;
    app.companion.view = Some(view);
    app.companion.on_bar = true;
    app.companion.due = Some(Instant::now() + Duration::from_secs(3));
    app.companion.next_trip = Some(Instant::now() + Duration::from_secs(50));
    Ok(place)
}

#[test]
#[ignore = "Owned offscreen windows only; no keyboard, pointer, taskbar, settings or location changes"]
fn native_switcher_freezes_deadlines_ignores_queued_ticks_and_resumes_the_remaining_time()
-> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let place = mount(&mut fixture)?;
    let app = &mut fixture.app;
    app.switching = true;
    app.sync_companion();
    let paused = app.companion.paused_at;
    assert!(paused.is_some());
    assert!(
        app.companion
            .view
            .as_ref()
            .is_some_and(Companion::is_paused)
    );
    let due = app.companion.due;
    app.sync_companion();
    app.companion_tick()?;
    app.poke_companion(Poke::Click);
    assert_eq!(app.companion.paused_at, paused);
    assert_eq!(app.companion.due, due);
    // Simulate a long switch without sleeping: an expired wall-clock deadline
    // still has two seconds left on the paused choreography.
    let before = Instant::now() - Duration::from_secs(30);
    app.companion.paused_at = Some(before);
    app.companion.due = Some(before + Duration::from_secs(2));
    app.companion.next_trip = Some(before + Duration::from_secs(10));
    app.switching = false;
    assert!(app.reuse_companion(place, 1.0)?);
    assert!(app.companion.paused_at.is_none());
    assert!(
        app.companion
            .view
            .as_ref()
            .is_some_and(|view| !view.is_paused())
    );
    let remaining = app
        .companion
        .due
        .ok_or_else(|| anyhow::anyhow!("resumed deadline"))?
        .saturating_duration_since(Instant::now());
    assert!(remaining > Duration::from_millis(1800) && remaining <= Duration::from_secs(2));
    let trip = app
        .companion
        .next_trip
        .ok_or_else(|| anyhow::anyhow!("next trip"))?
        .saturating_duration_since(Instant::now());
    assert!(trip > Duration::from_secs(9) && trip <= Duration::from_secs(10));
    let resumed = app.companion.due;
    assert!(app.reuse_companion(place, 1.0)?);
    assert_eq!(
        app.companion.due, resumed,
        "unchanged layouts must do no timer work"
    );
    app.suspend_companion();
    Ok(())
}

#[test]
#[ignore = "Owned offscreen windows only; no real switcher, focus or system preferences"]
fn native_paused_mascot_waits_for_bar_space_and_disposes_on_opt_out() -> Result<()> {
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let place = mount(&mut fixture)?;
    let app = &mut fixture.app;
    app.switching = true;
    app.sync_companion();
    app.switching = false;
    // This fixture has no menu bar: keep the retained view hidden, not on the Dock.
    app.sync_companion();
    assert!(app.companion.on_bar);
    assert!(
        app.companion
            .view
            .as_ref()
            .is_some_and(Companion::is_paused)
    );
    assert!(app.reuse_companion(
        Place::Bar {
            left: -32000,
            right: -31999,
            top: -32000,
            bottom: -31972
        },
        1.0
    )?);
    assert!(
        app.companion
            .view
            .as_ref()
            .is_some_and(Companion::is_paused)
    );
    assert!(app.reuse_companion(place, 1.0)?);
    app.switching = true;
    app.sync_companion();
    app.config.mascot_always_visible = false;
    // With today's postcard opened, nothing else brings it out.
    let today = crate::moments::today();
    let mut mailbox = crate::postcards::Mailbox::default();
    mailbox.open(&today, mailbox.card(&today));
    app.postcards.mailbox = Some(mailbox);
    app.sync_companion();
    assert!(app.companion.view.is_none());
    assert!(
        app.companion.paused_at.is_none()
            && app.companion.due.is_none()
            && app.companion.wake.is_none()
    );
    Ok(())
}

#[test]
#[ignore = "Owned offscreen windows only; no real switcher, focus or system preferences"]
fn native_focus_borrows_a_dock_card_only_while_it_runs() -> Result<()> {
    use crate::focus::{LENGTHS, Phase, Session};
    use muelle_config::DockWidget;
    let _queue = queue()?;
    let mut fixture = Fixture::new()?;
    let app = &mut fixture.app;
    app.config.dock_quote = false;
    assert!(app.menubar.is_none() && !app.shown_widgets().contains(&DockWidget::Quote));
    // Title, 25 and 50 minutes; then the time left and the way out.
    assert_eq!(app.focus_items().len(), 3);
    let start = Instant::now();
    app.focus = Some(Session::new(LENGTHS[0], start));
    assert!(app.focusing() && app.shown_widgets().contains(&DockWidget::Quote));
    assert_eq!(app.focus_items().len(), 2);
    // Its break shows too, but the mascot is no longer at work.
    if let Some(session) = &mut app.focus {
        session.advance(start + Duration::from_secs(25 * 60));
        assert_eq!(session.phase(), Phase::Break);
    }
    assert!(!app.focusing() && app.shown_widgets().contains(&DockWidget::Quote));
    app.focus = None;
    assert!(!app.shown_widgets().contains(&DockWidget::Quote));
    Ok(())
}
