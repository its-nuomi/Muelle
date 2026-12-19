//! The dock glass's shimmer: when it runs, and where its band sits.

use crate::frame::DockEdge;

/// A point on the surface, as a fraction of its width and height.
pub type Point = [f32; 2];

/// The gradient's start and end points at rest and after one pass. At rest the band
/// sits just outside the surface, so a stopped sweep leaves plain glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub start: (Point, Point),
    pub end: (Point, Point),
}

/// The band sweeps along the dock's long axis: X on a bottom dock, Y on a side dock.
#[must_use]
pub fn sweep(edge: DockEdge) -> Sweep {
    if edge.is_vertical() {
        Sweep {
            start: ([0.5, -0.55], [0.5, 1.05]),
            end: ([0.5, -0.05], [0.5, 1.55]),
        }
    } else {
        Sweep {
            start: ([-0.55, 0.5], [1.05, 0.5]),
            end: ([-0.05, 0.5], [1.55, 0.5]),
        }
    }
}

/// Mirror docks drive their slide from a spring normalized to `0` on screen and `1` away,
/// so a value this close to `1` counts as hidden.
pub const MIRROR_HIDDEN_AT: f32 = 0.99;

/// The sweep runs only while the dock is on screen and Windows animations are on.
#[must_use]
pub fn runs(animations: bool, visible: bool) -> bool {
    animations && visible
}

/// Main dock: `slide` is in pixels, so the dock is off screen once it cleared its own height.
#[must_use]
pub fn slid_away(slide: f32, height: f32) -> bool {
    slide >= height
}

/// Mirror docks: `slide` is the normalized spring value, not pixels.
#[must_use]
pub fn spring_away(slide: f32) -> bool {
    slide >= MIRROR_HIDDEN_AT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_hidden_never_runs() {
        assert!(!runs(true, false));
        assert!(!runs(false, false));
    }

    #[test]
    fn a_visible_dock_runs_only_with_animations_on() {
        assert!(runs(true, true));
        assert!(!runs(false, true));
    }

    #[test]
    fn toggling_animation_effects_stops_and_restarts_a_visible_dock() {
        assert!(!runs(false, true));
        assert!(runs(true, true));
    }

    #[test]
    fn the_main_dock_runs_only_while_it_is_on_screen() {
        let height = 96.0;
        for (slide, visible) in [
            (0.0, true),
            (48.0, true),
            (95.9, true),
            (96.0, false),
            (136.0, false),
        ] {
            assert_eq!(
                runs(true, !slid_away(slide, height)),
                visible,
                "slide {slide}"
            );
        }
    }

    #[test]
    fn the_mirror_dock_runs_only_while_its_spring_is_home() {
        for (slide, visible) in [
            (0.0, true),
            (0.5, true),
            (0.98, true),
            (0.99, false),
            (1.0, false),
        ] {
            assert_eq!(runs(true, !spring_away(slide)), visible, "slide {slide}");
        }
    }

    #[test]
    fn the_sweep_follows_the_dock_edge() {
        assert_eq!(
            sweep(DockEdge::Bottom),
            Sweep {
                start: ([-0.55, 0.5], [1.05, 0.5]),
                end: ([-0.05, 0.5], [1.55, 0.5]),
            }
        );
        for edge in [DockEdge::Left, DockEdge::Right] {
            assert_eq!(
                sweep(edge),
                Sweep {
                    start: ([0.5, -0.55], [0.5, 1.05]),
                    end: ([0.5, -0.05], [0.5, 1.55]),
                }
            );
        }
    }

    #[test]
    fn the_band_rests_outside_the_surface() {
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            let sweep = sweep(edge);
            let axis = usize::from(edge.is_vertical());
            assert!(sweep.start.0[axis] < 0.0 && sweep.end.0[axis] < 0.0);
            assert_eq!(sweep.start.0[1 - axis], sweep.end.0[1 - axis]);
            assert!(sweep.start.1[axis] > 1.0 && sweep.end.1[axis] > 1.0);
        }
    }
}
