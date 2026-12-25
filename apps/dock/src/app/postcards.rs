//! The mascot's daily postcard on screen (see `postcards`): whether it has
//! one to hand over, and the open card.

use anyhow::Result;
use muelle_shell::log;
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
};

use super::App;
use crate::{
    mascot::companion::Spot,
    moments,
    postcards::{
        Card, Mailbox, Scene,
        album::Album,
        sheet::{Event, Next},
        window::Postcard,
    },
};

pub(super) enum Shown {
    /// With the place it shows, where the album opens from it.
    Card(Postcard, Scene),
    Album(Album),
}

#[derive(Default)]
pub(super) struct State {
    /// Read the first time the mascot shows.
    pub(super) mailbox: Option<Mailbox>,
    pub(super) shown: Option<Shown>,
    /// Where the mascot stood, and its scale, while something is open.
    at: Option<(Spot, f32)>,
}

impl App {
    /// Whether the mascot carries an unopened card today.
    pub(super) fn postcard_waiting(&mut self) -> bool {
        self.postcards
            .mailbox
            .get_or_insert_with(Mailbox::load)
            .waiting(&moments::today())
    }

    /// The mascot hands its card over, from where it stands.
    pub(super) fn open_postcard(&mut self, spot: Spot, scale: f32) -> Result<()> {
        let today = moments::today();
        self.postcards.at = Some((spot, scale));
        let mailbox = (self.postcards.mailbox).get_or_insert_with(Mailbox::load);
        let card = mailbox.card(&today);
        self.show_postcard(card, super::companion::companion_motion())?;
        // Only once it is on screen: a card that failed comes again.
        if let Some(mailbox) = &mut self.postcards.mailbox {
            mailbox.open(&today, card);
            if let Err(error) = mailbox.save() {
                log::line(&format!("guardar el buzón de postales: {error:#}"));
            }
        }
        Ok(())
    }

    fn show_postcard(&mut self, card: Card, motion: bool) -> Result<()> {
        let Some((spot, scale)) = self.postcards.at else {
            return Ok(());
        };
        self.clear_for_postcards();
        let shown = Postcard::open(
            &self.gfx,
            card,
            self.config.mascot_character,
            spot,
            screen_at(spot)?,
            scale,
            motion,
        )?;
        self.postcards.shown = Some(Shown::Card(shown, card.scene));
        self.suspend_companion();
        Ok(())
    }

    /// The album, next to the mascot.
    pub(super) fn open_postcard_album(&mut self, spot: Spot, scale: f32) -> Result<()> {
        self.postcards.at = Some((spot, scale));
        self.show_postcard_album(None)
    }

    fn show_postcard_album(&mut self, scene: Option<Scene>) -> Result<()> {
        let Some((spot, scale)) = self.postcards.at else {
            return Ok(());
        };
        self.clear_for_postcards();
        let mailbox = (self.postcards.mailbox).get_or_insert_with(Mailbox::load);
        let screen = screen_at(spot)?;
        let album = Album::open(&self.gfx, mailbox, scene, spot, screen, scale)?;
        self.postcards.shown = Some(Shown::Album(album));
        self.suspend_companion();
        Ok(())
    }

    /// Whatever was open gives the keyboard back first.
    fn clear_for_postcards(&mut self) {
        self.close_card_popups();
        self.popup_screen = None;
    }

    pub(super) fn close_postcard(&mut self) {
        if self.postcards.shown.take().is_some() {
            self.queue_weather_graphics_trim();
        }
    }

    pub(super) fn handle_postcard_event(&mut self, hwnd: HWND, event: Event) -> Result<()> {
        let (next, scene) = match &mut self.postcards.shown {
            Some(Shown::Card(card, scene)) if card.hwnd() == hwnd => {
                (card.handle(&self.gfx, event)?, Some(*scene))
            }
            Some(Shown::Album(album)) if album.hwnd() == hwnd => {
                (album.handle(&self.gfx, event)?, None)
            }
            _ => return Ok(()),
        };
        match next {
            Next::Stay => return Ok(()),
            Next::Album => return self.show_postcard_album(scene),
            Next::Show(scene) => {
                let mailbox = self.postcards.mailbox.as_ref();
                if let Some(card) = mailbox.and_then(|mailbox| mailbox.received(scene)) {
                    return self.show_postcard(card, false);
                }
            }
            Next::Close => {}
        }
        self.close_postcard();
        self.sync_companion();
        Ok(())
    }
}

fn screen_at(spot: Spot) -> Result<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Reads the monitor at a point into a local structure.
    unsafe {
        let monitor = MonitorFromPoint(spot.at, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).ok()?;
    }
    Ok(info.rcMonitor)
}
