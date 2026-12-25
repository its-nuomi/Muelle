//! The companion at work: a laptop, seen from behind, in front of it, and a
//! light bob as it types. The compositor plays each burst; between two of
//! them nothing moves.

use anyhow::Result;
use muelle_shell::icons::IconImage;
use std::time::Duration;
use windows::{UI::Composition::SpriteVisual, core::h};
use windows_numerics::Vector3;

use super::{
    Character, Gfx,
    art::{cells, laptop_image},
    companion::span,
    sprite,
};

/// One burst of typing, and the bobs in it.
pub(super) const TYPING: Duration = Duration::from_millis(4000);
const BOBS: u32 = 12;

pub(super) struct Desk {
    laptop: SpriteVisual,
    /// How far a bob goes: a cell.
    cell: f32,
}

impl Desk {
    pub(super) fn new(
        gfx: &Gfx,
        character: Character,
        (width, height): (f32, f32),
        on_bar: bool,
    ) -> Result<Self> {
        let cell = width / cells(character).0 as f32;
        let image: IconImage = laptop_image(cell, on_bar);
        let laptop = sprite(gfx, &image)?;
        laptop.SetOffset(Vector3::new(
            ((width - image.width as f32) / 2.0).round(),
            (height - image.height as f32).round(),
            0.0,
        ))?;
        Ok(Self { laptop, cell })
    }

    pub(super) fn visual(&self) -> &SpriteVisual {
        &self.laptop
    }

    /// Bobs `body` behind the laptop for `TYPING`.
    pub(super) fn type_away(&self, gfx: &Gfx, body: &SpriteVisual) -> Result<()> {
        let c = &gfx.compositor;
        let animation = c.CreateVector3KeyFrameAnimation()?;
        animation.SetDuration(span(TYPING))?;
        // Pixel art steps from one place to the other.
        let step = c.CreateStepEasingFunction()?;
        step.SetIsFinalStepSingleFrame(true)?;
        for bob in 0..=BOBS {
            let y = if bob % 2 == 1 { -self.cell } else { 0.0 };
            animation.InsertKeyFrameWithEasingFunction(
                bob as f32 / BOBS as f32,
                Vector3::new(0.0, y, 0.0),
                &step,
            )?;
        }
        body.StartAnimation(h!("Offset"), &animation)?;
        Ok(())
    }

    /// Whatever it was typing, `body` is back on the ground.
    pub(super) fn stop(&self, body: &SpriteVisual) -> Result<()> {
        body.StopAnimation(h!("Offset"))?;
        body.SetOffset(Vector3::new(0.0, 0.0, 0.0))?;
        Ok(())
    }
}
