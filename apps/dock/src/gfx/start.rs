//! The Start button's two pictures on the Dock (`StartIcon`): the white
//! Windows logo on a blue tile, or the logo alone in light greys.

use super::*;
use windows::Win32::Graphics::Direct2D::D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES;

/// `0xRRGGBB` as an opaque color.
const fn hex(value: u32) -> D2D1_COLOR_F {
    rgb(
        ((value >> 16) & 0xff) as f32 / 255.0,
        ((value >> 8) & 0xff) as f32 / 255.0,
        (value & 0xff) as f32 / 255.0,
        1.0,
    )
}

impl Gfx {
    /// `margin`: the tile's inset as a fraction of `side`, matching the other
    /// tiles while every icon is on one (`tiles::inset_for`).
    /// `logo_fraction`: the Windows logo's side as a fraction of `side`.
    pub fn start_brush(
        &self,
        side: u32,
        margin: f32,
        logo_fraction: f32,
    ) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        self.draw(side, side, |dc| {
            // Same margin and corner ratio as a macOS app icon.
            let inset = size * margin;
            let tile = D2D_RECT_F {
                left: inset,
                top: inset,
                right: size - inset,
                bottom: size - inset,
            };
            let radius = (size - 2.0 * inset) * 0.225;
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgb(0.40, 0.80, 1.0, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgb(0.04, 0.42, 0.95, 1.0),
                },
            ];
            // SAFETY: Brushes and geometry live for the duration of the drawing calls.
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
                        startPoint: Vector2 {
                            X: 0.0,
                            Y: tile.top,
                        },
                        endPoint: Vector2 {
                            X: 0.0,
                            Y: tile.bottom,
                        },
                    },
                    None,
                    &collection,
                )?;
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: tile,
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &gradient,
                );

                // The Windows logo: four square panes split by a thin gap
                // (0.85 of 18.5 units in its SVG), on whole pixels so the
                // edges stay sharp at every icon size.
                let white = dc.CreateSolidColorBrush(&rgb(1.0, 1.0, 1.0, 0.97), None)?;
                let logo = (size * logo_fraction).round();
                let gap = (logo * 0.046).round().max(1.0);
                let pane = ((logo - gap) / 2.0).floor();
                let origin = ((size - (2.0 * pane + gap)) / 2.0).round();
                for row in 0..2 {
                    for column in 0..2 {
                        let left = origin + column as f32 * (pane + gap);
                        let top = origin + row as f32 * (pane + gap);
                        dc.FillRectangle(
                            &D2D_RECT_F {
                                left,
                                top,
                                right: left + pane,
                                bottom: top + pane,
                            },
                            &white,
                        );
                    }
                }
            }
            Ok(())
        })
    }

    /// The Windows logo alone, with no tile (`StartIcon::Logo`), as in its
    /// SVG: three panes in one radial grey around the centre and the top
    /// left one lit white along its diagonal. `logo_fraction`: the logo's
    /// side as a fraction of `side`.
    pub fn start_logo_brush(
        &self,
        side: u32,
        logo_fraction: f32,
    ) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        self.draw(side, side, |dc| {
            // On whole pixels, like the tile's logo, so the edges stay sharp.
            let logo = (size * logo_fraction).round();
            // The gap: 0.41 of the SVG's 9.25 units.
            let gap = (logo * 0.044).round().max(1.0);
            let pane = ((logo - gap) / 2.0).floor();
            let span = 2.0 * pane + gap;
            let origin = ((size - span) / 2.0).round();
            let unit = span / 9.25;
            let at = |units: f32| origin + units * unit;
            let gradient = |stops: &[D2D1_GRADIENT_STOP]| {
                // SAFETY: Reads the stops during the call.
                unsafe {
                    dc.CreateGradientStopCollection(
                        stops,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_BUFFER_PRECISION_8BPC_UNORM,
                        D2D1_EXTEND_MODE_CLAMP,
                        D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                    )
                }
            };
            let stop = |position: f32, color: u32| D2D1_GRADIENT_STOP {
                position,
                color: hex(color),
            };
            let greys = gradient(&[
                stop(0.0, 0xCDCDCF),
                stop(0.430_686, 0xC7C7C9),
                stop(1.0, 0xD7D7D7),
            ])?;
            let lit = gradient(&[stop(0.514_473, 0xFFFFFF), stop(0.870_412, 0xCCCCCE)])?;
            // SAFETY: Brushes live for the duration of the drawing calls.
            unsafe {
                let radial = dc.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: Vector2::new(at(4.625), at(4.625)),
                        gradientOriginOffset: Vector2::new(0.0, 0.0),
                        radiusX: 4.625 * unit,
                        radiusY: 4.625 * unit,
                    },
                    None,
                    &greys,
                )?;
                let diagonal = dc.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2::new(at(0.625), at(0.625)),
                        endPoint: Vector2::new(at(4.625), at(4.625)),
                    },
                    None,
                    &lit,
                )?;
                for row in 0..2 {
                    for column in 0..2 {
                        let left = origin + column as f32 * (pane + gap);
                        let top = origin + row as f32 * (pane + gap);
                        let rect = D2D_RECT_F {
                            left,
                            top,
                            right: left + pane,
                            bottom: top + pane,
                        };
                        if row == 0 && column == 0 {
                            dc.FillRectangle(&rect, &diagonal);
                        } else {
                            dc.FillRectangle(&rect, &radial);
                        }
                    }
                }
            }
            Ok(())
        })
    }
}
