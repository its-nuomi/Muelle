//! Geometry and drawing of the island's triggers and popups, shared by the
//! bar and its copies.

use anyhow::Result;
use windows::{
    UI::{
        Color,
        Composition::{
            CompositionBrush, CompositionSurfaceBrush, Compositor, ShapeVisual, SpriteVisual,
            VisualCollection,
        },
    },
    core::Interface,
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    mascot,
    media::Track,
    scene::Theme,
    strings,
    usage::{self, ActiveProviders, Provider, ProviderUsage, State},
};

use super::{
    BUBBLE_MUSIC_WIDTH, BUBBLE_PROVIDER_WIDTH, BUBBLE_USAGE_PADDING, BUBBLE_VERTICAL_INSET,
    ISLAND_SINGLE_WIDTH, Island, IslandAction, IslandHit, Look, Span,
    paint::{add_rounded_box, add_visual, rgba},
};

#[derive(Clone, Copy)]
pub(crate) struct IslandGeometry {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) scale: f32,
    pub(crate) light: bool,
}

impl IslandGeometry {
    pub(super) fn new(span: Span, top: f32, look: &Look) -> Self {
        Self {
            left: span.left,
            top,
            width: span.width(),
            scale: look.scale,
            light: look.light,
        }
    }

    pub(super) fn for_island_popup(span: Span, top: f32, look: &Look) -> Self {
        Self {
            light: look.island_popup_light(),
            ..Self::new(span, top, look)
        }
    }

    pub(super) fn hit(
        self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        action: IslandAction,
    ) -> IslandHit {
        let left = self.left + x;
        let top = self.top + y;
        IslandHit {
            bounds: (left, top, left + width, top + height),
            action,
        }
    }

    pub(super) fn px(self, logical: f32) -> f32 {
        (logical * self.scale).round()
    }
    pub(super) fn ink(self) -> Ink {
        if self.light { Ink::Dark } else { Ink::Light }
    }
    pub(super) fn control_fill(self) -> Color {
        if self.light {
            rgba(0, 0, 0, 18)
        } else {
            rgba(255, 255, 255, 27)
        }
    }
    pub(super) fn border(self) -> Color {
        if self.light {
            rgba(35, 57, 83, 31)
        } else {
            rgba(223, 237, 255, 37)
        }
    }
}

pub(super) fn toggle_panel(open: Option<Island>, clicked: Island) -> Option<Island> {
    (open != Some(clicked)).then_some(clicked)
}

pub(super) fn available_panel(
    open: Option<Island>,
    music: bool,
    usage: bool,
    volume: bool,
) -> Option<Island> {
    open.filter(|island| match island {
        Island::Music => music,
        Island::Usage => usage,
        Island::Volume => volume,
        // Drawn only while the shelf is on; otherwise the bar closes it.
        Island::Notice | Island::Shelf => true,
    })
}

#[cfg(test)]
pub(super) fn trigger_layout(
    bounds: Span,
    center: f32,
    scale: f32,
    music: bool,
    providers: usize,
) -> [(Island, Option<Span>); 2] {
    let px = |v: f32| (v * scale).round();
    trigger_layout_sized(bounds, center, scale, music.then(|| px(214.0)), providers)
}

pub(super) fn trigger_layout_sized(
    bounds: Span,
    center: f32,
    scale: f32,
    music_desired: Option<f32>,
    providers: usize,
) -> [(Island, Option<Span>); 2] {
    let px = |v: f32| (v * scale).round();
    let mut result = [(Island::Music, None), (Island::Usage, None)];
    let music = music_desired.is_some();
    let gap = if music && providers > 0 { px(8.0) } else { 0.0 };
    let music_width = music_desired
        .map(|w| w.clamp(px(92.0), px(214.0)))
        .unwrap_or(0.0);
    let usage_width = match providers {
        0 => 0.0,
        1 => px(ISLAND_SINGLE_WIDTH),
        count => px(134.0 * count as f32),
    };
    let total = music_width + usage_width;
    let available = (bounds.width() - gap).min(total);
    if total == 0.0 || available < px(if gap > 0.0 { 85.0 } else { 42.0 }) {
        return result;
    }
    let music_width = if gap > 0.0 {
        (available * music_width / total)
            .round()
            .clamp(px(42.0), available - px(42.0))
    } else if music {
        available
    } else {
        0.0
    };
    let left = (center - (available + gap) / 2.0)
        .clamp(
            bounds.left,
            (bounds.right - available - gap).max(bounds.left),
        )
        .round();
    if music {
        result[0].1 = Some(Span {
            left,
            right: left + music_width,
        });
    }
    if providers > 0 {
        result[1].1 = Some(Span {
            left: left + music_width + gap,
            right: left + available + gap,
        });
    }
    result
}

