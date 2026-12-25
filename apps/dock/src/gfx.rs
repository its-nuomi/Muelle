//! Graphics device connecting the Windows compositor to Direct2D, allowing
//! icons and masks to be drawn on compositor surfaces.

#[path = "gfx/backdrop.rs"]
mod backdrop;
#[path = "gfx/fitness.rs"]
pub(crate) mod fitness;
#[path = "gfx/media.rs"]
pub(crate) mod media;
#[path = "gfx/paragraph.rs"]
mod paragraph;
#[cfg(test)]
#[path = "gfx/recovery_tests.rs"]
mod recovery_tests;
#[path = "gfx/start.rs"]
mod start;
#[cfg(test)]
#[path = "gfx/startup_tests.rs"]
mod startup_tests;
#[path = "gfx/status.rs"]
mod status;
#[path = "gfx/text.rs"]
mod text;
#[path = "gfx/tiles.rs"]
mod tiles;
#[path = "gfx/weather.rs"]
mod weather;

use text::{set_text_direction, text_font};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeatherGlyph {
    Sun,
    Moon,
    PartlyCloudy,
    NightCloud,
    Cloud,
    Fog,
    Rain,
    Snow,
    Storm,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepeatGlyph {
    Off,
    All,
    One,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransportGlyph {
    Previous,
    Play,
    Pause,
    Next,
}

use anyhow::{Context, Result};
use muelle_core::frame::DockEdge;
use muelle_shell::{icons::IconImage, system::icon_font};
use windows::{
    Foundation::Size,
    Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat},
    UI::{
        Color,
        Composition::{
            CompositionDrawingSurface, CompositionGraphicsDevice, CompositionStretch,
            CompositionSurfaceBrush, Compositor,
        },
    },
    Win32::{
        Foundation::{HMODULE, POINT},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT,
                    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
                    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
                    D2D1_PIXEL_FORMAT,
                },
                D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
                D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                D2D1_COLOR_SPACE_SRGB, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
                D2D1_EXTEND_MODE_CLAMP, D2D1_INTERPOLATION_MODE,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
                D2D1_PRIMITIVE_BLEND_COPY, D2D1_PRIMITIVE_BLEND_SOURCE_OVER, D2D1_ROUNDED_RECT,
                D2D1CreateDevice, ID2D1Device, ID2D1DeviceContext, ID2D1Multithread,
            },
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_HIT_TEST_METRICS, DWRITE_MEASURING_MODE_NATURAL, DWRITE_OVERHANG_METRICS,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
                DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
                DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
                IDWriteTextFormat, IDWriteTextLayout,
            },
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
        System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop},
    },
    core::{BOOL, Interface, w},
};
use windows_numerics::{Matrix3x2, Vector2};

const TRANSPARENT: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};
const WHITE: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

/// Static coating for a cached group tile. The scene supplies its own palette;
/// drawing also stays usable by diagnostics without app/theme globals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroupStyle {
    pub fill: Color,
    pub sheen: Color,
    pub rim_top: Color,
    pub rim_bottom: Color,
    pub slot: Color,
    pub ink: Color,
}

pub struct LabelBrush {
    pub brush: CompositionSurfaceBrush,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone)]
pub struct Gfx {
    pub compositor: Compositor,
    graphics: CompositionGraphicsDevice,
    d3d: ID3D11Device,
    // Surfaces depend on this device, so it must outlive them.
    _d2d: ID2D1Device,
    dwrite: IDWriteFactory,
    on_error: Option<fn(&anyhow::Error)>,
}

