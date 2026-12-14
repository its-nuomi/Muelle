//! The window's picture on the Windows compositor, which can round its corners
//! further than Windows rounds a window, with the blurred desktop behind.

use std::cell::Cell;

use windows::Foundation::{IClosable, Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::SizeInt32;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows::Win32::Foundation::{HMODULE, HWND, POINT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateDevice, ID2D1DeviceContext, ID2D1RenderTarget,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::core::{Interface, Result, h};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

/// How long the launcher takes to come and go, in milliseconds.
pub const APPEAR_MS: u32 = 220;
pub const LEAVE_MS: u32 = 150;
/// How much larger the launcher is when it starts to appear.
const ZOOM: f32 = 1.07;
/// How long one of the launcher's pages takes to slide into place.
const SLIDE_MS: u32 = 560;
/// A held app sinks to this size, then springs up past `LIFTED`.
const PRESSED: f32 = 0.88;
const SPRUNG: f32 = 1.13;
const LIFTED: f32 = 1.09;
const POP_MS: u32 = 340;

pub struct Surface {
    target: DesktopWindowTarget,
    root: ContainerVisual,
    backdrop: SpriteVisual,
    content: SpriteVisual,
    outline: CompositionRoundedRectangleGeometry,
    /// What the visuals were last given, to change them only when they differ.
    size: (i32, i32),
    corner_radius: f32,
    backdrop_visible: bool,
    base: Layer,
    /// The launcher's page and the one it is replacing, above the rest.
    pages: [(SpriteVisual, Layer); 2],
    current: Cell<usize>,
    /// The icon being held, beneath the page so a menu covers it.
    lift: (SpriteVisual, Layer),
}

/// A drawing surface and the size it has now.
struct Layer {
    drawing: CompositionDrawingSurface,
    size: Cell<(i32, i32)>,
}

impl Surface {
    /// Needs a dispatcher queue on this thread.
    pub fn new(window: HWND) -> Result<Self> {
        let compositor = Compositor::new()?;
        // SAFETY: D3D writes only to the output slot, and the devices are kept
        // alive by the graphics device made from them.
        let graphics = unsafe {
            let mut d3d = None;
            // Drawn in software, as the dock does, to hold less memory.
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = d3d.ok_or_else(windows::core::Error::empty)?.cast()?;
            let d2d = D2D1CreateDevice(&dxgi, None)?;
            compositor
                .cast::<ICompositorInterop>()?
                .CreateGraphicsDevice(&d2d)?
        };
        let layer = || -> Result<Layer> {
            Ok(Layer {
                drawing: graphics.CreateDrawingSurface(
                    Size {
                        Width: 1.0,
                        Height: 1.0,
                    },
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    DirectXAlphaMode::Premultiplied,
                )?,
                size: Cell::new((1, 1)),
            })
        };
        let base = layer()?;
        let root = compositor.CreateContainerVisual()?;
        let outline = compositor.CreateRoundedRectangleGeometry()?;
        root.SetClip(&compositor.CreateGeometricClipWithGeometry(&outline)?)?;
        let backdrop = compositor.CreateSpriteVisual()?;
        backdrop.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        let content = compositor.CreateSpriteVisual()?;
        content.SetBrush(&compositor.CreateSurfaceBrushWithSurface(&base.drawing)?)?;
        root.Children()?.InsertAtTop(&backdrop)?;
        root.Children()?.InsertAtTop(&content)?;
        let page = || -> Result<(SpriteVisual, Layer)> {
            let layer = layer()?;
            let visual = compositor.CreateSpriteVisual()?;
            visual.SetBrush(&compositor.CreateSurfaceBrushWithSurface(&layer.drawing)?)?;
            visual.SetIsVisible(false)?;
            root.Children()?.InsertAtTop(&visual)?;
            Ok((visual, layer))
        };
        let lift = page()?;
        let pages = [page()?, page()?];
        // SAFETY: `window` is our own and outlives this target.
        let target = unsafe {
            compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(window, false)?
        };
        target.SetRoot(&root)?;
        Ok(Self {
            target,
            root,
            backdrop,
            content,
            outline,
            size: (0, 0),
            corner_radius: -1.0,
            backdrop_visible: true,
            base,
            pages,
            current: Cell::new(0),
            lift,
        })
    }

    /// Stops any animation and leaves the picture shown or unseen.
    pub fn settle(&self, shown: bool) -> Result<()> {
        self.root.StopAnimation(h!("Opacity"))?;
        self.root.StopAnimation(h!("Scale"))?;
        self.root.SetScale(Vector3::new(1.0, 1.0, 1.0))?;
        // A page caught half way goes where it was headed.
        for (index, (visual, _)) in self.pages.iter().enumerate() {
            visual.StopAnimation(h!("Offset.X"))?;
            visual.StopAnimation(h!("Opacity"))?;
            visual.SetOffset(Vector3::new(0.0, 0.0, 0.0))?;
            visual.SetOpacity(1.0)?;
            if index != self.current.get() {
                visual.SetIsVisible(false)?;
            }
        }
        self.hide_lift()?;
        self.root.SetOpacity(if shown { 1.0 } else { 0.0 })
    }

    /// Fades and zooms the picture in, or out, about its middle.
    pub fn animate(&self, entering: bool) -> Result<()> {
        let (width, height) = self.base.size.get();
        self.root
            .SetCenterPoint(Vector3::new(width as f32 / 2.0, height as f32 / 2.0, 0.0))?;
        let compositor = self.root.Compositor()?;
        let milliseconds = if entering { APPEAR_MS } else { LEAVE_MS };
        let duration = TimeSpan {
            Duration: i64::from(milliseconds) * 10_000,
        };
        // Quick to start and gentle to stop.
        let ease = compositor
            .CreateCubicBezierEasingFunction(Vector2::new(0.2, 0.8), Vector2::new(0.2, 1.0))?;
        let (from, to) = if entering { (0.0, 1.0) } else { (1.0, 0.0) };
        let fade = compositor.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0.0, from)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, to, &ease)?;
        fade.SetDuration(duration)?;
        let size = |scale| Vector3::new(scale, scale, 1.0);
        let (from, to) = if entering { (ZOOM, 1.0) } else { (1.0, ZOOM) };
        let zoom = compositor.CreateVector3KeyFrameAnimation()?;
        zoom.InsertKeyFrame(0.0, size(from))?;
        zoom.InsertKeyFrameWithEasingFunction(1.0, size(to), &ease)?;
        zoom.SetDuration(duration)?;
        self.root.StartAnimation(h!("Opacity"), &fade)?;
        self.root.StartAnimation(h!("Scale"), &zoom)
    }

    /// Sizes the window's shape, then draws it with `paint`, which works in
    /// device independent pixels. `radius` is in those too. `backdrop` toggles
    /// the DWM host backdrop sprite independently of the D2D fill alpha so
    /// translucent themes never render a solid black host backdrop when DWM
    /// disables blur.
    pub fn draw(
        &mut self,
        (width, height): (i32, i32),
        scale: f32,
        radius: f32,
        backdrop: bool,
        paint: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        if (width, height) != self.size {
            let size = Vector2::new(width as f32, height as f32);
            self.root.SetSize(size)?;
            self.backdrop.SetSize(size)?;
            self.content.SetSize(size)?;
            self.outline.SetSize(size)?;
            self.size = (width, height);
        }
        if backdrop != self.backdrop_visible {
            self.backdrop.SetIsVisible(backdrop)?;
            self.backdrop_visible = backdrop;
        }
        let corner_radius = radius * scale;
        if (corner_radius - self.corner_radius).abs() > f32::EPSILON {
            self.outline
                .SetCornerRadius(Vector2::new(corner_radius, corner_radius))?;
            self.corner_radius = corner_radius;
        }
        self.base.draw((width, height), scale, paint)
    }

    /// Keeps the picture of the page showing, so another can be drawn beside
    /// it and slid in.
    pub fn turn_page(&self) {
        self.current.set(1 - self.current.get());
    }

    /// Draws the page over what `draw` drew.
    pub fn draw_page(
        &self,
        (width, height): (i32, i32),
        scale: f32,
        paint: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        let (visual, layer) = &self.pages[self.current.get()];
        layer.draw((width, height), scale, paint)?;
        visual.SetSize(Vector2::new(width as f32, height as f32))?;
        visual.SetIsVisible(true)
    }

    /// Draws the held icon as a square of `side` pixels at `at`.
    pub fn draw_lift(
        &self,
        at: (f32, f32),
        side: i32,
        scale: f32,
        paint: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        let (visual, layer) = &self.lift;
        layer.draw((side, side), scale, paint)?;
        let half = side as f32 / 2.0;
        visual.SetSize(Vector2::new(side as f32, side as f32))?;
        visual.SetOffset(Vector3::new(at.0, at.1, 0.0))?;
        visual.SetCenterPoint(Vector3::new(half, half, 0.0))?;
        visual.SetIsVisible(true)
    }

    pub fn hide_lift(&self) -> Result<()> {
        let (visual, _) = &self.lift;
        visual.StopAnimation(h!("Scale"))?;
        visual.SetScale(Vector3::new(1.0, 1.0, 1.0))?;
        visual.SetIsVisible(false)
    }

    /// Sinks the held icon while the button is down.
    pub fn press(&self, milliseconds: u32) -> Result<()> {
        self.scale_lift(&[(1.0, PRESSED)], milliseconds)
    }

    /// Springs the held icon up as its menu opens.
    pub fn pop(&self) -> Result<()> {
        self.scale_lift(&[(0.6, SPRUNG), (1.0, LIFTED)], POP_MS)
    }

    /// Eases the held icon back to its own size.
    pub fn drop_back(&self, milliseconds: u32) -> Result<()> {
        self.scale_lift(&[(1.0, 1.0)], milliseconds)
    }

    fn scale_lift(&self, steps: &[(f32, f32)], milliseconds: u32) -> Result<()> {
        let compositor = self.root.Compositor()?;
        // Soft at both ends.
        let ease = compositor
            .CreateCubicBezierEasingFunction(Vector2::new(0.35, 0.0), Vector2::new(0.25, 1.0))?;
        let motion = compositor.CreateVector3KeyFrameAnimation()?;
        motion.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        for &(at, size) in steps {
            motion.InsertKeyFrameWithEasingFunction(at, Vector3::new(size, size, 1.0), &ease)?;
        }
        motion.SetDuration(TimeSpan {
            Duration: i64::from(milliseconds) * 10_000,
        })?;
        self.lift.0.StartAnimation(h!("Scale"), &motion)
    }

    pub fn hide_pages(&self) -> Result<()> {
        for (visual, _) in &self.pages {
            visual.SetIsVisible(false)?;
        }
        Ok(())
    }

    /// Slides the page just drawn in beside the one before it, which leaves
    /// the other way, each fading with its distance from the middle. `towards`
    /// is 1 going on to a later page and -1 going back, and `travel` is how
    /// far apart the pages are, in pixels.
    pub fn slide(&self, towards: f32, travel: f32) -> Result<()> {
        let compositor = self.root.Compositor()?;
        let current = self.current.get();
        let (incoming, outgoing) = (&self.pages[current].0, &self.pages[1 - current].0);
        // Gently away and a long soft landing.
        let ease = compositor
            .CreateCubicBezierEasingFunction(Vector2::new(0.25, 0.1), Vector2::new(0.2, 1.0))?;
        let motion = compositor.CreateScalarKeyFrameAnimation()?;
        // From wherever it is, if the last turn is still under way.
        motion.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        motion.InsertKeyFrameWithEasingFunction(1.0, -towards * travel, &ease)?;
        motion.SetDuration(TimeSpan {
            Duration: i64::from(SLIDE_MS) * 10_000,
        })?;
        outgoing.StartAnimation(h!("Offset.X"), &motion)?;
        // The new page keeps its place beside the old one all the way.
        let beside =
            compositor.CreateExpressionAnimationWithExpression(h!("out.Offset.X + gap"))?;
        beside.SetReferenceParameter(h!("out"), outgoing)?;
        beside.SetScalarParameter(h!("gap"), towards * travel)?;
        incoming.StartAnimation(h!("Offset.X"), &beside)?;
        let fade = compositor.CreateExpressionAnimationWithExpression(h!(
            "Clamp(1.0 - Abs(this.Target.Offset.X) / travel, 0.0, 1.0)"
        ))?;
        fade.SetScalarParameter(h!("travel"), travel)?;
        incoming.StartAnimation(h!("Opacity"), &fade)?;
        outgoing.StartAnimation(h!("Opacity"), &fade)
    }
}

