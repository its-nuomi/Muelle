//! Concentration with the mascot: started from a right click on it or on the
//! Dock, the time left shows where the phrase goes, the mascot works at its
//! laptop meanwhile and celebrates the end, and a short break follows. One
//! wake-up a minute while it runs; nothing otherwise.

use std::time::Instant;

use anyhow::Result;
use muelle_core::bounce;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::{App, FOCUS_TIMER, MenuItem, MenuRequest, MenuTarget, Outside};
use crate::{
    focus::{self, Ended, LENGTHS, Phase, Session},
    mascot::{
        Act,
        companion::{Spot, Toward},
    },
    menu::Placement,
    postcards,
};

/// Ends the session; the lengths follow it.
const STOP: u32 = 380;
const START: u32 = STOP + 1;
/// On the mascot's own menu.
const ALBUM: u32 = STOP - 1;

/// Whether `command` is one of `App::focus_items`.
pub(super) fn is_command(command: u32) -> bool {
    (STOP..START + LENGTHS.len() as u32).contains(&command)
}

impl App {
    /// The lengths to choose from, or the way out of the one under way.
    pub(super) fn focus_items(&self) -> Vec<MenuItem> {
        let texts = focus::texts();
        if let Some(session) = &self.focus {
            return vec![
                MenuItem::Header(session.label(Instant::now())),
                MenuItem::action(STOP, texts.stop),
            ];
        }
        let mut items = vec![MenuItem::Header(texts.focus.to_owned())];
        items.extend(
            (START..)
                .zip(LENGTHS)
                .map(|(command, (minutes, _))| MenuItem::Action {
                    command,
                    label: focus::minutes(u64::from(minutes)),
                    checked: false,
                    enabled: true,
                    icon: None,
                }),
        );
        items
    }

    pub(super) fn focus_command(&mut self, command: u32) -> Result<()> {
        self.focus = command
            .checked_sub(START)
            .and_then(|index| LENGTHS.get(index as usize))
            .map(|&length| Session::new(length, Instant::now()));
        self.focus_changed()?;
        self.focus_card_changed()
    }

    /// Whether the mascot is at work.
    pub(super) fn focusing(&self) -> bool {
        self.focus
            .is_some_and(|session| session.phase() == Phase::Focus)
    }

    /// What it reads now, if there is a session.
    pub(super) fn focus_label(&self) -> Option<String> {
        self.focus.map(|session| session.label(Instant::now()))
    }

    /// Whether the Dock lends it a card, for lack of a menu bar.
    pub(super) fn focus_needs_card(&self) -> bool {
        self.focus.is_some() && self.menubar.is_none()
    }

    /// A minute went by, or the computer woke up.
    pub(super) fn focus_tick(&mut self) -> Result<()> {
        let Some(session) = &mut self.focus else {
            // SAFETY: Our own window's timer.
            unsafe {
                let _ = KillTimer(Some(self.input), FOCUS_TIMER);
            }
            return Ok(());
        };
        let ended = session.advance(Instant::now());
        if ended == Some(Ended::All) {
            self.focus = None;
            self.focus_changed()?;
            return self.focus_card_changed();
        }
        self.focus_changed()?;
        if ended == Some(Ended::Focus) {
            // The break it was going to remind of has come.
            self.moments.rested();
            if let Some(place) = self.dock_edge().filter(|_| self.can_perform()) {
                self.perform(Act::Updated, place);
            } else {
                self.peek_for_attention(3.0 * bounce::HOP_SECONDS)?;
            }
        }
        Ok(())
    }

    /// Shows what is left everywhere, and wakes when it changes.
    fn focus_changed(&mut self) -> Result<()> {
        // SAFETY: Our own window, on its thread; the same id replaces an
        // earlier timer.
        unsafe {
            match &self.focus {
                Some(session) => {
                    let wait = session.next_change(Instant::now());
                    SetTimer(Some(self.input), FOCUS_TIMER, wait, None);
                }
                None => {
                    let _ = KillTimer(Some(self.input), FOCUS_TIMER);
                }
            }
        }
        let label = self.focus_label();
        if let Some(bar) = &mut self.menubar {
            bar.set_focus_label(&self.gfx, label)?;
        }
        self.sync_dock_quote();
        self.sync_companion();
        Ok(())
    }

    /// Without a menu bar, the card comes and goes with the session.
    fn focus_card_changed(&mut self) -> Result<()> {
        if self.menubar.is_none() {
            self.refresh_dock()?;
            self.hide_if_unused()?;
        }
        Ok(())
    }

    /// The mascot's menu: its postcards, and a time to concentrate.
    pub(super) fn mascot_menu(&self, spot: Spot, scale: f32) -> Outside {
        let mut items = vec![
            MenuItem::action(ALBUM, postcards::strings::album()),
            MenuItem::Separator,
        ];
        items.extend(self.focus_items());
        Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Mascot { spot, scale },
            items,
            anchor: spot.at,
            placement: match spot.toward {
                Toward::Up => Placement::Above,
                Toward::Down => Placement::Below,
                Toward::Left => Placement::Left,
                Toward::Right => Placement::Right,
            },
            look: crate::appearance::current(),
        })
    }

    pub(super) fn mascot_command(&mut self, command: u32, spot: Spot, scale: f32) -> Result<()> {
        if command == ALBUM {
            return self.open_postcard_album(spot, scale);
        }
        Ok(())
    }
}