pub(super) fn bubble_trigger_layout(
    bounds: Span,
    scale: f32,
    music_width: Option<f32>,
    providers: usize,
) -> [(Island, Option<Span>); 2] {
    let px = |v: f32| (v * scale).round();
    let mut result = [(Island::Music, None), (Island::Usage, None)];
    let music = music_width.is_some();
    let gap = if music && providers > 0 { px(8.0) } else { 0.0 };
    let music_width = music_width
        .map(|width| width.clamp(px(36.0), px(BUBBLE_MUSIC_WIDTH)))
        .unwrap_or(0.0);
    let usage_width = if providers > 0 {
        px(BUBBLE_USAGE_PADDING + BUBBLE_PROVIDER_WIDTH * providers as f32)
    } else {
        0.0
    };
    let total = music_width + usage_width;
    let available = (bounds.width() - gap).min(total);
    if total == 0.0 || available < px(if gap > 0.0 { 72.0 } else { 36.0 }) {
        return result;
    }
    let music_width = if gap > 0.0 {
        (available * music_width / total)
            .round()
            .clamp(px(36.0), available - px(36.0))
    } else if music {
        available
    } else {
        0.0
    };
    let left = (bounds.right - available - gap).max(bounds.left).round();
    if music {
        result[0].1 = Some(Span {
            left,
            right: left + music_width,
        });
    }
    if providers > 0 {
        result[1].1 = Some(Span {
            left: left + music_width + gap,
            right: left + available + gap,
        });
    }
    result
}

/// Moves laid out triggers, together, to be centred on `middle`, as far as
/// the free room from `left` to `right` allows.
pub(super) fn move_triggers(
    mut triggers: [(Island, Option<Span>); 2],
    left: f32,
    right: f32,
    middle: f32,
) -> [(Island, Option<Span>); 2] {
    let spans = || triggers.iter().filter_map(|(_, span)| *span);
    let (Some(start), Some(end)) = (
        spans().map(|span| span.left).reduce(f32::min),
        spans().map(|span| span.right).reduce(f32::max),
    ) else {
        return triggers;
    };
    let width = end - start;
    let by = (middle - width / 2.0)
        .clamp(left, (right - width).max(left))
        .round()
        - start;
    for (_, span) in &mut triggers {
        if let Some(span) = span {
            span.left += by;
            span.right += by;
        }
    }
    triggers
}

pub(super) fn panel_span(trigger: Span, screen_width: f32, desired: f32) -> Span {
    let width = desired.max(trigger.width()).min(screen_width);
    let left = ((trigger.left + trigger.right - width) / 2.0)
        .clamp(0.0, screen_width - width)
        .round();
    Span {
        left,
        right: left + width,
    }
}

pub(super) fn bubble_panel_span(anchor: Span, screen_width: f32, desired: f32) -> Span {
    let width = desired.max(anchor.width()).min(screen_width);
    let left = (anchor.right - width)
        .clamp(0.0, screen_width - width)
        .round();
    Span {
        left,
        right: left + width,
    }
}

pub(crate) type IslandProvider<'a> = (Provider, &'a ProviderUsage, Color);

