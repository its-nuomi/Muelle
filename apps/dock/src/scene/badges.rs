//! What sits on an icon: attention dots, unread badges and progress bars.

use super::*;

/// App badge on a minimized-window thumbnail: side relative to the slot, and
/// how much of it lies inside the slot.
pub const BADGE_SIZE: f32 = 0.42;

pub const BADGE_INSIDE: f32 = 0.85;

/// A native attention request, deliberately without a fabricated unread count.
/// Its vector is allocated on first use and only transformed during animation.
pub(crate) struct AttentionBadge {
    pub(crate) visual: ShapeVisual,
    pub(super) visible: bool,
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
pub(super) fn overlay_rect(icon: Rect) -> Rect {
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
pub(super) fn progress_rect(icon: Rect, scale: f32) -> Rect {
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
pub(super) struct ProgressBar {
    pub(super) shown: Progress,
    pub(super) visual: ContainerVisual,
    /// Rounds the bar's ends; sized with it.
    clip: CompositionRoundedRectangleGeometry,
    pub(super) fill: SpriteVisual,
}

impl ProgressBar {
    pub(super) fn new(gfx: &Gfx, progress: Progress) -> Result<Self> {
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
    pub(super) fn show(&mut self, gfx: &Gfx, progress: Progress) -> Result<()> {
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

    pub(super) fn place(&self, icon: Rect, scale: f32, opacity: f32, snap: bool) -> Result<()> {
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

pub(super) fn attention_rect(icon: Rect, scale: f32) -> Rect {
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
