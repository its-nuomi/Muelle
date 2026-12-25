//! The user's phrase as a Dock card (issue #320): the words alone, on the
//! same glass as the other cards, as large as they fit.

use anyhow::Result;
use windows::UI::Composition::ContainerVisual;
use windows_numerics::Vector2;

use crate::{
    gfx::Gfx,
    weather::{Face, Key, glass_tile, label},
};

/// Font sizes tried, for a card 48 units thick.
const FONTS: [f32; 4] = [15.0, 13.0, 11.0, 9.5];
const SIDE_FONTS: [f32; 4] = [11.0, 10.0, 9.0, 8.0];

pub struct QuoteFace<'a>(pub &'a str);

impl Face for QuoteFace<'_> {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let ink = glass_tile(gfx, key, root, size)?;
        let compact = key.placement.compact;
        let u = if compact { size.X } else { size.Y } / 48.0;
        let (fonts, x, y) = if compact {
            (SIDE_FONTS, 3.0 * u, 5.0 * u)
        } else {
            (FONTS, 9.0 * u, 4.0 * u)
        };
        let room = (size.X - 2.0 * x, size.Y - 2.0 * y);
        let text = gfx.paragraph_brush(self.0, room, &fonts.map(|font| font * u), ink)?;
        label(gfx, root, text, x.round(), y.round(), 1.0)
    }

    fn caption(&self, _key: Key) -> String {
        self.0.to_owned()
    }
}
