//! Dock tiles that are drawn rather than read from an app: groups, the
//! placeholder of a missing icon and the close button of a preview.

use super::*;

fn color_float(color: Color) -> D2D1_COLOR_F {
    rgb(
        f32::from(color.R) / 255.0,
        f32::from(color.G) / 255.0,
        f32::from(color.B) / 255.0,
        f32::from(color.A) / 255.0,
    )
}

impl Gfx {
    /// A group's icon: a frosted rounded square with a rim, holding the first
    /// apps' icons in a 2×2 grid, so a group never looks like a single app.
    /// With more than four apps the last cell counts the others. `icons` are
    /// the first apps' images (`None` while one is loading); `count` is how
    /// many apps the group has.
    pub fn group_brush(
        &self,
        side: u32,
        icons: &[Option<&IconImage>],
        count: usize,
        style: GroupStyle,
    ) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        let inset = size * 0.02;
        let tile = size - 2.0 * inset;
        let radius = tile * 0.225;
        let pad = tile * 0.075;
        let gap = tile * 0.05;
        let cell = (tile - 2.0 * pad - gap) / 2.0;
        let stroke = (size * 0.012).max(0.8);
        let more = if count > 4 {
            Some(self.centered_text(&format!("+{}", count - 3), cell * 0.5, cell)?)
        } else {
            None
        };
        self.draw(side, side, |dc| {
            let half = stroke / 2.0;
            // SAFETY: Brushes, the text layout and the images stay alive
            // through the drawing calls.
            unsafe {
                let fill = dc.CreateSolidColorBrush(&color_float(style.fill), None)?;
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: inset,
                            top: inset,
                            right: size - inset,
                            bottom: size - inset,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &fill,
                );
                let gradient = |colors: &[(f32, Color)]| -> Result<_> {
                    let stops: Vec<_> = colors
                        .iter()
                        .map(|(position, color)| D2D1_GRADIENT_STOP {
                            position: *position,
                            color: color_float(*color),
                        })
                        .collect();
                    let collection = dc.CreateGradientStopCollection(
                        &stops,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_BUFFER_PRECISION_8BPC_UNORM,
                        D2D1_EXTEND_MODE_CLAMP,
                        D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                    )?;
                    Ok(dc.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: Vector2::new(inset, inset),
                            endPoint: Vector2::new(size - inset, size - inset),
                        },
                        None,
                        &collection,
                    )?)
                };
                let sheen = gradient(&[
                    (0.0, style.sheen),
                    (
                        0.6,
                        Color {
                            A: 0,
                            ..style.sheen
                        },
                    ),
                    (1.0, style.sheen),
                ])?;
                dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: inset,
                            top: inset,
                            right: size - inset,
                            bottom: size - inset,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &sheen,
                );
                let rim = gradient(&[
                    (0.0, style.rim_top),
                    (0.5, style.rim_bottom),
                    (1.0, style.rim_top),
                ])?;
                dc.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: inset + half,
                            top: inset + half,
                            right: size - inset - half,
                            bottom: size - inset - half,
                        },
                        radiusX: (radius - half).max(0.0),
                        radiusY: (radius - half).max(0.0),
                    },
                    &rim,
                    stroke,
                    None,
                );
                let slot = dc.CreateSolidColorBrush(&color_float(style.slot), None)?;
                let ink = dc.CreateSolidColorBrush(&color_float(style.ink), None)?;
                for index in 0..count.min(4) {
                    let left = inset + pad + (index % 2) as f32 * (cell + gap);
                    let top = inset + pad + (index / 2) as f32 * (cell + gap);
                    let rect = D2D_RECT_F {
                        left,
                        top,
                        right: left + cell,
                        bottom: top + cell,
                    };
                    let rounded = D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: cell * 0.22,
                        radiusY: cell * 0.22,
                    };
                    if index == 3
                        && let Some(more) = &more
                    {
                        dc.FillRoundedRectangle(&rounded, &slot);
                        dc.DrawTextLayout(
                            Vector2 { X: left, Y: top },
                            more,
                            &ink,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    } else if let Some(Some(icon)) = icons.get(index) {
                        draw_image_in(dc, icon, rect, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC)?;
                    } else {
                        dc.FillRoundedRectangle(&rounded, &slot);
                    }
                }
            }
            Ok(())
        })
    }

    pub fn placeholder_brush(&self, side: u32, light: bool) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        self.draw(side, side, |dc| {
            let tile = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: size * 0.08,
                    top: size * 0.08,
                    right: size * 0.92,
                    bottom: size * 0.92,
                },
                radiusX: size * 0.18,
                radiusY: size * 0.18,
            };
            let shade = if light { 0.72 } else { 0.36 };
            // SAFETY: Geometry and brushes remain valid for these drawing calls.
            unsafe {
                let fill = dc.CreateSolidColorBrush(&rgb(shade, shade, shade, 1.0), None)?;
                dc.FillRoundedRectangle(&tile, &fill);
                let ink = dc.CreateSolidColorBrush(&rgb(1.0, 1.0, 1.0, 0.7), None)?;
                dc.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: size * 0.27,
                            top: size * 0.28,
                            right: size * 0.73,
                            bottom: size * 0.72,
                        },
                        radiusX: size * 0.04,
                        radiusY: size * 0.04,
                    },
                    &ink,
                    (size * 0.035).max(1.0),
                    None,
                );
            }
            Ok(())
        })
    }

    /// Circular "✕" close button for preview thumbnails and notification banners.
    pub fn close_button_brush(
        &self,
        side: u32,
        hovered: bool,
        light: bool,
    ) -> Result<CompositionSurfaceBrush> {
        let size = side as f32;
        self.draw(side, side, |dc| {
            let center = size / 2.0;
            let radius = (size / 2.0) - 1.0;
            let ellipse = D2D1_ELLIPSE {
                point: Vector2 {
                    X: center,
                    Y: center,
                },
                radiusX: radius,
                radiusY: radius,
            };
            // SAFETY: Direct2D drawing calls with valid brushes.
            unsafe {
                let (bg_color, cross_color) = if hovered {
                    // macOS traffic-light close button red when hovered
                    (rgb(1.0, 0.37, 0.34, 1.0), rgb(1.0, 1.0, 1.0, 0.95))
                } else if light {
                    (rgb(0.0, 0.0, 0.0, 0.22), rgb(1.0, 1.0, 1.0, 0.9))
                } else {
                    (rgb(1.0, 1.0, 1.0, 0.22), rgb(1.0, 1.0, 1.0, 0.9))
                };
                let bg_brush = dc.CreateSolidColorBrush(&bg_color, None)?;
                dc.FillEllipse(&ellipse, &bg_brush);

                let cross_brush = dc.CreateSolidColorBrush(&cross_color, None)?;
                let arm = radius * 0.42;
                let stroke_width = (size * 0.08).max(1.2);
                dc.DrawLine(
                    Vector2 {
                        X: center - arm,
                        Y: center - arm,
                    },
                    Vector2 {
                        X: center + arm,
                        Y: center + arm,
                    },
                    &cross_brush,
                    stroke_width,
                    None,
                );
                dc.DrawLine(
                    Vector2 {
                        X: center - arm,
                        Y: center + arm,
                    },
                    Vector2 {
                        X: center + arm,
                        Y: center - arm,
                    },
                    &cross_brush,
                    stroke_width,
                    None,
                );
            }
            Ok(())
        })
    }
}
