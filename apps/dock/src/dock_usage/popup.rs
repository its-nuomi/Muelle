//! The AI usage panel over the Dock's card: the menu bar's own panel
//! (`UsageCanvas`), whether that bar is on or not.

use anyhow::Result;
use muelle_core::frame::DockEdge;
use windows::{
    UI::Composition::{ContainerVisual, Desktop::DesktopWindowTarget, Visual},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        System::WinRT::Composition::ICompositorDesktopInterop,
        UI::WindowsAndMessaging::{
            DefWindowProcW, DestroyWindow, HWND_TOPMOST, MA_NOACTIVATE, PostMessageW,
            SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetWindowPos, ShowWindow, WM_ACTIVATE, WM_APP,
            WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL,
        },
    },
    core::{Interface, w},
};
use windows_numerics::Vector2;

use crate::{
    appearance::Look,
    dock_media::popup::create_window,
    gfx::Gfx,
    menubar::{
        ISLAND_EXPANDED_WIDTH, IslandAction, IslandHit, PANEL_RADIUS, PANEL_SHADOW_MARGIN,
        UsageViewport,
        island::{IslandGeometry, popup_surface, usage_providers},
        keyboard::MusicKeyboard,
        panels::{UsageCanvas, usage_panel_height},
    },
    scene::Theme,
    usage::{ActiveProviders, Snapshot},
    weather::{close_tree, popup_origin},
};

const FOCUS_LOST: u32 = WM_APP + 131;
/// How far a wheel notch, and an arrow, move the rows.
const NOTCH: f32 = 48.0;
const ARROW: f32 = 72.0;

pub enum PopupEvent {
    Click(f32, f32),
    Wheel(POINT, i16),
    Key(u16),
    FocusLost,
    Close,
}

/// What the Dock does after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Close,
    /// Ask the providers again now.
    Refresh,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Context {
    pub anchor: RECT,
    pub screen: RECT,
    pub edge: DockEdge,
    pub scale: f32,
    pub look: Look,
    pub dark: bool,
}

impl Context {
    /// The panel's size: as tall as its rows, or as the room beside the Dock.
    fn panel(&self, natural: f32) -> (f32, f32) {
        let px = |v: f32| (v * self.scale).round();
        let screen = (self.screen.bottom - self.screen.top) as f32;
        let room = match self.edge {
            DockEdge::Bottom => (self.anchor.top - self.screen.top) as f32,
            DockEdge::Left | DockEdge::Right => screen,
        } - 2.0 * px(8.0);
        (
            px(ISLAND_EXPANDED_WIDTH),
            px(natural).min(room).max(px(120.0)),
        )
    }
}

/// What the panel lists.
#[derive(Clone, PartialEq, Eq)]
pub struct Reading {
    pub usage: Snapshot,
    pub active: ActiveProviders,
    pub refreshing: bool,
}

pub struct UsagePopup {
    hwnd: HWND,
    target: DesktopWindowTarget,
    context: Context,
    reading: Reading,
    hits: Vec<IslandHit>,
    scroll: f32,
    viewport: Option<UsageViewport>,
    keyboard: Option<MusicKeyboard>,
}

impl UsagePopup {
    pub fn open(gfx: &Gfx, context: Context, reading: Reading) -> Result<Self> {
        let mut popup = Self::show(gfx, context, reading)?;
        popup.keyboard = MusicKeyboard::acquire(popup.hwnd);
        Ok(popup)
    }

    /// The panel on screen, without taking the keyboard.
    pub(super) fn show(gfx: &Gfx, context: Context, reading: Reading) -> Result<Self> {
        let hwnd = create_window(
            w!("MuelleDockUsagePopup"),
            w!("Muelle AI"),
            Some(popup_proc),
        )?;
        // SAFETY: `hwnd` is the live window created above.
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()
                .and_then(|interop| interop.CreateDesktopWindowTarget(hwnd, true))
        }
        .inspect_err(|_| {
            // SAFETY: Our own window, which nothing owns yet.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        })?;
        let mut popup = Self {
            hwnd,
            target,
            context,
            reading,
            hits: Vec::new(),
            scroll: 0.0,
            viewport: None,
            keyboard: None,
        };
        popup.rebuild(gfx)?;
        // SAFETY: Our own live window.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(popup)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        if let Some(root) = self.root() {
            gfx.refresh_window_backdrops(self.hwnd, &root)?;
        }
        Ok(())
    }

    pub fn update(&mut self, gfx: &Gfx, context: Context, reading: &Reading) -> Result<()> {
        if self.context == context && self.reading == *reading {
            return Ok(());
        }
        self.context = context;
        self.reading = reading.clone();
        self.rebuild(gfx)
    }

    fn root(&self) -> Option<ContainerVisual> {
        self.target.Root().ok()?.cast().ok()
    }