impl Layer {
    fn draw(
        &self,
        (width, height): (i32, i32),
        scale: f32,
        paint: impl FnOnce(&ID2D1RenderTarget) -> Result<()>,
    ) -> Result<()> {
        // Resizing throws the picture away, so not for every frame.
        if self.size.get() != (width, height) {
            self.drawing.Resize(SizeInt32 {
                Width: width,
                Height: height,
            })?;
            self.size.set((width, height));
        }
        let interop: ICompositionDrawingSurfaceInterop = self.drawing.cast()?;
        let mut offset = POINT::default();
        // SAFETY: BeginDraw and EndDraw are paired, and `offset` outlives the
        // call that writes it.
        unsafe {
            let context: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
            let drawn = context.cast::<ID2D1RenderTarget>().and_then(|target| {
                target.SetDpi(96.0 * scale, 96.0 * scale);
                // The surface may be part of a larger one.
                target.SetTransform(&Matrix3x2::translation(
                    offset.x as f32 / scale,
                    offset.y as f32 / scale,
                ));
                // ClearType cannot blend onto a translucent background.
                target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                paint(&target)
            });
            let ended = interop.EndDraw();
            drawn.and(ended)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // A window takes only one target, so this one must let go of it.
        if let Ok(closable) = self.target.cast::<IClosable>() {
            let _ = closable.Close();
        }
    }
}
