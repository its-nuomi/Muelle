//! Text on one line: labels, pills, badges and the search and rename fields.

use super::*;

/// Use the first letter, not the app language: media and window titles may
/// use another script. Skip punctuation, numbers and bidi isolation marks.
pub(super) fn text_reads_rtl(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}

pub(super) fn set_text_direction(format: &IDWriteTextFormat, text: &str) -> Result<()> {
    if text_reads_rtl(text) {
        // SAFETY: The format is live and belongs to the current drawing thread.
        unsafe {
            format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            // The brush is cropped to the measured text width. Keep the text
            // at physical x=0 instead of the far end of its 4096px layout box.
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
        }
    }
    Ok(())
}

pub struct EditableTextBrush {
    pub brush: CompositionSurfaceBrush,
    pub width: f32,
    pub height: f32,
    pub caret_x: f32,
    pub selection: Option<(f32, f32)>,
}

/// The interface font: Segoe UI Variable on Windows 11, Segoe UI on
/// Windows 10, which does not have it.
pub(super) fn text_font() -> windows::core::PCWSTR {
    if muelle_shell::system::is_windows_11() {
        w!("Segoe UI Variable Text")
    } else {
        w!("Segoe UI")
    }
}

pub(super) fn optical_center_origin(
    canvas_width: f32,
    canvas_height: f32,
    layout_width: f32,
    layout_height: f32,
    fallback_x: f32,
    overhang: DWRITE_OVERHANG_METRICS,
) -> Vector2 {
    let ink_left = -overhang.left;
    let ink_right = layout_width + overhang.right;
    let ink_top = -overhang.top;
    let ink_bottom = layout_height + overhang.bottom;
    let x = if ink_right > ink_left {
        canvas_width / 2.0 - (ink_left + ink_right) / 2.0
    } else {
        fallback_x
    };
    let y = if ink_bottom > ink_top {
        canvas_height / 2.0 - (ink_top + ink_bottom) / 2.0
    } else {
        0.0
    };
    Vector2 { X: x, Y: y }
}

pub(super) fn input_badge_label(text: &str) -> &str {
    match text.split_once(':') {
        Some((_, mode)) if !mode.is_empty() => mode,
        Some((language, _)) => language,
        None => text,
    }
}

