//! Dock visual tree: shadow, glass, specular border, dock-only shimmer, dividers,
//! icons, indicators, and labels. It is built once per configuration; only its
//! elements move per frame. The shimmer is a soft gradient sweep driven by the
//! compositor, started only on a visible dock and stopped as soon as it hides.

#[cfg(test)]
#[path = "scene/material_tests.rs"]
mod material_tests;

use std::{cell::Cell, rc::Rc};

use anyhow::Result;
use muelle_core::{
    frame::{DockEdge, Frame as DockFrame},
    layout::{ItemKind, Layout, Rect},
    magnify::Magnified,
    shimmer,
};
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{
            AnimationIterationBehavior, CompositionBrush, CompositionColorSpace,
            CompositionLinearGradientBrush, CompositionRoundedRectangleGeometry,
            CompositionStretch, CompositionSurfaceBrush, ContainerVisual, ShapeVisual,
            SpriteVisual, Vector2KeyFrameAnimation, Visual,
        },
    },
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    appearance::{Glass, Look, Material},
    gfx::{Gfx, LabelBrush},
};
use muelle_shell::{
    app_badges::Badge,
    icons::IconImage,
    system::animations_enabled,
    taskband::{Progress, ProgressState},
};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub light: bool,
    /// Native DWM blur, translucent alpha without a host backdrop, or opaque.
    glass: Glass,
    tint: Color,
    /// A neutral, static optical coating; no capture, shader or animation loop.
    lens: bool,
    /// Shared text-panel tint over the native blurred backdrop,
    /// with a denser frosted preset and a lighter clear/liquid coating.
    panel_tint: Color,
    /// Top of the light that falls on the glass, fading by the middle.
    sheen: u8,
    /// The rim's brightness at its corners and sides (see `GlassSurface`).
    rim: [u8; 4],
    separator: Color,
    shadow: Color,
    indicator: Color,
}

/// Curved-glass surface optics tuned per palette: a tight upper meniscus
/// catchlight, a crystal-clear quiet centre, subtle lower curvature depth,
/// and an opposing bottom internal reflection. Allocated only when a surface
/// is built; zero screen capture or per-frame shader cost.
const LENS_COATING_LIGHT: [(f32, Color); 6] = [
    (0.0, rgba(255, 255, 255, 108)),
    (0.14, rgba(255, 255, 255, 26)),
    (0.42, rgba(255, 255, 255, 0)),
    (0.76, rgba(16, 24, 38, 18)),
    (0.92, rgba(255, 255, 255, 28)),
    (1.0, rgba(255, 255, 255, 86)),
];

const LENS_COATING_DARK: [(f32, Color); 6] = [
    (0.0, rgba(235, 245, 255, 72)),
    (0.15, rgba(225, 238, 255, 14)),
    (0.44, rgba(225, 238, 255, 0)),
    (0.76, rgba(0, 4, 12, 34)),
    (0.92, rgba(215, 234, 255, 22)),
    (1.0, rgba(235, 246, 255, 60)),
];

/// Inner refractive bevel drawn just inside the outer specular rim for Liquid
/// Glass, giving rounded edges physical thickness without a screen capture.
const LENS_BEVEL_LIGHT: [(f32, Color); 5] = [
    (0.0, rgba(255, 255, 255, 118)),
    (0.28, rgba(255, 255, 255, 14)),
    (0.55, rgba(0, 0, 0, 0)),
    (0.80, rgba(12, 20, 34, 24)),
    (1.0, rgba(255, 255, 255, 84)),
];

const LENS_BEVEL_DARK: [(f32, Color); 5] = [
    (0.0, rgba(232, 244, 255, 86)),
    (0.28, rgba(220, 236, 255, 10)),
    (0.55, rgba(0, 0, 0, 0)),
    (0.80, rgba(0, 0, 0, 44)),
    (1.0, rgba(222, 238, 255, 64)),
];

fn lens_coating_stops(light: bool) -> &'static [(f32, Color)] {
    if light {
        &LENS_COATING_LIGHT
    } else {
        &LENS_COATING_DARK
    }
}

fn lens_bevel_stops(light: bool) -> &'static [(f32, Color)] {
    if light {
        &LENS_BEVEL_LIGHT
    } else {
        &LENS_BEVEL_DARK
    }
}

impl Theme {
    pub fn group_style(self) -> crate::gfx::GroupStyle {
        crate::gfx::GroupStyle {
            fill: self.tint,
            sheen: rgba(255, 255, 255, self.sheen),
            rim_top: rgba(255, 255, 255, self.rim[0]),
            rim_bottom: if self.light {
                rgba(0, 0, 0, 38)
            } else {
                rgba(255, 255, 255, self.rim[2])
            },
            slot: if self.light {
                rgba(0, 0, 0, 20)
            } else {
                rgba(255, 255, 255, 22)
            },
            ink: if self.light {
                rgba(20, 24, 30, 235)
            } else {
                rgba(245, 248, 252, 245)
            },
        }
    }
    /// With `Glass::Solid` (`Appearance::Auto` while Windows transparency is
    /// off or energy saver is on) the material is opaque. With
    /// `Glass::Translucent` (explicit themes without DWM host backdrop) it
    /// keeps its translucent finish without attaching a host backdrop brush.
    pub fn new(look: Look) -> Self {
        let Look {
            material,
            light,
            glass,
        } = look;
        let translucent = glass.is_translucent();
        let pick = |clear: Color, solid: Color| if translucent { clear } else { solid };
        let tint = match (material, light) {
            (Material::Standard, true) => pick(rgba(255, 255, 255, 46), rgba(226, 226, 228, 255)),
            (Material::Standard, false) => pick(rgba(28, 28, 30, 82), rgba(44, 44, 46, 255)),
            (Material::Frosted, true) => pick(rgba(250, 251, 253, 104), rgba(236, 238, 242, 255)),
            (Material::Frosted, false) => pick(rgba(34, 38, 46, 144), rgba(40, 44, 52, 255)),
            (Material::Clear, _) => pick(rgba(255, 255, 255, 14), rgba(38, 40, 46, 255)),
            (Material::LiquidGlass, true) => {
                pick(rgba(246, 250, 255, 24), rgba(230, 234, 240, 255))
            }
            (Material::LiquidGlass, false) => pick(rgba(18, 24, 34, 46), rgba(34, 40, 50, 255)),
        };
        let (sheen, rim) = match (material, light) {
            (Material::Standard, _) => (38, [150, 40, 30, 105]),
            (Material::Frosted, true) => (46, [190, 60, 50, 135]),
            (Material::Frosted, false) => (30, [115, 35, 28, 90]),
            // All the light is on the edge, like a lens.
            (Material::Clear, _) => (56, [235, 80, 60, 190]),
            (Material::LiquidGlass, _) if !translucent => (0, [100, 30, 25, 70]),
            (Material::LiquidGlass, true) => (64, [255, 68, 24, 235]),
            (Material::LiquidGlass, false) => (48, [245, 56, 20, 205]),
        };
        let panel_tint = match (material, light) {
            // A single translucent coating over the native blur. Do not add
            // another luminosity/tint layer: it makes these panels look solid.
            (Material::Standard, true) => pick(rgba(246, 246, 248, 140), tint),
            (Material::Standard, false) => pick(rgba(40, 40, 44, 128), tint),
            (Material::Frosted, true) => pick(rgba(246, 248, 252, 160), tint),
            (Material::Frosted, false) => pick(rgba(38, 42, 50, 148), tint),
            (Material::Clear, _) => pick(rgba(24, 24, 28, 112), tint),
            (Material::LiquidGlass, true) => pick(rgba(246, 250, 255, 124), tint),
            (Material::LiquidGlass, false) => pick(rgba(22, 28, 38, 114), tint),
        };
        Self {
            light,
            glass,
            tint,
            lens: material == Material::LiquidGlass && translucent,
            panel_tint,
            sheen,
            rim,
            separator: if light {
                rgba(0, 0, 0, 56)
            } else {
                rgba(255, 255, 255, 64)
            },
            shadow: if light {
                rgba(0, 0, 0, 56)
            } else {
                rgba(0, 0, 0, 96)
            },
            indicator: if light {
                rgba(0, 0, 0, 170)
            } else {
                rgba(255, 255, 255, 215)
            },
        }
    }

    /// The menu bar: the same material, a little denser so that the clock
    /// and the status items stay readable over any wallpaper.
    pub(crate) fn for_bar(look: Look) -> Self {
        let pick = |clear: Color, solid: Color| {
            if look.glass.is_translucent() {
                clear
            } else {
                solid
            }
        };
        let tint = match (look.material, look.light) {
            (Material::Standard, true) => pick(rgba(255, 255, 255, 110), rgba(236, 236, 238, 255)),
            (Material::Standard, false) => pick(rgba(24, 24, 26, 120), rgba(36, 36, 38, 255)),
            (Material::Frosted, true) => pick(rgba(250, 251, 253, 136), rgba(238, 240, 244, 255)),
            (Material::Frosted, false) => pick(rgba(28, 32, 40, 184), rgba(38, 42, 50, 255)),
            (Material::Clear, _) => pick(rgba(0, 0, 0, 38), rgba(30, 32, 38, 255)),
            (Material::LiquidGlass, true) => {
                pick(rgba(246, 250, 255, 102), rgba(236, 240, 246, 255))
            }
            (Material::LiquidGlass, false) => pick(rgba(20, 26, 36, 122), rgba(30, 36, 46, 255)),
        };
        Self {
            tint,
            ..Self::new(look)
        }
    }

