//! Style: sunglasses drop onto its face, catch the light, and it nods to a
//! beat; the girl wears heart-shaped ones, and the capybara gets a yuzu on its head
//! and sways slowly, eyes closed. Cached art and compositor keyframes, no
//! frame timer (as `workout`).
use super::{
    Character, Gfx,
    art::{Face, cells, paint, shrink},
    sprite,
};
use anyhow::Result;
use std::{cell::Cell, time::Duration};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{CompositionEasingFunction, ContainerVisual, SpriteVisual},
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

pub const DURATION: Duration = Duration::from_millis(3600);
/// Rows drawn above the sprite, for a prop that sits on its head.
const LIFT: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Dark sunglasses.
    Shades,
    /// Heart-shaped sunglasses, touching in the middle.
    Hearts,
    /// A yuzu on its head.
    Yuzu,
}

/// Where the prop goes, in the character's own cell grid: the top row, the
/// left lens's first column, each lens's width, the gap between the lenses
/// and how far the arms reach past them. A yuzu uses `left` alone.
#[derive(Clone, Copy, Debug)]
struct Fit {
    kind: Kind,
    top: usize,
    left: usize,
    lens: usize,
    gap: usize,
    arms: usize,
}

fn fit(character: Character) -> Fit {
    let shades = |top, left, lens, gap, arms| Fit {
        kind: Kind::Shades,
        top,
        left,
        lens,
        gap,
        arms,
    };
    match character {
        Character::Crab => shades(5, 4, 6, 2, 0),
        Character::Cat => shades(8, 4, 6, 4, 1),
        Character::Fox => shades(6, 4, 6, 4, 2),
        // Its raised hands sit where the arms would.
        Character::Mochi => shades(6, 5, 6, 2, 0),
        Character::Santa => shades(11, 6, 5, 2, 1),
        Character::Girl => Fit {
            kind: Kind::Hearts,
            ..shades(11, 8, 7, 0, 0)
        },
        // Between its ears, resting on its head.
        Character::Capybara => Fit {
            kind: Kind::Yuzu,
            ..shades(0, 9, 6, 0, 0)
        },
    }
}

/// The face it wears under the prop.
pub(crate) fn face(character: Character) -> Face {
    if fit(character).kind == Kind::Yuzu {
        Face::Sleep
    } else {
        Face::Happy
    }
}

const YUZU: [&str; 5] = ["...ill", ".kkik.", "kYwYYk", "kYYYZk", ".kZZk."];
/// Outlined, so two hearts side by side read as two.
const HEART: [&str; 6] = [
    ".qq.qq.", "qTxqxxq", "qxxxxxq", ".qxxxq.", "..qxq..", "...q...",
];
/// The light across a heart: a streak in place of its highlight.
const HEART_GLINT: [&str; 6] = [
    ".qq.qq.", "qxxqxwq", "qxxxwxq", ".qxwxq.", "..qxq..", "...q...",
];

/// Draws `rows` on `grid` from (`top`, `left`), leaving `.` cells as they are.
fn stamp(grid: &mut [Vec<u8>], top: usize, left: usize, rows: &[&str]) {
    for (y, row) in rows.iter().enumerate() {
        for (x, &cell) in row.as_bytes().iter().enumerate() {
            if cell != b'.' {
                grid[top + y][left + x] = cell;
            }
        }
    }
}

