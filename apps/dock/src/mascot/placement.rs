//! Shared placement for event acts and the quiet companion.
use super::{Character, art::cells};
use muelle_core::frame::DockEdge;
use windows::Win32::Foundation::RECT;
use windows_numerics::Matrix4x4;

pub(super) struct Geometry {
    pub rect: RECT,
    pub turn: Turn,
    pub crab: (f32, f32),
    pub crab_top: f32,
    pub cell: f32,
    /// In the menu bar, the exact size its poses are drawn at (see
    /// `super::shrink`): every character as tall, whatever its grid.
    pub sprite: Option<(u32, u32)>,
}

impl Geometry {
    pub fn new(character: Character, place: Place, scale: f32) -> Self {
        let (columns, rows) = cells(character);
        let cell_px = (scale * 1.6).round().max(2.0) as u32;
        // In the menu bar every character stands as tall, about three
        // quarters of the bar, whatever its grid's rows (the crab and the
        // mochi have 15, the girl 26): a fraction of a cell each.
        let sprite = match place {
            Place::Bar { top, bottom, .. } => {
                let tall = ((bottom - top) as f32 * 0.76).round().max(8.0);
                let wide = (tall * columns as f32 / rows as f32).round();
                Some((wide as u32, tall as u32))
            }
            _ => None,
        };
        let cell = sprite.map_or(cell_px as f32, |(_, tall)| tall as f32 / rows as f32);
        let crab = sprite.map_or(
            (
                (columns as u32 * cell_px) as f32,
                (rows as u32 * cell_px) as f32,
            ),
            |(wide, tall)| (wide as f32, tall as f32),
        );
        // Room above the crab for hops and the emote.
        let headroom = 14.0 * cell;
        let height = crab.1 + headroom;
        let (rect, crab_top) = match place {
            // Feet two pixels above the bar's bottom edge.
            Place::Bar {
                left,
                right,
                top,
                bottom,
            } => (
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                ((bottom - top) as f32 - crab.1 - 2.0).max(0.0),
            ),
            Place::Under { x, top } => {
                let width = crab.0 + 8.0 * cell;
                let left = x - (width / 2.0) as i32;
                // Hangs a little below the bar.
                let top = top + cell as i32;
                (
                    RECT {
                        left,
                        top,
                        right: left + width as i32,
                        bottom: top + height as i32,
                    },
                    headroom,
                )
            }
            // Feet one cell into the rim, as if standing on it.
            Place::Along {
                left,
                right,
                top,
                edge: DockEdge::Bottom,
            } => {
                let bottom = top + cell as i32;
                (
                    RECT {
                        left,
                        top: bottom - height as i32,
                        right,
                        bottom,
                    },
                    headroom,
                )
            }
            Place::Along {
                left: start,
                right: end,
                top: rim,
                edge,
            } => {
                let feet = if edge == DockEdge::Left {
                    rim - cell as i32
                } else {
                    rim + cell as i32 - height as i32
                };
                (
                    RECT {
                        left: feet,
                        top: start,
                        right: feet + height as i32,
                        bottom: end,
                    },
                    headroom,
                )
            }
        };
        let turn = match place {
            Place::Along { edge, .. } if edge.is_vertical() => Turn {
                edge,
                width: (rect.bottom - rect.top) as f32,
                height,
            },
            _ => Turn {
                edge: DockEdge::Bottom,
                width: (rect.right - rect.left) as f32,
                height: (rect.bottom - rect.top) as f32,
            },
        };
        Self {
            rect,
            turn,
            crab,
            crab_top,
            cell,
            sprite,
        }
    }
}

/// Where the act happens, in screen pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// Below a point of the menu bar's island: `x` is the centre, `top` the
    /// bar's bottom edge.
    Under { x: i32, top: i32 },
    /// Walking on the dock's inner rim. `left..right` is the span along the
    /// dock and `top` the rim (screen y on a bottom dock; the screen x of its
    /// inner side on a left or right one, where the crab walks up the wall).
    Along {
        left: i32,
        right: i32,
        top: i32,
        edge: DockEdge,
    },
    /// Walking inside the menu bar, smaller: `left..right` is free room in
    /// it and `top..bottom` the bar.
    Bar {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    },
}

/// The act is choreographed upright, in a "scene" `width` long and `height`
/// tall with the rim at the bottom; on a side dock the window holds it
/// turned a quarter (a pure rotation, so the sprites are never mirrored).
#[derive(Clone, Copy)]
pub(super) struct Turn {
    pub(super) edge: DockEdge,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl Turn {
    /// Scene point of a point in the window.
    pub(super) fn to_scene(self, x: f32, y: f32) -> (f32, f32) {
        match self.edge {
            DockEdge::Bottom => (x, y),
            // Head toward the screen's inside: right on a left dock...
            DockEdge::Left => (y, self.height - x),
            // ...left on a right dock, walking from the bottom up.
            DockEdge::Right => (self.width - y, x),
        }
    }

    /// The scene's transform into the window (row vectors, as Composition).
    pub(super) fn matrix(self) -> Option<Matrix4x4> {
        let (m11, m12, m21, m22, m41, m42) = match self.edge {
            DockEdge::Bottom => return None,
            DockEdge::Left => (0.0, 1.0, -1.0, 0.0, self.height, 0.0),
            DockEdge::Right => (0.0, -1.0, 1.0, 0.0, 0.0, self.width),
        };
        Some(Matrix4x4 {
            M11: m11,
            M12: m12,
            M21: m21,
            M22: m22,
            M33: 1.0,
            M41: m41,
            M42: m42,
            M44: 1.0,
            ..Matrix4x4::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scene's rim (bottom) lands on the dock side of the window, and
    /// `to_scene` undoes the window transform.
    #[test]
    fn a_turned_scene_stands_on_the_dock_and_maps_back() {
        for edge in [DockEdge::Left, DockEdge::Right] {
            let turn = Turn {
                edge,
                width: 600.0,
                height: 80.0,
            };
            let m = turn.matrix().unwrap_or_default();
            let to_window =
                |x: f32, y: f32| (x * m.M11 + y * m.M21 + m.M41, x * m.M12 + y * m.M22 + m.M42);
            // Feet (scene bottom) at the dock: left side of a left dock's
            // window, right side of a right dock's.
            let (feet_x, _) = to_window(300.0, 80.0);
            assert_eq!(feet_x, if edge == DockEdge::Left { 0.0 } else { 80.0 });
            for (x, y) in [(0.0, 0.0), (123.0, 40.0), (600.0, 80.0)] {
                let (wx, wy) = to_window(x, y);
                let (sx, sy) = turn.to_scene(wx, wy);
                assert!((sx - x).abs() < 1e-3 && (sy - y).abs() < 1e-3, "{edge:?}");
            }
        }
    }
}