    /// The bar in exactly the colour of the window under it: opaque and
    /// without coating, so the wallpaper cannot shade it unevenly.
    pub(crate) fn tinted(self, [r, g, b]: [u8; 3]) -> Self {
        Self {
            tint: rgba(r, g, b, 255),
            lens: false,
            ..self
        }
    }

    /// Deep dark obsidian surface matching the Dynamic Island pill, for the
    /// media and AI usage popups when `menu_bar_island_dark_popups` is enabled.
    pub(crate) fn for_island_dark(glass: Glass) -> Self {
        let tint = if glass.is_translucent() {
            rgba(7, 9, 13, 242)
        } else {
            rgba(10, 12, 17, 255)
        };
        Self {
            light: false,
            glass,
            tint,
            lens: false,
            panel_tint: tint,
            sheen: 0,
            rim: [52, 32, 24, 36],
            separator: rgba(255, 255, 255, 48),
            shadow: rgba(0, 0, 0, 112),
            indicator: rgba(255, 255, 255, 215),
        }
    }

    /// Brushes that fill a surface of this theme, bottom first: what is
    /// behind it (with glass), the tint, and an optional lens coating.
    pub(crate) fn fills(&self, gfx: &Gfx) -> Result<Vec<CompositionBrush>> {
        self.fills_on(gfx, DockEdge::Bottom)
    }

    fn fills_on(&self, gfx: &Gfx, edge: DockEdge) -> Result<Vec<CompositionBrush>> {
        let c = &gfx.compositor;
        // Leave room for GlassSurface's sheen too, so building it never grows
        // the buffer after adding the optional coating.
        let mut fills = Vec::with_capacity(4);
        if self.glass.has_backdrop() {
            fills.push(c.CreateHostBackdropBrush()?.cast()?);
        }
        fills.push(c.CreateColorBrushWithColor(self.tint)?.cast()?);
        if self.lens {
            let coating = c.CreateLinearGradientBrush()?;
            let (start, end) = reflection_axis(edge);
            coating.SetStartPoint(start)?;
            coating.SetEndPoint(end)?;
            let stops = coating.ColorStops()?;
            for &(at, color) in lens_coating_stops(self.light) {
                stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
            }
            fills.push(coating.cast()?);
        }
        Ok(fills)
    }

    /// Inside the frame around the icon a dragged app would join.
    fn merge_fill(&self) -> Color {
        if self.light {
            rgba(255, 255, 255, 120)
        } else {
            rgba(255, 255, 255, 46)
        }
    }

    pub(crate) fn popup_fill(&self) -> Color {
        self.panel_tint
    }

    pub(crate) fn popup_border(&self) -> Color {
        if self.light {
            rgba(0, 0, 0, 34)
        } else {
            rgba(255, 255, 255, self.rim[1].max(36))
        }
    }

    pub(crate) fn has_backdrop(&self) -> bool {
        self.glass.has_backdrop()
    }

    pub(crate) fn lens_coating(&self, gfx: &Gfx) -> Result<Option<CompositionBrush>> {
        if !self.lens {
            return Ok(None);
        }
        let c = &gfx.compositor;
        let coating = c.CreateLinearGradientBrush()?;
        let (start, end) = reflection_axis(DockEdge::Bottom);
        coating.SetStartPoint(start)?;
        coating.SetEndPoint(end)?;
        let stops = coating.ColorStops()?;
        for &(at, color) in lens_coating_stops(self.light) {
            stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
        }
        Ok(Some(coating.cast()?))
    }

    /// All custom popups share the owner's material and text-panel translucency.
    /// No second context-menu palette; Windows' solid fallback is preserved.
    pub(crate) fn for_popup_look(look: Look) -> Self {
        let theme = Self::new(look);
        Self {
            tint: theme.panel_tint,
            ..theme
        }
    }

    /// A fixed-size blurred panel using the owner's tint, coating and rim.
    pub fn panel(
        &self,
        gfx: &Gfx,
        size: Vector2,
        radius: f32,
        scale: f32,
    ) -> Result<ContainerVisual> {
        let stroke = scale.max(1.0);
        let panel = Self {
            tint: self.panel_tint,
            // Keep the native blur visible without a second milky coating.
            sheen: if self.lens { self.sheen } else { 0 },
            ..*self
        };
        let material = GlassSurface::build(gfx, panel, radius, stroke, DockEdge::Bottom, false)?;
        material.set_size(size, stroke)?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(size)?;
        root.Children()?.InsertAtTop(&material.glass)?;
        root.Children()?.InsertAtTop(&material.rim)?;
        Ok(root)
    }
}

/// The dock's loop animation: a gradient sweep the compositor runs while the dock is on screen.
/// The animations are created once and started or stopped as visibility and the Windows
/// animation setting change, so a hidden dock or a still panel costs nothing.
struct Shimmer {
    brush: CompositionLinearGradientBrush,
    start: Vector2KeyFrameAnimation,
    end: Vector2KeyFrameAnimation,
    running: Cell<bool>,
    /// The Dock Shimmer Effect setting; a disabled sweep never runs.
    enabled: Cell<bool>,
}

impl Shimmer {
    fn set_running(&self, run: bool) -> Result<()> {
        if run == self.running.get() {
            return Ok(());
        }
        if run {
            self.brush.StartAnimation(h!("StartPoint"), &self.start)?;
            self.brush.StartAnimation(h!("EndPoint"), &self.end)?;
        } else {
            self.brush.StopAnimation(h!("StartPoint"))?;
            self.brush.StopAnimation(h!("EndPoint"))?;
        }
        self.running.set(run);
        Ok(())
    }
}

/// The sweep's band, in relative coordinates. The shared core owns it so its tests run
/// off Windows.
fn shimmer_points(edge: DockEdge) -> (Vector2, Vector2, Vector2, Vector2) {
    let sweep = shimmer::sweep(edge);
    let [s0, e0, s1, e1] =
        [sweep.start.0, sweep.end.0, sweep.start.1, sweep.end.1].map(|[x, y]| v2(x, y));
    (s0, e0, s1, e1)
}

/// A hidden dock (fullscreen or slid off screen) has nothing to look at, so the sweep pauses
/// instead of animating off screen. The Windows animation setting is only read while a shimmer
/// exists.
fn apply_shimmer(glass: Option<&Shimmer>, visible: bool) -> Result<()> {
    let Some(glass) = glass else {
        return Ok(());
    };
    glass.set_running(glass.enabled.get() && shimmer::runs(animations_enabled(), visible))?;
    Ok(())
}

/// The material is shared so dock and preview panels follow the same theme
/// and opaque fallback when Windows transparency is disabled.
struct GlassSurface {
    glass: ContainerVisual,
    outline: CompositionRoundedRectangleGeometry,
    rim: ShapeVisual,
    rim_geometry: CompositionRoundedRectangleGeometry,
    bevel: Option<(CompositionRoundedRectangleGeometry, f32)>,
    /// Only the dock passes `shimmer: true`; panels and popups stay still.
    shimmer: Option<Shimmer>,
}

impl GlassSurface {
    fn set_size(&self, size: Vector2, stroke: f32) -> Result<()> {
        self.glass.SetSize(size)?;
        self.outline.SetSize(size)?;
        self.rim.SetSize(size)?;
        self.rim_geometry
            .SetSize(v2((size.X - stroke).max(0.0), (size.Y - stroke).max(0.0)))?;
        if let Some((bevel_geometry, inset)) = &self.bevel {
            bevel_geometry.SetSize(v2(
                (size.X - inset * 2.0).max(0.0),
                (size.Y - inset * 2.0).max(0.0),
            ))?;
        }
        Ok(())
    }

