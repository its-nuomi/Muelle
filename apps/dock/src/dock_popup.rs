//! A small window over the Dock for what the menu bar shows in its own
//! popups: the shelf, and Claude Code's notice.

use anyhow::Result;
use windows::{
    UI::Composition::{ContainerVisual, Desktop::DesktopWindowTarget, Visual, VisualCollection},
    Win32::{
        Foundation::HWND,
        System::WinRT::Composition::ICompositorDesktopInterop,
        UI::WindowsAndMessaging::{
            DestroyWindow, HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetWindowPos,
            ShowWindow, WNDPROC,
        },
    },
    core::{Interface, PCWSTR},
};
use windows_numerics::Vector2;

pub use crate::dock_usage::popup::Context;
use crate::{
    dock_media::popup::create_window,
    gfx::Gfx,
    menubar::{
        IslandAction, IslandHit, PANEL_RADIUS, PANEL_SHADOW_MARGIN,
        island::{IslandGeometry, popup_surface},
    },
    scene::Theme,
    weather::{close_tree, popup_origin},
};

pub struct Popup {
    hwnd: HWND,
    target: DesktopWindowTarget,
    hits: Vec<IslandHit>,
}

impl Popup {
    /// A hidden window: `draw` fills and places it, `show` brings it up.
    pub fn new(gfx: &Gfx, class: PCWSTR, title: PCWSTR, procedure: WNDPROC) -> Result<Self> {
        let hwnd = create_window(class, title, procedure)?;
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
        Ok(Self {
            hwnd,
            target,
            hits: Vec::new(),
        })
    }

    pub fn show(&self) {
        // SAFETY: Our own live window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn action_at(&self, x: f32, y: f32) -> Option<IslandAction> {
        self.hits
            .iter()
            .find(|hit| hit.at(x, y))
            .map(|hit| hit.action)
    }

    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        if let Some(root) = self.root() {
            gfx.refresh_window_backdrops(self.hwnd, &root)?;
        }
        Ok(())
    }

    fn root(&self) -> Option<ContainerVisual> {
        self.target.Root().ok()?.cast().ok()
    }

    /// Draws it again, `size` in logical pixels, beside `context.anchor`.
    pub fn draw(
        &mut self,
        gfx: &Gfx,
        context: Context,
        size: (f32, f32),
        paint: impl FnOnce(&VisualCollection, IslandGeometry, &mut Vec<IslandHit>) -> Result<()>,
    ) -> Result<()> {
        let scale = context.scale;
        let px = |logical: f32| (logical * scale).round();
        let shadow = px(PANEL_SHADOW_MARGIN);
        let (width, height) = (px(size.0), px(size.1));
        let (left, top) = popup_origin(
            context.anchor,
            context.screen,
            context.edge,
            scale,
            (width, height),
        );
        let whole = Vector2::new(width + 2.0 * shadow, height + 2.0 * shadow);
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(whole)?;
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
        let radius = px(PANEL_RADIUS).min(height / 2.0);
        let content = popup_surface(gfx, theme, &root.Children()?, geometry, height, radius)?;
        self.hits.clear();
        paint(&content, geometry, &mut self.hits)?;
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
                whole.X as i32,
                whole.Y as i32,
                SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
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

#[cfg(test)]
#[path = "dock_popup/tests.rs"]
mod tests;
