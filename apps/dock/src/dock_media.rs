//! Now Playing card for the Dock (issue #314): a compact media pill alongside
//! Clock and Weather, with rounded album artwork, track title/artist, a live
//! GPU-updated progress bar, and direct Previous, Play/Pause and Next controls. Clicking
//! the artwork or track body opens the full music player popup anchored to the
//! Dock.

pub mod popup;

use std::{cell::RefCell, time::Instant};

use anyhow::Result;
use windows::{
    UI::Composition::{CompositionRoundedRectangleGeometry, ContainerVisual, VisualCollection},
    core::Interface,
};
use windows_numerics::Vector2;

use crate::{
    gfx::{Gfx, Ink, TransportGlyph},
    media::{Timeline, Track},
    menubar::{
        island::track_title,
        paint::{add_rounded_box, add_visual, retained_rounded_box, rgba},
    },
    weather::{Face as Paint, Key, glass_tile, label},
};

/// Which interactive zone of the Dock Media Card a click landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardHit {
    Previous,
    PlayPause,
    Next,
    Body,
}

/// Retained progress-bar fill geometry on the card so 1-second playback ticks
/// update only the fill width without rebuilding the card's visual tree.
#[derive(Clone)]
pub struct ProgressSlot {
    fill: CompositionRoundedRectangleGeometry,
    width: f32,
    height: f32,
    radius: f32,
}

impl ProgressSlot {
    pub fn update(&self, timeline: Timeline, now: Instant) -> Result<()> {
        let duration = timeline.duration.as_secs_f64();
        let fraction = if duration > 0.0 {
            (timeline.position_at(now).as_secs_f64() / duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let filled = (self.width * fraction).clamp(0.0, self.width);
        self.fill.SetSize(Vector2::new(filled, self.height))?;
        self.fill
            .SetCornerRadius(Vector2::new(self.radius.min(filled / 2.0), self.radius))?;
        Ok(())
    }
}

/// Layout geometry of the horizontal card's quick controls, shared verbatim by
/// both painting and click hit-testing.
struct ControlsLayout {
    /// Left out of the short card, where only the cover and two buttons fit.
    previous: Option<(f32, f32, f32)>,
    play: (f32, f32, f32),
    next: (f32, f32, f32),
    text_left: f32,
    text_width: f32,
    art_x: f32,
    art_y: f32,
    art_side: f32,
    u: f32,
}

/// The least room, in units, that a title is worth drawing in.
const ROOMY_TEXT: f32 = 24.0;

fn horizontal_layout(width: f32, height: f32) -> ControlsLayout {
    let u = (height / 48.0).max(0.5);
    let art_side = (36.0 * u).round().max(1.0);
    let art_x = (6.0 * u).round();
    let art_y = ((height - art_side) / 2.0).round();

    let next_size = (24.0 * u).round().max(1.0);
    let play_size = (28.0 * u).round().max(1.0);
    let right_pad = (7.0 * u).round();
    let button_gap = (4.0 * u).round();

    let next_x = (width - right_pad - next_size).round();
    let next_y = ((height - next_size) / 2.0).round();
    let play_x = (next_x - button_gap - play_size).round();
    let play_y = ((height - play_size) / 2.0).round();

    let text_left = art_x + art_side + (8.0 * u).round();
    let text_gap = (8.0 * u).round();
    let previous_x = (play_x - button_gap - next_size).round();
    let previous = (previous_x - text_gap - text_left >= ROOMY_TEXT * u)
        .then_some((previous_x, next_y, next_size));
    let text_right = previous.map_or(play_x, |(x, ..)| x) - text_gap;
    let text_width = (text_right - text_left).max(1.0);

    ControlsLayout {
        previous,
        play: (play_x, play_y, play_size),
        next: (next_x, next_y, next_size),
        text_left,
        text_width,
        art_x,
        art_y,
        art_side,
        u,
    }
}

/// Maps card-local coordinates `(x, y)` inside a card of size `(width, height)`
/// to the clicked control or the card body. Compact vertical cards open the
/// popup from anywhere on the tile.
#[must_use]
pub fn hit_test(x: f32, y: f32, width: f32, height: f32, compact: bool) -> CardHit {
    if compact || width <= height {
        return CardHit::Body;
    }
    let layout = horizontal_layout(width, height);
    let slop = (3.0 * layout.u).round();
    let inside = |(bx, by, side): (f32, f32, f32)| {
        x >= bx - slop && x < bx + side + slop && y >= by - slop && y < by + side + slop
    };
    if inside(layout.play) {
        CardHit::PlayPause
    } else if layout.previous.is_some_and(inside) {
        CardHit::Previous
    } else if inside(layout.next) {
        CardHit::Next
    } else {
        CardHit::Body
    }
}

/// Paintable face for `weather::Card` representing the current media track.
pub struct MediaFace<'a> {
    track: &'a Track,
    progress_slot: RefCell<Option<ProgressSlot>>,
}

impl<'a> MediaFace<'a> {
    pub fn new(track: &'a Track) -> Self {
        Self {
            track,
            progress_slot: RefCell::new(None),
        }
    }