pub(crate) fn provider_accent(provider: Provider) -> Color {
    match provider {
        Provider::Claude => rgba(217, 119, 87, 255),
        Provider::Codex => rgba(135, 190, 245, 255),
        Provider::OpenCode => rgba(132, 196, 166, 255),
        Provider::Gemini => rgba(111, 146, 255, 255),
        Provider::Zai => rgba(79, 110, 247, 255),
    }
}

pub(crate) fn usage_providers(
    usage: &usage::Snapshot,
    active: ActiveProviders,
) -> Vec<IslandProvider<'_>> {
    Provider::ALL
        .into_iter()
        .filter(|provider| active.has(*provider))
        .map(|provider| (provider, usage.get(provider), provider_accent(provider)))
        .collect()
}

pub(super) fn island_providers(look: &Look) -> Vec<IslandProvider<'_>> {
    usage_providers(&look.usage, look.active_providers)
}

pub(crate) fn popup_surface(
    gfx: &Gfx,
    theme: Theme,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    height: f32,
    radius: f32,
) -> Result<VisualCollection> {
    let c = &gfx.compositor;
    let size = Vector2::new(geometry.width, height);
    let panel = theme.panel(gfx, size, radius, geometry.scale)?;
    let popup = c.CreateContainerVisual()?;
    popup.SetSize(size)?;
    popup.SetOffset(Vector3::new(geometry.left.round(), geometry.top, 0.0))?;
    let children = popup.Children()?;
    let mask = c.CreateNineGridBrush()?;
    mask.SetSource(&gfx.rounded_mask(radius)?)?;
    mask.SetInsets(radius.ceil() + 1.0)?;
    children.InsertAtTop(&island_shadow(c, &mask.cast()?, size, geometry)?)?;
    children.InsertAtTop(&panel)?;
    layers.InsertAtTop(&popup)?;
    Ok(children)
}

pub(super) fn island_shadow(
    c: &Compositor,
    mask: &CompositionBrush,
    size: Vector2,
    geometry: IslandGeometry,
) -> Result<SpriteVisual> {
    let shadow = c.CreateDropShadow()?;
    shadow.SetMask(mask)?;
    shadow.SetBlurRadius(geometry.px(12.0))?;
    shadow.SetOffset(Vector3::new(0.0, geometry.px(5.0), 0.0))?;
    shadow.SetColor(rgba(0, 0, 0, 92))?;
    let host = c.CreateSpriteVisual()?;
    host.SetSize(size)?;
    host.SetShadow(&shadow)?;
    Ok(host)
}

pub(super) fn island_surface(
    gfx: &Gfx,
    look: &Look,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    island_height: f32,
) -> Result<VisualCollection> {
    let c = &gfx.compositor;
    let px = |v| geometry.px(v);
    let island_left = geometry.left;
    let island_width = geometry.width;
    let scale = geometry.scale;
    let size = Vector2::new(island_width, island_height);
    let island = c.CreateContainerVisual()?;
    island.SetSize(size)?;
    island.SetOffset(Vector3::new(island_left.round(), 0.0, 0.0))?;
    let content = island.Children()?;
    let silhouette = gfx.island_mask(island_width, island_height, scale)?;
    content.InsertAtTop(&island_shadow(c, &silhouette.cast()?, size, geometry)?)?;

    let tint = match (look.light, look.glass.is_translucent()) {
        (true, true) => rgba(247, 249, 252, 243),
        (false, true) => rgba(7, 9, 13, 242),
        (true, false) => rgba(247, 249, 252, 255),
        (false, false) => rgba(10, 12, 17, 255),
    };
    if look.glass.has_backdrop() {
        // The backdrop cannot be used as a mask-brush source. Inset its
        // rounded clip so it stays entirely inside the curved silhouette.
        let inset = (12.0 * scale)
            .min(island_width / 5.0)
            .min(island_height / 2.0);
        let glass_width = island_width - inset * 2.0;
        let glass = c.CreateContainerVisual()?;
        glass.SetSize(Vector2 {
            X: glass_width,
            Y: island_height,
        })?;
        glass.SetOffset(Vector3 {
            X: inset,
            Y: 0.0,
            Z: 0.0,
        })?;
        let outline = c.CreateRoundedRectangleGeometry()?;
        let lift = px(22.0);
        outline.SetSize(Vector2 {
            X: glass_width,
            Y: island_height + lift,
        })?;
        outline.SetOffset(Vector2 { X: 0.0, Y: -lift })?;
        outline.SetCornerRadius(Vector2 { X: lift, Y: lift })?;
        glass.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;
        add_visual(
            c,
            &glass.Children()?,
            &c.CreateHostBackdropBrush()?.cast()?,
            0.0,
            0.0,
            glass_width,
            island_height,
        )?;
        content.InsertAtTop(&glass)?;
    }
    let masked = c.CreateMaskBrush()?;
    masked.SetSource(&c.CreateColorBrushWithColor(tint)?)?;
    masked.SetMask(&silhouette)?;
    add_visual(
        c,
        &content,
        &masked.cast()?,
        0.0,
        0.0,
        island_width,
        island_height,
    )?;

    layers.InsertAtTop(&island)?;
    Ok(content)
}