impl Gfx {
    /// Creates an app-name label: a dark pill (light in light theme) with an
    /// arrow pointing at the icon: down on a bottom dock, toward the screen
    /// edge on a side dock (the label sits beside the icon there).
    pub fn label_brush(
        &self,
        text: &str,
        scale: f32,
        light: bool,
        edge: DockEdge,
    ) -> Result<LabelBrush> {
        let (pad_x, pad_y, arrow) = (11.0 * scale, 5.0 * scale, 6.0 * scale);
        let (fill, ink) = if light {
            (rgb(0.96, 0.96, 0.97, 0.92), rgb(0.0, 0.0, 0.0, 0.88))
        } else {
            (rgb(0.13, 0.13, 0.14, 0.86), rgb(1.0, 1.0, 1.0, 0.95))
        };

        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: Strings and structures passed to each call remain alive for its duration.
        let (layout, metrics) = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0 * scale,
                w!(""),
            )?;
            set_text_direction(&format, text)?;
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, 4096.0, 256.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            (layout, metrics)
        };

        let body_height = (metrics.height + 2.0 * pad_y).ceil();
        let body_width = (metrics.width + 2.0 * pad_x).ceil();
        let (width, height) = if edge.is_vertical() {
            (body_width + arrow, body_height)
        } else {
            (body_width, body_height + arrow)
        };
        // Where the pill starts: after the arrow on a left dock's label.
        let body_left = if edge == DockEdge::Left { arrow } else { 0.0 };
        // The arrow: its base on the pill (1 px into it, so no seam shows)
        // and its tip pointing at the icon.
        let (base_a, base_b, tip) = match edge {
            DockEdge::Bottom => (
                (width / 2.0 - arrow, body_height - 1.0),
                (width / 2.0 + arrow, body_height - 1.0),
                (width / 2.0, height),
            ),
            DockEdge::Left => (
                (arrow + 1.0, height / 2.0 - arrow),
                (arrow + 1.0, height / 2.0 + arrow),
                (0.0, height / 2.0),
            ),
            DockEdge::Right => (
                (body_width - 1.0, height / 2.0 - arrow),
                (body_width - 1.0, height / 2.0 + arrow),
                (width, height / 2.0),
            ),
        };
        let brush = self.draw(width as u32, height as u32, |dc| {
            let body = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: body_left,
                    top: 0.0,
                    right: body_left + body_width,
                    bottom: body_height,
                },
                radiusX: 7.0 * scale,
                radiusY: 7.0 * scale,
            };
            // SAFETY: All created objects remain alive until the end of the block.
            unsafe {
                let fill = dc.CreateSolidColorBrush(&fill, None)?;
                dc.FillRoundedRectangle(&body, &fill);

                let triangle = dc.GetFactory()?.CreatePathGeometry()?;
                let sink = triangle.Open()?;
                let point = |(x, y): (f32, f32)| Vector2 { X: x, Y: y };
                sink.BeginFigure(point(base_a), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(point(base_b));
                sink.AddLine(point(tip));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                dc.FillGeometry(&triangle, &fill, None);

                let ink = dc.CreateSolidColorBrush(&ink, None)?;
                dc.DrawTextLayout(
                    Vector2 {
                        X: body_left + pad_x,
                        Y: pad_y,
                    },
                    &layout,
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height,
        })
    }

    /// One line centered in a `side` × `side` square, to draw inside an icon.
    pub(super) fn centered_text(
        &self,
        text: &str,
        font_size: f32,
        side: f32,
    ) -> Result<IDWriteTextLayout> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: The string and the format live through each call.
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size.max(1.0),
                w!(""),
            )?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            Ok(self
                .dwrite
                .CreateTextLayout(&utf16, &format, side.max(1.0), side.max(1.0))?)
        }
    }

    /// A name on a rounded pill, cut with an ellipsis to fit `max_width`:
    /// the names beside the apps of an unfolded group.
    pub fn pill_brush(
        &self,
        text: &str,
        scale: f32,
        light: bool,
        max_width: f32,
    ) -> Result<LabelBrush> {
        let (pad_x, pad_y) = (10.0 * scale, 4.0 * scale);
        let (fill_color, ink_color) = if light {
            (rgb(0.96, 0.96, 0.97, 0.92), rgb(0.0, 0.0, 0.0, 0.88))
        } else {
            (rgb(0.13, 0.13, 0.14, 0.86), rgb(1.0, 1.0, 1.0, 0.95))
        };
        let room = (max_width - 2.0 * pad_x).max(1.0);
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: Strings and structures passed to each call remain alive for its duration.
        let (layout, metrics) = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0 * scale,
                w!(""),
            )?;
            set_text_direction(&format, text)?;
            let layout = self.dwrite.CreateTextLayout(&utf16, &format, room, 256.0)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &ellipsis,
            )?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            (layout, metrics)
        };
        let width = (metrics.width.ceil().clamp(1.0, room) + 2.0 * pad_x).ceil();
        let height = (metrics.height + 2.0 * pad_y).ceil();
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: The brushes and the layout live through the drawing calls.
            unsafe {
                let fill = dc.CreateSolidColorBrush(&fill_color, None)?;
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: 0.0,
                            top: 0.0,
                            right: width,
                            bottom: height,
                        },
                        radiusX: height / 2.0,
                        radiusY: height / 2.0,
                    },
                    &fill,
                );
                let ink = dc.CreateSolidColorBrush(&ink_color, None)?;
                dc.DrawTextLayout(
                    Vector2 { X: pad_x, Y: pad_y },
                    &layout,
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height,
        })
    }

    /// Shared temporary app tile while a shell icon is loading or unavailable.
    /// An app's notification badge (issue #74): a red pill with its count
    /// in white, or a red dot when it has no number. Drawn tall enough for
    /// the largest magnified icon and scaled down by the visual.
    pub fn badge_brush(&self, text: &str, light: bool) -> Result<LabelBrush> {
        const HEIGHT: f32 = 48.0;
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: Strings and structures passed to each call remain alive for its duration.
        let layout = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                HEIGHT * 0.62,
                w!(""),
            )?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            self.dwrite
                .CreateTextLayout(&utf16, &format, 4096.0, HEIGHT)?
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` lives for the call.
        unsafe { layout.GetMetrics(&mut metrics)? };
        // One digit stays a circle; more grow into a pill, as on macOS.
        let width = if text.is_empty() {
            HEIGHT
        } else {
            (metrics.width + HEIGHT * 0.55).max(HEIGHT).ceil()
        };
        // SAFETY: The layout lives for the drawing below.
        unsafe { layout.SetMaxWidth(width)? };
        let brush = self.draw(width as u32, HEIGHT as u32, |dc| {
            let pill = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: width,
                    bottom: HEIGHT,
                },
                radiusX: HEIGHT / 2.0,
                radiusY: HEIGHT / 2.0,
            };
            // The system red, a shade lighter in dark mode, as the
            // attention dot uses.
            let red = if light {
                rgb(1.0, 59.0 / 255.0, 48.0 / 255.0, 1.0)
            } else {
                rgb(1.0, 69.0 / 255.0, 58.0 / 255.0, 1.0)
            };
            // SAFETY: Brushes and geometry live for these drawing calls.
            unsafe {
                dc.FillRoundedRectangle(&pill, &dc.CreateSolidColorBrush(&red, None)?);
                dc.DrawTextLayout(
                    Vector2 { X: 0.0, Y: 0.0 },
                    &layout,
                    &dc.CreateSolidColorBrush(&rgb(1.0, 1.0, 1.0, 1.0), None)?,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height: HEIGHT,
        })
    }

    /// Plain text on a transparent background (menu bar).
    pub fn text_brush(&self, text: &str, scale: f32, bold: bool, ink: Ink) -> Result<LabelBrush> {
        self.text_brush_sized(text, scale, 13.0, bold, ink)
    }

    /// Compact fixed-width input source badge (macOS style): shows the IME mode
    /// glyph directly ("中", "A", "あ", "한") when present, or the language code
    /// ("EN", "FR") otherwise, keeping neighboring menu bar icons stationary.
    pub fn input_brush(&self, text: &str, scale: f32, ink: Ink) -> Result<LabelBrush> {
        let label = input_badge_label(text);
        let font_size = if label.chars().count() >= 3 {
            9.0 * scale
        } else {
            10.5 * scale
        };
        let utf16: Vec<u16> = label.encode_utf16().collect();
        let width = (24.0 * scale).round();
        let height = (16.0 * scale).round();
        let padding = (2.0 * scale).round();
        let stroke = scale.max(1.0);
        let layout_width = width - 2.0 * padding;
        // SAFETY: DirectWrite receives an owned UTF-16 buffer that lives
        // through the call.
        let (layout, origin) = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size,
                w!(""),
            )?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, layout_width, height)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &ellipsis,
            )?;
            let overhang = layout.GetOverhangMetrics()?;
            let origin =
                optical_center_origin(width, height, layout_width, height, padding, overhang);
            (layout, origin)
        };
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: The brush and layouts live for the drawing calls.
            unsafe {
                let ink = dc.CreateSolidColorBrush(&ink.color(), None)?;
                let radius = 3.5 * scale;
                ink.SetOpacity(0.85);
                dc.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: stroke / 2.0,
                            top: stroke / 2.0,
                            right: width - stroke / 2.0,
                            bottom: height - stroke / 2.0,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &ink,
                    stroke,
                    None,
                );
                ink.SetOpacity(0.95);
                dc.DrawTextLayout(origin, &layout, &ink, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            Ok(())
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height,
        })
    }

    /// Text at a chosen logical font size for the expanded usage panel.
    pub fn text_brush_sized(
        &self,
        text: &str,
        scale: f32,
        font_size: f32,
        bold: bool,
        ink: Ink,
    ) -> Result<LabelBrush> {
        self.draw_text_brush(text, scale, font_size, bold, ink, None)
    }

    /// Single line, elided to the available physical width.
    pub fn text_brush_fitted(
        &self,
        text: &str,
        scale: f32,
        font_size: f32,
        bold: bool,
        ink: Ink,
        max_width: f32,
    ) -> Result<LabelBrush> {
        self.draw_text_brush(text, scale, font_size, bold, ink, Some(max_width))
    }

    fn single_line_layout(
        &self,
        text: &str,
        scale: f32,
        font_size: f32,
    ) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS, usize)> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: Strings and structures passed to each DirectWrite call live for its duration.
        let (layout, metrics) = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size * scale,
                w!(""),
            )?;
            set_text_direction(&format, text)?;
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, 4096.0, 256.0)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            (layout, metrics)
        };
        Ok((layout, metrics, utf16.len()))
    }

    /// Renders a single-line editable text run and measures exact DirectWrite caret
    /// and selection coordinates in physical pixels.
    pub fn editable_text_brush(
        &self,
        text: &str,
        scale: f32,
        font_size: f32,
        ink: Ink,
        caret_utf16: u32,
        selection_utf16: Option<(u32, u32)>,
    ) -> Result<EditableTextBrush> {
        let (layout, metrics, len) = self.single_line_layout(text, scale, font_size)?;
        let x_of = |pos: u32| -> f32 {
            if len == 0 {
                return 0.0;
            }
            if pos as usize >= len {
                return metrics.widthIncludingTrailingWhitespace;
            }
            let (mut x, mut y) = (0.0f32, 0.0f32);
            let mut hit = DWRITE_HIT_TEST_METRICS::default();
            // SAFETY: `layout` is live and `x`, `y`, `hit` are valid output references.
            unsafe {
                if layout
                    .HitTestTextPosition(pos, false, &mut x, &mut y, &mut hit)
                    .is_ok()
                {
                    x
                } else {
                    metrics.widthIncludingTrailingWhitespace
                }
            }
        };
        let caret_x = x_of(caret_utf16);
        let selection = selection_utf16.map(|(start, end)| {
            let a = x_of(start);
            let b = x_of(end);
            (a.min(b), a.max(b))
        });
        let width = metrics.widthIncludingTrailingWhitespace.ceil().max(1.0);
        let height = metrics.height.ceil().max(1.0);
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: The brush and layout live for the drawing call.
            unsafe {
                let ink = dc.CreateSolidColorBrush(&ink.color(), None)?;
                dc.DrawTextLayout(
                    Vector2 { X: 0.0, Y: 0.0 },
                    &layout,
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        })?;
        Ok(EditableTextBrush {
            brush,
            width,
            height,
            caret_x,
            selection,
        })
    }

    /// Maps a horizontal pixel offset inside an editable text run to the nearest
    /// UTF-16 caret position using DirectWrite hit testing.
    pub fn hit_test_text_utf16(
        &self,
        text: &str,
        scale: f32,
        font_size: f32,
        x: f32,
    ) -> Result<u32> {
        if text.is_empty() {
            return Ok(0);
        }
        let (layout, _, _) = self.single_line_layout(text, scale, font_size)?;
        let mut is_trailing = BOOL(0);
        let mut is_inside = BOOL(0);
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        // SAFETY: `layout` is live and all output pointers are valid.
        unsafe {
            layout.HitTestPoint(x.max(0.0), 0.0, &mut is_trailing, &mut is_inside, &mut hit)?;
        }
        Ok(hit.textPosition + if is_trailing.as_bool() { hit.length } else { 0 })
    }

    fn draw_text_brush(
        &self,
        text: &str,
        scale: f32,
        font_size: f32,
        bold: bool,
        ink: Ink,
        fitted: Option<f32>,
    ) -> Result<LabelBrush> {
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        if fitted.is_some() {
            for unit in &mut utf16 {
                if matches!(*unit, 9..=13 | 0x85 | 0x2028 | 0x2029) {
                    *unit = u16::from(b' ');
                }
            }
        }
        let max_width = fitted.map_or(4096.0, |width| width.floor().max(1.0));
        let weight = if bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        // SAFETY: Strings and structures passed to each call remain alive for its duration.
        let (layout, metrics) = unsafe {
            let format = self.dwrite.CreateTextFormat(
                text_font(),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size * scale,
                w!(""),
            )?;
            set_text_direction(&format, text)?;
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, max_width, 256.0)?;
            if fitted.is_some() {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
                layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &ellipsis,
                )?;
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            (layout, metrics)
        };
        let (width, height) = (
            fitted.map_or_else(
                || metrics.width.ceil().max(1.0),
                |_| metrics.width.ceil().clamp(1.0, max_width),
            ),
            metrics.height.ceil().max(1.0),
        );
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: The brush and layout live for the drawing call.
            unsafe {
                let ink = dc.CreateSolidColorBrush(&ink.color(), None)?;
                dc.DrawTextLayout(
                    Vector2 { X: 0.0, Y: 0.0 },
                    &layout,
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            Ok(())
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height,
        })
    }
}