/// The prop alone, on a grid `LIFT` rows taller than the sprite; with
/// `glint`, the light runs across its lenses.
fn prop_grid(character: Character, glint: bool) -> Vec<Vec<u8>> {
    let (columns, rows) = cells(character);
    let mut grid = vec![vec![b'.'; columns]; rows + LIFT];
    let f = fit(character);
    let top = f.top + LIFT;
    let right = f.left + f.lens + f.gap;
    match f.kind {
        Kind::Yuzu => {
            stamp(&mut grid, f.top, f.left, &YUZU);
            return grid;
        }
        Kind::Hearts => {
            let heart = if glint { &HEART_GLINT } else { &HEART };
            for left in [f.left, right] {
                stamp(&mut grid, top, left, heart);
            }
            return grid;
        }
        Kind::Shades => {}
    }
    for left in [f.left, right] {
        let w = f.lens;
        grid[top + 1][left..left + w].fill(b'q');
        grid[top + 2][left + 1..left + w - 1].fill(b'q');
        if glint {
            // A diagonal streak, inside the lens's rounded shape.
            for (dy, dx) in [(0, w - 2), (1, w - 3), (2, w.wrapping_sub(4))] {
                if dx < w && (dy < 2 || (1..w - 1).contains(&dx)) {
                    grid[top + dy][left + dx] = b'w';
                }
            }
        } else {
            grid[top + 1][left + 1] = b'w';
            if w >= 5 {
                grid[top + 1][left + 2] = b'w';
            }
        }
    }
    // The frame's top bar: both lenses, the bridge and the arms.
    for cell in &mut grid[top][f.left - f.arms..right + f.lens + f.arms] {
        if *cell != b'w' {
            *cell = b'q';
        }
    }
    grid
}

/* -------------------------------------------------------------- Timeline */

/// How a keyframe is reached from the one before it.
#[derive(Clone, Copy, Debug)]
enum Ease {
    Linear,
    /// Speeding up, as it falls.
    Fall,
    /// Slowing down, as it is lifted.
    Rise,
    /// In and out, for the capybara's slow sway.
    Sway,
}

impl Ease {
    /// The cubic Bézier control points, as the compositor takes them.
    fn controls(self) -> ((f32, f32), (f32, f32)) {
        match self {
            Self::Linear => ((0.0, 0.0), (1.0, 1.0)),
            Self::Fall => ((0.5, 0.0), (1.0, 0.6)),
            Self::Rise => ((0.3, 0.0), (0.5, 1.0)),
            Self::Sway => ((0.45, 0.0), (0.55, 1.0)),
        }
    }
}

/// A keyframe: its moment (0 to 1 of `DURATION`), its value and its easing.
type Key = (f32, f32, Ease);

/// How high above its resting place the prop is, in cells: it falls on,
/// bounces once and is lifted off.
const DROP: [Key; 6] = [
    (0.0, 9.0, Ease::Linear),
    (0.12, 0.0, Ease::Fall),
    (0.15, 1.0, Ease::Rise),
    (0.18, 0.0, Ease::Fall),
    (0.86, 0.0, Ease::Linear),
    (0.96, 5.0, Ease::Rise),
];
/// The prop's opacity.
const FADE: [Key; 4] = [
    (0.0, 0.0, Ease::Linear),
    (0.04, 1.0, Ease::Linear),
    (0.90, 1.0, Ease::Linear),
    (0.96, 0.0, Ease::Linear),
];
/// When the light crosses the lenses.
const SHINE: [(f32, f32); 2] = [(0.20, 0.25), (0.58, 0.62)];
/// When the prop is on its face, from landing to leaving.
const WORN: (f32, f32) = (0.12, 0.94);
/// When it nods.
const NODDING: (f32, f32) = (0.22, 0.86);

/// `cells` in whole pixels, so the pixel art stays crisp.
fn lift_px(cells: f32, cell: f32) -> f32 {
    if cells == 0.0 {
        0.0
    } else {
        (cells * cell).round().max(1.0)
    }
}

/// `inside` during each span and `1 - inside` around them, switched at once.
fn stepped(spans: &[(f32, f32)], inside: f32) -> Vec<Key> {
    let mut keys = vec![(0.0, 1.0 - inside, Ease::Linear)];
    for &(from, to) in spans {
        for (t, value) in [(from, inside), (to, 1.0 - inside)] {
            keys.push((t - 0.0005, 1.0 - value, Ease::Linear));
            keys.push((t, value, Ease::Linear));
        }
    }
    keys
}