pub(super) fn bubble_surface(
    gfx: &Gfx,
    look: &Look,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    bar_height: f32,
) -> Result<(VisualCollection, f32)> {
    let c = &gfx.compositor;
    let inset_y = geometry.px(BUBBLE_VERTICAL_INSET);
    let pill_height = (bar_height - 2.0 * inset_y).max(1.0);
    let radius = pill_height / 2.0;
    let size = Vector2::new(geometry.width, pill_height);
    let bubble = c.CreateContainerVisual()?;
    bubble.SetSize(size)?;
    bubble.SetOffset(Vector3::new(geometry.left.round(), inset_y, 0.0))?;
    let content = bubble.Children()?;

    let tint = match (look.light, look.glass.is_translucent()) {
        (true, true) => rgba(247, 249, 252, 243),
        (false, true) => rgba(7, 9, 13, 242),
        (true, false) => rgba(247, 249, 252, 255),
        (false, false) => rgba(10, 12, 17, 255),
    };
    if look.glass.has_backdrop() {
        let glass = c.CreateContainerVisual()?;
        glass.SetSize(size)?;
        let outline = c.CreateRoundedRectangleGeometry()?;
        outline.SetSize(size)?;
        outline.SetCornerRadius(Vector2 {
            X: radius,
            Y: radius,
        })?;
        glass.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;
        add_visual(
            c,
            &glass.Children()?,
            &c.CreateHostBackdropBrush()?.cast()?,
            0.0,
            0.0,
            geometry.width,
            pill_height,
        )?;
        content.InsertAtTop(&glass)?;
    }
    add_rounded_box(
        c,
        &content,
        0.0,
        0.0,
        geometry.width,
        pill_height,
        radius,
        tint,
        None,
    )?;

    layers.InsertAtTop(&bubble)?;
    Ok((content, pill_height))
}

/// Draws the providers in the closed island and returns where each one's
/// figure sits (its centre, from the segment's left edge), for the crab.
/// The moment an AI plan's figure crosses a line worth showing, comparing
/// the previous update with this one: a limit reset to 0 % (after being in
/// use), past 90 %, or at 100 %. Nothing on the first figures after starting,
/// which have nothing to compare with.
pub(crate) fn usage_moment(
    old: &usage::Snapshot,
    new: &usage::Snapshot,
    active: &ActiveProviders,
) -> Option<(Provider, mascot::Act)> {
    Provider::ALL
        .into_iter()
        .filter(|p| active.has(*p))
        .find_map(|provider| {
            let previous = old.get(provider);
            let current = new.get(provider);
            if previous.state != State::Ready
                || current.state != State::Ready
                || previous.local_account != current.local_account
                || previous.antigravity != current.antigravity
            {
                return None;
            }
            let before_window = previous.main_window()?;
            let now_window = current.main_window()?;
            if before_window.minutes != now_window.minutes
                || before_window.label != now_window.label
            {
                return None;
            }
            if let (Some(before), Some(now)) = (previous.fetched_at, current.fetched_at)
                && now <= before
            {
                return None;
            }
            let before = before_window.used_percent;
            let now = now_window.used_percent;
            let act = if now >= 100 && before < 100 {
                mascot::Act::Exhausted
            } else if now >= 90 && before < 90 {
                mascot::Act::Nervous
            } else if now <= 1 && before >= 20 {
                mascot::Act::Fresh
            } else {
                return None;
            };
            Some((provider, act))
        })
}