impl Gfx {
    /// Submit deferred drawing/destruction work on the owning UI thread.
    /// Use only for coalesced idle maintenance, never per frame or per surface.
    pub(crate) fn flush_released_drawings(&self) -> Result<()> {
        // Keep pipeline state and live resources intact. Flush is asynchronous;
        // no GPU wait, device reset or operation on another app's device.
        unsafe {
            let context = self.d3d.GetImmediateContext()?;
            let threading: ID2D1Multithread = self._d2d.GetFactory()?.cast()?;
            // Explicit D3D calls must share D2D's factory lock. All fallible
            // setup is outside the lock, keeping Enter/Leave balanced.
            threading.Enter();
            context.Flush();
            threading.Leave();
        }
        Ok(())
    }
    pub fn new() -> Result<Self> {
        let compositor = Compositor::new().context("inicio gráfico: crear el compositor")?;
        // SAFETY: D3D writes only to the initialized output slot; the returned
        // device is immediately wrapped in an owned COM interface.
        let (d3d, d2d, graphics) = unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                // The device is shared with Windows Composition. Do not opt
                // out of D3D safety or D2D's inherited factory protection.
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )
            .context("inicio gráfico: crear el dispositivo Direct3D WARP")?;
            let d3d = d3d.context("Direct3D no devolvió un dispositivo")?;
            let dxgi: IDXGIDevice = d3d.cast().context("inicio gráfico: obtener DXGI")?;
            let d2d = D2D1CreateDevice(&dxgi, None).context("inicio gráfico: crear Direct2D")?;
            let graphics = compositor
                .cast::<ICompositorInterop>()?
                .CreateGraphicsDevice(&d2d)
                .context("inicio gráfico: asociar Direct2D al compositor")?;
            (d3d, d2d, graphics)
        };
        Ok(Self {
            compositor,
            graphics,
            d3d,
            _d2d: d2d,
            dwrite: unsafe {
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                    .context("inicio gráfico: crear DirectWrite")?
            },
            on_error: None,
        })
    }

    pub fn with_error_handler(mut self, handler: fn(&anyhow::Error)) -> Self {
        self.on_error = Some(handler);
        self
    }

    /// A read-only query on the UI thread, reusing the watchdog's existing
    /// heartbeat. Detects lost devices even when the dock has nothing to redraw.
    pub fn check_device(&self) -> Result<()> {
        // SAFETY: The owned device is queried only on its creation thread.
        unsafe { self.d3d.GetDeviceRemovedReason()? };
        Ok(())
    }

    /// Creates a `width` × `height` pixel surface, draws on it, and returns it
    /// as a brush for a visual.
    fn draw(
        &self,
        width: u32,
        height: u32,
        paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<CompositionSurfaceBrush> {
        let surface = self.draw_surface(width, height, paint)?;
        Ok(self.compositor.CreateSurfaceBrushWithSurface(&surface)?)
    }

    fn draw_surface(
        &self,
        width: u32,
        height: u32,
        paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<CompositionDrawingSurface> {
        self.try_draw_surface(width, height, paint)
            .inspect_err(|error| {
                if let Some(handler) = self.on_error {
                    handler(error);
                }
            })
    }

    fn try_draw_surface(
        &self,
        width: u32,
        height: u32,
        paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<CompositionDrawingSurface> {
        let surface = self.graphics.CreateDrawingSurface(
            Size {
                Width: width as f32,
                Height: height as f32,
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;

        // SAFETY: BeginDraw and EndDraw are paired, and `offset` lives through the call.
        unsafe {
            let mut offset = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
            // The surface may be part of an atlas, so draw at the specified offset.
            dc.SetDpi(96.0, 96.0);
            dc.SetTransform(&Matrix3x2::translation(offset.x as f32, offset.y as f32));
            dc.Clear(Some(&TRANSPARENT));
            let painted = paint(&dc);
            interop.EndDraw()?;
            painted?;
        }
        Ok(surface)
    }

    pub fn icon_brush(&self, icon: &IconImage, side: u32) -> Result<CompositionSurfaceBrush> {
        self.picture_brush(icon, side, side)
    }

    /// `image` smoothly resized to `width` x `height`.
    pub fn picture_brush(
        &self,
        image: &IconImage,
        width: u32,
        height: u32,
    ) -> Result<CompositionSurfaceBrush> {
        self.draw(width, height, |dc| {
            let quality = D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC;
            draw_image(dc, image, width as f32, height as f32, quality)
        })
    }

    /// A white ellipse that fills `width` x `height` and fades to nothing at
    /// its rim, from `core` of the way out on.
    pub fn soft_dot(&self, width: u32, height: u32, core: f32) -> Result<CompositionSurfaceBrush> {
        let (width, height) = (width.max(1), height.max(1));
        self.draw(width, height, |dc| {
            let radius = Vector2 {
                X: width as f32 / 2.0,
                Y: height as f32 / 2.0,
            };
            let stop = |position, alpha| D2D1_GRADIENT_STOP {
                position,
                color: rgb(0.95, 0.98, 1.0, alpha),
            };
            let half = core + (1.0 - core) * 0.5;
            // SAFETY: The brush lives for the duration of the drawing call.
            unsafe {
                let stops = dc.CreateGradientStopCollection(
                    &[stop(core, 1.0), stop(half, 0.36), stop(1.0, 0.0)],
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_COLOR_SPACE_SRGB,
                    D2D1_BUFFER_PRECISION_8BPC_UNORM,
                    D2D1_EXTEND_MODE_CLAMP,
                    D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                )?;
                let brush = dc.CreateRadialGradientBrush(
                    &windows::Win32::Graphics::Direct2D::D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: radius,
                        gradientOriginOffset: Vector2::default(),
                        radiusX: radius.X,
                        radiusY: radius.Y,
                    },
                    None,
                    &stops,
                )?;
                dc.FillRectangle(
                    &D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: width as f32,
                        bottom: height as f32,
                    },
                    &brush,
                );
            }
            Ok(())
        })
    }

    /// A surface holding `image` at its own size, to be shared by many brushes.
    pub fn image_surface(&self, image: &IconImage) -> Result<CompositionDrawingSurface> {
        self.draw_surface(image.width, image.height, |dc| {
            // Drawn 1:1, so there is nothing to interpolate.
            let (width, height) = (image.width as f32, image.height as f32);
            draw_image(
                dc,
                image,
                width,
                height,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            )
        })
    }

    /// Creates a minimal opaque rounded rectangle sized for `radius.ceil() + 1`
    /// nine-grid insets (leaving a 2 px center strip) with `Stretch::Fill` so
    /// a `CompositionNineGridBrush` drop-shadow mask stretches across the full
    /// dock on Windows 10 instead of collapsing to a centered square.
    pub fn rounded_mask(&self, radius: f32) -> Result<CompositionSurfaceBrush> {
        let side = (radius.ceil() + 1.0) * 2.0 + 2.0;
        let brush = self.draw(side as u32, side as u32, |dc| {
            let shape = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: side,
                    bottom: side,
                },
                radiusX: radius,
                radiusY: radius,
            };
            // SAFETY: The brush and geometry remain alive during the call.
            unsafe {
                let brush = dc.CreateSolidColorBrush(&WHITE, None)?;
                dc.FillRoundedRectangle(&shape, &brush);
            }
            Ok(())
        })?;
        brush.SetStretch(CompositionStretch::Fill)?;
        Ok(brush)
    }

    /// Opaque island silhouette with curved shoulders at the screen edge.
    pub fn island_mask(
        &self,
        width: f32,
        height: f32,
        scale: f32,
    ) -> Result<CompositionSurfaceBrush> {
        self.island_shape(width, height, scale, None)
    }

    /// The same silhouette as a line `line` wide along its sides and bottom,
    /// just inside it: the edge of a grown notch that is not one solid colour.
    pub fn island_outline(
        &self,
        width: f32,
        height: f32,
        scale: f32,
        line: f32,
    ) -> Result<CompositionSurfaceBrush> {
        self.island_shape(width, height, scale, Some(line))
    }

    fn island_shape(
        &self,
        width: f32,
        height: f32,
        scale: f32,
        line: Option<f32>,
    ) -> Result<CompositionSurfaceBrush> {
        self.draw(width.ceil() as u32, height.ceil() as u32, |dc| {
            // Half the line inwards, so none of it falls outside the surface.
            let half = line.map_or(0.0, |line| line * 0.5);
            let (width, height) = (width - 2.0 * half, height - half);
            let at = |x: f32, y: f32| Vector2 { X: x + half, Y: y };
            let shoulder = (12.0 * scale).min(width / 5.0).min(height / 2.0);
            let corner = (22.0 * scale)
                .min(width / 2.0 - shoulder)
                .min(height - shoulder);
            // SAFETY: The geometries, sink and brush stay alive through the drawing calls.
            unsafe {
                let white = dc.CreateSolidColorBrush(&WHITE, None)?;
                let shape = dc.GetFactory()?.CreatePathGeometry()?;
                let sink = shape.Open()?;
                // The outline leaves the top, at the screen's edge, open.
                if line.is_some() {
                    sink.BeginFigure(at(width, 0.0), D2D1_FIGURE_BEGIN_HOLLOW);
                } else {
                    sink.BeginFigure(at(0.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddLine(at(width, 0.0));
                }
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: at(width - shoulder, 0.0),
                    point2: at(width - shoulder, shoulder * 0.7),
                    point3: at(width - shoulder, shoulder),
                });
                sink.AddLine(at(width - shoulder, height - corner));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: at(width - shoulder, height - corner * 0.35),
                    point2: at(width - shoulder - corner * 0.35, height),
                    point3: at(width - shoulder - corner, height),
                });
                sink.AddLine(at(shoulder + corner, height));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: at(shoulder + corner * 0.35, height),
                    point2: at(shoulder, height - corner * 0.35),
                    point3: at(shoulder, height - corner),
                });
                sink.AddLine(at(shoulder, shoulder));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: at(shoulder, shoulder * 0.7),
                    point2: at(shoulder, 0.0),
                    point3: at(0.0, 0.0),
                });
                sink.EndFigure(if line.is_some() {
                    D2D1_FIGURE_END_OPEN
                } else {
                    D2D1_FIGURE_END_CLOSED
                });
                sink.Close()?;
                match line {
                    Some(line) => dc.DrawGeometry(&shape, &white, line, None),
                    None => dc.FillGeometry(&shape, &white, None),
                }
            }
            Ok(())
        })
    }
}

