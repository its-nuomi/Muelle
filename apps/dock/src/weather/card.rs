use super::Placement;
use crate::{
    appearance::Look,
    gfx::{Gfx, Ink, LabelBrush, WeatherGlyph},
};
use anyhow::Result;
use muelle_config::WeatherStyle;
use std::sync::OnceLock;
use windows::{
    UI::{
        Color,
        Composition::{CompositionSurfaceBrush, ContainerVisual, Desktop::DesktopWindowTarget},
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
                DWMWCP_DONOTROUND, DwmSetWindowAttribute,
            },
            Gdi::PtInRect,
        },
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetCursorPos,
                GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IDC_ARROW,
                LoadCursorW, MA_NOACTIVATE, RegisterClassW, SM_CXDRAG, SM_CYDRAG,
                SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetCursor,
                SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_CAPTURECHANGED,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
                WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{HSTRING, Interface, w},
};
use windows_numerics::{Vector2, Vector3};
const WM_MOUSELEAVE: u32 = 0x02A3; // Not exported by this Windows metadata version.

#[derive(Clone, Copy, PartialEq)]
pub struct Key {
    pub placement: Placement,
    pub screen: RECT,
    pub look: Look,
    pub scale: f32,
    pub revision: u64,
    pub language: muelle_config::Language,
    pub temperature_unit: muelle_config::WeatherTemperatureUnit,
    /// What the weather is drawn on; the clock is always on the glass.
    pub style: muelle_config::WeatherStyle,
}

impl Key {
    pub fn visible_bounds(self) -> Option<RECT> {
        let r = self.placement.bounds;
        let visible = RECT {
            left: r.left.max(self.screen.left),
            top: r.top.max(self.screen.top),
            right: r.right.min(self.screen.right),
            bottom: r.bottom.min(self.screen.bottom),
        };
        (visible.left < visible.right && visible.top < visible.bottom).then_some(visible)
    }
    pub fn same_surface(self, other: Self) -> bool {
        let a = self.placement.bounds;
        let b = other.placement.bounds;
        a.right - a.left == b.right - b.left
            && a.bottom - a.top == b.bottom - b.top
            && self.placement.compact == other.placement.compact
            && self.look == other.look
            && self.scale == other.scale
            && self.revision == other.revision
            && self.language == other.language
            && self.temperature_unit == other.temperature_unit
            && self.style == other.style
    }
}

pub struct Model {
    pub degrees: String,
    pub title: String,
    pub subtitle: String,
    pub glyph: WeatherGlyph,
}

/// What a card shows: the weather, or the clock (`super::clock::Face`).
pub trait Face {
    /// Draws into `root`, `width` by `height` pixels, already rounded.
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()>;
    /// What a screen reader reads for the card.
    fn caption(&self, key: Key) -> String;
}

impl Face for Model {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        paint_weather(gfx, key, self, root, size.X, size.Y)
    }
    fn caption(&self, key: Key) -> String {
        format!(
            "{}{} · {} · {}",
            self.degrees.trim_end_matches('°'),
            if self.degrees == "—" {
                ""
            } else {
                key.temperature_unit.symbol()
            },
            self.title,
            self.subtitle
        )
    }
}

pub struct Card {
    hwnd: HWND,
    target: DesktopWindowTarget,
    pub key: Key,
}

