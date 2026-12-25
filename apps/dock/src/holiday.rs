//! The season's decoration, only around the Dock's top left corner: a Santa
//! hat, snow on the rim beside it, frost on the glass, flakes that fall on it
//! and cold mist that sinks from it. All of it is under the icons.
//!
//! The compositor plays the flakes and the mist by itself; the Dock never
//! wakes for them. They stop with the Dock out of sight, with Windows'
//! animations off and on energy saver, and the rest stays, still.

use std::{cell::Cell, sync::OnceLock};

use anyhow::Result;
use muelle_core::frame::DockEdge;
use muelle_shell::{
    icons::IconImage,
    system::{animations_enabled, energy_saver_on},
};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        AnimationIterationBehavior, CompositionStretch, CompositionSurfaceBrush, ContainerVisual,
        ScalarKeyFrameAnimation, SpriteVisual, Vector3KeyFrameAnimation, VisualCollection,
    },
    core::h,
};
use windows_numerics::{Vector2, Vector3};

use crate::{assets::decode_png, gfx::Gfx};

/// The decoration's only switch, on purpose not a setting: `true` shows it,
/// `false` leaves the Dock as always.
pub const HOLIDAY_DECORATION: bool = true;

/// The hat's side: of the Dock's height, and at most, in logical pixels. A
/// larger one would not fit in the room the window keeps around the Dock.
const HAT: f32 = 0.95;
const HAT_LARGEST: f32 = 54.0;
/// The hat's corner from the glass's, in hats.
const HAT_AT: (f32, f32) = (-0.36, -0.74);
/// The snow's size and where it starts, in hats: from under the fur, on.
const SNOW: (f32, f32) = (2.6, 0.46);
const SNOW_FROM: f32 = 0.24;
/// How far down its picture the rim it lies on is.
const SNOW_RIM: f32 = 0.78;
/// The frost's size, in hats, from the glass's corner.
const FROST: (f32, f32) = (2.2, 1.0);

const FLAKES: u16 = 14;
/// How high they start, in logical pixels: within the room over the Dock,
/// less at the end of a side one.
const SKY: f32 = 56.0;
const SIDE_SKY: f32 = 40.0;
const PUFFS: u16 = 3;

fn hat() -> Option<&'static IconImage> {
    static HAT: OnceLock<Option<IconImage>> = OnceLock::new();
    HAT.get_or_init(|| decode_png(include_bytes!("../../../assets/holiday/hat.png")))
        .as_ref()
}

fn snow() -> Option<&'static IconImage> {
    static SNOW: OnceLock<Option<IconImage>> = OnceLock::new();
    SNOW.get_or_init(|| decode_png(include_bytes!("../../../assets/holiday/snow.png")))
        .as_ref()
}

fn frost() -> Option<&'static IconImage> {
    static FROST: OnceLock<Option<IconImage>> = OnceLock::new();
    FROST
        .get_or_init(|| decode_png(include_bytes!("../../../assets/holiday/frost.png")))
        .as_ref()
}

/// Where each picture goes: left, top, width and height.
type Area = (f32, f32, f32, f32);

/// The hat and the snow, from the corner of a glass `width` wide on screen. A
/// narrow one, on a side Dock, gets less snow. On the left the screen may
/// end with the glass, so the hat does too.
fn areas(side: f32, width: f32, edge: DockEdge) -> [Area; 2] {
    let hat = if edge == DockEdge::Left {
        0.0
    } else {
        HAT_AT.0 * side
    };
    let from = SNOW_FROM * side;
    let room = (width * 0.86 - SNOW_FROM * side).max(1.0);
    let long = (SNOW.0 * side).min(room);
    // Still a heap when there is little room.
    let tall = side * (SNOW.1 * long / (SNOW.0 * side)).max(0.26);
    [
        (hat, HAT_AT.1 * side, side, side),
        (from, -SNOW_RIM * tall, long, tall),
    ]
}

/// A number in 0..1 for one trait of one flake: it looks random, and is the
/// same each time the Dock is drawn.
fn chance(index: u16, seed: u32) -> f32 {
    let mut mixed =
        (u32::from(index) + 1).wrapping_mul(0x9E37_79B9) ^ seed.wrapping_mul(0x85EB_CA6B);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2C1B_3C6D);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297A_2D39);
    ((mixed ^ (mixed >> 15)) >> 16) as f32 / 65_536.0
}

/// The `index`th of `count` even slots over 0..1, anywhere within it.
fn slot(index: u16, count: u16, seed: u32) -> f32 {
    (f32::from(index) + chance(index, seed)) / f32::from(count)
}

/// Something that comes and goes over and over: where it moves and how it
/// fades.
struct Drifter {
    visual: SpriteVisual,
    path: Vector3KeyFrameAnimation,
    fade: ScalarKeyFrameAnimation,
    /// How far into its lap it starts, so they never set off together.
    phase: f32,
}

