//! Dock visual tree: shadow, glass, specular border, dock-only shimmer, dividers,
//! icons, indicators, and labels. It is built once per configuration; only its
//! elements move per frame. The shimmer is a soft gradient sweep driven by the
//! compositor, started only on a visible dock and stopped as soon as it hides.

#[cfg(test)]
#[path = "scene/attention_tests.rs"]
mod attention_tests;
#[path = "scene/badges.rs"]
mod badges;
#[path = "scene/glass.rs"]
mod glass;
#[cfg(test)]
#[path = "scene/material_tests.rs"]
mod material_tests;
#[path = "scene/theme.rs"]
mod theme;

pub(crate) use badges::AttentionBadge;
pub use badges::{BADGE_INSIDE, BADGE_SIZE};
pub use theme::Theme;

use badges::{ProgressBar, attention_rect, overlay_rect};
use glass::{GlassSurface, Shimmer, apply_shimmer};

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
    holiday::Holiday,
};
use muelle_shell::{
    app_badges::Badge,
    icons::IconImage,
    system::animations_enabled,
    taskband::{Progress, ProgressState},
};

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
    /// Whether the Dock's continuous glass highlight is enabled.
    pub shimmer_enabled: bool,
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
    /// The season's hat and snow, over the glass and under the icons.
    holiday: Option<Holiday>,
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
        self.show_holiday(visible)?;
        apply_shimmer(self.shimmer.as_ref(), visible)
    }

    fn show_holiday(&self, visible: bool) -> Result<()> {
        self.holiday
            .as_ref()
            .map_or(Ok(()), |holiday| holiday.set_visible(visible))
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
            shimmer_enabled,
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
        if let Some(glass) = &shimmer {
            glass.enabled.set(shimmer_enabled);
        }
        layers.InsertAtTop(&glass)?;
        layers.InsertAtTop(&rim)?;
        let holiday = Holiday::new(
            gfx,
            &layers,
            &glass,
            (layout.width, layout.height),
            frame.edge,
            scale,
        )?;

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
            holiday,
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
        self.show_holiday(visible)?;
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
        if let Some(holiday) = &self.holiday {
            holiday.apply((plate.x, plate.y), slide)?;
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