    pub fn take_progress_slot(&self) -> Option<ProgressSlot> {
        self.progress_slot.borrow_mut().take()
    }
}

impl Paint for MediaFace<'_> {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let (width, height) = (size.X, size.Y);
        let ink = glass_tile(gfx, key, root, size)?;
        let layers = root.Children()?;

        if key.placement.compact || width <= height {
            let slot = paint_compact(gfx, key, self.track, root, &layers, width, height, ink)?;
            *self.progress_slot.borrow_mut() = slot;
        } else {
            let slot = paint_horizontal(gfx, key, self.track, root, &layers, width, height, ink)?;
            *self.progress_slot.borrow_mut() = slot;
        }
        Ok(())
    }

    fn caption(&self, _key: Key) -> String {
        let title = track_title(self.track);
        if self.track.artist.trim().is_empty() {
            title.to_owned()
        } else {
            format!("{title} · {}", self.track.artist)
        }
    }
}

fn draw_cover(
    gfx: &Gfx,
    layers: &VisualCollection,
    track: &Track,
    (x, y, side, radius): (f32, f32, f32, f32),
    border: windows::UI::Color,
) -> Result<()> {
    let c = &gfx.compositor;
    let pixel_side = side.round().max(1.0) as u32;
    let brush = match &track.artwork {
        Some(image) => gfx.icon_brush(image, pixel_side)?,
        None => gfx.gradient_cover_brush(track_title(track), &track.artist, pixel_side, radius)?,
    };
    let visual = add_visual(c, layers, &brush.cast()?, x, y, side, side)?;
    let clip_geom = c.CreateRoundedRectangleGeometry()?;
    clip_geom.SetSize(Vector2::new(side, side))?;
    clip_geom.SetCornerRadius(Vector2::new(radius, radius))?;
    visual.SetClip(&c.CreateGeometricClipWithGeometry(&clip_geom)?)?;
    if !track.playing {
        visual.SetOpacity(0.82)?;
    }
    if track.artwork.is_none() {
        let note = gfx.glyph_brush(&[('\u{E8D6}', 0.85)], (side / 36.0).max(0.5), Ink::Light)?;
        add_visual(
            c,
            layers,
            &note.brush.cast()?,
            x + (side - note.width) / 2.0,
            y + (side - note.height) / 2.0,
            note.width,
            note.height,
        )?
        .SetOpacity(0.92)?;
    }
    add_rounded_box(
        c,
        layers,
        x,
        y,
        side,
        side,
        radius,
        rgba(0, 0, 0, 0),
        Some(border),
    )?;
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Card painting shares graphics context, layout key, track and surface layers"
)]
fn paint_horizontal(
    gfx: &Gfx,
    key: Key,
    track: &Track,
    root: &ContainerVisual,
    layers: &VisualCollection,
    width: f32,
    height: f32,
    ink: Ink,
) -> Result<Option<ProgressSlot>> {
    let c = &gfx.compositor;
    let layout = horizontal_layout(width, height);
    let u = layout.u;
    let light = key.look.light;

    let border = if light {
        rgba(35, 57, 83, 32)
    } else {
        rgba(255, 255, 255, 36)
    };
    let control_fill = if light {
        rgba(0, 0, 0, 20)
    } else {
        rgba(255, 255, 255, 28)
    };
    let track_bg = if light {
        rgba(0, 0, 0, 28)
    } else {
        rgba(255, 255, 255, 42)
    };
    let track_fill = if light {
        rgba(28, 36, 48, 220)
    } else {
        rgba(244, 247, 252, 235)
    };

    // Rounded album artwork on the left.
    draw_cover(
        gfx,
        layers,
        track,
        (
            layout.art_x,
            layout.art_y,
            layout.art_side,
            (8.0 * u).round(),
        ),
        border,
    )?;

    // Short for lack of room: the cover and the buttons only.
    let roomy = layout.text_width >= ROOMY_TEXT * u;
    // Track title, muted artist subtitle, and thin progress bar in the middle.
    let has_artist = !track.artist.trim().is_empty();
    let has_timeline = track.timeline.is_some();
    let title = gfx.text_brush_fitted(track_title(track), u, 11.5, true, ink, layout.text_width)?;
    let title_y = match (has_artist, has_timeline) {
        (true, true) => (6.0 * u).round(),
        (true, false) => (9.0 * u).round(),
        (false, true) => (12.0 * u).round(),
        (false, false) => ((height - title.height) / 2.0).round(),
    };
    if roomy {
        label(gfx, root, title, layout.text_left, title_y, 1.0)?;
    }

    if roomy && has_artist {
        let artist = gfx.text_brush_fitted(&track.artist, u, 9.5, false, ink, layout.text_width)?;
        let artist_y = if has_timeline {
            (21.0 * u).round()
        } else {
            (26.0 * u).round()
        };
        label(gfx, root, artist, layout.text_left, artist_y, 0.68)?;
    }

    let progress_slot = if let Some(timeline) = track.timeline.filter(|_| roomy) {
        let bar_h = (3.0 * u).round().max(2.0);
        let bar_r = bar_h / 2.0;
        let bar_y = (height - (9.0 * u).round() - bar_h).max((35.0 * u).round());
        add_rounded_box(
            c,
            layers,
            layout.text_left,
            bar_y,
            layout.text_width,
            bar_h,
            bar_r,
            track_bg,
            None,
        )?;
        let (_, fill) = retained_rounded_box(
            c,
            layers,
            layout.text_left,
            bar_y,
            layout.text_width,
            bar_h,
            bar_r,
            track_fill,
            None,
        )?;
        let slot = ProgressSlot {
            fill,
            width: layout.text_width,
            height: bar_h,
            radius: bar_r,
        };
        slot.update(timeline, Instant::now())?;
        Some(slot)
    } else {
        None
    };

    // Previous, the Play/Pause pill and Next on the right.
    let (play_x, play_y, play_size) = layout.play;
    add_rounded_box(
        c,
        layers,
        play_x,
        play_y,
        play_size,
        play_size,
        play_size / 2.0,
        control_fill,
        Some(border),
    )?;
    let play_glyph = if track.playing {
        TransportGlyph::Pause
    } else {
        TransportGlyph::Play
    };
    let play_icon = gfx.transport_brush(play_glyph, u * 0.85, ink)?;
    add_visual(
        c,
        layers,
        &play_icon.brush.cast()?,
        play_x + (play_size - play_icon.width) / 2.0,
        play_y + (play_size - play_icon.height) / 2.0,
        play_icon.width,
        play_icon.height,
    )?
    .SetOpacity(if track.toggle { 0.96 } else { 0.32 })?;

    let skips = [
        (layout.previous, TransportGlyph::Previous, track.previous),
        (Some(layout.next), TransportGlyph::Next, track.next),
    ];
    for (place, glyph, enabled) in skips {
        let Some((x, y, size)) = place else {
            continue;
        };
        let icon = gfx.transport_brush(glyph, u * 0.80, ink)?;
        add_visual(
            c,
            layers,
            &icon.brush.cast()?,
            x + (size - icon.width) / 2.0,
            y + (size - icon.height) / 2.0,
            icon.width,
            icon.height,
        )?
        .SetOpacity(if enabled { 0.88 } else { 0.30 })?;
    }

    Ok(progress_slot)
}