pub(super) fn draw_compact_usage(
    gfx: &Gfx,
    content: &VisualCollection,
    geometry: IslandGeometry,
    bar_height: f32,
    providers: &[IslandProvider<'_>],
) -> Result<Vec<(Provider, f32)>> {
    let c = &gfx.compositor;
    let px = |v| geometry.px(v);
    let ink = geometry.ink();
    let scale = geometry.scale;
    let inset = px(13.0);
    let half = (geometry.width - 2.0 * inset) / providers.len().max(1) as f32;
    if half < px(20.0) {
        let icon = gfx.glyph_brush(&[('\u{E9D9}', 1.0)], scale, ink)?;
        add_visual(
            c,
            content,
            &icon.brush.cast()?,
            (geometry.width - icon.width) / 2.0,
            (bar_height - icon.height) / 2.0,
            icon.width,
            icon.height,
        )?;
        let centre = geometry.width / 2.0;
        return Ok(providers
            .iter()
            .map(|(provider, ..)| (*provider, centre))
            .collect());
    }
    let mut anchors = Vec::with_capacity(providers.len());
    for (index, (provider, usage, accent)) in providers.iter().enumerate() {
        anchors.push((*provider, inset + (index as f32 + 0.5) * half));
        // When space is tight the full list is still available in the panel.
        if half < px(20.0) {
            break;
        }
        let icon_size = px(18.0) as u32;
        let start = inset
            + index as f32 * half
            + if half < px(84.0) {
                (half - icon_size as f32) / 2.0
            } else {
                px(21.0)
            };
        if let Some(image) = usage::logo(*provider) {
            let image_brush = gfx.icon_brush(image, icon_size)?;
            let brush: CompositionBrush =
                if !matches!(provider, Provider::Claude | Provider::Gemini) && geometry.light {
                    let tinted = c.CreateMaskBrush()?;
                    tinted.SetMask(&image_brush)?;
                    tinted.SetSource(&c.CreateColorBrushWithColor(rgba(27, 34, 45, 255))?)?;
                    tinted.cast()?
                } else {
                    image_brush.cast()?
                };
            add_visual(
                c,
                content,
                &brush,
                start,
                (bar_height - icon_size as f32) / 2.0,
                icon_size as f32,
                icon_size as f32,
            )?;
        }
        let percent = usage.compact_text();
        if half > px(106.0) {
            let font = if usage.main_window().is_some() {
                14.0
            } else {
                12.0
            };
            let label = gfx.text_brush_sized(&percent, scale, font, true, ink)?;
            let reserve = if usage.main_window().is_some() {
                74.0
            } else {
                50.0
            };
            if label.width <= half - px(reserve) {
                add_visual(
                    c,
                    content,
                    &label.brush.cast()?,
                    start + px(25.0),
                    (bar_height - label.height) / 2.0,
                    label.width,
                    label.height,
                )?;
            }
        }
        // Missing credentials or a failed request is unknown usage, not 0%.
        if half >= px(84.0)
            && let Some(window) = usage.main_window()
        {
            let ring = gfx.usage_ring(Some(window.used_percent), scale, *accent)?;
            add_visual(
                c,
                content,
                &ring.brush.cast()?,
                inset + (index + 1) as f32 * half - px(16.0) - ring.width,
                (bar_height - ring.height) / 2.0,
                ring.width,
                ring.height,
            )?;
        }
    }
    Ok(anchors)
}

pub(super) fn draw_bubble_usage(
    gfx: &Gfx,
    content: &VisualCollection,
    geometry: IslandGeometry,
    pill_height: f32,
    providers: &[IslandProvider<'_>],
) -> Result<Vec<(Provider, f32)>> {
    let c = &gfx.compositor;
    let px = |v| geometry.px(v);
    let ink = geometry.ink();
    let scale = geometry.scale;
    let inset = px(8.0);
    let slot = (geometry.width - 2.0 * inset) / providers.len().max(1) as f32;
    if slot < px(20.0) {
        let icon = gfx.glyph_brush(&[('\u{E9D9}', 1.0)], scale, ink)?;
        add_visual(
            c,
            content,
            &icon.brush.cast()?,
            (geometry.width - icon.width) / 2.0,
            (pill_height - icon.height) / 2.0,
            icon.width,
            icon.height,
        )?;
        let centre = geometry.width / 2.0;
        return Ok(providers
            .iter()
            .map(|(provider, ..)| (*provider, centre))
            .collect());
    }
    let icon_size = px(15.0) as u32;
    let gap = px(4.0);
    let mut anchors = Vec::with_capacity(providers.len());
    for (index, (provider, usage, _accent)) in providers.iter().enumerate() {
        let slot_left = inset + index as f32 * slot;
        anchors.push((*provider, slot_left + slot / 2.0));
        let percent = usage.compact_text();
        let label = if slot >= px(44.0) {
            let label = gfx.text_brush_sized(&percent, scale, 11.5, true, ink)?;
            (label.width + icon_size as f32 + gap <= slot).then_some(label)
        } else {
            None
        };
        let group_width = icon_size as f32 + label.as_ref().map_or(0.0, |text| gap + text.width);
        let start = slot_left + ((slot - group_width) / 2.0).max(0.0);
        if let Some(image) = usage::logo(*provider) {
            let image_brush = gfx.icon_brush(image, icon_size)?;
            let brush: CompositionBrush =
                if !matches!(provider, Provider::Claude | Provider::Gemini) && geometry.light {
                    let tinted = c.CreateMaskBrush()?;
                    tinted.SetMask(&image_brush)?;
                    tinted.SetSource(&c.CreateColorBrushWithColor(rgba(27, 34, 45, 255))?)?;
                    tinted.cast()?
                } else {
                    image_brush.cast()?
                };
            add_visual(
                c,
                content,
                &brush,
                start,
                (pill_height - icon_size as f32) / 2.0,
                icon_size as f32,
                icon_size as f32,
            )?;
        }
        if let Some(label) = label {
            add_visual(
                c,
                content,
                &label.brush.cast()?,
                start + icon_size as f32 + gap,
                (pill_height - label.height) / 2.0,
                label.width,
                label.height,
            )?;
        }
    }
    Ok(anchors)
}

pub(crate) fn track_title(track: &Track) -> &str {
    if track.title.trim().is_empty() {
        // Muelle's own player kept on screen before any track plays must not
        // read as playing (#307).
        if track.player == crate::media::LOCAL_PLAYER_ID && !track.playing {
            strings::text().media_idle
        } else {
            strings::text().media_title
        }
    } else {
        &track.title
    }
}

/// Width reserved on the right side of the compact music trigger for the
/// 4-bar equalizer visualizer (4 × 2px bars + 3 × 2px gaps + 8px leading gap).
const VISUALIZER_ROOM: f32 = 22.0;

pub(super) fn prepare_notch_music_width(
    gfx: &Gfx,
    look: &Look,
    track: &Track,
    has_usage: bool,
) -> Result<f32> {
    let px = |v: f32| (v * look.scale).round();
    let ink = if look.light { Ink::Dark } else { Ink::Light };
    let side = px(18.0);
    let left_pad = px(18.0);
    let text_gap = px(5.0);
    let viz_room = if look.widgets.music_visualizer {
        px(VISUALIZER_ROOM)
    } else {
        0.0
    };
    // When Music is the rightmost segment (no AI usage beside it), match the
    // left curve inset so the visualizer / title never clips into the right ear.
    let right_pad = if has_usage { px(12.0) } else { px(22.0) };
    let max_text = (px(214.0) - left_pad - side - text_gap - viz_room - right_pad).max(px(18.0));
    let label = gfx.text_brush_fitted(track_title(track), look.scale, 11.5, true, ink, max_text)?;
    Ok(
        (left_pad + side + text_gap + label.width + viz_room + right_pad)
            .clamp(px(100.0), px(214.0))
            .ceil(),
    )
}

/// Four recent output peaks. The worker only changes their scale; there is no
/// fabricated animation, PCM capture or per-frame visual-tree rebuild.
pub(super) fn draw_music_visualizer(
    gfx: &Gfx,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    left: f32,
    height: f32,
    playing: bool,
) -> Result<Vec<ShapeVisual>> {
    let c = &gfx.compositor;
    let px = |v| geometry.px(v);
    let bar_w = px(2.0).max(2.0);
    let bar_gap = px(2.0).max(2.0);
    let max_h = px(12.0).max(8.0);
    let top = ((height - max_h) * 0.5).round();
    let color = if geometry.light {
        rgba(24, 34, 48, if playing { 215 } else { 115 })
    } else {
        rgba(255, 255, 255, if playing { 225 } else { 110 })
    };
    let brush = c.CreateColorBrushWithColor(color)?;
    let mut bars = Vec::with_capacity(4);
    for i in 0..4 {
        let rect = c.CreateRoundedRectangleGeometry()?;
        rect.SetSize(Vector2::new(bar_w, max_h))?;
        rect.SetCornerRadius(Vector2::new(bar_w * 0.5, bar_w * 0.5))?;
        let shape = c.CreateSpriteShapeWithGeometry(&rect)?;
        shape.SetFillBrush(&brush)?;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(bar_w, max_h))?;
        visual.SetOffset(Vector3::new(left + i as f32 * (bar_w + bar_gap), top, 0.0))?;
        visual.SetCenterPoint(Vector3::new(bar_w * 0.5, max_h * 0.5, 0.0))?;
        visual.Shapes()?.Append(&shape)?;
        visual.SetScale(Vector3::new(1.0, 0.2, 1.0))?;
        layers.InsertAtTop(&visual)?;
        bars.push(visual);
    }
    Ok(bars)
}

pub(super) fn draw_compact_player(
    gfx: &Gfx,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    height: f32,
    track: &Track,
    cover: Option<&CompositionSurfaceBrush>,
    look: &Look,
) -> Result<Vec<ShapeVisual>> {
    let width = geometry.width;
    let has_usage = look.active_providers.any() && !look.widgets.usage_separate;
    let c = &gfx.compositor;
    let px = |v| geometry.px(v);
    let ink = geometry.ink();
    let side = px(18.0).min(height).min(width);
    let x = px(23.0) + side;
    let right_pad = if has_usage { px(12.0) } else { px(22.0) };
    let viz_room = if look.widgets.music_visualizer && width >= x + right_pad + px(28.0) {
        px(VISUALIZER_ROOM)
    } else {
        0.0
    };
    let show_title = width > x + viz_room + right_pad + px(14.0);
    let note_x = if show_title {
        px(18.0)
    } else {
        (width - side) / 2.0
    };
    if let Some(cover) = cover {
        add_visual(
            c,
            layers,
            &cover.cast()?,
            note_x,
            (height - side) / 2.0,
            side,
            side,
        )?
        .SetOpacity(if track.playing { 1.0 } else { 0.7 })?;
    }
    if show_title {
        let label = gfx.text_brush_fitted(
            track_title(track),
            geometry.scale,
            11.5,
            true,
            ink,
            width - x - viz_room - right_pad,
        )?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            x,
            (height - label.height) / 2.0,
            label.width,
            label.height,
        )?;
    }
    if viz_room > 0.0 {
        let viz_w = px(14.0);
        let viz_left = width - right_pad - viz_w;
        return draw_music_visualizer(gfx, layers, geometry, viz_left, height, track.playing);
    }
    Ok(Vec::new())
}

