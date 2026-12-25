//! A piece of glass: its fill, bevel and rim, and the shimmer of the dock.

use super::{theme::lens_bevel_stops, *};

/// The dock's loop animation: a gradient sweep the compositor runs while the dock is on screen.
/// The animations are created once and started or stopped as visibility and the Windows
/// animation setting change, so a hidden dock or a still panel costs nothing.
pub(super) struct Shimmer {
    pub(super) brush: CompositionLinearGradientBrush,
    start: Vector2KeyFrameAnimation,
    end: Vector2KeyFrameAnimation,
    pub(super) running: Cell<bool>,
    /// The Dock Shimmer Effect setting; a disabled sweep never runs.
    pub(super) enabled: Cell<bool>,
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
pub(super) fn apply_shimmer(glass: Option<&Shimmer>, visible: bool) -> Result<()> {
    let Some(glass) = glass else {
        return Ok(());
    };
    glass.set_running(glass.enabled.get() && shimmer::runs(animations_enabled(), visible))?;
    Ok(())
}

/// The material is shared so dock and preview panels follow the same theme
/// and opaque fallback when Windows transparency is disabled.
pub(super) struct GlassSurface {
    pub(super) glass: ContainerVisual,
    pub(super) outline: CompositionRoundedRectangleGeometry,
    pub(super) rim: ShapeVisual,
    pub(super) rim_geometry: CompositionRoundedRectangleGeometry,
    pub(super) bevel: Option<(CompositionRoundedRectangleGeometry, f32)>,
    /// Only the dock passes `shimmer: true`; panels and popups stay still.
    pub(super) shimmer: Option<Shimmer>,
}

impl GlassSurface {
    pub(super) fn set_size(&self, size: Vector2, stroke: f32) -> Result<()> {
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

    pub(super) fn build(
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

/// The highlight follows the dock's depth, even when its long axis is vertical.
pub(super) fn reflection_axis(edge: DockEdge) -> (Vector2, Vector2) {
    match edge {
        DockEdge::Bottom => (v2(0.0, 0.0), v2(0.0, 1.0)),
        DockEdge::Left => (v2(1.0, 0.0), v2(0.0, 0.0)),
        DockEdge::Right => (v2(0.0, 0.0), v2(1.0, 0.0)),
    }
}
