//! What the launcher shows while it is open.

use crate::launchpad::{self, Popup, SEARCH_TOP, Screen, Slot};
use crate::search::Entry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// The button is down on it.
    Pressed,
    /// Its menu is open.
    Open,
    /// Let go, on its way back.
    Dropping,
}

/// How long a let go icon takes to settle back.
pub const DROP_MS: u32 = 220;
/// How long the button is held on an item before its menu opens.
pub const HOLD_MS: u32 = 450;

pub struct Launch {
    /// The screen's size, in device independent pixels.
    pub width: f32,
    pub height: f32,
    pub pinned: Vec<Entry>,
    /// Files opened lately, each with when.
    pub recommended: Vec<(Entry, String)>,
    pub apps: Vec<Entry>,
    pub page: usize,
    pub selected: Option<Slot>,
    pub popup: Option<Popup>,
    /// The menu item waiting for a second click.
    pub confirming: Option<usize>,
    pub user: String,
    /// Hidden apps are listed, to bring them back.
    pub show_hidden: bool,
    /// The app whose icon is off its place on the grid.
    pub hold: Option<(Slot, Held)>,
}

impl Launch {
    pub fn screen(&self) -> Screen {
        launchpad::screen(
            self.width,
            self.height,
            self.pinned.len(),
            self.recommended.len(),
            self.apps.len(),
            self.page,
        )
    }

    /// Where the results panel of a search goes.
    pub fn panel_origin(&self, panel_width: f32) -> (f32, f32) {
        ((self.width - panel_width) / 2.0, SEARCH_TOP - 8.0)
    }

    pub fn entry(&self, slot: Slot) -> Option<&Entry> {
        match slot {
            Slot::Pinned(i) => self.pinned.get(i),
            Slot::Recommended(i) => self.recommended.get(i).map(|(entry, _)| entry),
            Slot::App(i) => self.apps.get(i),
            _ => None,
        }
    }

    pub fn turn(&mut self, pages: isize) {
        let last = self.screen().pages.saturating_sub(1);
        self.page = self.page.saturating_add_signed(pages).min(last);
        self.selected = None;
        self.hold = None;
    }

    /// Lets go of the icon whose menu has closed, or which was `released`
    /// before one opened. `true` if it now has to settle back.
    pub fn let_go(&mut self, released: bool) -> bool {
        let Some((slot, held)) = self.hold else {
            return false;
        };
        let closed = held == Held::Open && self.popup.is_none();
        if !closed && !(released && held == Held::Pressed) {
            return false;
        }
        self.hold = Some((slot, Held::Dropping));
        // No highlight appears around it until the pointer moves again.
        self.selected = None;
        true
    }
}
