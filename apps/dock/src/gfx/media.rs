//! Vector transport icons (shuffle, repeat) and deterministic gradient fallback
//! covers for the music island and popup, rendered with Direct2D at any DPI.

use super::*;
use windows::Win32::Graphics::Direct2D::{
    Common::{D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN},
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_LINE_JOIN_ROUND,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_STROKE_STYLE_PROPERTIES, ID2D1Brush, ID2D1Factory,
    ID2D1StrokeStyle,
};

struct GradientPreset {
    stops: [(f32, D2D1_COLOR_F); 3],
    /// Optional soft atmospheric highlight `(cx, cy, radius, color)` in 0..1 coordinates.
    glow: Option<(f32, f32, f32, D2D1_COLOR_F)>,
}

const fn srgb(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

/// Twelve curated gradients (6 warm/rich editorial + 6 atmospheric dark/light)
/// used whenever a local or SMTC track has no embedded cover artwork.
const COVER_GRADIENTS: [GradientPreset; 12] = [
    // 1. Sunset terracotta -> rose -> deep plum
    GradientPreset {
        stops: [
            (0.0, srgb(206, 112, 58, 1.0)),
            (0.52, srgb(154, 58, 66, 1.0)),
            (1.0, srgb(70, 31, 78, 1.0)),
        ],
        glow: None,
    },
    // 2. Deep pine -> sage -> warm ochre
    GradientPreset {
        stops: [
            (0.0, srgb(30, 74, 65, 1.0)),
            (0.52, srgb(95, 118, 84, 1.0)),
            (1.0, srgb(206, 178, 108, 1.0)),
        ],
        glow: None,
    },
    // 3. Midnight indigo -> twilight lavender -> warm peach
    GradientPreset {
        stops: [
            (0.0, srgb(28, 43, 92, 1.0)),
            (0.55, srgb(106, 101, 140, 1.0)),
            (1.0, srgb(232, 184, 160, 1.0)),
        ],
        glow: None,
    },
    // 4. Ocean petrol -> muted teal -> warm sand
    GradientPreset {
        stops: [
            (0.0, srgb(20, 70, 88, 1.0)),
            (0.52, srgb(84, 132, 134, 1.0)),
            (1.0, srgb(222, 209, 168, 1.0)),
        ],
        glow: None,
    },
    // 5. Burnt copper -> amber clay -> soft apricot
    GradientPreset {
        stops: [
            (0.0, srgb(144, 59, 39, 1.0)),
            (0.52, srgb(188, 112, 72, 1.0)),
            (1.0, srgb(216, 162, 138, 1.0)),
        ],
        glow: None,
    },
    // 6. Dark mulberry -> dusty wine -> rose terracotta
    GradientPreset {
        stops: [
            (0.0, srgb(72, 26, 61, 1.0)),
            (0.52, srgb(124, 66, 80, 1.0)),
            (1.0, srgb(184, 122, 98, 1.0)),
        ],
        glow: None,
    },
    // 7. Obsidian -> violet mist glow
    GradientPreset {
        stops: [
            (0.0, srgb(16, 16, 20, 1.0)),
            (0.65, srgb(32, 30, 48, 1.0)),
            (1.0, srgb(82, 74, 126, 1.0)),
        ],
        glow: Some((0.82, 0.20, 0.68, srgb(226, 224, 246, 0.72))),
    },
    // 8. Abyssal navy -> deep emerald teal glow
    GradientPreset {
        stops: [
            (0.0, srgb(18, 25, 44, 1.0)),
            (0.55, srgb(20, 56, 68, 1.0)),
            (1.0, srgb(54, 112, 128, 1.0)),
        ],
        glow: Some((0.80, 0.78, 0.65, srgb(112, 178, 194, 0.45))),
    },
    // 9. Charcoal aubergine -> amber dusk glow
    GradientPreset {
        stops: [
            (0.0, srgb(34, 33, 40, 1.0)),
            (0.55, srgb(70, 45, 66, 1.0)),
            (1.0, srgb(142, 96, 82, 1.0)),
        ],
        glow: Some((0.86, 0.82, 0.62, srgb(204, 146, 108, 0.48))),
    },
    // 10. Cool pearl -> silver slate mist
    GradientPreset {
        stops: [
            (0.0, srgb(244, 247, 251, 1.0)),
            (0.58, srgb(222, 229, 238, 1.0)),
            (1.0, srgb(182, 196, 212, 1.0)),
        ],
        glow: Some((0.76, 0.78, 0.60, srgb(154, 176, 198, 0.36))),
    },
    // 11. Warm ivory -> soft peach cream
    GradientPreset {
        stops: [
            (0.0, srgb(252, 248, 240, 1.0)),
            (0.56, srgb(245, 233, 216, 1.0)),
            (1.0, srgb(236, 206, 182, 1.0)),
        ],
        glow: Some((0.78, 0.78, 0.58, srgb(234, 190, 158, 0.42))),
    },
    // 12. Soft eucalyptus -> sage mist
    GradientPreset {
        stops: [
            (0.0, srgb(184, 204, 192, 1.0)),
            (0.55, srgb(212, 224, 212, 1.0)),
            (1.0, srgb(174, 194, 190, 1.0)),
        ],
        glow: Some((0.74, 0.22, 0.62, srgb(230, 242, 232, 0.52))),
    },
];

/// Deterministic palette index from a track's title and artist: anchored on the
/// first alphanumeric character (alphabetical grouping) mixed with a stable hash
/// so tracks sharing an initial still distribute cleanly across all 12 presets.
#[must_use]
pub fn cover_palette_index(title: &str, artist: &str) -> usize {
    let first = title
        .chars()
        .chain(artist.chars())
        .find(|ch| ch.is_alphanumeric())
        .map_or(0u32, |ch| {
            ch.to_lowercase().next().map_or(0, |lower| lower as u32)
        });
    let mut hash: u32 = 2_166_136_261;
    for byte in title
        .trim()
        .to_lowercase()
        .bytes()
        .chain(std::iter::once(0x1f))
        .chain(artist.trim().to_lowercase().bytes())
    {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    ((first.wrapping_add(hash)) as usize) % COVER_GRADIENTS.len()
}

/// Predominant RGB colour (`0.0..=255.0`) of the generated gradient preset at
/// `palette`, weighted toward vivid stops so "song colour" matches fallback
/// gradient covers the same way it matches embedded artwork.
#[must_use]
pub fn cover_palette_color(palette: usize) -> [f32; 3] {
    let preset = &COVER_GRADIENTS[palette % COVER_GRADIENTS.len()];
    let mut sum = [0.0_f32; 3];
    let mut total = 0.0_f32;
    for (_, color) in preset.stops {
        let [r, g, b] = [color.r * 255.0, color.g * 255.0, color.b * 255.0];
        let spread = (r.max(g).max(b) - r.min(g).min(b)) / 255.0;
        let weight = 0.02 + spread * spread * spread;
        for (channel, value) in sum.iter_mut().zip([r, g, b]) {
            *channel += value * weight;
        }
        total += weight;
    }
    if total > 0.0 {
        sum.map(|channel| channel / total)
    } else {
        [13.0, 27.0, 52.0]
    }
}

impl Gfx {
    /// Shuffle transport icon matching Fluent `ArrowShuffle28Regular` (28×28):
    /// continuous bottom-left→top-right arrow crossing over a gapped
    /// top-left→bottom-right arrow, with a clean diagonal slash when off.
    pub fn shuffle_brush(&self, active: bool, scale: f32, ink: Ink) -> Result<LabelBrush> {
        let side = (18.0 * scale).round().max(1.0);
        let brush = self.draw(side as u32, side as u32, |dc| {
            paint_shuffle(dc, side, active, ink)
        })?;
        Ok(LabelBrush {
            brush,
            width: side,
            height: side,
        })
    }

    /// Repeat transport icon: loop arrows (All), slashed loop (Off), or loop
    /// with a `"1"` badge (One).
    pub fn repeat_brush(&self, mode: RepeatGlyph, scale: f32, ink: Ink) -> Result<LabelBrush> {
        let side = (18.0 * scale).round().max(1.0);
        let brush = self.draw(side as u32, side as u32, |dc| {
            paint_repeat(dc, side, mode, ink)
        })?;
        Ok(LabelBrush {
            brush,
            width: side,
            height: side,
        })
    }

    /// Playlist / music-library icon: three dots and three rounded lines
    /// symmetrically centered on a 20×20 grid so it sits dead-center inside
    /// circular and rounded-square buttons at every DPI.
    pub fn library_brush(&self, scale: f32, ink: Ink) -> Result<LabelBrush> {
        let side = (16.0 * scale).round().max(1.0);
        let brush = self.draw(side as u32, side as u32, |dc| paint_library(dc, side, ink))?;
        Ok(LabelBrush {
            brush,
            width: side,
            height: side,
        })
    }

    /// Solid vector media transport icon (`Previous`, `Play`, `Pause`, `Next`),
    /// optically centered on a 20×20 grid at any DPI.
    pub fn transport_brush(
        &self,
        glyph: TransportGlyph,
        scale: f32,
        ink: Ink,
    ) -> Result<LabelBrush> {
        let side = (18.0 * scale).round().max(1.0);
        let brush = self.draw(side as u32, side as u32, |dc| {
            paint_transport(dc, side, glyph, ink)
        })?;
        Ok(LabelBrush {
            brush,
            width: side,
            height: side,
        })
    }

    /// Deterministic gradient cover art for tracks without embedded artwork.
    /// Pass `radius = side as f32 / 2.0` for circular triggers or a corner
    /// radius for rounded square popup/list thumbnails.
    pub fn gradient_cover_brush(
        &self,
        title: &str,
        artist: &str,
        side: u32,
        radius: f32,
    ) -> Result<CompositionSurfaceBrush> {
        let preset = &COVER_GRADIENTS[cover_palette_index(title, artist)];
        let side = side.max(1);
        self.draw(side, side, |dc| {
            paint_gradient_cover(dc, side as f32, radius, preset)
        })
    }
}

struct MediaPen<'a> {
    dc: &'a ID2D1DeviceContext,
    factory: ID2D1Factory,
    unit: f32,
    stroke: f32,
    round: ID2D1StrokeStyle,
    ink: ID2D1Brush,
    clear: ID2D1Brush,
}

impl<'a> MediaPen<'a> {
    fn new(
        dc: &'a ID2D1DeviceContext,
        side: f32,
        grid: f32,
        stroke_units: f32,
        ink: Ink,
    ) -> Result<Self> {
        let unit = side / grid;
        let stroke = (stroke_units * unit).max(1.2);
        // SAFETY: Factory, stroke style and brushes belong to the live drawing context.
        unsafe {
            let factory = dc.GetFactory()?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            let ink_brush: ID2D1Brush = dc.CreateSolidColorBrush(&ink.color(), None)?.cast()?;
            let clear: ID2D1Brush = dc.CreateSolidColorBrush(&TRANSPARENT, None)?.cast()?;
            Ok(Self {
                dc,
                factory,
                unit,
                stroke,
                round,
                ink: ink_brush,
                clear,
            })
        }
    }

    fn pt(&self, x: f32, y: f32) -> Vector2 {
        Vector2::new(x * self.unit, y * self.unit)
    }

    fn stroke_polyline(&self, points: &[(f32, f32)], brush: &ID2D1Brush, width: f32) -> Result<()> {
        let Some(&(first_x, first_y)) = points.first() else {
            return Ok(());
        };
        // SAFETY: Path geometry and sink stay alive for the drawing call.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(self.pt(first_x, first_y), D2D1_FIGURE_BEGIN_HOLLOW);
            for &(x, y) in &points[1..] {
                sink.AddLine(self.pt(x, y));
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            self.dc.DrawGeometry(&path, brush, width, Some(&self.round));
        }
        Ok(())
    }

    fn draw_slash(&self, from: (f32, f32), to: (f32, f32)) {
        let start = self.pt(from.0, from.1);
        let end = self.pt(to.0, to.1);
        // SAFETY: Brushes and stroke style live for both drawing calls, and the
        // blend mode is always restored before returning.
        unsafe {
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            self.dc.DrawLine(
                start,
                end,
                &self.clear,
                self.stroke * 2.4,
                Some(&self.round),
            );
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            self.dc
                .DrawLine(start, end, &self.ink, self.stroke, Some(&self.round));
        }
    }
}

fn paint_shuffle(dc: &ID2D1DeviceContext, side: f32, active: bool, ink: Ink) -> Result<()> {
    // 28×28 Fluent ArrowShuffle28Regular grid (2.0-unit stroke).
    let pen = MediaPen::new(dc, side, 28.0, 2.0, ink)?;
    // SAFETY: Geometries, sinks and brushes stay alive through every draw call,
    // and the blend mode is restored to SOURCE_OVER before returning.
    unsafe {
        // Under-passing curve: top-left (4, 9) -> bottom-right (23.2, 19).
        let under = pen.factory.CreatePathGeometry()?;
        let sink = under.Open()?;
        sink.BeginFigure(pen.pt(4.0, 9.0), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pen.pt(10.2, 9.0),
            point2: pen.pt(16.6, 19.0),
            point3: pen.pt(23.2, 19.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        dc.DrawGeometry(&under, &pen.ink, pen.stroke, Some(&pen.round));

        // Over-passing curve: bottom-left (4, 19) -> top-right (23.2, 9).
        let over = pen.factory.CreatePathGeometry()?;
        let sink = over.Open()?;
        sink.BeginFigure(pen.pt(4.0, 19.0), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pen.pt(10.2, 19.0),
            point2: pen.pt(16.6, 9.0),
            point3: pen.pt(23.2, 9.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        // Clean crossing break on the under-passing curve, matching the SVG gap.
        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
        dc.DrawGeometry(&over, &pen.clear, pen.stroke * 2.25, Some(&pen.round));
        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        dc.DrawGeometry(&over, &pen.ink, pen.stroke, Some(&pen.round));
    }
    // Top-right and bottom-right 3-unit chevrons matching the 28×28 SVG tips.
    pen.stroke_polyline(
        &[(21.0, 6.0), (24.0, 9.0), (21.0, 12.0)],
        &pen.ink,
        pen.stroke,
    )?;
    pen.stroke_polyline(
        &[(21.0, 16.0), (24.0, 19.0), (21.0, 22.0)],
        &pen.ink,
        pen.stroke,
    )?;
    if !active {
        pen.draw_slash((4.2, 4.2), (23.8, 23.8));
    }
    Ok(())
}

fn paint_repeat(dc: &ID2D1DeviceContext, side: f32, mode: RepeatGlyph, ink: Ink) -> Result<()> {
    let pen = MediaPen::new(dc, side, 20.0, 1.65, ink)?;
    // SAFETY: Path geometry and brushes stay alive through the drawing calls.
    unsafe {
        let path = pen.factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        // Upper loop arc ending in a right-pointing arrow.
        sink.BeginFigure(pen.pt(3.8, 11.4), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pen.pt(2.5, 8.2),
            point2: pen.pt(4.4, 4.6),
            point3: pen.pt(8.0, 4.6),
        });
        sink.AddLine(pen.pt(14.2, 4.6));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        // Lower loop arc (180° symmetric) ending in a left-pointing arrow.
        sink.BeginFigure(pen.pt(16.2, 8.6), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pen.pt(17.5, 11.8),
            point2: pen.pt(15.6, 15.4),
            point3: pen.pt(12.0, 15.4),
        });
        sink.AddLine(pen.pt(5.8, 15.4));
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        dc.DrawGeometry(&path, &pen.ink, pen.stroke, Some(&pen.round));
    }
    pen.stroke_polyline(
        &[(11.8, 2.3), (14.4, 4.6), (11.8, 6.9)],
        &pen.ink,
        pen.stroke,
    )?;
    pen.stroke_polyline(
        &[(8.2, 13.1), (5.6, 15.4), (8.2, 17.7)],
        &pen.ink,
        pen.stroke,
    )?;
    match mode {
        RepeatGlyph::All => {}
        RepeatGlyph::Off => pen.draw_slash((2.8, 2.8), (17.2, 17.2)),
        RepeatGlyph::One => {
            let center = pen.pt(14.2, 14.2);
            let cutout = D2D1_ELLIPSE {
                point: center,
                radiusX: 5.1 * pen.unit,
                radiusY: 5.1 * pen.unit,
            };
            let badge = D2D1_ELLIPSE {
                point: center,
                radiusX: 4.1 * pen.unit,
                radiusY: 4.1 * pen.unit,
            };
            // SAFETY: Blend mode is paired and restored to SOURCE_OVER below.
            unsafe {
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
                dc.FillEllipse(&cutout, &pen.clear);
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                dc.FillEllipse(&badge, &pen.ink);
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            }
            let drawn = pen.stroke_polyline(
                &[(13.2, 13.1), (14.4, 12.0), (14.4, 16.3)],
                &pen.clear,
                (1.35 * pen.unit).max(1.1),
            );
            // SAFETY: Always restore SOURCE_OVER even if stroking returned an error.
            unsafe {
                dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            }
            drawn?;
        }
    }
    Ok(())
}

fn paint_library(dc: &ID2D1DeviceContext, side: f32, ink: Ink) -> Result<()> {
    // 20×20 symmetric grid:
    // Left ink edge: dot cx(4.15) - r(1.05) = 3.10
    // Right ink edge: bar end(16.05) + stroke/2(0.85) = 16.90
    // 3.10 + 16.90 = 20.00 -> exact horizontal center = 10.00.
    // Vertical rows: 5.5, 10.0, 14.5 -> exact vertical center = 10.00.
    let pen = MediaPen::new(dc, side, 20.0, 1.7, ink)?;
    let dot_r = (1.05 * pen.unit).max(0.95);
    // SAFETY: Brush, stroke style and ellipses stay alive through every draw call.
    unsafe {
        for y in [5.5, 10.0, 14.5] {
            let dot = D2D1_ELLIPSE {
                point: pen.pt(4.15, y),
                radiusX: dot_r,
                radiusY: dot_r,
            };
            dc.FillEllipse(&dot, &pen.ink);
            dc.DrawLine(
                pen.pt(7.7, y),
                pen.pt(16.05, y),
                &pen.ink,
                pen.stroke,
                Some(&pen.round),
            );
        }
    }
    Ok(())
}

fn paint_transport(
    dc: &ID2D1DeviceContext,
    side: f32,
    glyph: TransportGlyph,
    ink: Ink,
) -> Result<()> {
    let pen = MediaPen::new(dc, side, 20.0, 1.5, ink)?;
    let fill_rounded = |left: f32, top: f32, right: f32, bottom: f32, radius: f32| {
        let rect = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: left * pen.unit,
                top: top * pen.unit,
                right: right * pen.unit,
                bottom: bottom * pen.unit,
            },
            radiusX: radius * pen.unit,
            radiusY: radius * pen.unit,
        };
        // SAFETY: `pen.ink` lives through the synchronous draw call.
        unsafe {
            dc.FillRoundedRectangle(&rect, &pen.ink);
        }
    };
    let fill_triangle = |p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)| -> Result<()> {
        // SAFETY: Path geometry and sink live for both fill and rounded-corner stroke.
        unsafe {
            let path = pen.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(pen.pt(p0.0, p0.1), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(pen.pt(p1.0, p1.1));
            sink.AddLine(pen.pt(p2.0, p2.1));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            dc.FillGeometry(&path, &pen.ink, None);
            // Soft round join removes sharp pixel spikes at the triangle vertices.
            dc.DrawGeometry(&path, &pen.ink, (1.1 * pen.unit).max(0.8), Some(&pen.round));
        }
        Ok(())
    };
    match glyph {
        TransportGlyph::Pause => {
            fill_rounded(5.4, 4.3, 8.5, 15.7, 1.1);
            fill_rounded(11.5, 4.3, 14.6, 15.7, 1.1);
        }
        TransportGlyph::Play => {
            // Optically shifted slightly right so the triangle's visual center
            // sits dead-center inside circular buttons.
            fill_triangle((6.6, 4.7), (15.4, 10.0), (6.6, 15.3))?;
        }
        TransportGlyph::Previous => {
            fill_rounded(4.4, 5.1, 6.2, 14.9, 0.8);
            fill_triangle((7.2, 10.0), (15.0, 5.4), (15.0, 14.6))?;
        }
        TransportGlyph::Next => {
            fill_triangle((5.0, 5.4), (12.8, 10.0), (5.0, 14.6))?;
            fill_rounded(13.8, 5.1, 15.6, 14.9, 0.8);
        }
    }
    Ok(())
}

fn paint_gradient_cover(
    dc: &ID2D1DeviceContext,
    side: f32,
    radius: f32,
    preset: &GradientPreset,
) -> Result<()> {
    let radius = radius.min(side / 2.0);
    let rounded = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: side,
            bottom: side,
        },
        radiusX: radius,
        radiusY: radius,
    };
    let stops = preset
        .stops
        .map(|(position, color)| D2D1_GRADIENT_STOP { position, color });
    // SAFETY: Brushes, geometries and stop collections live through every draw call.
    unsafe {
        let collection = dc.CreateGradientStopCollection(
            &stops,
            D2D1_COLOR_SPACE_SRGB,
            D2D1_COLOR_SPACE_SRGB,
            D2D1_BUFFER_PRECISION_8BPC_UNORM,
            D2D1_EXTEND_MODE_CLAMP,
            D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
        )?;
        let gradient = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2::new(0.0, 0.0),
                endPoint: Vector2::new(side, side),
            },
            None,
            &collection,
        )?;
        dc.FillRoundedRectangle(&rounded, &gradient);

        if let Some((gx, gy, gr, color)) = preset.glow {
            let glow_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color,
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F { a: 0.0, ..color },
                },
            ];
            let glow_collection = dc.CreateGradientStopCollection(
                &glow_stops,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_COLOR_SPACE_SRGB,
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                D2D1_EXTEND_MODE_CLAMP,
                D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
            )?;
            let radial = dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: Vector2::new(gx * side, gy * side),
                    gradientOriginOffset: Vector2::new(0.0, 0.0),
                    radiusX: gr * side,
                    radiusY: gr * side,
                },
                None,
                &glow_collection,
            )?;
            dc.FillRoundedRectangle(&rounded, &radial);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_palette_index_is_deterministic_and_covers_all_presets() {
        assert_eq!(
            cover_palette_index("Querer Querernos", "Canserbero"),
            cover_palette_index("querer querernos", "Canserbero")
        );
        let mut seen = [false; COVER_GRADIENTS.len()];
        for letter in 'a'..='z' {
            for idx in 0..4 {
                let title = format!("{letter} Song {idx}");
                seen[cover_palette_index(&title, "Artist")] = true;
            }
        }
        assert!(seen.iter().all(|hit| *hit));
    }

    #[test]
    #[ignore = "Offscreen compositor surfaces only; no desktop or settings changes"]
    fn shuffle_repeat_and_gradient_covers_render_at_every_scale_and_state() -> Result<()> {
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
            for ink in [Ink::Light, Ink::Dark] {
                for active in [false, true] {
                    let icon = gfx.shuffle_brush(active, scale, ink)?;
                    assert!(icon.width > 0.0 && icon.height == icon.width);
                    assert!(icon.brush.Surface().is_ok());
                }
                for mode in [RepeatGlyph::Off, RepeatGlyph::All, RepeatGlyph::One] {
                    let icon = gfx.repeat_brush(mode, scale, ink)?;
                    assert!(icon.width > 0.0 && icon.height == icon.width);
                    assert!(icon.brush.Surface().is_ok());
                }
                let library = gfx.library_brush(scale, ink)?;
                assert!(library.width > 0.0 && library.height == library.width);
                assert!(library.brush.Surface().is_ok());
                for glyph in [
                    TransportGlyph::Previous,
                    TransportGlyph::Play,
                    TransportGlyph::Pause,
                    TransportGlyph::Next,
                ] {
                    let icon = gfx.transport_brush(glyph, scale, ink)?;
                    assert!(icon.width > 0.0 && icon.height == icon.width);
                    assert!(icon.brush.Surface().is_ok());
                }
            }
            let side = (34.0 * scale).round() as u32;
            let cover = gfx.gradient_cover_brush("Midnight City", "M83", side, 8.0 * scale)?;
            assert!(cover.Surface().is_ok());
        }
        Ok(())
    }
}