impl Drifter {
    /// `path` and `fade` are `(progress, value)` keys of one lap of `lap`
    /// seconds, the first from `phase` on.
    fn new(
        gfx: &Gfx,
        brush: &CompositionSurfaceBrush,
        size: Vector2,
        (lap, phase): (f32, f32),
        path_keys: &[(f32, Vector3)],
        fade_keys: &[(f32, f32)],
    ) -> Result<Self> {
        let c = &gfx.compositor;
        let visual = c.CreateSpriteVisual()?;
        visual.SetBrush(brush)?;
        visual.SetSize(size)?;
        visual.SetOpacity(0.0)?;
        let lap = TimeSpan {
            Duration: (lap * 1e7) as i64,
        };
        let even = c.CreateLinearEasingFunction()?;
        let path = c.CreateVector3KeyFrameAnimation()?;
        for &(at, to) in path_keys {
            path.InsertKeyFrameWithEasingFunction(at, to, &even)?;
        }
        path.SetDuration(lap)?;
        path.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        for &(at, to) in fade_keys {
            fade.InsertKeyFrameWithEasingFunction(at, to, &even)?;
        }
        fade.SetDuration(lap)?;
        fade.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        Ok(Self {
            visual,
            path,
            fade,
            phase,
        })
    }

    fn set_running(&self, run: bool) -> Result<()> {
        if run {
            self.visual.StartAnimation(h!("Offset"), &self.path)?;
            self.visual.StartAnimation(h!("Opacity"), &self.fade)?;
            for property in [h!("Offset"), h!("Opacity")] {
                let lap = self.visual.TryGetAnimationController(property)?;
                lap.Pause()?;
                lap.SetProgress(self.phase)?;
                lap.Resume()?;
            }
        } else {
            self.visual.StopAnimation(h!("Offset"))?;
            self.visual.StopAnimation(h!("Opacity"))?;
            self.visual.SetOpacity(0.0)?;
        }
        Ok(())
    }
}

/// A flake: down from the sky to the snow, swaying, where it melts.
fn flake(
    gfx: &Gfx,
    dot: &CompositionSurfaceBrush,
    index: u16,
    (from, to): (f32, f32),
    sky: f32,
    scale: f32,
) -> Result<Drifter> {
    // Near ones are larger, brighter and faster.
    let near = chance(index, 1);
    let size = (2.2 + 2.6 * near) * scale;
    let lap = 7.5 - 3.0 * near;
    let x = from + (to - from) * slot(index, FLAKES, 2);
    let sway = (2.0 + 4.0 * chance(index, 3)) * scale;
    let at = |down: f32, side: f32| Vector3::new(x + side * sway, -sky * (1.0 - down), 0.0);
    let bright = 0.55 + 0.4 * near;
    Drifter::new(
        gfx,
        dot,
        Vector2::new(size, size),
        (lap, slot(index * 5 % FLAKES, FLAKES, 4)),
        &[
            (0.0, at(0.0, 0.0)),
            (0.25, at(0.25, 1.0)),
            (0.5, at(0.5, 0.2)),
            (0.75, at(0.75, 1.2)),
            (1.0, at(1.0, 0.6)),
        ],
        &[(0.0, 0.0), (0.15, bright), (0.85, bright), (1.0, 0.0)],
    )
}

/// A puff of cold air: off the snow and slowly down over the glass.
fn puff(
    gfx: &Gfx,
    brush: &CompositionSurfaceBrush,
    index: u16,
    side: f32,
    long: f32,
) -> Result<Drifter> {
    let size = Vector2::new((1.3 * side).min(long), 0.55 * side);
    let lap = 9.0 + 2.0 * f32::from(index);
    let from = (long - size.X * 0.6).max(0.0) * f32::from(index) / f32::from(PUFFS);
    // It drifts along the snow, never past its end.
    let drift = (0.45 * side).min((long - from - size.X).max(0.0));
    let at = |x: f32, y: f32| Vector3::new(from + x, y * side, 0.0);
    Drifter::new(
        gfx,
        brush,
        size,
        (lap, f32::from(index) / f32::from(PUFFS)),
        &[(0.0, at(0.0, -0.4)), (1.0, at(drift, 0.3))],
        &[(0.0, 0.0), (0.35, 0.5), (0.6, 0.45), (1.0, 0.0)],
    )
}

pub struct Holiday {
    /// Everything but the frost, from the glass's corner on.
    group: ContainerVisual,
    drifters: Vec<Drifter>,
    running: Cell<bool>,
    height: f32,
}