/// Its tilt, in degrees: snapped to eight beats, as pixel art moves; the
/// capybara sways slowly and smoothly instead, as it is relaxing.
fn nod(kind: Kind) -> Vec<Key> {
    let (start, end) = NODDING;
    let mut keys = vec![(0.0, 0.0, Ease::Linear)];
    if kind == Kind::Yuzu {
        keys.push((start, 0.0, Ease::Linear));
        for (i, angle) in [-5.0, 5.0, -5.0, 0.0].into_iter().enumerate() {
            let t = start + (end - start) * (i + 1) as f32 / 4.0;
            keys.push((t, angle, Ease::Sway));
        }
    } else {
        let beats = [-8.0, 0.0, 8.0, 0.0, -8.0, 0.0, 8.0, 0.0];
        let mut previous = 0.0;
        for (i, angle) in beats.into_iter().enumerate() {
            let t = start + (end - start) * i as f32 / beats.len() as f32;
            keys.push((t - 0.0005, previous, Ease::Linear));
            keys.push((t, angle, Ease::Linear));
            previous = angle;
        }
    }
    keys
}

/// For the Settings and website previews: the prop on its own, at rest and
/// with the light across it, side by side, `cell` pixels a cell. It is
/// `LIFT` cells taller than the sprite, at whose top it starts.
#[cfg(test)]
pub(super) fn preview_strip(character: Character, cell: u32) -> muelle_shell::icons::IconImage {
    let rest = prop_grid(character, false);
    let glint = prop_grid(character, true);
    let joined: Vec<Vec<u8>> = rest
        .into_iter()
        .zip(glint)
        .map(|(mut a, b)| {
            a.extend(b);
            a
        })
        .collect();
    paint(&joined, cell)
}

/// For the previews: the face it wears under the prop, as an index into
/// the exported poses (idle, blink, happy...).
#[cfg(test)]
pub(super) fn preview_face(character: Character) -> usize {
    match face(character) {
        Face::Sleep => 1,
        _ => 2,
    }
}

/// For the previews: whether it sways slowly (the capybara) instead of
/// nodding to the beat.
#[cfg(test)]
pub(super) fn preview_sways(character: Character) -> bool {
    fit(character).kind == Kind::Yuzu
}

/// For the previews: the act's timeline as TypeScript, from the same tracks
/// the compositor plays. Each key is `[offset, value, easing]`; the easing,
/// a cubic Bézier, leads into that key.
#[cfg(test)]
pub(super) fn preview_timeline() -> String {
    let number = |value: f32| {
        let text = format!("{value:.4}");
        let text = text.trim_end_matches('0').trim_end_matches('.');
        if text == "-0" {
            "0".to_owned()
        } else {
            text.to_owned()
        }
    };
    let track = |keys: &[Key]| {
        let keys: Vec<String> = keys
            .iter()
            .map(|&(t, value, ease)| {
                let ((a, b), (c, d)) = ease.controls();
                format!(
                    "[{}, {}, [{}, {}, {}, {}]]",
                    number(t),
                    number(value),
                    number(a),
                    number(b),
                    number(c),
                    number(d)
                )
            })
            .collect();
        format!("[{}]", keys.join(", "))
    };
    format!(
        "export const STYLE_TIMELINE = {{\n  duration: {},\n  lift: {LIFT},\n  drop: {},\n  fade: {},\n  shine: {},\n  worn: {},\n  nod: {},\n  sway: {},\n}} as const;\n",
        DURATION.as_millis(),
        track(&DROP),
        track(&FADE),
        track(&stepped(&SHINE, 1.0)),
        track(&stepped(&[WORN], 1.0)),
        track(&nod(Kind::Shades)),
        track(&nod(Kind::Yuzu)),
    )
}

pub struct Groove {
    /// The prop, above the poses in the companion's path.
    pub root: ContainerVisual,
    /// The prop with the light across it, shown for a moment.
    shine: Option<SpriteVisual>,
    /// The prop's height in the path at rest.
    rest: f32,
    cell: f32,
    size: (f32, f32),
    character: Character,
    /// Whether it is on now, or was left as its last act ended.
    worn: Cell<bool>,
}