    fn build(
        gfx: &Gfx,
        theme: Theme,
        radius: f32,
        stroke: f32,
        edge: DockEdge,
        shimmer: bool,
    ) -> Result<Self> {
        let c = &gfx.compositor;
        let glass = c.CreateContainerVisual()?;
        let outline = c.CreateRoundedRectangleGeometry()?;
        outline.SetCornerRadius(v2(radius, radius))?;
        glass.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;

        let mut fills = theme.fills_on(gfx, edge)?;
        if theme.sheen > 0 {
            let sheen = c.CreateLinearGradientBrush()?;
            let (start, end) = reflection_axis(if theme.lens { edge } else { DockEdge::Bottom });
            sheen.SetStartPoint(start)?;
            sheen.SetEndPoint(end)?;
            let stops = sheen.ColorStops()?;
            stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(
                0.0,
                rgba(255, 255, 255, theme.sheen),
            )?)?;
            let falloff = if theme.lens { 0.12 } else { 0.55 };
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(falloff, rgba(255, 255, 255, 0))?,
            )?;
            fills.push(sheen.cast()?);
        }
        for brush in &fills {
            let fill = c.CreateSpriteVisual()?;
            fill.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            fill.SetBrush(brush)?;
            glass.Children()?.InsertAtTop(&fill)?;
        }

        // Subtle continuous shimmer that sweeps along the dock's long axis.
        // Kept very soft so it reads as living glass rather than a busy highlight.
        let shimmer = if shimmer && theme.sheen > 0 {
            let sweep = c.CreateSpriteVisual()?;
            sweep.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            let brush = c.CreateLinearGradientBrush()?;
            brush.SetInterpolationSpace(CompositionColorSpace::RgbLinear)?;
            // Start and end points place a soft band just outside the surface,
            // so the loop restart is invisible. The sweep follows the dock's
            // long axis, which the dock caller passes as `edge`.
            let (s0, e0, s1, e1) = shimmer_points(edge);
            // The resting position is the band just outside the surface: a stopped
            // shimmer leaves plain glass instead of a frozen highlight.
            brush.SetStartPoint(s0)?;
            brush.SetEndPoint(e0)?;
            let stops = brush.ColorStops()?;
            let peak = (theme.sheen as u16 * 22 / 64).min(36) as u8; // scale with sheen, soft cap
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(0.0, rgba(255, 255, 255, 0))?,
            )?;
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(0.38, rgba(255, 255, 255, 0))?,
            )?;
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(0.5, rgba(255, 255, 255, peak))?,
            )?;
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(0.62, rgba(255, 255, 255, 0))?,
            )?;
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(1.0, rgba(255, 255, 255, 0))?,
            )?;
            sweep.SetBrush(&brush)?;
            glass.Children()?.InsertAtTop(&sweep)?;

            const SHIMMER: TimeSpan = TimeSpan {
                Duration: 48_000_000, // 4.8 s — slow, elegant sweep
            };
            let start = c.CreateVector2KeyFrameAnimation()?;
            start.InsertKeyFrame(0.0, s0)?;
            start.InsertKeyFrame(1.0, s1)?;
            start.SetDuration(SHIMMER)?;
            start.SetIterationBehavior(AnimationIterationBehavior::Forever)?;

            let end = c.CreateVector2KeyFrameAnimation()?;
            end.InsertKeyFrame(0.0, e0)?;
            end.InsertKeyFrame(1.0, e1)?;
            end.SetDuration(SHIMMER)?;
            end.SetIterationBehavior(AnimationIterationBehavior::Forever)?;

            // Started by `Scene::apply` once the dock is actually on screen.
            Some(Shimmer {
                brush,
                start,
                end,
                running: Cell::new(false),
                enabled: Cell::new(true),
            })
        } else {
            None
        };

        let rim_brush = c.CreateLinearGradientBrush()?;
        rim_brush.SetStartPoint(v2(0.0, 0.0))?;
        rim_brush.SetEndPoint(v2(1.0, 1.0))?;
        rim_brush.SetInterpolationSpace(CompositionColorSpace::RgbLinear)?;
        let stops = rim_brush.ColorStops()?;
        for (at, alpha) in [0.0, 0.35, 0.65, 1.0].into_iter().zip(theme.rim) {
            stops.Append(
                &c.CreateColorGradientStopWithOffsetAndColor(at, rgba(255, 255, 255, alpha))?,
            )?;
        }
        let rim_geometry = c.CreateRoundedRectangleGeometry()?;
        rim_geometry.SetOffset(v2(stroke / 2.0, stroke / 2.0))?;
        rim_geometry.SetCornerRadius(v2(radius - stroke / 2.0, radius - stroke / 2.0))?;
        let rim_shape = c.CreateSpriteShapeWithGeometry(&rim_geometry)?;
        rim_shape.SetStrokeBrush(&rim_brush)?;
        rim_shape.SetStrokeThickness(stroke)?;
        let rim = c.CreateShapeVisual()?;
        let shapes = rim.Shapes()?;
        let bevel = if theme.lens {
            let bevel_stroke = (stroke * 1.75).max(1.5);
            let bevel_inset = stroke + bevel_stroke / 2.0;
            let bevel_radius = (radius - bevel_inset).max(0.0);
            let bevel_brush = c.CreateLinearGradientBrush()?;
            let (start, end) = reflection_axis(edge);
            bevel_brush.SetStartPoint(start)?;
            bevel_brush.SetEndPoint(end)?;
            bevel_brush.SetInterpolationSpace(CompositionColorSpace::RgbLinear)?;
            let bevel_stops = bevel_brush.ColorStops()?;
            for &(at, color) in lens_bevel_stops(theme.light) {
                bevel_stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
            }
            let bevel_geometry = c.CreateRoundedRectangleGeometry()?;
            bevel_geometry.SetOffset(v2(bevel_inset, bevel_inset))?;
            bevel_geometry.SetCornerRadius(v2(bevel_radius, bevel_radius))?;
            let bevel_shape = c.CreateSpriteShapeWithGeometry(&bevel_geometry)?;
            bevel_shape.SetStrokeBrush(&bevel_brush)?;
            bevel_shape.SetStrokeThickness(bevel_stroke)?;
            shapes.Append(&bevel_shape)?;
            Some((bevel_geometry, bevel_inset))
        } else {
            None
        };
        shapes.Append(&rim_shape)?;
        Ok(Self {
            glass,
            outline,
            rim,
            rim_geometry,
            bevel,
            shimmer,
        })
    }
}

/// Outline of the icon a dragged app would join in a group.
const MERGE_ACCENT: Color = rgba(80, 150, 255, 230);

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color {
        A: a,
        R: r,
        G: g,
        B: b,
    }
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

/// The highlight follows the dock's depth, even when its long axis is vertical.
fn reflection_axis(edge: DockEdge) -> (Vector2, Vector2) {
    match edge {
        DockEdge::Bottom => (v2(0.0, 0.0), v2(0.0, 1.0)),
        DockEdge::Left => (v2(1.0, 0.0), v2(0.0, 0.0)),
        DockEdge::Right => (v2(0.0, 0.0), v2(1.0, 0.0)),
    }
}

#[derive(Clone, Copy, Default)]
pub struct SlotContent<'a> {
    pub icon: Option<&'a CompositionSurfaceBrush>,
    pub label: Option<&'a LabelBrush>,
    pub running: bool,
    /// App icon shown in the corner of a minimized-window thumbnail.
    pub badge: Option<&'a CompositionSurfaceBrush>,
}

pub struct SceneInput<'a> {
    pub layout: &'a Layout,
    pub contents: &'a [SlotContent<'a>],
    pub theme: Theme,
    pub scale: f32,
    /// Where the resting dock sits in the visual window, and on which edge:
    /// every position the scene draws goes through it.
    pub frame: DockFrame,
    /// Shown above an icon dragged out of the dock.
    pub remove_label: Option<&'a LabelBrush>,
}

/// Diameter of the open-app indicator dot, in physical pixels.
pub(crate) fn indicator_size(scale: f32) -> f32 {
    (4.0 * scale).round()
}

/// Space between the open-app indicator dot and the outer edge of the dock glass.
fn indicator_edge_margin(scale: f32) -> f32 {
    (2.0 * scale).round()
}

/// Minimum screen-edge padding so the open-app dot sits cleanly inside the dock
/// glass with breathing room below icons, even in compact density or when a
/// crowded dock shrinks to fit the display.
pub(crate) fn indicator_gutter(scale: f32) -> f32 {
    3.0 * scale + indicator_size(scale) + indicator_edge_margin(scale)
}

/// Cross-axis position of the open-app dot in dock coordinates.
fn indicator_y(dock_height: f32, scale: f32) -> f32 {
    dock_height - indicator_size(scale) - indicator_edge_margin(scale)
}

/// App badge on a minimized-window thumbnail: side relative to the slot, and
/// how much of it lies inside the slot.
pub const BADGE_SIZE: f32 = 0.42;
pub const BADGE_INSIDE: f32 = 0.85;

/// A native attention request, deliberately without a fabricated unread count.
/// Its vector is allocated on first use and only transformed during animation.
pub(crate) struct AttentionBadge {
    pub(crate) visual: ShapeVisual,
    visible: bool,
}

impl AttentionBadge {
    pub(crate) fn new(gfx: &Gfx, theme: Theme) -> Result<Self> {
        let c = &gfx.compositor;
        let circle = c.CreateEllipseGeometry()?;
        circle.SetCenter(v2(0.5, 0.5))?;
        circle.SetRadius(v2(0.43, 0.43))?;
        let shape = c.CreateSpriteShapeWithGeometry(&circle)?;
        shape.SetFillBrush(&c.CreateColorBrushWithColor(if theme.light {
            rgba(255, 59, 48, 255)
        } else {
            rgba(255, 69, 58, 255)
        })?)?;
        shape.SetStrokeBrush(&c.CreateColorBrushWithColor(if theme.light {
            rgba(255, 255, 255, 245)
        } else {
            rgba(38, 38, 40, 245)
        })?)?;
        shape.SetStrokeThickness(0.12)?;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(1.0, 1.0))?;
        visual.Shapes()?.Append(&shape)?;
        visual.SetIsVisible(false)?;
        Ok(Self {
            visual,
            visible: false,
        })
    }

    pub(crate) fn set_visible(&mut self, visible: bool) -> Result<()> {
        if self.visible != visible {
            self.visual.SetIsVisible(visible)?;
            self.visible = visible;
        }
        Ok(())
    }

    pub(crate) fn place(&self, icon: Rect, scale: f32, opacity: f32, snap: bool) -> Result<()> {
        if !self.visible {
            return Ok(());
        }
        let rect = attention_rect(icon, scale);
        let fit = |value: f32| if snap { value.round() } else { value };
        self.visual
            .SetScale(Vector3::new(fit(rect.width), fit(rect.height), 1.0))?;
        self.visual.SetOffset(v3(fit(rect.x), fit(rect.y)))?;
        self.visual.SetOpacity(opacity)?;
        Ok(())
    }
}