#[expect(
    clippy::too_many_arguments,
    reason = "Compact card painting shares graphics context, layout key, track and surface layers"
)]
fn paint_compact(
    gfx: &Gfx,
    key: Key,
    track: &Track,
    _root: &ContainerVisual,
    layers: &VisualCollection,
    width: f32,
    height: f32,
    ink: Ink,
) -> Result<Option<ProgressSlot>> {
    let c = &gfx.compositor;
    let u = (width / 48.0).max(0.5);
    let light = key.look.light;
    let border = if light {
        rgba(35, 57, 83, 32)
    } else {
        rgba(255, 255, 255, 36)
    };
    let art_side = (36.0 * u).round().min(width - 6.0 * u).max(1.0);
    let art_x = ((width - art_side) / 2.0).round();
    let art_y = (7.0 * u).round();
    draw_cover(
        gfx,
        layers,
        track,
        (art_x, art_y, art_side, (8.0 * u).round()),
        border,
    )?;

    // Play/pause state glyph below the cover on a vertical side Dock.
    let glyph = if track.playing {
        TransportGlyph::Pause
    } else {
        TransportGlyph::Play
    };
    let icon = gfx.transport_brush(glyph, u * 0.72, ink)?;
    let icon_y =
        (art_y + art_side + (5.0 * u).round()).min(height - icon.height - (8.0 * u).round());
    add_visual(
        c,
        layers,
        &icon.brush.cast()?,
        (width - icon.width) / 2.0,
        icon_y,
        icon.width,
        icon.height,
    )?
    .SetOpacity(0.88)?;

    if let Some(timeline) = track.timeline {
        let bar_w = art_side;
        let bar_h = (3.0 * u).round().max(2.0);
        let bar_r = bar_h / 2.0;
        let bar_y = (height - (6.0 * u).round() - bar_h).max(art_y + art_side + 2.0);
        let track_bg = if light {
            rgba(0, 0, 0, 28)
        } else {
            rgba(255, 255, 255, 42)
        };
        let track_fill = if light {
            rgba(28, 36, 48, 220)
        } else {
            rgba(244, 247, 252, 235)
        };
        add_rounded_box(c, layers, art_x, bar_y, bar_w, bar_h, bar_r, track_bg, None)?;
        let (_, fill) = retained_rounded_box(
            c, layers, art_x, bar_y, bar_w, bar_h, bar_r, track_fill, None,
        )?;
        let slot = ProgressSlot {
            fill,
            width: bar_w,
            height: bar_h,
            radius: bar_r,
        };
        slot.update(timeline, Instant::now())?;
        return Ok(Some(slot));
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::{CardHit, hit_test, horizontal_layout};

    #[test]
    fn horizontal_hit_test_distinguishes_the_buttons_and_body() {
        let width = 250.0;
        let height = 48.0;
        let layout = horizontal_layout(width, height);

        let (px, py, ps) = layout.play;
        assert_eq!(
            hit_test(px + ps / 2.0, py + ps / 2.0, width, height, false),
            CardHit::PlayPause
        );

        let (nx, ny, ns) = layout.next;
        assert_eq!(
            hit_test(nx + ns / 2.0, ny + ns / 2.0, width, height, false),
            CardHit::Next
        );

        let (bx, by, bs) = layout.previous.unwrap_or_default();
        assert!(bs > 0.0, "the full card has room for it");
        assert_eq!(
            hit_test(bx + bs / 2.0, by + bs / 2.0, width, height, false),
            CardHit::Previous
        );

        // Artwork and title area open the full music popup.
        assert_eq!(hit_test(20.0, 24.0, width, height, false), CardHit::Body);
        assert_eq!(
            hit_test(layout.text_left + 12.0, 14.0, width, height, false),
            CardHit::Body
        );
    }

    #[test]
    fn the_short_card_keeps_play_and_next_only() {
        let (width, height) = (115.0, 48.0);
        let layout = horizontal_layout(width, height);
        assert!(layout.previous.is_none());
        assert!(layout.play.0 >= layout.art_x + layout.art_side);
    }

    #[test]
    fn compact_vertical_card_always_opens_popup() {
        assert_eq!(hit_test(24.0, 30.0, 48.0, 77.0, true), CardHit::Body);
        assert_eq!(hit_test(40.0, 60.0, 48.0, 77.0, false), CardHit::Body);
    }
}