impl Groove {
    /// `sprite` is the companion's exact size in the menu bar (see
    /// `Geometry`), `cell` its cell in pixels.
    pub fn new(
        gfx: &Gfx,
        character: Character,
        size: (f32, f32),
        sprite_size: Option<(u32, u32)>,
        cell: f32,
    ) -> Result<Self> {
        let (_, rows) = cells(character);
        let image = |glint| {
            let grid = prop_grid(character, glint);
            match sprite_size {
                Some((wide, tall)) => {
                    let tall = (tall as f32 * (rows + LIFT) as f32 / rows as f32).round();
                    shrink(&paint(&grid, 8), wide, tall as u32)
                }
                None => paint(&grid, cell as u32),
            }
        };
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let base = image(false);
        let rest = size.1 - base.height as f32;
        root.SetSize(Vector2::new(base.width as f32, base.height as f32))?;
        root.SetOffset(Vector3::new(0.0, rest, 0.0))?;
        root.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&sprite(gfx, &base)?)?;
        let shine = if fit(character).kind == Kind::Yuzu {
            None
        } else {
            let shine = sprite(gfx, &image(true))?;
            shine.SetOpacity(0.0)?;
            root.Children()?.InsertAtTop(&shine)?;
            Some(shine)
        };
        Ok(Self {
            root,
            shine,
            rest,
            cell,
            size,
            character,
            worn: Cell::new(false),
        })
    }

    /// Drops the prop on, swaps `neutral` for `face` under it, nods `path`
    /// to the beat and takes the prop off again, all in `DURATION`.
    pub fn start(
        &self,
        gfx: &Gfx,
        path: &ContainerVisual,
        neutral: &SpriteVisual,
        face: &SpriteVisual,
    ) -> Result<()> {
        let c = &gfx.compositor;
        let time = TimeSpan {
            Duration: DURATION.as_micros() as i64 * 10,
        };
        let linear: CompositionEasingFunction = c.CreateLinearEasingFunction()?.cast()?;
        let curve = |(a, b): ((f32, f32), (f32, f32))| -> Result<CompositionEasingFunction> {
            Ok(
                c.CreateCubicBezierEasingFunction(Vector2::new(a.0, a.1), Vector2::new(b.0, b.1))?
                    .cast()?,
            )
        };
        let eases = [
            linear.clone(),
            curve(Ease::Fall.controls())?,
            curve(Ease::Rise.controls())?,
            curve(Ease::Sway.controls())?,
        ];
        let scalar = |track: &[Key], value: &dyn Fn(f32) -> f32| -> Result<_> {
            let animation = c.CreateScalarKeyFrameAnimation()?;
            animation.SetDuration(time)?;
            for &(t, v, ease) in track {
                animation.InsertKeyFrameWithEasingFunction(t, value(v), &eases[ease as usize])?;
            }
            Ok(animation)
        };
        let drop = c.CreateVector3KeyFrameAnimation()?;
        drop.SetDuration(time)?;
        for &(t, cells, ease) in &DROP {
            let y = self.rest - lift_px(cells, self.cell);
            drop.InsertKeyFrameWithEasingFunction(
                t,
                Vector3::new(0.0, y, 0.0),
                &eases[ease as usize],
            )?;
        }
        self.root.StartAnimation(h!("Offset"), &drop)?;
        self.root
            .StartAnimation(h!("Opacity"), &scalar(&FADE, &|v| v)?)?;
        if let Some(shine) = &self.shine {
            shine.StartAnimation(h!("Opacity"), &scalar(&stepped(&SHINE, 1.0), &|v| v)?)?;
        }
        // Its face changes as the prop lands, and back as it leaves.
        neutral.StartAnimation(h!("Opacity"), &scalar(&stepped(&[WORN], 0.0), &|v| v)?)?;
        face.StartAnimation(h!("Opacity"), &scalar(&stepped(&[WORN], 1.0), &|v| v)?)?;
        path.SetCenterPoint(Vector3::new(self.size.0 / 2.0, self.size.1, 0.0))?;
        let nod = scalar(&nod(fit(self.character).kind), &|v| v)?;
        path.StartAnimation(h!("RotationAngleInDegrees"), &nod)?;
        self.worn.set(true);
        Ok(())
    }

    /// Takes the prop off and stands `path` upright, at once.
    pub fn stop(&self, path: &ContainerVisual) -> Result<()> {
        if !self.worn.replace(false) {
            return Ok(());
        }
        self.root.StopAnimation(h!("Offset"))?;
        self.root.StopAnimation(h!("Opacity"))?;
        self.root.SetOffset(Vector3::new(0.0, self.rest, 0.0))?;
        self.root.SetOpacity(0.0)?;
        if let Some(shine) = &self.shine {
            shine.StopAnimation(h!("Opacity"))?;
            shine.SetOpacity(0.0)?;
        }
        path.StopAnimation(h!("RotationAngleInDegrees"))?;
        path.SetRotationAngleInDegrees(0.0)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        art::{Pet, color, pet, pose_image},
        crab::crab_grid,
    };
    use super::*;

    const CHARACTERS: [Character; 7] = [
        Character::Crab,
        Character::Cat,
        Character::Fox,
        Character::Capybara,
        Character::Mochi,
        Character::Girl,
        Character::Santa,
    ];

    /// The character's face marks with `face`: what differs from its bare
    /// body.
    fn marks(character: Character, face: Face) -> Vec<(usize, usize)> {
        let (with, without) = match pet(character) {
            Some(pet) => (
                pet.grid(face, false),
                Pet {
                    face: |_| (&[], &[]),
                    ..*pet
                }
                .grid(face, false),
            ),
            None => (crab_grid(face, false), {
                let mut grid = crab_grid(Face::Neutral, false);
                for &(row, column, _) in Face::Neutral.marks() {
                    grid[row][column] = b'o';
                }
                grid
            }),
        };
        let mut cells = Vec::new();
        for (y, (a, b)) in with.iter().zip(&without).enumerate() {
            for (x, (p, q)) in a.iter().zip(b).enumerate() {
                if p != q {
                    cells.push((y, x));
                }
            }
        }
        cells
    }

    #[test]
    fn the_glasses_hide_both_eyes_and_leave_the_mouth_alone() {
        // Where each character's eyes are, in rows and columns, measured
        // from its art independently of `fit`.
        type Eyes = (std::ops::Range<usize>, [std::ops::Range<usize>; 2]);
        let eyes = |character| -> Option<Eyes> {
            Some(match character {
                Character::Crab => (5..8, [5..10, 12..17]),
                Character::Cat => (8..11, [5..9, 14..19]),
                Character::Fox => (6..9, [5..9, 14..19]),
                Character::Mochi => (6..9, [6..10, 13..18]),
                Character::Santa => (11..14, [7..11, 13..17]),
                Character::Girl => (12..15, [10..14, 16..20]),
                Character::Capybara => return None,
            })
        };
        for character in CHARACTERS {
            let Some((rows, columns)) = eyes(character) else {
                continue;
            };
            for glint in [false, true] {
                let prop = prop_grid(character, glint);
                for face in [Face::Neutral, face(character)] {
                    let grid = match pet(character) {
                        Some(pet) => pet.grid(face, false),
                        None => crab_grid(face, false),
                    };
                    for (row, column) in marks(character, face) {
                        let covered = prop[row + LIFT][column] != b'.';
                        let eye = rows.contains(&row)
                            && columns.iter().any(|range| range.contains(&column));
                        let where_ = format!("{character:?} {face:?} ({row}, {column}) {glint}");
                        if eye {
                            assert!(covered, "an eye shows through: {where_}");
                        } else if grid[row][column] != b'p' {
                            // Cheeks may hide under big hearts; nothing else.
                            assert!(!covered, "the glasses cover the mouth: {where_}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_prop_fits_its_grid_in_colors_of_the_palette() {
        for character in CHARACTERS {
            let (columns, rows) = cells(character);
            for glint in [false, true] {
                let prop = prop_grid(character, glint);
                assert_eq!(prop.len(), rows + LIFT);
                assert!(prop.iter().all(|row| row.len() == columns));
                assert!(prop.iter().flatten().any(|&cell| cell != b'.'));
                for &cell in prop.iter().flatten() {
                    assert!(cell == b'.' || color(cell).is_some());
                }
            }
        }
    }

    #[test]
    fn the_yuzu_rests_on_the_capybara_s_head_between_its_ears() -> Result<()> {
        let body = pet(Character::Capybara)
            .ok_or_else(|| anyhow::anyhow!("the capybara is a pet"))?
            .grid(Face::Sleep, false);
        let prop = prop_grid(Character::Capybara, false);
        for (y, row) in prop.iter().enumerate() {
            for (x, &cell) in row.iter().enumerate() {
                if cell != b'.' && y >= LIFT {
                    assert_eq!(body[y - LIFT][x], b'.', "the yuzu covers its ears at {x}");
                }
            }
        }
        // Its lowest row sits on the head's outline.
        let bottom = YUZU.len() - 1 - LIFT;
        assert!((10..14).all(|x| body[bottom + 1][x] == b'k'));
        Ok(())
    }

    #[test]
    fn every_track_moves_forward_in_time_and_leaves_it_as_it_was() {
        let tracks: Vec<(&str, Vec<Key>)> = vec![
            ("drop", DROP.to_vec()),
            ("fade", FADE.to_vec()),
            ("shine", stepped(&SHINE, 1.0)),
            ("worn", stepped(&[WORN], 1.0)),
            ("nod", nod(Kind::Shades)),
            ("sway", nod(Kind::Yuzu)),
        ];
        for (name, track) in tracks {
            assert_eq!(track[0].0, 0.0, "{name}");
            assert!(track.windows(2).all(|pair| pair[0].0 < pair[1].0), "{name}");
            assert!(track.iter().all(|key| key.0 <= 1.0), "{name}");
            // Back where it began: no tilt, the prop off, its usual face.
            // The drop ends lifted, but by then the prop has faded out.
            if name != "drop" {
                assert_eq!(track[0].1, track[track.len() - 1].1, "{name}");
            }
        }
    }

    /// The value of `track` at `t`, as the compositor computes it.
    fn sample(track: &[Key], t: f32) -> f32 {
        let Some(i) = track.iter().rposition(|key| key.0 <= t) else {
            return track[0].1;
        };
        let Some(&(t1, v1, ease)) = track.get(i + 1) else {
            return track[i].1;
        };
        let (t0, v0, _) = track[i];
        let x = (t - t0) / (t1 - t0);
        let ((x1, y1), (x2, y2)) = ease.controls();
        let curve = |u: f32, a: f32, b: f32| {
            3.0 * (1.0 - u) * (1.0 - u) * u * a + 3.0 * (1.0 - u) * u * u * b + u * u * u
        };
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..30 {
            let u = (low + high) / 2.0;
            if curve(u, x1, x2) < x {
                low = u;
            } else {
                high = u;
            }
        }
        v0 + (v1 - v0) * curve((low + high) / 2.0, y1, y2)
    }

    #[test]
    #[ignore = "Explicitly writes the act's frames for a preview GIF, without windows or input"]
    fn export_groove_animation() -> Result<()> {
        let output = std::env::var_os("MUELLE_MASCOT_EXPORT")
            .ok_or_else(|| anyhow::anyhow!("set MUELLE_MASCOT_EXPORT to an output folder"))?;
        let frames = std::path::Path::new(&output).join("frames");
        std::fs::create_dir_all(&frames)?;
        let cell = 4;
        let (tile_w, tile_h) = (38 * cell, 48 * cell);
        let floor = tile_h - 4 * cell;
        let (width, height) = (tile_w * CHARACTERS.len() as u32, tile_h);
        // The act at 25 fps, with half a second at rest on each side.
        let (fps, hold) = (25.0, 0.5);
        let total = ((DURATION.as_secs_f32() + 2.0 * hold) * fps).round() as u32;
        let art: Vec<_> = CHARACTERS
            .into_iter()
            .map(|character| {
                let pose = |face| pose_image(character, face, false, cell);
                let prop = |glint| paint(&prop_grid(character, glint), cell);
                (
                    character,
                    [pose(Face::Neutral), pose(face(character))],
                    [prop(false), prop(true)],
                    nod(fit(character).kind),
                )
            })
            .collect();
        let (worn, shine) = (stepped(&[WORN], 1.0), stepped(&SHINE, 1.0));
        for frame in 0..total {
            let seconds = frame as f32 / fps - hold;
            let t = seconds / DURATION.as_secs_f32();
            let active = (0.0..=1.0).contains(&t);
            let t = t.clamp(0.0, 1.0);
            let mut rgba = vec![0u8; (width * height * 4) as usize];
            for (i, (character, poses, props, tilt)) in art.iter().enumerate() {
                let body = &poses[usize::from(sample(&worn, t) > 0.5)];
                let glint = fit(*character).kind != Kind::Yuzu && sample(&shine, t) > 0.5;
                let prop = &props[usize::from(glint)];
                let alpha = if active { sample(&FADE, t) } else { 0.0 };
                let prop_y = (body.height as f32 - prop.height as f32)
                    - lift_px(sample(&DROP, t), cell as f32);
                let angle = sample(tilt, t).to_radians();
                let (sin, cos) = angle.sin_cos();
                let (pivot_x, pivot_y) = ((i as u32 * tile_w + tile_w / 2) as f32, floor as f32);
                let pixel = |image: &muelle_shell::icons::IconImage, x: f32, y: f32| {
                    if x < 0.0 || y < 0.0 || x >= image.width as f32 || y >= image.height as f32 {
                        return None;
                    }
                    let at = ((y as u32 * image.width + x as u32) * 4) as usize;
                    let p = &image.bgra[at..at + 4];
                    (p[3] > 0).then(|| [p[2], p[1], p[0]])
                };
                for y in 0..tile_h {
                    for x in i as u32 * tile_w..(i as u32 + 1) * tile_w {
                        let mut color = if (floor..floor + cell).contains(&y) {
                            [64.0, 64.0, 74.0]
                        } else {
                            [30.0, 30.0, 36.0]
                        };
                        // Back from the screen into the sprite, undoing the
                        // tilt about its feet (clockwise is positive).
                        let (dx, dy) = (x as f32 + 0.5 - pivot_x, y as f32 + 0.5 - pivot_y);
                        let sx = cos * dx + sin * dy + body.width as f32 / 2.0;
                        let sy = -sin * dx + cos * dy + body.height as f32;
                        if let Some(c) = pixel(body, sx, sy) {
                            color = c.map(f32::from);
                        }
                        if let Some(c) = pixel(prop, sx, sy - prop_y) {
                            for (out, c) in color.iter_mut().zip(c) {
                                *out += (f32::from(c) - *out) * alpha;
                            }
                        }
                        let at = ((y * width + x) * 4) as usize;
                        rgba[at..at + 3].copy_from_slice(&color.map(|c| c.round() as u8));
                        rgba[at + 3] = 255;
                    }
                }
            }
            let mut encoder = png::Encoder::new(
                std::fs::File::create(frames.join(format!("{frame:03}.png")))?,
                width,
                height,
            );
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header()?.write_image_data(&rgba)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "Explicitly writes a contact sheet of every character in style, without windows or input"]
    fn export_groove_contact_sheet() -> Result<()> {
        let output = std::env::var_os("MUELLE_MASCOT_EXPORT")
            .ok_or_else(|| anyhow::anyhow!("set MUELLE_MASCOT_EXPORT to an output folder"))?;
        let cell = 8;
        let (tile_w, tile_h) = (28 * cell, (32 + LIFT as u32) * cell);
        let (width, height) = (tile_w * CHARACTERS.len() as u32, tile_h * 2);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for (i, character) in CHARACTERS.into_iter().enumerate() {
            for (j, glint) in [false, true].into_iter().enumerate() {
                let body = pose_image(character, face(character), false, cell);
                let prop = paint(&prop_grid(character, glint), cell);
                let mut blit = |image: &muelle_shell::icons::IconImage, top: u32| {
                    for y in 0..image.height {
                        for x in 0..image.width {
                            let from = ((y * image.width + x) * 4) as usize;
                            let p = &image.bgra[from..from + 4];
                            if p[3] == 0 {
                                continue;
                            }
                            let to =
                                (((y + top + j as u32 * tile_h) * width + x + i as u32 * tile_w)
                                    * 4) as usize;
                            rgba[to..to + 4].copy_from_slice(&[p[2], p[1], p[0], p[3]]);
                        }
                    }
                };
                blit(&body, LIFT as u32 * cell);
                blit(&prop, 0);
            }
        }
        let mut encoder = png::Encoder::new(
            std::fs::File::create(std::path::Path::new(&output).join("groove.png"))?,
            width,
            height,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&rgba)?;
        Ok(())
    }
}