/// Where an app's own overlay icon goes (issue #65): its unread count or
/// status, at the top right of the dock icon as a macOS badge, a little
/// past its corner so it reads as on top of the icon.
fn overlay_rect(icon: Rect) -> Rect {
    let side = icon.width.min(icon.height) * 0.42;
    Rect {
        x: icon.x + icon.width - side * 0.85,
        y: icon.y - side * 0.15,
        width: side,
        height: side,
    }
}

/// Where an app's progress bar goes: across the bottom of its icon, inside
/// it, as macOS draws a download's.
fn progress_rect(icon: Rect, scale: f32) -> Rect {
    let width = icon.width * 0.78;
    let height = (icon.height * 0.1)
        .clamp(3.0 * scale, 8.0 * scale)
        .min(icon.height * 0.2);
    Rect {
        x: icon.x + (icon.width - width) / 2.0,
        y: icon.y + icon.height * 0.92 - height,
        width,
        height,
    }
}

/// The colours of the taskbar's own progress bars: green while working,
/// yellow when paused, red on an error.
fn progress_color(state: ProgressState) -> Color {
    match state {
        ProgressState::Normal | ProgressState::Indeterminate => rgba(52, 199, 89, 255),
        ProgressState::Paused => rgba(255, 204, 0, 255),
        ProgressState::Error => rgba(255, 69, 58, 255),
    }
}

/// How long an indeterminate bar takes to fade out and back.
const BUSY_PULSE: TimeSpan = TimeSpan {
    Duration: 14_000_000,
};

/// An app's progress bar on its icon (see `overlays`): a dark track with a
/// coloured fill. An indeterminate bar is full and pulses; the compositor
/// runs that animation, so it costs the dock no frames.
struct ProgressBar {
    shown: Progress,
    visual: ContainerVisual,
    /// Rounds the bar's ends; sized with it.
    clip: CompositionRoundedRectangleGeometry,
    fill: SpriteVisual,
}

impl ProgressBar {
    fn new(gfx: &Gfx, progress: Progress) -> Result<Self> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        let clip = c.CreateRoundedRectangleGeometry()?;
        visual.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
        let track = c.CreateSpriteVisual()?;
        track.SetBrush(&c.CreateColorBrushWithColor(rgba(24, 24, 26, 175))?)?;
        track.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let fill = c.CreateSpriteVisual()?;
        let children = visual.Children()?;
        children.InsertAtTop(&track)?;
        children.InsertAtTop(&fill)?;
        let bar = Self {
            shown: progress,
            visual,
            clip,
            fill,
        };
        bar.paint(gfx, progress, None)?;
        Ok(bar)
    }

    /// Shows `progress`; a repeated value changes nothing.
    fn show(&mut self, gfx: &Gfx, progress: Progress) -> Result<()> {
        if progress != self.shown {
            self.paint(gfx, progress, Some(self.shown))?;
            self.shown = progress;
        }
        Ok(())
    }

    fn paint(&self, gfx: &Gfx, progress: Progress, before: Option<Progress>) -> Result<()> {
        let busy = progress.state == ProgressState::Indeterminate;
        if before.map(|before| before.state) != Some(progress.state) {
            let c = &gfx.compositor;
            self.fill
                .SetBrush(&c.CreateColorBrushWithColor(progress_color(progress.state))?)?;
            self.fill.StopAnimation(h!("Opacity"))?;
            self.fill.SetOpacity(1.0)?;
            if busy {
                let pulse = c.CreateScalarKeyFrameAnimation()?;
                pulse.InsertKeyFrame(0.0, 1.0)?;
                pulse.InsertKeyFrame(0.5, 0.35)?;
                pulse.InsertKeyFrame(1.0, 1.0)?;
                pulse.SetDuration(BUSY_PULSE)?;
                pulse.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                self.fill.StartAnimation(h!("Opacity"), &pulse)?;
            }
        }
        let done = if busy {
            1.0
        } else {
            progress.fraction.clamp(0.0, 1.0)
        };
        self.fill.SetRelativeSizeAdjustment(v2(done, 1.0))?;
        Ok(())
    }

    fn place(&self, icon: Rect, scale: f32, opacity: f32, snap: bool) -> Result<()> {
        let rect = progress_rect(icon, scale);
        let fit = |value: f32| if snap { value.round() } else { value };
        let size = v2(fit(rect.width), fit(rect.height));
        self.visual.SetOffset(v3(fit(rect.x), fit(rect.y)))?;
        self.visual.SetSize(size)?;
        self.clip.SetSize(size)?;
        self.clip.SetCornerRadius(v2(size.Y / 2.0, size.Y / 2.0))?;
        self.visual.SetOpacity(opacity)?;
        Ok(())
    }
}

fn attention_rect(icon: Rect, scale: f32) -> Rect {
    let side = (icon.width * 0.25)
        .clamp(8.0 * scale, 14.0 * scale)
        .min(icon.width.min(icon.height) * 0.45);
    let inset = scale.min((icon.width - side) / 2.0).max(0.0);
    Rect {
        x: icon.x + icon.width - side - inset,
        y: icon.y + inset,
        width: side,
        height: side,
    }
}

#[cfg(test)]
mod attention_tests {
    use super::*;
    use muelle_core::{
        layout::{Metrics, layout},
        magnify::{Magnifier, magnify},
    };