impl Holiday {
    /// For a Dock `(length, height)` along `edge`; `None` while it is
    /// switched off. The frost goes in the `glass`, whose shape cuts it.
    pub fn new(
        gfx: &Gfx,
        layers: &VisualCollection,
        glass: &ContainerVisual,
        (length, height): (f32, f32),
        edge: DockEdge,
        scale: f32,
    ) -> Result<Option<Self>> {
        let (Some(hat), Some(snow), Some(frost)) = (hat(), snow(), frost()) else {
            return Ok(None);
        };
        if !HOLIDAY_DECORATION {
            return Ok(None);
        }
        let side = (height * HAT).min(HAT_LARGEST * scale).round();
        let width = if edge.is_vertical() { height } else { length };
        let [hat_area, snow_area] = areas(side, width, edge);
        let place = |into: &VisualCollection, image: &IconImage, area: Area| -> Result<()> {
            let (x, y, width, height) = area;
            let (width, height) = (width.round().max(1.0), height.round().max(1.0));
            let visual = gfx.compositor.CreateSpriteVisual()?;
            visual.SetBrush(&gfx.picture_brush(image, width as u32, height as u32)?)?;
            visual.SetSize(Vector2::new(width, height))?;
            visual.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
            into.InsertAtTop(&visual)?;
            Ok(())
        };
        let frost_area = (0.0, 0.0, FROST.0 * side, FROST.1 * side);
        place(&glass.Children()?, frost, frost_area)?;

        let group = gfx.compositor.CreateContainerVisual()?;
        let children = group.Children()?;
        place(&children, snow, snow_area)?;
        let long = snow_area.0 + snow_area.2;
        let mut drifters = Vec::with_capacity(usize::from(PUFFS + FLAKES));
        let mist = gfx.soft_dot((1.3 * side) as u32, (0.55 * side) as u32, 0.0)?;
        mist.SetStretch(CompositionStretch::Fill)?;
        for index in 0..PUFFS {
            let puff = puff(gfx, &mist, index, side, long)?;
            children.InsertAtTop(&puff.visual)?;
            drifters.push(puff);
        }
        // The hat over the snow: it hides where it begins.
        place(&children, hat, hat_area)?;
        let dot = gfx.soft_dot((6.0 * scale) as u32, (6.0 * scale) as u32, 0.45)?;
        dot.SetStretch(CompositionStretch::Fill)?;
        let sky = if edge.is_vertical() { SIDE_SKY } else { SKY } * scale;
        for index in 0..FLAKES {
            let flake = flake(gfx, &dot, index, (hat_area.0, long), sky, scale)?;
            children.InsertAtTop(&flake.visual)?;
            drifters.push(flake);
        }
        layers.InsertAtTop(&group)?;
        Ok(Some(Self {
            group,
            drifters,
            running: Cell::new(false),
            height,
        }))
    }

    /// Follows the glass's corner, and fades as the Dock slides away.
    pub fn apply(&self, (x, y): (f32, f32), slide: f32) -> Result<()> {
        self.group
            .SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
        self.group
            .SetOpacity((1.0 - slide / self.height).clamp(0.0, 1.0))?;
        Ok(())
    }

    /// Whether the Dock is on screen; out of sight, nothing falls.
    pub fn set_visible(&self, visible: bool) -> Result<()> {
        let run = visible && animations_enabled() && !energy_saver_on();
        if self.running.replace(run) != run {
            for drifter in &self.drifters {
                drifter.set_running(run)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_pictures_decode() {
        assert!(hat().is_some_and(|image| image.width == image.height));
        assert!(snow().is_some_and(|image| image.width == 8 * image.height));
        assert!(frost().is_some());
    }

    #[test]
    fn the_snow_lies_on_the_rim_starts_under_the_hat_and_ends_inside_the_dock() {
        for (width, edge) in [
            (900.0, DockEdge::Bottom),
            (64.0, DockEdge::Left),
            (64.0, DockEdge::Right),
        ] {
            let [hat, snow] = areas(54.0, width, edge);
            assert!(snow.0 < hat.0 + hat.2 && snow.0 > hat.0);
            assert!(hat.0 >= 0.0 || edge != DockEdge::Left);
            assert!(snow.0 + snow.2 < width);
            assert!(snow.1 < 0.0 && snow.1 + snow.3 > 0.0);
            // Beside the hat, never along a whole Dock.
            assert!(snow.2 < 3.0 * hat.2);
        }
    }

    #[test]
    fn flakes_fill_the_width_and_never_fall_in_step() {
        let mut starts: Vec<_> = (0..FLAKES)
            .map(|index| slot(index * 5 % FLAKES, FLAKES, 4))
            .collect();
        for index in 0..FLAKES {
            let at = slot(index, FLAKES, 2) * f32::from(FLAKES);
            assert_eq!(at as u16, index);
        }
        starts.sort_by(f32::total_cmp);
        for (index, start) in starts.iter().enumerate() {
            assert_eq!((start * f32::from(FLAKES)) as usize, index);
        }
    }
}
