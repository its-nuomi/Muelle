//! Text on several lines, centred in a box.

use super::*;
use anyhow::Context;

impl Gfx {
    /// `text` centred in `room` pixels, at the first of `fonts` (pixel sizes,
    /// largest first) that shows it whole without breaking a word; the last
    /// one ends in an ellipsis if it must.
    pub fn paragraph_brush(
        &self,
        text: &str,
        (width, height): (f32, f32),
        fonts: &[f32],
        ink: Ink,
    ) -> Result<LabelBrush> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let (width, height) = (width.floor().max(1.0), height.floor().max(1.0));
        let mut chosen = None;
        for &font in fonts {
            // SAFETY: Strings and structures live through each call.
            let (layout, fits) = unsafe {
                let format = self.dwrite.CreateTextFormat(
                    text_font(),
                    None,
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    font,
                    w!(""),
                )?;
                set_text_direction(&format, text)?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let layout = self
                    .dwrite
                    .CreateTextLayout(&utf16, &format, width, height)?;
                // Measured before trimming, which hides the lines left over.
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                let whole_words = layout.DetermineMinWidth()? <= width;
                let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
                layout.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &ellipsis,
                )?;
                (layout, whole_words && metrics.height <= height)
            };
            chosen = Some(layout);
            if fits {
                break;
            }
        }
        let layout = chosen.context("paragraph without font sizes")?;
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: The brush and layout live for the drawing call.
            unsafe {
                let ink = dc.CreateSolidColorBrush(&ink.color(), None)?;
                dc.DrawTextLayout(
                    Vector2::default(),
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