    #[test]
    fn attention_stays_inside_small_magnified_and_high_dpi_icons() {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            for width in [16.0, 32.0, 48.0, 96.0] {
                let icon = Rect {
                    x: 17.0,
                    y: -32.0,
                    width: width * scale,
                    height: width * scale,
                };
                let overlay = overlay_rect(icon);
                assert!(
                    overlay.width > 0.0 && overlay.x + overlay.width > icon.x + icon.width * 0.8
                );
                assert!(overlay.y <= icon.y && overlay.y + overlay.height > icon.y);
                let badge = attention_rect(icon, scale);
                assert!(badge.x >= icon.x && badge.y >= icon.y);
                assert!(badge.x + badge.width <= icon.x + icon.width);
                assert!(badge.y + badge.height <= icon.y + icon.height);
                assert!(badge.width > 0.0);
            }
        }
    }

    #[test]
    #[ignore = "Requires Windows desktop composition"]
    fn windows_app_badges_show_counts_and_dots_at_the_icons_corner() -> Result<()> {
        use muelle_shell::app_badges::Badge;
        use windows::Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let scale = 1.25;
        let layout = layout(
            &[ItemKind::Icon, ItemKind::Icon],
            &Metrics::DEFAULT.scaled(scale),
        );
        let contents = [SlotContent::default(); 2];
        let mut scene = Scene::build(
            &gfx,
            &SceneInput {
                layout: &layout,
                contents: &contents,
                theme: Theme::new(Look {
                    material: crate::appearance::Material::Standard,
                    light: true,
                    glass: Glass::Blurred,
                }),
                scale,
                frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
                remove_label: None,
            },
        )?;
        let visual = |scene: &Scene, index: usize| {
            scene.counts[index]
                .as_ref()
                .map(|(_, visual, aspect)| (visual.clone(), *aspect))
        };
        scene.set_counts(&gfx, [Some(Badge::Count(7)), Some(Badge::Dot)].into_iter())?;
        let (seven, round) = visual(&scene, 0).ok_or_else(|| anyhow::anyhow!("no count"))?;
        let (_, dot) = visual(&scene, 1).ok_or_else(|| anyhow::anyhow!("no dot"))?;
        // One digit and a dot are circles.
        assert!((round - 1.0).abs() < 0.01 && (dot - 1.0).abs() < 0.01);
        // The same badge keeps its visual; another count makes a new one,
        // wider for more digits.
        scene.set_counts(&gfx, [Some(Badge::Count(7)), Some(Badge::Dot)].into_iter())?;
        assert!(visual(&scene, 0).is_some_and(|(kept, _)| kept == seven));
        scene.set_counts(
            &gfx,
            [Some(Badge::Count(128)), Some(Badge::Dot)].into_iter(),
        )?;
        let (many, wide) = visual(&scene, 0).ok_or_else(|| anyhow::anyhow!("no count"))?;
        assert!(many != seven && wide > 1.3);
        let state = magnify(
            &layout,
            24.0 * scale,
            1.0,
            &Magnifier {
                range: 144.0 * scale,
                max_scale: 1.6,
            },
        );
        scene.apply(&Frame {
            state: &state,
            hovered: None,
            lifts: &[0.0, 0.0],
            drag: None,
            target: None,
            slide: 0.0,
            snap: true,
            visible: true,
        })?;
        // At the icon's top right, ending where an overlay would.
        let icon = state.rects[0];
        let corner = overlay_rect(icon);
        let (size, offset) = (many.Size()?, many.Offset()?);
        assert!(size.Y > 0.0 && size.X > size.Y);
        assert!((offset.X + size.X - (corner.x + corner.width)).abs() <= 1.0);
        assert!(offset.Y <= icon.y + 1.0);
        scene.set_counts(&gfx, [None, None].into_iter())?;
        assert!(scene.counts.iter().all(Option::is_none));
        Ok(())
    }

    #[test]
    #[ignore = "Requires Windows desktop composition"]
    fn native_app_overlays_keep_their_visual_follow_the_icon_and_go() -> Result<()> {
        use windows::Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let scale = 1.25;
        let layout = layout(
            &[ItemKind::Icon, ItemKind::Icon],
            &Metrics::DEFAULT.scaled(scale),
        );
        let contents = [SlotContent::default(); 2];
        let mut scene = Scene::build(
            &gfx,
            &SceneInput {
                layout: &layout,
                contents: &contents,
                theme: Theme::new(Look {
                    material: crate::appearance::Material::Standard,
                    light: true,
                    glass: Glass::Blurred,
                }),
                scale,
                frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
                remove_label: None,
            },
        )?;
        let root = scene.root.clone();
        // A red dot with an unread count, as Slack sends it.
        let image = Rc::new(IconImage {
            width: 16,
            height: 16,
            bgra: [60u8, 59, 255, 255].repeat(256),
        });
        scene.set_overlays(&gfx, [Some(image.clone()), None].into_iter())?;
        let visual = scene.overlays[0]
            .as_ref()
            .map(|(_, visual)| visual.clone())
            .ok_or_else(|| anyhow::anyhow!("missing overlay"))?;
        assert!(scene.overlays[1].is_none());
        // The same image again keeps its visual.
        scene.set_overlays(&gfx, [Some(image), None].into_iter())?;
        assert!(
            scene.overlays[0]
                .as_ref()
                .is_some_and(|(_, kept)| *kept == visual)
        );
        let state = magnify(
            &layout,
            24.0 * scale,
            1.0,
            &Magnifier {
                range: 144.0 * scale,
                max_scale: 1.6,
            },
        );
        scene.apply(&Frame {
            state: &state,
            hovered: None,
            lifts: &[0.0, 0.0],
            drag: None,
            target: None,
            slide: 0.0,
            snap: true,
            visible: true,
        })?;
        let icon = state.rects[0];
        assert!(visual.Size()?.X > 0.0);
        assert!(visual.Offset()?.X > icon.x);
        scene.set_overlays(&gfx, [None, None].into_iter())?;
        assert!(scene.overlays.iter().all(Option::is_none));
        assert!(scene.root == root);
        Ok(())
    }

    #[test]
    fn progress_bars_sit_inside_the_bottom_of_small_magnified_and_high_dpi_icons() {
        for (side, scale) in [(24.0, 1.0), (48.0, 1.0), (77.0, 1.6), (40.0, 2.5)] {
            let icon = Rect {
                x: 10.0,
                y: 5.0,
                width: side,
                height: side,
            };
            let bar = progress_rect(icon, scale);
            assert!(bar.x >= icon.x && bar.x + bar.width <= icon.x + icon.width);
            assert!(bar.y >= icon.y + icon.height / 2.0, "in the lower half");
            assert!(bar.y + bar.height <= icon.y + icon.height);
            assert!(bar.height >= 2.0 && bar.height <= 8.0 * scale);
            assert!(bar.width > bar.height * 4.0, "reads as a bar");
        }
    }

    #[test]
    fn open_app_indicators_keep_clear_of_icons_and_rim_in_compact_and_shrunk_docks() {
        use muelle_config::DockDensity;

        let densities = [
            DockDensity::Compact,
            DockDensity::Normal,
            DockDensity::Spacious,
        ];
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let dot_size = indicator_size(scale);
            let gutter = indicator_gutter(scale);
            let stroke = scale.max(1.0);
            for icon_size in [24.0_f32, 32.0, 45.0, 47.0, 48.0, 64.0, 96.0] {
                let mut heights = Vec::new();
                for density in densities {
                    let (gap, padding) = density.spacing();
                    for shrink in [1.0_f32, 0.72] {
                        let mut metrics = Metrics {
                            icon: icon_size,
                            gap,
                            padding,
                            ..Metrics::DEFAULT
                        }
                        .scaled(scale * shrink);
                        metrics.edge_padding = gutter;
                        let mut dock = layout(&[ItemKind::Icon; 3], &metrics);
                        dock.height = dock.height.round();
                        if shrink == 1.0 {
                            heights.push(dock.height);
                        }

                        let dot_v = indicator_y(dock.height, scale);
                        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                            let frame = DockFrame::new(edge, (100.0, 200.0), dock.height);
                            let slot = dock.slots[0].rect;
                            let icon = frame.rect(slot);
                            let dot = frame.rect(Rect {
                                x: slot.x + (slot.width - dot_size) / 2.0,
                                y: dot_v,
                                width: dot_size,
                                height: dot_size,
                            });
                            let plate = frame.rect(Rect {
                                x: 0.0,
                                y: 0.0,
                                width: dock.width.round(),
                                height: dock.height,
                            });

                            let (icon_to_dot, dot_to_outer) = match edge {
                                DockEdge::Bottom => (
                                    dot.y.round() - (icon.y.round() + icon.height.round()),
                                    (plate.y + plate.height) - (dot.y.round() + dot_size),
                                ),
                                DockEdge::Left => (
                                    icon.x.round() - (dot.x.round() + dot_size),
                                    dot.x.round() - plate.x,
                                ),
                                DockEdge::Right => (
                                    dot.x.round() - (icon.x.round() + icon.width.round()),
                                    (plate.x + plate.width) - (dot.x.round() + dot_size),
                                ),
                            };
                            assert!(
                                icon_to_dot >= (2.0 * scale).floor().max(2.0),
                                "dot crowded icon ({icon_to_dot}px) for {density:?} {edge:?} scale={scale} icon={icon_size} shrink={shrink}"
                            );
                            assert!(
                                dot_to_outer >= stroke,
                                "dot overlapped dock rim ({dot_to_outer}px < {stroke}px) for {density:?} {edge:?} scale={scale}"
                            );
                        }
                    }
                }
                assert!(
                    heights[0] < heights[1] && heights[1] < heights[2],
                    "compact should stay shorter than normal and spacious: {heights:?} (scale={scale}, icon={icon_size})"
                );
            }
        }
    }

    #[test]
    #[ignore = "Requires Windows desktop composition"]
    fn progress_bars_keep_their_visual_follow_the_icon_and_go() -> Result<()> {
        use muelle_shell::taskband::{Progress, ProgressState};
        use windows::Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let scale = 1.25;
        let layout = layout(
            &[ItemKind::Icon, ItemKind::Icon],
            &Metrics::DEFAULT.scaled(scale),
        );
        let contents = [SlotContent::default(); 2];
        let mut scene = Scene::build(
            &gfx,
            &SceneInput {
                layout: &layout,
                contents: &contents,
                theme: Theme::new(Look {
                    material: crate::appearance::Material::Standard,
                    light: true,
                    glass: Glass::Blurred,
                }),
                scale,
                frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
                remove_label: None,
            },
        )?;
        let downloading = Progress {
            state: ProgressState::Normal,
            fraction: 0.4,
        };
        scene.set_progress(&gfx, [Some(downloading), None].into_iter())?;
        let visual = scene.progress[0]
            .as_ref()
            .map(|bar| bar.visual.clone())
            .ok_or_else(|| anyhow::anyhow!("missing progress bar"))?;
        assert!(scene.progress[1].is_none());
        assert_eq!(
            scene.progress[0].as_ref().map(|bar| bar
                .fill
                .RelativeSizeAdjustment()
                .map(|size| size.X)
                .ok()),
            Some(Some(0.4))
        );
        // More done, then paused: the same visual, redrawn.
        let paused = Progress {
            state: ProgressState::Paused,
            fraction: 0.7,
        };
        scene.set_progress(&gfx, [Some(paused), None].into_iter())?;
        let bar = scene.progress[0]
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("progress bar dropped"))?;
        assert!(bar.visual == visual);
        assert_eq!(bar.shown, paused);
        assert_eq!(bar.fill.RelativeSizeAdjustment()?.X, 0.7);
        // An indeterminate bar is full.
        let busy = Progress {
            state: ProgressState::Indeterminate,
            fraction: 0.7,
        };
        scene.set_progress(&gfx, [Some(busy), None].into_iter())?;
        assert_eq!(
            scene.progress[0].as_ref().map(|bar| bar
                .fill
                .RelativeSizeAdjustment()
                .map(|size| size.X)
                .ok()),
            Some(Some(1.0))
        );
        let state = magnify(
            &layout,
            24.0 * scale,
            1.0,
            &Magnifier {
                range: 144.0 * scale,
                max_scale: 1.6,
            },
        );
        scene.apply(&Frame {
            state: &state,
            hovered: None,
            lifts: &[0.0, 0.0],
            drag: None,
            target: None,
            slide: 0.0,
            snap: true,
            visible: true,
        })?;
        let icon = state.rects[0];
        assert!(visual.Size()?.X > 0.0 && visual.Size()?.X < icon.width);
        assert!(visual.Offset()?.X > icon.x);
        assert_eq!(visual.Opacity()?, 1.0);
        scene.set_progress(&gfx, [None, None].into_iter())?;
        assert!(scene.progress.iter().all(Option::is_none));
        Ok(())
    }

    #[test]
    #[ignore = "Requires Windows desktop composition; creates no visible window"]
    fn native_attention_badges_reuse_visuals_follow_drag_and_hide_without_rebuilding() -> Result<()>
    {
        use windows::Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (material, light) in crate::appearance::Material::ALL
                .into_iter()
                .flat_map(|material| [(material, false), (material, true)])
            {
                let layout = layout(
                    &[ItemKind::Icon, ItemKind::Icon],
                    &Metrics::DEFAULT.scaled(scale),
                );
                let contents = [SlotContent::default(); 2];
                let mut scene = Scene::build(
                    &gfx,
                    &SceneInput {
                        layout: &layout,
                        contents: &contents,
                        theme: Theme::new(Look {
                            material,
                            light,
                            glass: Glass::Blurred,
                        }),
                        scale,
                        frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
                        remove_label: None,
                    },
                )?;
                let root = scene.root.clone();
                scene.set_attention(&gfx, [true, false].into_iter())?;
                let visual = scene.attention[0]
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("missing badge"))?
                    .visual
                    .clone();
                scene.set_attention(&gfx, [true, false].into_iter())?;
                assert!(
                    scene.attention[0]
                        .as_ref()
                        .is_some_and(|badge| badge.visual == visual)
                );
                assert!(scene.attention[1].is_none());
                let state = magnify(
                    &layout,
                    24.0 * scale,
                    1.0,
                    &Magnifier {
                        range: 144.0 * scale,
                        max_scale: 1.6,
                    },
                );
                scene.apply(&Frame {
                    state: &state,
                    hovered: None,
                    lifts: &[8.0 * scale, 0.0],
                    drag: Some(Drag {
                        index: 0,
                        center: (80.0 * scale, 20.0 * scale),
                        removing: false,
                        ghost: false,
                    }),
                    target: None,
                    slide: 0.0,
                    snap: false,
                    visible: true,
                })?;
                assert!(visual.IsVisible()?);
                assert!(visual.Scale()?.X > 0.0);
                scene.set_attention(&gfx, [false, false].into_iter())?;
                assert!(!visual.IsVisible()?);
                assert!(scene.root == root);
            }
        }
        Ok(())
    }
}

