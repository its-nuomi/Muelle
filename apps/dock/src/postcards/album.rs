//! The album: every place on a sheet of paper, the ones the mascot has been
//! to as small cards and the rest still to come. A click on a card opens it.

use anyhow::Result;
use muelle_shell::icons::IconImage;
use windows::{
    UI::{Color, Composition::ContainerVisual},
    Win32::Foundation::{HWND, RECT},
};

use super::{
    Mailbox, Scene,
    sheet::{Event, Next, Sheet},
    strings,
    window::{Art, CANVAS, cell},
};
use crate::{gfx::Gfx, mascot::companion::Spot};

const COLUMNS: usize = 3;
const PAGE: usize = COLUMNS * 4;
/// In cells, as the cards: a slot, the gap around it, and what is over and
/// under the grid.
const SLOT: (f32, f32) = (38.0, 28.5);
const GAP: f32 = 4.0;
const EDGE: f32 = (CANVAS.0 - 3.0 * SLOT.0 - 2.0 * GAP) / 2.0;
const HEAD: f32 = 15.0;
const FOOT: f32 = 13.0;
const SIZE: (f32, f32) = (CANVAS.0, HEAD + 4.0 * (SLOT.1 + GAP) + FOOT);

pub const PAPER: Color = rgb(253, 236, 203);
const EMPTY: Color = rgb(240, 216, 178);
pub const BORDER: Color = rgb(217, 180, 135);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        A: 255,
        R: r,
        G: g,
        B: b,
    }
}

/// The corner of a page's slot.
fn slot(at: usize) -> (f32, f32) {
    (
        EDGE + (at % COLUMNS) as f32 * (SLOT.0 + GAP),
        HEAD + (at / COLUMNS) as f32 * (SLOT.1 + GAP),
    )
}

/// The slot of a page under a point, in cells.
fn slot_at(x: f32, y: f32) -> Option<usize> {
    (0..PAGE).find(|&at| {
        let (left, top) = slot(at);
        (left..left + SLOT.0).contains(&x) && (top..top + SLOT.1).contains(&y)
    })
}

fn pages() -> usize {
    Scene::ALL.len().div_ceil(PAGE)
}

pub struct Album {
    sheet: Sheet,
    page: ContainerVisual,
    cell: f32,
    at: usize,
    received: Vec<Scene>,
}

impl Album {
    /// On the page that has `scene`, or on the first one.
    pub fn open(
        gfx: &Gfx,
        mailbox: &Mailbox,
        scene: Option<Scene>,
        from: Spot,
        screen: RECT,
        scale: f32,
    ) -> Result<Self> {
        let cell = cell(scale, (screen.bottom - screen.top) as f32 * 0.8);
        let mut sheet = Sheet::new(gfx, from, (SIZE.0 * cell, SIZE.1 * cell), screen)?;
        let art = Art { gfx, cell };
        let layer = art.layer(SIZE, 0.0, 0.0)?;
        art.paper(&layer, (0.0, 0.0), SIZE)?;
        sheet.root.Children()?.InsertAtTop(&layer)?;
        let received: Vec<Scene> = (Scene::ALL.iter().copied())
            .filter(|&scene| mailbox.received(scene).is_some())
            .collect();
        let head = (EDGE, 1.0, SIZE.0 - 2.0 * EDGE, HEAD - 1.0);
        let title = format!(
            "{}  ·  {} / {}",
            strings::album(),
            received.len(),
            Scene::ALL.len()
        );
        art.text(&layer, &title, head, 6.0, 1.0)?;
        let at = scene.map_or(0, |scene| scene as usize / PAGE);
        let page = draw_page(&art, &received, at)?;
        sheet.root.Children()?.InsertAtTop(&page)?;
        sheet.show();
        Ok(Self {
            sheet,
            page,
            cell,
            at,
            received,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.sheet.hwnd
    }

    pub fn handle(&mut self, gfx: &Gfx, event: Event) -> Result<Next> {
        Ok(match event {
            Event::Close => Next::Close,
            Event::FocusLost if self.sheet.lost_focus() => Next::Close,
            Event::FocusLost | Event::Turn => Next::Stay,
            Event::Page(step) => {
                self.go(gfx, step)?;
                Next::Stay
            }
            Event::Click(x, y) => {
                let (x, y) = (x / self.cell, y / self.cell);
                if y >= SIZE.1 - FOOT {
                    self.go(gfx, if x < SIZE.0 / 2.0 { -1 } else { 1 })?;
                    return Ok(Next::Stay);
                }
                slot_at(x, y)
                    .and_then(|at| Scene::ALL.get(self.at * PAGE + at))
                    .filter(|scene| self.received.contains(scene))
                    .map_or(Next::Stay, |&scene| Next::Show(scene))
            }
        })
    }

    fn go(&mut self, gfx: &Gfx, step: i32) -> Result<()> {
        let to = (self.at.saturating_add_signed(step as isize)).min(pages() - 1);
        if to == self.at {
            return Ok(());
        }
        let art = Art {
            gfx,
            cell: self.cell,
        };
        let page = draw_page(&art, &self.received, to)?;
        let layers = self.sheet.root.Children()?;
        layers.InsertAtTop(&page)?;
        layers.Remove(&self.page)?;
        crate::weather::close_tree(&self.page);
        (self.page, self.at) = (page, to);
        Ok(())
    }
}

fn draw_page(art: &Art, received: &[Scene], page: usize) -> Result<ContainerVisual> {
    let layer = art.layer(SIZE, 0.0, 0.0)?;
    let scenes = Scene::ALL.iter().skip(page * PAGE).take(PAGE);
    for (at, scene) in scenes.enumerate() {
        let (x, y) = slot(at);
        if received.contains(scene) {
            let image: IconImage = scene.image()?;
            art.block(
                &layer,
                (x - 1.0, y - 1.0),
                (SLOT.0 + 2.0, SLOT.1 + 2.0),
                BORDER,
            )?;
            art.thumbnail(&layer, &image, (x, y), SLOT)?;
        } else {
            art.block(&layer, (x, y), SLOT, EMPTY)?;
            art.text(&layer, "?", (x, y, SLOT.0, SLOT.1), 10.0, 0.3)?;
        }
    }
    if pages() > 1 {
        let foot = (EDGE, SIZE.1 - FOOT, SIZE.0 - 2.0 * EDGE, FOOT - 1.0);
        let text = format!("‹    {} / {}    ›", page + 1, pages());
        art.text(&layer, &text, foot, 5.4, 0.7)?;
    }
    Ok(layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_is_inside_the_sheet_and_found_by_its_own_clicks() {
        for at in 0..PAGE {
            let (x, y) = slot(at);
            assert!(x >= 2.0 && x + SLOT.0 <= SIZE.0 - 2.0);
            assert!(y >= HEAD && y + SLOT.1 <= SIZE.1 - FOOT);
            assert_eq!(slot_at(x + 1.0, y + 1.0), Some(at));
        }
        assert_eq!(slot_at(EDGE + SLOT.0 + 1.0, HEAD + 1.0), None);
        assert!(pages() * PAGE >= Scene::ALL.len());
    }
}