impl Card {
    pub fn new(gfx: &Gfx, key: Key, model: &dyn Face) -> Result<Self> {
        let root = surface(gfx, key, model)?;
        apply_crop(&root, key)?;
        let visible = key
            .visible_bounds()
            .ok_or_else(|| anyhow::anyhow!("weather outside monitor"))?;
        let hwnd = create(visible)?;
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)
        };
        let target = match target {
            Ok(target) => target,
            Err(error) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(error.into());
            }
        };
        let view = Self { hwnd, target, key };
        view.target.SetRoot(&root)?;
        view.caption(key, model)?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        view.raise();
        Ok(view)
    }

    pub fn update(&mut self, gfx: &Gfx, key: Key, model: &dyn Face) -> Result<()> {
        if !self.key.same_surface(key) {
            let next = surface(gfx, key, model)?;
            apply_crop(&next, key)?;
            let previous = self.target.Root()?.cast()?;
            self.target.SetRoot(&next)?;
            super::close_tree(&previous);
        }
        if self.key.revision != key.revision
            || self.key.language != key.language
            || self.key.temperature_unit != key.temperature_unit
        {
            self.caption(key, model)?;
        }
        self.reposition(key)
    }

    /// Only translate the retained window during the Dock's existing animation.
    pub fn reposition(&mut self, key: Key) -> Result<()> {
        if self.key.placement != key.placement || self.key.screen != key.screen {
            let r = key
                .visible_bounds()
                .ok_or_else(|| anyhow::anyhow!("weather outside monitor"))?;
            // Crop the actual HWND too: no transparent input area or pixels
            // may slide onto a different monitor across this screen's edge.
            self.crop(key)?;
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE,
                )?;
            }
        }
        self.key = key;
        Ok(())
    }
    fn crop(&self, key: Key) -> Result<()> {
        let root: ContainerVisual = self.target.Root()?.cast()?;
        apply_crop(&root, key)
    }
    fn caption(&self, key: Key, model: &dyn Face) -> Result<()> {
        unsafe {
            SetWindowTextW(self.hwnd, &HSTRING::from(model.caption(key)))?;
        }
        Ok(())
    }
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
    pub fn track_after_menu(&self, inside: bool) -> bool {
        // A modal menu held capture. Re-arm leave tracking once after it closes,
        // so a stationary pointer does not either hide or pin the Dock forever.
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if inside {
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tracking).is_ok() {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 1);
                    return true;
                }
            }
        }
        false
    }
    pub fn raise(&self) {
        // The Dock's larger invisible magnification window must not sit over
        // this card's input. Only called with existing Dock placement work.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
    }
    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        if let Ok(root) = self.target.Root() {
            gfx.refresh_window_backdrops(self.hwnd, &root.cast()?)?;
        }
        Ok(())
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let previous = self
            .target
            .Root()
            .and_then(|v| v.cast::<ContainerVisual>())
            .ok();
        let _ = self
            .target
            .SetRoot(None::<&windows::UI::Composition::Visual>);
        let _ = self.target.Close();
        if let Some(root) = previous {
            super::close_tree(&root);
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub(super) fn add(
    gfx: &Gfx,
    root: &ContainerVisual,
    brush: &CompositionSurfaceBrush,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Result<()> {
    let sprite = gfx.compositor.CreateSpriteVisual()?;
    sprite.SetBrush(brush)?;
    sprite.SetSize(Vector2::new(w, h))?;
    sprite.SetOffset(Vector3::new(x, y, 0.0))?;
    root.Children()?.InsertAtTop(&sprite)?;
    Ok(())
}
pub(crate) fn label(
    gfx: &Gfx,
    root: &ContainerVisual,
    brush: LabelBrush,
    x: f32,
    y: f32,
    opacity: f32,
) -> Result<()> {
    let sprite = gfx.compositor.CreateSpriteVisual()?;
    sprite.SetBrush(&brush.brush)?;
    sprite.SetSize(Vector2::new(brush.width, brush.height))?;
    // On whole pixels: between two, the compositor blurs the letters.
    sprite.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
    sprite.SetOpacity(opacity)?;
    root.Children()?.InsertAtTop(&sprite)?;
    Ok(())
}

/// A quiet tile on the Dock's own glass, which shows through it blurred:
/// darker on a dark Dock, lighter on a light one. Returns the ink for the
/// text on it, the Dock's own.
pub(crate) fn glass_tile(
    gfx: &Gfx,
    key: Key,
    root: &ContainerVisual,
    size: Vector2,
) -> Result<Ink> {
    let (tint, ink) = if key.look.light {
        (
            Color {
                A: 120,
                R: 255,
                G: 255,
                B: 255,
            },
            Ink::Dark,
        )
    } else {
        (
            Color {
                A: 72,
                R: 0,
                G: 0,
                B: 0,
            },
            Ink::Light,
        )
    };
    let tile = gfx.compositor.CreateSpriteVisual()?;
    tile.SetSize(size)?;
    tile.SetBrush(&gfx.compositor.CreateColorBrushWithColor(tint)?)?;
    root.Children()?.InsertAtTop(&tile)?;
    Ok(ink)
}

/// The weather's blue sky, deeper at night: one static gradient, no
/// backdrop, capture, shader or animation. Its text is light.
fn sky_tile(gfx: &Gfx, model: &Model, root: &ContainerVisual, size: Vector2) -> Result<Ink> {
    let tint = gfx.compositor.CreateLinearGradientBrush()?;
    tint.SetStartPoint(Vector2::new(0.0, 0.0))?;
    tint.SetEndPoint(Vector2::new(1.0, 1.0))?;
    let night = matches!(model.glyph, WeatherGlyph::Moon | WeatherGlyph::NightCloud);
    let colors = if night {
        [(0.0, (54, 105, 174)), (1.0, (28, 53, 112))]
    } else {
        [(0.0, (81, 174, 233)), (1.0, (39, 112, 211))]
    };
    for (at, (red, green, blue)) in colors {
        tint.ColorStops()?
            .Append(&gfx.compositor.CreateColorGradientStopWithOffsetAndColor(
                at,
                Color {
                    A: 255,
                    R: red,
                    G: green,
                    B: blue,
                },
            )?)?;
    }
    let sky = gfx.compositor.CreateSpriteVisual()?;
    sky.SetSize(size)?;
    sky.SetBrush(&tint)?;
    root.Children()?.InsertAtTop(&sky)?;
    Ok(Ink::Light)
}

fn apply_crop(root: &ContainerVisual, key: Key) -> Result<()> {
    let visible = key
        .visible_bounds()
        .ok_or_else(|| anyhow::anyhow!("weather outside monitor"))?;
    let full = key.placement.bounds;
    root.SetOffset(Vector3::new(
        (full.left - visible.left) as f32,
        (full.top - visible.top) as f32,
        0.0,
    ))?;
    Ok(())
}

fn surface(gfx: &Gfx, key: Key, model: &dyn Face) -> Result<ContainerVisual> {
    let r = key.placement.bounds;
    let (width, height) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let root = gfx.compositor.CreateContainerVisual()?;
    root.SetSize(Vector2::new(width, height))?;
    let radius = (height.min(width) * 0.28).min(18.0 * key.scale);
    let round = gfx.compositor.CreateRoundedRectangleGeometry()?;
    round.SetSize(Vector2::new(width, height))?;
    round.SetCornerRadius(Vector2::new(radius, radius))?;
    root.SetClip(&gfx.compositor.CreateGeometricClipWithGeometry(&round)?)?;
    model.paint(gfx, key, &root, Vector2::new(width, height))?;
    Ok(root)
}

fn paint_weather(
    gfx: &Gfx,
    key: Key,
    model: &Model,
    root: &ContainerVisual,
    width: f32,
    height: f32,
) -> Result<()> {
    let size = Vector2::new(width, height);
    let ink = match key.style {
        WeatherStyle::Sky => sky_tile(gfx, model, root, size)?,
        WeatherStyle::Glass => glass_tile(gfx, key, root, size)?,
    };
    if key.placement.compact && height > width {
        // A side Dock remains narrow: upright degrees above an illustration,
        // rather than rotated text or an external floating weather window.
        let u = width / 48.0;
        let degrees = gfx.text_brush_fitted(
            &model.degrees,
            u,
            24.0,
            false,
            ink,
            (width - 8.0 * u).max(1.0),
        )?;
        let x = ((width - degrees.width) / 2.0).max(0.0);
        label(gfx, root, degrees, x, 6.0 * u, 1.0)?;
        let side = width * 1.1;
        let icon = gfx.weather_icon(model.glyph, side / 40.0)?;
        add(
            gfx,
            root,
            &icon,
            (width - side) / 2.0,
            (height - side - 3.0 * u).max(0.0),
            side,
            side,
        )?;
    } else {
        let u = height / 48.0;
        let side = height * 1.22;
        let icon_left = width - side * 0.82;
        let has_degrees = model.degrees != "—";
        let (text_width, show_degrees) =
            horizontal_text_width(width, height, key.placement.compact, has_degrees);
        let degrees_x = (width - 104.0 * u).max(10.0 * u);
        // Compact along the bottom (#198): the same degrees and sky, without
        // the place and the conditions before them.
        if let Some(text_width) = text_width {
            label(
                gfx,
                root,
                gfx.text_brush_fitted(&model.title, u, 11.5, true, ink, text_width)?,
                12.0 * u,
                7.0 * u,
                1.0,
            )?;
            label(
                gfx,
                root,
                gfx.text_brush_fitted(&model.subtitle, u, 10.5, false, ink, text_width)?,
                12.0 * u,
                27.0 * u,
                0.82,
            )?;
        }
        if show_degrees {
            let font = match model.degrees.chars().count() {
                5.. => 23.0,
                4 => 29.0,
                _ => 36.0,
            };
            let degrees = gfx.text_brush_fitted(&model.degrees, u, font, false, ink, 63.0 * u)?;
            let y = ((height - degrees.height) / 2.0).max(0.0);
            label(gfx, root, degrees, degrees_x, y, 1.0)?;
        }
        // Art can bleed into the rounded right edge, as in the reference.
        // It is clipped by the tile, never by the neighboring app's bounds.
        let icon = gfx.weather_icon(model.glyph, side / 40.0)?;
        add(
            gfx,
            root,
            &icon,
            icon_left,
            (height - side) * 0.5,
            side,
            side,
        )?;
    }
    Ok(())
}

/// Computes the text column width and whether to paint the large degrees column
/// on a horizontal weather card. When no temperature is available (`—`) in full
/// mode, omitting the placeholder dash gives setup/loading labels room to read
/// cleanly without truncating.
fn horizontal_text_width(
    width: f32,
    height: f32,
    compact: bool,
    has_degrees: bool,
) -> (Option<f32>, bool) {
    if compact {
        return (None, true);
    }
    let u = height / 48.0;
    if has_degrees {
        let degrees_x = (width - 104.0 * u).max(10.0 * u);
        (Some((degrees_x - 18.0 * u).max(1.0)), true)
    } else {
        let icon_left = width - height * 1.22 * 0.82;
        (Some((icon_left - 18.0 * u).max(1.0)), false)
    }
}

fn create(r: RECT) -> Result<HWND> {
    static CLASS: OnceLock<()> = OnceLock::new();
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("MuelleWeather");
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class,
            w!("Weather"),
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        crate::menu::apply_popup_frame(hwnd);
        // No frame from Windows: the tile rounds itself (see `surface`).
        // Rounded by Windows, the window also casts a shadow, which shows
        // through a translucent tile as a dark rim along its edge.
        let square = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const square).cast(),
            size_of_val(&square) as u32,
        );
        let disabled = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            (&raw const disabled).cast(),
            size_of_val(&disabled) as u32,
        );
        Ok(hwnd)
    }
}