    fn rebuild(&mut self, gfx: &Gfx) -> Result<()> {
        let context = self.context;
        let scale = context.scale;
        let shadow = (PANEL_SHADOW_MARGIN * scale).round();
        let providers = usage_providers(&self.reading.usage, self.reading.active);
        let (width, height) = context.panel(usage_panel_height(&providers));
        let (left, top) = popup_origin(
            context.anchor,
            context.screen,
            context.edge,
            scale,
            (width, height),
        );
        let size = Vector2::new(width + 2.0 * shadow, height + 2.0 * shadow);
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(size)?;
        let (theme, light) = if context.dark {
            (Theme::for_island_dark(context.look.glass), false)
        } else {
            (Theme::new(context.look), context.look.light)
        };
        let geometry = IslandGeometry {
            left: shadow,
            top: shadow,
            width,
            scale,
            light,
        };
        let radius = (PANEL_RADIUS * scale).round();
        let layers = root.Children()?;
        let content = popup_surface(gfx, theme, &layers, geometry, height, radius)?;
        self.hits.clear();
        self.viewport = None;
        UsageCanvas {
            island_hits: &mut self.hits,
            usage_scroll: &mut self.scroll,
            usage_viewport: &mut self.viewport,
        }
        .draw(
            gfx,
            &content,
            geometry,
            height,
            self.reading.refreshing,
            &providers,
        )?;
        let previous = self.root();
        self.target.SetRoot(&root)?;
        if let Some(previous) = previous {
            close_tree(&previous);
        }
        // SAFETY: Moves our own live window.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                (left - shadow) as i32,
                (top - shadow) as i32,
                size.X as i32,
                size.Y as i32,
                SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }

    fn scroll_by(&mut self, delta: f32) -> Result<()> {
        if let Some(viewport) = &self.viewport {
            self.scroll = viewport.scroll(self.scroll, delta)?;
        }
        Ok(())
    }

    pub fn handle_event(&mut self, event: PopupEvent) -> Result<Outcome> {
        match event {
            PopupEvent::Close => return Ok(Outcome::Close),
            PopupEvent::FocusLost => {
                if self.keyboard.as_ref().is_some_and(|kb| !kb.owns_focus()) {
                    return Ok(Outcome::Close);
                }
            }
            PopupEvent::Click(x, y) => {
                let action = self.hits.iter().find(|hit| hit.at(x, y));
                match action.map(|hit| hit.action) {
                    Some(IslandAction::Refresh) => return Ok(Outcome::Refresh),
                    Some(IslandAction::ScrollUsage(direction)) => {
                        self.scroll_by(f32::from(direction) * ARROW)?;
                    }
                    _ => {}
                }
            }
            PopupEvent::Wheel(mut point, delta) => {
                // SAFETY: Converts a local point for our own live window.
                let inside = unsafe { ScreenToClient(self.hwnd, &mut point) }.as_bool()
                    && self
                        .viewport
                        .as_ref()
                        .is_some_and(|v| v.contains(point.x as f32, point.y as f32));
                if inside {
                    self.scroll_by(-f32::from(delta) / 120.0 * NOTCH)?;
                }
            }
            // Escape; up and down; F5.
            PopupEvent::Key(0x1b) => return Ok(Outcome::Close),
            PopupEvent::Key(0x26) => self.scroll_by(-NOTCH)?,
            PopupEvent::Key(0x28) => self.scroll_by(NOTCH)?,
            PopupEvent::Key(0x74) => return Ok(Outcome::Refresh),
            PopupEvent::Key(_) => {}
        }
        Ok(Outcome::Stay)
    }
}

impl Drop for UsagePopup {
    fn drop(&mut self) {
        // Hands the focus back while the window still has it.
        self.keyboard = None;
        let root = self.root();
        let _ = self.target.SetRoot(None::<&Visual>);
        let _ = self.target.Close();
        if let Some(root) = root {
            close_tree(&root);
        }
        // SAFETY: Our own window, on its thread.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || POINT {
        x: i32::from(l.0 as i16),
        y: i32::from((l.0 >> 16) as i16),
    };
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => PopupEvent::Close,
        // Sent while the focus moves, even by our own `Drop`: look again once
        // it has settled.
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            // SAFETY: Posting to our own window.
            unsafe {
                let _ = PostMessageW(Some(hwnd), FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        FOCUS_LOST => PopupEvent::FocusLost,
        WM_KEYDOWN => PopupEvent::Key(w.0 as u16),
        WM_LBUTTONUP => PopupEvent::Click(at().x as f32, at().y as f32),
        WM_MOUSEWHEEL => PopupEvent::Wheel(at(), (w.0 >> 16) as u16 as i16),
        // SAFETY: Standard forwarding of unhandled messages.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::dock_usage_popup_event(hwnd, event);
    LRESULT(0)
}