/// An icon following the cursor while it is dragged.
#[derive(Clone, Copy)]
pub struct Drag {
    pub index: usize,
    /// Icon center in dock coordinates (along, across the dock).
    pub center: (f32, f32),
    /// Released here, the icon would leave the dock.
    pub removing: bool,
    /// Taken out of a group: a window of its own follows the pointer (see
    /// `group_view::DragGhost`), and the slot only shows, faded, where the
    /// app will land.
    pub ghost: bool,
}

/// Everything that changes from one frame to the next.
pub struct Frame<'a> {
    pub state: &'a Magnified,
    pub hovered: Option<usize>,
    pub lifts: &'a [f32],
    pub drag: Option<Drag>,
    /// The icon the dragged app would join in a group if released now.
    pub target: Option<usize>,
    /// How far the whole dock has slid toward the screen edge (auto-hide),
    /// in pixels.
    pub slide: f32,
    /// Align to whole pixels; only at rest, where sharpness matters.
    pub snap: bool,
    /// Whether the dock window is actually on screen: false while a fullscreen app hides it
    /// and once it has slid fully away, so the shimmer loop stops in both cases.
    pub visible: bool,
}

struct Label {
    visual: SpriteVisual,
    width: f32,
    height: f32,
}

impl Label {
    fn new(c: &windows::UI::Composition::Compositor, brush: &LabelBrush) -> Result<Self> {
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(v2(brush.width, brush.height))?;
        visual.SetBrush(&brush.brush)?;
        visual.SetIsVisible(false)?;
        Ok(Self {
            visual,
            width: brush.width,
            height: brush.height,
        })
    }
}

pub struct Scene {
    pub root: ContainerVisual,
    frame: DockFrame,
    height: f32,
    stroke: f32,
    label_gap: f32,
    indicator_size: f32,
    indicator_y: f32,
    frames: [Visual; 3],
    outline: CompositionRoundedRectangleGeometry,
    rim_geometry: CompositionRoundedRectangleGeometry,
    bevel: Option<(CompositionRoundedRectangleGeometry, f32)>,
    content: ContainerVisual,
    /// Frame drawn around the icon a dragged app would join.
    merge: ShapeVisual,
    merge_geometry: CompositionRoundedRectangleGeometry,
    merge_stroke: f32,
    /// The slot brought to the front for the current drag, so it passes
    /// over the icons it is dropped on.
    raised: Cell<Option<usize>>,
    slots: Vec<SpriteVisual>,
    badges: Vec<Option<SpriteVisual>>,
    attention: Vec<Option<AttentionBadge>>,
    /// Each app's own overlay icon, from its taskbar button, and the image
    /// it shows (see `overlays`).
    overlays: Vec<Option<(Rc<IconImage>, SpriteVisual)>>,
    /// Each app's notification badge (issue #74): what it shows, its visual
    /// and its width for its height.
    counts: Vec<Option<(Badge, SpriteVisual, f32)>>,
    /// Each app's progress bar, from its taskbar button.
    progress: Vec<Option<ProgressBar>>,
    attention_theme: Theme,
    scale: f32,
    indicators: Vec<Option<ShapeVisual>>,
    labels: Vec<Option<Label>>,
    remove_label: Option<Label>,
    /// The dock glass's looping sweep; stopped whenever the dock is hidden or Windows
    /// animations are off.
    shimmer: Option<Shimmer>,
}

impl Scene {
    /// Turns the dock shimmer on or off (the Dock Shimmer Effect setting). It takes effect on
    /// the next `apply` or `set_shimmer_visible`.
    pub fn set_shimmer_enabled(&self, enabled: bool) {
        if let Some(glass) = &self.shimmer {
            glass.enabled.set(enabled);
        }
    }

    /// Starts or stops the dock shimmer right away, for transitions that only move windows
    /// (fullscreen hide and reveal) and may not draw another frame on an idle dock.
    pub fn set_shimmer_visible(&self, visible: bool) -> Result<()> {
        apply_shimmer(self.shimmer.as_ref(), visible)
    }

    /// Where the slot is drawn now, along the dock, in dock coordinates.
    pub fn slot_along(&self, index: usize) -> Option<f32> {
        let offset = self.slots.get(index)?.Offset().ok()?;
        let size = self.slots.get(index)?.Size().ok()?;
        // The box's top-left maps from a different dock corner on each edge;
        // its centre maps from its centre on all of them.
        let (along, _) = self
            .frame
            .to_dock(offset.X + size.X / 2.0, offset.Y + size.Y / 2.0);
        let length = if self.frame.edge.is_vertical() {
            size.Y
        } else {
            size.X
        };
        Some(along - length / 2.0)
    }