/// What the card's window tells the app, as `crate::app::weather_signal`'s
/// event: the pointer left or entered it, it was clicked or right-clicked,
/// or it is being dragged along the Dock to another place among the cards.
pub mod event {
    pub const LEAVE: usize = 0;
    pub const ENTER: usize = 1;
    pub const CLICK: usize = 2;
    pub const MENU: usize = 3;
    pub const DRAG_START: usize = 4;
    pub const DRAG_MOVE: usize = 5;
    pub const DROP: usize = 6;
    pub const DRAG_CANCEL: usize = 7;
    pub const WHEEL_UP: usize = 8;
    pub const WHEEL_DOWN: usize = 9;
}

// The window's flags (`GWLP_USERDATA`).
const TRACKING: isize = 1;
const LEFT_DOWN: isize = 2;
const RIGHT_DOWN: isize = 4;
const DRAGGING: isize = 8;

thread_local! {
    /// Where the left button went down on a card, until it is released.
    static PRESS: std::cell::Cell<POINT> = const { std::cell::Cell::new(POINT { x: 0, y: 0 }) };
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    // SAFETY: Writes only the local point.
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    point
}

/// Whether the pointer moved far enough from the press to start a drag, by
/// the system's own drag threshold.
pub(crate) fn moved_to_drag(from: POINT, to: POINT) -> bool {
    // SAFETY: Plain metric queries.
    let (dx, dy) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
    (to.x - from.x).abs() > dx.max(1) || (to.y - from.y).abs() > dy.max(1)
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let flags = || unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    let set = |value: isize| unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, value);
    };
    let signal = |event: usize| crate::app::weather_signal(hwnd, event);
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            if flags() & TRACKING == 0 {
                let mut tracked = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: Tracks our own window.
                if unsafe { TrackMouseEvent(&mut tracked) }.is_ok() {
                    set(flags() | TRACKING);
                    signal(event::ENTER);
                }
            }
            let state = flags();
            if state & DRAGGING != 0 {
                signal(event::DRAG_MOVE);
            } else if state & LEFT_DOWN != 0 && moved_to_drag(PRESS.get(), cursor()) {
                set(state | DRAGGING);
                // SAFETY: Our own window keeps the pointer while it is dragged.
                unsafe {
                    SetCapture(hwnd);
                }
                signal(event::DRAG_START);
            }
        }
        // A drag holds the pointer: leaving is told when it ends.
        WM_MOUSELEAVE if flags() & DRAGGING != 0 => set(flags() & !TRACKING),
        WM_MOUSELEAVE => {
            set(0);
            signal(event::LEAVE);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let bit = if msg == WM_LBUTTONDOWN {
                PRESS.set(cursor());
                LEFT_DOWN
            } else {
                RIGHT_DOWN
            };
            set(flags() | bit);
        }
        WM_LBUTTONUP if flags() & DRAGGING != 0 => {
            // Cleared first: releasing the capture reports a capture change.
            set(flags() & !(LEFT_DOWN | DRAGGING | TRACKING));
            // SAFETY: Ends our own capture.
            unsafe {
                let _ = ReleaseCapture();
            }
            signal(event::DROP);
            let mut bounds = RECT::default();
            // SAFETY: Reads our own window's rectangle.
            let inside = unsafe { GetWindowRect(hwnd, &mut bounds) }.is_ok()
                && unsafe { PtInRect(&bounds, cursor()) }.as_bool();
            if !inside {
                signal(event::LEAVE);
            }
        }
        WM_CAPTURECHANGED if flags() & DRAGGING != 0 && l.0 != hwnd.0 as isize => {
            set(flags() & !(LEFT_DOWN | DRAGGING | TRACKING));
            signal(event::DRAG_CANCEL);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let bit = if msg == WM_LBUTTONUP {
                LEFT_DOWN
            } else {
                RIGHT_DOWN
            };
            let state = flags();
            set(state & !bit);
            // An outside click can dismiss the popup on button-down. Its
            // later release over the card must not immediately reopen it.
            if state & bit != 0 {
                signal(if bit == LEFT_DOWN {
                    event::CLICK
                } else {
                    event::MENU
                });
            }
        }
        WM_MOUSEWHEEL => {
            let delta = (w.0 >> 16) as u16 as i16;
            if delta > 0 {
                signal(event::WHEEL_UP);
                return LRESULT(0);
            }
            if delta < 0 {
                signal(event::WHEEL_DOWN);
                return LRESULT(0);
            }
        }
        WM_SETCURSOR => {
            unsafe {
                if let Ok(cursor) = LoadCursorW(None, IDC_ARROW) {
                    SetCursor(Some(cursor));
                }
            }
            return LRESULT(1);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::Material;
    use windows::{
        UI::Composition::{CompositionBackdropBrush, SpriteVisual},
        Win32::{
            Foundation::RECT,
            System::WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions,
            },
            UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, IsWindow},
        },
    };

    fn backdrops(root: &ContainerVisual) -> Result<usize> {
        let mut count = 0;
        if let Ok(sprite) = root.cast::<SpriteVisual>()
            && let Ok(brush) = sprite.Brush()
            && brush.cast::<CompositionBackdropBrush>().is_ok()
        {
            count += 1;
        }
        for visual in root.Children()? {
            if let Ok(child) = visual.cast::<ContainerVisual>() {
                count += backdrops(&child)?;
            }
        }
        Ok(count)
    }

    #[test]
    #[ignore = "Offscreen weather cards only; no location, network, real Dock or focus changes"]
    fn native_weather_cards_retain_windows_clip_the_sky_and_bound_materials() -> Result<()> {
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for material in Material::ALL {
                for light in [false, true] {
                    for glass in crate::appearance::Glass::ALL {
                        // Full, on a side Dock, and compact along the bottom (#198).
                        for (width, height, compact) in [
                            (220.8, 48.0, false),
                            (48.0, 105.6, true),
                            (115.2, 48.0, true),
                        ] {
                            let bounds = RECT {
                                left: -32000,
                                top: -32000,
                                right: -32000 + (width * scale) as i32,
                                bottom: -32000 + (height * scale) as i32,
                            };
                            let key = Key {
                                placement: Placement { bounds, compact },
                                screen: RECT {
                                    left: -33000,
                                    top: -33000,
                                    right: -30000,
                                    bottom: -30000,
                                },
                                look: Look {
                                    material,
                                    light,
                                    glass,
                                },
                                scale,
                                revision: 0,
                                language: muelle_config::Language::Es,
                                temperature_unit: Default::default(),
                                // Both styles (#201), on every material, at
                                // half the scales each.
                                style: if scale == 1.25 || scale == 2.0 {
                                    WeatherStyle::Glass
                                } else {
                                    WeatherStyle::Sky
                                },
                            };
                            let model = Model {
                                degrees: "-100°".into(),
                                title: "Parcialmente nublado".into(),
                                subtitle: "Ubicación actual".into(),
                                glyph: WeatherGlyph::PartlyCloudy,
                            };
                            let mut card = Card::new(&gfx, key, &model)?;
                            let hwnd = card.hwnd();
                            assert_ne!(
                                unsafe { GetForegroundWindow() },
                                hwnd,
                                "the non-activating card must not take focus"
                            );
                            let root: ContainerVisual = card.target.Root()?.cast()?;
                            assert_eq!(backdrops(&root)?, 0, "neither style adds a backdrop");
                            assert!(root.Clip().is_ok());
                            // The weather illustration deliberately bleeds past
                            // the right edge; the root's rounded clip bounds it.
                            let retained = root.clone();
                            let moved = Key {
                                placement: Placement {
                                    bounds: RECT {
                                        left: bounds.left + 1,
                                        right: bounds.right + 1,
                                        ..bounds
                                    },
                                    compact,
                                },
                                ..key
                            };
                            card.update(&gfx, moved, &model)?;
                            assert!(
                                card.target.Root()?
                                    == retained.cast::<windows::UI::Composition::Visual>()?,
                                "moving the Dock must not rasterize weather text or art"
                            );
                            let clipped = Key {
                                screen: RECT {
                                    left: bounds.left + 10,
                                    ..key.screen
                                },
                                ..key
                            };
                            card.update(&gfx, clipped, &model)?;
                            let mut native_bounds = RECT::default();
                            unsafe { GetWindowRect(hwnd, &mut native_bounds)? };
                            assert_eq!(
                                Some(native_bounds),
                                clipped.visible_bounds(),
                                "the input window must not leak onto an adjacent monitor"
                            );
                            assert_eq!(card.target.Root()?.Offset()?.X, -10.0);
                            assert!(
                                card.target.Root()?
                                    == retained.cast::<windows::UI::Composition::Visual>()?
                            );
                            card.update(
                                &gfx,
                                Key { revision: 1, ..key },
                                &Model {
                                    degrees: "17°".into(),
                                    title: "Clear".into(),
                                    subtitle: "Current location".into(),
                                    glyph: WeatherGlyph::Sun,
                                },
                            )?;
                            assert_eq!(
                                card.hwnd(),
                                hwnd,
                                "a data update must keep the input window"
                            );
                            assert!(unsafe { IsWindow(Some(hwnd)) }.as_bool());
                            assert_ne!(
                                unsafe { GetForegroundWindow() },
                                hwnd,
                                "updating or moving the card must not take focus"
                            );
                            drop(card);
                            assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
                        }
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn same_surface_invalidates_when_theme_look_changes_but_not_on_translation() {
        let base = Key {
            placement: Placement {
                bounds: RECT {
                    left: 100,
                    top: 900,
                    right: 220,
                    bottom: 948,
                },
                compact: false,
            },
            screen: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            look: Look {
                material: Material::Standard,
                light: false,
                glass: crate::appearance::Glass::Blurred,
            },
            scale: 1.0,
            revision: 123,
            language: muelle_config::Language::Es,
            temperature_unit: Default::default(),
            style: Default::default(),
        };
        let moved = Key {
            placement: Placement {
                bounds: RECT {
                    left: 140,
                    top: 900,
                    right: 260,
                    bottom: 948,
                },
                compact: false,
            },
            ..base
        };
        let light = Key {
            look: Look {
                light: true,
                ..base.look
            },
            ..base
        };
        assert!(base.same_surface(moved));
        assert!(!base.same_surface(light));
        // Sky or glass (#201) draws another card.
        let glass = Key {
            style: muelle_config::WeatherStyle::Glass,
            ..base
        };
        assert!(!base.same_surface(glass));
    }

    #[test]
    fn empty_full_weather_card_omits_placeholder_dash_and_widens_text_column() {
        let (with_temp, show_with_temp) = horizontal_text_width(192.0, 48.0, false, true);
        let (without_temp, show_without_temp) = horizontal_text_width(192.0, 48.0, false, false);
        assert!(show_with_temp);
        assert!(!show_without_temp);
        assert!(without_temp > with_temp);
        assert!(without_temp.is_some_and(|w| w > 120.0));

        // Compact cards keep the placeholder dash since they have no text column.
        assert_eq!(
            horizontal_text_width(115.0, 48.0, true, false),
            (None, true)
        );
    }
}