pub(super) struct BubbleMusic {
    pub(super) artwork_size: f32,
    pub(super) label: LabelBrush,
    pub(super) width: f32,
    /// Room kept at the right for the equalizer (`Config::menu_bar_music_visualizer`),
    /// as in the notch; 0 when it is off.
    pub(super) visualizer_room: f32,
}

pub(super) fn prepare_bubble_music(gfx: &Gfx, look: &Look, track: &Track) -> Result<BubbleMusic> {
    let px = |v: f32| (v * look.scale).round();
    let ink = if look.light { Ink::Dark } else { Ink::Light };
    let artwork_size = px(18.0);
    let left_pad = px(10.0);
    let gap = px(6.0);
    let right_pad = px(8.0);
    let visualizer_room = if look.widgets.music_visualizer {
        px(VISUALIZER_ROOM)
    } else {
        0.0
    };
    // The pill keeps its maximum width: the title gives up the room.
    let max_text =
        (px(BUBBLE_MUSIC_WIDTH) - left_pad - artwork_size - gap - visualizer_room - right_pad)
            .max(px(18.0));
    let label = gfx.text_brush_fitted(track_title(track), look.scale, 11.5, true, ink, max_text)?;
    let width = (left_pad + artwork_size + gap + label.width + visualizer_room + right_pad)
        .min(px(BUBBLE_MUSIC_WIDTH))
        .ceil();
    Ok(BubbleMusic {
        artwork_size,
        label,
        width,
        visualizer_room,
    })
}