    pub fn build(gfx: &Gfx, input: &SceneInput<'_>) -> Result<Self> {
        let c = &gfx.compositor;
        let SceneInput {
            layout,
            theme,
            scale,
            frame,
            ..
        } = *input;
        let radius = layout.height * 0.36;

        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let layers = root.Children()?;

        let shadow = c.CreateDropShadow()?;
        let mask = c.CreateNineGridBrush()?;
        mask.SetSource(&gfx.rounded_mask(radius)?)?;
        mask.SetInsets(radius.ceil() + 1.0)?;
        shadow.SetMask(&mask)?;
        shadow.SetBlurRadius(22.0 * scale)?;
        shadow.SetOffset(v3(0.0, 8.0 * scale))?;
        shadow.SetColor(theme.shadow)?;
        let shadow_host = c.CreateSpriteVisual()?;
        shadow_host.SetShadow(&shadow)?;
        layers.InsertAtTop(&shadow_host)?;

        let stroke = scale.max(1.0);
        let GlassSurface {
            glass,
            outline,
            rim,
            rim_geometry,
            bevel,
            shimmer,
        } = GlassSurface::build(gfx, theme, radius, stroke, frame.edge, true)?;
        layers.InsertAtTop(&glass)?;
        layers.InsertAtTop(&rim)?;

        // Children are placed in window coordinates through `frame`.
        let content = c.CreateContainerVisual()?;
        let children = content.Children()?;
        let indicator_size = indicator_size(scale);
        let dot = c.CreateEllipseGeometry()?;
        dot.SetCenter(v2(indicator_size / 2.0, indicator_size / 2.0))?;
        dot.SetRadius(v2(indicator_size / 2.0, indicator_size / 2.0))?;
        let dot_brush = c.CreateColorBrushWithColor(theme.indicator)?;

        // Below the icons: it frames the one under the dragged app.
        let merge_stroke = (2.0 * scale).max(1.0);
        let merge_geometry = c.CreateRoundedRectangleGeometry()?;
        merge_geometry.SetOffset(v2(merge_stroke / 2.0, merge_stroke / 2.0))?;
        let merge_shape = c.CreateSpriteShapeWithGeometry(&merge_geometry)?;
        merge_shape.SetFillBrush(&c.CreateColorBrushWithColor(theme.merge_fill())?)?;
        merge_shape.SetStrokeBrush(&c.CreateColorBrushWithColor(MERGE_ACCENT)?)?;
        merge_shape.SetStrokeThickness(merge_stroke)?;
        let merge = c.CreateShapeVisual()?;
        merge.Shapes()?.Append(&merge_shape)?;
        merge.SetIsVisible(false)?;
        children.InsertAtTop(&merge)?;

        let mut slots = Vec::with_capacity(layout.slots.len());
        let mut badges = Vec::with_capacity(layout.slots.len());
        let mut indicators = Vec::with_capacity(layout.slots.len());
        let mut labels = Vec::with_capacity(layout.slots.len());
        for (slot, item) in layout.slots.iter().zip(input.contents) {
            let visual = c.CreateSpriteVisual()?;
            match (slot.kind, item.icon) {
                (ItemKind::Separator, _) => {
                    visual.SetBrush(&c.CreateColorBrushWithColor(theme.separator)?)?;
                }
                (ItemKind::Icon, Some(icon)) => visual.SetBrush(icon)?,
                (ItemKind::Icon, None) => {}
            }
            children.InsertAtTop(&visual)?;
            slots.push(visual);
            badges.push(match item.badge {
                Some(brush) => {
                    let badge = c.CreateSpriteVisual()?;
                    badge.SetBrush(brush)?;
                    children.InsertAtTop(&badge)?;
                    Some(badge)
                }
                None => None,
            });

            indicators.push(if item.running {
                let shape = c.CreateSpriteShapeWithGeometry(&dot)?;
                shape.SetFillBrush(&dot_brush)?;
                let visual = c.CreateShapeVisual()?;
                visual.SetSize(v2(indicator_size, indicator_size))?;
                visual.Shapes()?.Append(&shape)?;
                children.InsertAtTop(&visual)?;
                Some(visual)
            } else {
                None
            });

            labels.push(item.label.map(|label| Label::new(c, label)).transpose()?);
        }

        let remove_label = input
            .remove_label
            .map(|label| Label::new(c, label))
            .transpose()?;
        for label in labels.iter().flatten().chain(&remove_label) {
            children.InsertAtTop(&label.visual)?;
        }
        layers.InsertAtTop(&content)?;

        Ok(Self {
            root,
            frame,
            height: layout.height,
            stroke,
            label_gap: 8.0 * scale,
            indicator_size,
            indicator_y: indicator_y(layout.height, scale),
            frames: [shadow_host.cast()?, glass.cast()?, rim.cast()?],
            outline,
            rim_geometry,
            bevel,
            content,
            merge,
            merge_geometry,
            merge_stroke,
            raised: Cell::new(None),
            slots,
            badges,
            attention: (0..layout.slots.len()).map(|_| None).collect(),
            overlays: (0..layout.slots.len()).map(|_| None).collect(),
            counts: (0..layout.slots.len()).map(|_| None).collect(),
            progress: (0..layout.slots.len()).map(|_| None).collect(),
            attention_theme: theme,
            scale,
            indicators,
            labels,
            remove_label,
            shimmer,
        })
    }

    /// Changes only badge visuals: notifications never rebuild the layout or
    /// close an open window picker. Repeated events reuse the same visual.
    /// Shows each app's own overlay icon, as its taskbar button would. Only
    /// these visuals change; an unchanged image keeps its visual.
    pub fn set_overlays(
        &mut self,
        gfx: &Gfx,
        images: impl Iterator<Item = Option<Rc<IconImage>>>,
    ) -> Result<()> {
        for (slot, image) in self.overlays.iter_mut().zip(images) {
            let same = match (slot.as_ref(), image.as_ref()) {
                (Some((old, _)), Some(new)) => Rc::ptr_eq(old, new),
                (None, None) => true,
                _ => false,
            };
            if same {
                continue;
            }
            if let Some((_, visual)) = slot.take() {
                self.content.Children()?.Remove(&visual)?;
            }
            if let Some(image) = image {
                let c = &gfx.compositor;
                let brush = c.CreateSurfaceBrushWithSurface(&gfx.image_surface(&image)?)?;
                brush.SetStretch(CompositionStretch::Uniform)?;
                let visual = c.CreateSpriteVisual()?;
                visual.SetBrush(&brush)?;
                self.content.Children()?.InsertAtTop(&visual)?;
                *slot = Some((image, visual));
            }
        }
        Ok(())
    }

    /// Each slot's notification badge, if any (issue #74). A visual is made
    /// only when what it shows changes.
    pub fn set_counts(
        &mut self,
        gfx: &Gfx,
        badges: impl Iterator<Item = Option<Badge>>,
    ) -> Result<()> {
        for (slot, badge) in self.counts.iter_mut().zip(badges) {
            if slot.as_ref().map(|(shown, _, _)| *shown) == badge {
                continue;
            }
            if let Some((_, visual, _)) = slot.take() {
                self.content.Children()?.Remove(&visual)?;
            }
            if let Some(badge) = badge {
                let drawn = gfx.badge_brush(&badge.text(), self.attention_theme.light)?;
                drawn.brush.SetStretch(CompositionStretch::Fill)?;
                let visual = gfx.compositor.CreateSpriteVisual()?;
                visual.SetBrush(&drawn.brush)?;
                self.content.Children()?.InsertAtTop(&visual)?;
                *slot = Some((badge, visual, drawn.width / drawn.height));
            }
        }
        Ok(())
    }

    /// How much of an icon `side` pixels wide slot `index`'s notification
    /// badge covers at its top-right corner (an overlay, a count or the
    /// attention dot), as fractions of the icon: from its right edge, and
    /// from its top. A minimized window's thumbnail leaves that corner free:
    /// DWM draws it above everything the dock draws (issue #219).
    pub fn top_badge(&self, index: usize, side: f32) -> Option<(f32, f32)> {
        if side <= 0.0 {
            return None;
        }
        let icon = Rect {
            x: 0.0,
            y: 0.0,
            width: side,
            height: side,
        };
        let count = self.counts.get(index)?.as_ref().map(|(_, _, aspect)| {
            let corner = overlay_rect(icon);
            let wide = corner.height * aspect;
            Rect {
                x: corner.x + corner.width - wide,
                width: wide,
                ..corner
            }
        });
        let badges = [
            self.overlays
                .get(index)
                .and_then(Option::as_ref)
                .map(|_| overlay_rect(icon)),
            count,
            self.attention
                .get(index)
                .and_then(Option::as_ref)
                .filter(|badge| badge.visible)
                .map(|_| attention_rect(icon, self.scale)),
        ];
        badges.into_iter().flatten().fold(None, |covered, badge| {
            let (width, height) = covered.unwrap_or((0.0, 0.0));
            Some((
                ((side - badge.x) / side).clamp(width, 1.0),
                ((badge.y + badge.height) / side).clamp(height, 1.0),
            ))
        })
    }