fn draw_image(
    dc: &ID2D1DeviceContext,
    image: &IconImage,
    width: f32,
    height: f32,
    interpolation: D2D1_INTERPOLATION_MODE,
) -> Result<()> {
    let dest = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: width,
        bottom: height,
    };
    draw_image_in(dc, image, dest, interpolation)
}

/// Draws `image` stretched over `dest`.
fn draw_image_in(
    dc: &ID2D1DeviceContext,
    image: &IconImage,
    dest: D2D_RECT_F,
    interpolation: D2D1_INTERPOLATION_MODE,
) -> Result<()> {
    let properties = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        ..Default::default()
    };
    // SAFETY: `image.bgra` contains `width * height * 4` bytes and the stride is `width * 4`.
    unsafe {
        let bitmap = dc.CreateBitmap(
            D2D_SIZE_U {
                width: image.width,
                height: image.height,
            },
            Some(image.bgra.as_ptr().cast()),
            image.width * 4,
            &properties,
        )?;
        dc.DrawBitmap(&bitmap, Some(&dest), 1.0, interpolation, None, None);
    }
    Ok(())
}

const fn rgb(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

/// Foreground color of menu bar content, by theme.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// Dark content for a light bar.
    Dark,
    /// Light content for a dark bar.
    Light,
}

impl Ink {
    fn color(self) -> D2D1_COLOR_F {
        match self {
            Self::Dark => rgb(0.0, 0.0, 0.0, 0.86),
            Self::Light => rgb(1.0, 1.0, 1.0, 0.94),
        }
    }

    fn faded(self) -> D2D1_COLOR_F {
        match self {
            Self::Dark => rgb(0.0, 0.0, 0.0, 0.5),
            Self::Light => rgb(1.0, 1.0, 1.0, 0.55),
        }
    }
}