/// Visualizer width kept inside a bubble music pill, or `0.0` when disabled
/// or when a narrow bar squeezes the pill too tightly for cover + bars.
pub(super) fn bubble_visualizer_room(
    width: f32,
    side: f32,
    scale: f32,
    visualizer_room: f32,
) -> f32 {
    let px = |v: f32| (v * scale).round();
    if visualizer_room > 0.0 && width >= px(10.0) + side + visualizer_room + px(8.0) {
        visualizer_room
    } else {
        0.0
    }
}

/// Draws the bubble's song and returns the equalizer bars, if any, for the
/// level events to scale (`MenuBar::music_bars`), exactly as the notch does.
pub(super) fn draw_bubble_player(
    gfx: &Gfx,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    height: f32,
    track: &Track,
    prepared: &BubbleMusic,
    cover: Option<&CompositionSurfaceBrush>,
) -> Result<Vec<ShapeVisual>> {
    let width = geometry.width;
    let c = &gfx.compositor;
    let px = |v| geometry.px(v);
    let ink = geometry.ink();
    let side = prepared.artwork_size.min(height).min(width);
    let left_pad = px(10.0);
    let gap = px(6.0);
    let right_pad = px(8.0);
    // A pill squeezed by a narrow bar drops the bars before the cover.
    let viz_room = bubble_visualizer_room(width, side, geometry.scale, prepared.visualizer_room);
    let text_x = left_pad + side + gap;
    let max_label_width = width - text_x - viz_room - right_pad;
    let show_title = max_label_width > 0.0 && max_label_width >= prepared.label.width.min(px(18.0));
    let note_x = if show_title || viz_room > 0.0 {
        left_pad
    } else {
        (width - side) / 2.0
    };
    if let Some(cover) = cover {
        add_visual(
            c,
            layers,
            &cover.cast()?,
            note_x,
            (height - side) / 2.0,
            side,
            side,
        )?
        .SetOpacity(if track.playing { 1.0 } else { 0.7 })?;
    }
    if show_title {
        let fitted;
        let label = if prepared.label.width <= max_label_width {
            &prepared.label
        } else {
            fitted = gfx.text_brush_fitted(
                track_title(track),
                geometry.scale,
                11.5,
                true,
                ink,
                max_label_width,
            )?;
            &fitted
        };
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            text_x,
            (height - label.height) / 2.0,
            label.width,
            label.height,
        )?;
    }
    if viz_room > 0.0 {
        let viz_w = px(2.0).max(2.0) * 7.0;
        let viz_left = width - right_pad - viz_w;
        return draw_music_visualizer(gfx, layers, geometry, viz_left, height, track.playing);
    }
    Ok(Vec::new())
}