    /// Each slot's progress bar, if any. A bar keeps its visual while it
    /// shows; only what changed is redrawn.
    pub fn set_progress(
        &mut self,
        gfx: &Gfx,
        bars: impl Iterator<Item = Option<Progress>>,
    ) -> Result<()> {
        for (slot, progress) in self.progress.iter_mut().zip(bars) {
            match (slot.as_mut(), progress) {
                (Some(bar), Some(progress)) => bar.show(gfx, progress)?,
                (None, Some(progress)) => {
                    let bar = ProgressBar::new(gfx, progress)?;
                    // Hidden until the next frame places it.
                    bar.visual.SetOpacity(0.0)?;
                    self.content.Children()?.InsertAtTop(&bar.visual)?;
                    *slot = Some(bar);
                }
                (Some(_), None) => {
                    if let Some(bar) = slot.take() {
                        self.content.Children()?.Remove(&bar.visual)?;
                    }
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    pub fn set_attention(&mut self, gfx: &Gfx, pending: impl Iterator<Item = bool>) -> Result<()> {
        for (notice, on) in self.attention.iter_mut().zip(pending) {
            if on && notice.is_none() {
                let badge = AttentionBadge::new(gfx, self.attention_theme)?;
                self.content.Children()?.InsertAtTop(&badge.visual)?;
                *notice = Some(badge);
            }
            if let Some(badge) = notice {
                badge.set_visible(on)?;
            }
        }
        Ok(())
    }

    /// - `lifts`: how far each slot rises above its resting position (bounce).
    /// - `snap`: whether to align to pixels. Used at rest for sharpness; fractional
    ///   positions are retained during movement for smooth animation.
    /// - `visible`: whether the dock is on screen; a hidden dock stops the shimmer.
    pub fn apply(&self, frame: &Frame<'_>) -> Result<()> {
        let Frame {
            state,
            hovered,
            lifts,
            drag,
            target,
            slide,
            snap,
            visible,
        } = *frame;
        let fit = |value: f32| if snap { value.round() } else { value };
        let place = |rect: Rect| self.frame.rect(rect);
        let (slide_x, slide_y) = self.frame.outward(slide);
        self.root.SetOffset(v3(slide_x, slide_y))?;
        apply_shimmer(self.shimmer.as_ref(), visible)?;
        self.raise(drag.map(|drag| drag.index))?;
        self.place_merge(target.and_then(|index| {
            Some((
                *state.rects.get(index)?,
                lifts.get(index).copied().unwrap_or(0.0),
            ))
        }))?;

        let plate = place(Rect {
            x: fit(state.left),
            y: 0.0,
            width: fit(state.right - state.left),
            height: self.height,
        });
        let size = v2(plate.width, plate.height);
        let offset = v3(plate.x, plate.y);
        for frame in &self.frames {
            frame.SetSize(size)?;
            frame.SetOffset(offset)?;
        }
        self.outline.SetSize(size)?;
        self.rim_geometry
            .SetSize(v2(size.X - self.stroke, size.Y - self.stroke))?;
        if let Some((bevel_geometry, inset)) = &self.bevel {
            bevel_geometry.SetSize(v2(
                (size.X - inset * 2.0).max(0.0),
                (size.Y - inset * 2.0).max(0.0),
            ))?;
        }

        for (index, rect) in state.rects.iter().enumerate() {
            let Rect {
                x,
                y,
                width,
                height,
            } = *rect;
            let dragged = drag.filter(|drag| drag.index == index);
            let (x, y) = match dragged.filter(|drag| !drag.ghost) {
                Some(drag) => (drag.center.0 - width / 2.0, drag.center.1 - height / 2.0),
                None => (x, y - lifts.get(index).copied().unwrap_or(0.0)),
            };
            // In dock coordinates up to here; from here on, in the window.
            let dot = place(Rect {
                x: x + (width - self.indicator_size) / 2.0,
                y: self.indicator_y,
                width: self.indicator_size,
                height: self.indicator_size,
            });
            let Rect {
                x,
                y,
                width,
                height,
            } = place(Rect {
                x,
                y,
                width,
                height,
            });

            if let Some(visual) = self.slots.get(index) {
                visual.SetOffset(v3(fit(x), fit(y)))?;
                visual.SetSize(v2(fit(width), fit(height)))?;
                let opacity = match dragged {
                    Some(drag) if drag.removing => 0.55,
                    Some(drag) if drag.ghost => 0.35,
                    _ => 1.0,
                };
                visual.SetOpacity(opacity)?;
            }
            if let Some(Some(badge)) = self.badges.get(index) {
                let side = width * BADGE_SIZE;
                badge.SetSize(v2(fit(side), fit(side)))?;
                badge.SetOffset(v3(
                    fit(x + width - side * BADGE_INSIDE),
                    fit(y + height - side * BADGE_INSIDE),
                ))?;
            }
            if let Some(Some((_, overlay))) = self.overlays.get(index) {
                let badge = overlay_rect(Rect {
                    x,
                    y,
                    width,
                    height,
                });
                overlay.SetSize(v2(fit(badge.width), fit(badge.height)))?;
                overlay.SetOffset(v3(fit(badge.x), fit(badge.y)))?;
                overlay.SetOpacity(if dragged.is_some_and(|drag| drag.ghost) {
                    0.35
                } else if dragged.is_some_and(|drag| drag.removing) {
                    0.55
                } else {
                    1.0
                })?;
            }
            if let Some(Some((_, count, aspect))) = self.counts.get(index) {
                // Where an overlay would go, as tall; a longer count grows
                // to the left from the same right edge.
                let corner = overlay_rect(Rect {
                    x,
                    y,
                    width,
                    height,
                });
                let wide = corner.height * aspect;
                count.SetSize(v2(fit(wide), fit(corner.height)))?;
                count.SetOffset(v3(fit(corner.x + corner.width - wide), fit(corner.y)))?;
                count.SetOpacity(if dragged.is_some_and(|drag| drag.ghost) {
                    0.35
                } else if dragged.is_some_and(|drag| drag.removing) {
                    0.55
                } else {
                    1.0
                })?;
            }
            if let Some(Some(bar)) = self.progress.get(index) {
                bar.place(
                    Rect {
                        x,
                        y,
                        width,
                        height,
                    },
                    self.scale,
                    if dragged.is_some_and(|drag| drag.ghost) {
                        0.35
                    } else if dragged.is_some_and(|drag| drag.removing) {
                        0.55
                    } else {
                        1.0
                    },
                    snap,
                )?;
            }
            if let Some(Some(notice)) = self.attention.get(index) {
                notice.place(
                    Rect {
                        x,
                        y,
                        width,
                        height,
                    },
                    self.scale,
                    if dragged.is_some_and(|drag| drag.ghost) {
                        0.35
                    } else if dragged.is_some_and(|drag| drag.removing) {
                        0.55
                    } else {
                        1.0
                    },
                    snap,
                )?;
            }
            if let Some(Some(indicator)) = self.indicators.get(index) {
                indicator.SetIsVisible(dragged.is_none())?;
                indicator.SetOffset(v3(fit(dot.x), fit(dot.y)))?;
            }
            if let Some(Some(label)) = self.labels.get(index) {
                let shown = hovered == Some(index) && drag.is_none();
                label.visual.SetIsVisible(shown)?;
                if shown {
                    self.place_label(
                        label,
                        Rect {
                            x,
                            y,
                            width,
                            height,
                        },
                    )?;
                }
            }
            if let (Some(label), Some(drag)) = (&self.remove_label, dragged) {
                label.visual.SetIsVisible(drag.removing)?;
                if drag.removing {
                    self.place_label(
                        label,
                        Rect {
                            x,
                            y,
                            width,
                            height,
                        },
                    )?;
                }
            }
        }
        if drag.is_none()
            && let Some(label) = &self.remove_label
        {
            label.visual.SetIsVisible(false)?;
        }
        Ok(())
    }

    /// Brings the dragged slot above the others, once per drag (the scene
    /// is rebuilt whenever the order changes).
    fn raise(&self, index: Option<usize>) -> Result<()> {
        if index.is_none() || self.raised.get() == index {
            return Ok(());
        }
        if let Some(visual) = index.and_then(|index| self.slots.get(index)) {
            let children = self.content.Children()?;
            children.Remove(visual)?;
            children.InsertAtTop(visual)?;
            if let Some(Some(badge)) = index.and_then(|index| self.badges.get(index)) {
                children.Remove(badge)?;
                children.InsertAtTop(badge)?;
            }
            if let Some(Some(badge)) = index.and_then(|index| self.attention.get(index)) {
                children.Remove(&badge.visual)?;
                children.InsertAtTop(&badge.visual)?;
            }
            if let Some(Some((_, overlay))) = index.and_then(|index| self.overlays.get(index)) {
                children.Remove(overlay)?;
                children.InsertAtTop(overlay)?;
            }
            if let Some(Some((_, count, _))) = index.and_then(|index| self.counts.get(index)) {
                children.Remove(count)?;
                children.InsertAtTop(count)?;
            }
            if let Some(Some(bar)) = index.and_then(|index| self.progress.get(index)) {
                children.Remove(&bar.visual)?;
                children.InsertAtTop(&bar.visual)?;
            }
        }
        self.raised.set(index);
        Ok(())
    }

    /// Frames `target` (its rectangle and how far it is lifted), or hides
    /// the frame.
    fn place_merge(&self, target: Option<(Rect, f32)>) -> Result<()> {
        let Some((rect, lift)) = target else {
            self.merge.SetIsVisible(false)?;
            return Ok(());
        };
        let rect = self.frame.rect(Rect {
            y: rect.y - lift,
            ..rect
        });
        let pad = (rect.width * 0.1).round();
        let size = v2(rect.width + 2.0 * pad, rect.height + 2.0 * pad);
        self.merge.SetOffset(v3(rect.x - pad, rect.y - pad))?;
        self.merge.SetSize(size)?;
        self.merge_geometry
            .SetSize(v2(size.X - self.merge_stroke, size.Y - self.merge_stroke))?;
        let radius = size.X * 0.26;
        self.merge_geometry.SetCornerRadius(v2(radius, radius))?;
        self.merge.SetIsVisible(true)?;
        Ok(())
    }

    /// Beside the icon, on the side away from the screen edge: above it on
    /// a bottom dock, to its right on a left dock, to its left on a right one.
    fn place_label(&self, label: &Label, icon: Rect) -> Result<()> {
        let Rect {
            x,
            y,
            width,
            height,
        } = icon;
        let middle = y + (height - label.height) / 2.0;
        let (left, top) = match self.frame.edge {
            DockEdge::Bottom => (
                x + (width - label.width) / 2.0,
                y - self.label_gap - label.height,
            ),
            DockEdge::Left => (x + width + self.label_gap, middle),
            DockEdge::Right => (x - self.label_gap - label.width, middle),
        };
        label.visual.SetOffset(v3(left.round(), top.round()))?;
        Ok(())
    }
}
