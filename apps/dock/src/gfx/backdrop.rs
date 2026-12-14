//! Wallpaper changes affect the host sample, not layout, icons or input state.

use anyhow::Result;
use windows::{
    UI::Composition::{CompositionBackdropBrush, ContainerVisual, SpriteVisual},
    Win32::Foundation::HWND,
    core::Interface,
};

use super::Gfx;

impl Gfx {
    /// A host brush also depends on its HWND's DWM opt-in. Rebinding the brush
    /// alone cannot repair an opt-in that failed while Windows was starting.
    /// Only owned windows are passed here, on startup recovery/change events.
    pub fn refresh_window_backdrops(&self, hwnd: HWND, root: &ContainerVisual) -> Result<usize> {
        // Re-applying `SetWindowCompositionAttribute` on a live Windows 10
        // composition HWND can access-violate in `dwmcore.dll`, so only
        // Windows 11 re-enables the DWM attribute here.
        if muelle_shell::system::is_windows_11()
            && !muelle_shell::system::enable_host_backdrop(hwnd.0 as isize)
        {
            anyhow::bail!("no se pudo restablecer el cristal de la ventana en DWM");
        }
        self.refresh_backdrops(root)
    }

    /// Stronger recovery for existing composition windows (menu bar, popups):
    /// on Windows 11 toggles `DWMWA_USE_HOSTBACKDROPBRUSH` off and back on so
    /// DWM cannot treat a stale `TRUE` attribute as a no-op, then rebinds host
    /// backdrop brushes. On Windows 10 only rebinds brushes without touching
    /// `SetWindowCompositionAttribute` on a live composition HWND.
    pub fn reset_window_backdrops(&self, hwnd: HWND, root: &ContainerVisual) -> Result<usize> {
        if muelle_shell::system::is_windows_11()
            && !muelle_shell::system::reset_host_backdrop(hwnd.0 as isize)
        {
            anyhow::bail!("no se pudo reiniciar el cristal de la ventana en DWM");
        }
        self.refresh_backdrops(root)
    }

    /// Rebinds only existing host backdrop brushes, including nested popup
    /// surfaces. All backdrop brushes in Muelle are host brushes. Solid themes
    /// allocate no replacement brushes. Called only on a change event.
    pub fn refresh_backdrops(&self, root: &ContainerVisual) -> Result<usize> {
        let mut refreshed = 0;
        if let Ok(sprite) = root.cast::<SpriteVisual>()
            && let Ok(brush) = sprite.Brush()
            && brush.cast::<CompositionBackdropBrush>().is_ok()
        {
            sprite.SetBrush(&self.compositor.CreateHostBackdropBrush()?)?;
            refreshed += 1;
        }
        for child in root.Children()? {
            if let Ok(container) = child.cast::<ContainerVisual>() {
                refreshed += self.refresh_backdrops(&container)?;
            }
        }
        Ok(refreshed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{
        UI::Color,
        Win32::System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
    };
    use windows_numerics::Vector3;

    #[test]
    #[ignore = "Hidden owned window only; does not change Windows theme or power settings"]
    fn recovery_reenables_the_host_and_preserves_existing_visuals() -> Result<()> {
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
            },
            core::w,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        // No WS_VISIBLE, taskbar registration, focus or desktop mutations.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Muelle host recovery test"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?
        };
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        let _window = Window(hwnd);
        let root = gfx.compositor.CreateContainerVisual()?;
        let visual = gfx.compositor.CreateSpriteVisual()?;
        let original = gfx.compositor.CreateHostBackdropBrush()?;
        visual.SetBrush(&original)?;
        visual.SetOffset(Vector3::new(20.0, 30.0, 0.0))?;
        root.Children()?.InsertAtTop(&visual)?;
        if muelle_shell::system::is_windows_11() {
            use windows::Win32::Graphics::Dwm::{
                DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute,
            };
            let disabled = windows::core::BOOL::from(false);
            unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_HOSTBACKDROPBRUSH,
                    (&raw const disabled).cast(),
                    size_of_val(&disabled) as u32,
                )?;
            }
        }
        assert_eq!(gfx.refresh_window_backdrops(hwnd, &root)?, 1);
        assert_ne!(visual.Brush()?, original.cast()?);
        assert_eq!(visual.Offset()?, Vector3::new(20.0, 30.0, 0.0));
        assert_eq!(root.Children()?.Count()?, 1);
        // Repeated recovery replaces only a brush, not the visual tree.
        assert_eq!(gfx.refresh_window_backdrops(hwnd, &root)?, 1);
        assert_eq!(root.Children()?.Count()?, 1);
        let before_reset = visual.Brush()?;
        assert_eq!(gfx.reset_window_backdrops(hwnd, &root)?, 1);
        assert_ne!(visual.Brush()?, before_reset);
        assert_eq!(root.Children()?.Count()?, 1);
        Ok(())
    }

    #[test]
    #[ignore = "Native compositor regression; no desktop or wallpaper changes"]
    fn wallpaper_refresh_preserves_content_geometry_and_solid_materials() -> Result<()> {
        // SAFETY: A private dispatcher and compositor on this test thread.
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let popup = c.CreateContainerVisual()?;
        popup.SetOffset(Vector3::new(17.0, 31.0, 0.0))?;
        popup.SetOpacity(0.75)?;
        root.Children()?.InsertAtTop(&popup)?;
        let background = c.CreateSpriteVisual()?;
        let old_brush = c.CreateHostBackdropBrush()?;
        background.SetBrush(&old_brush)?;
        popup.Children()?.InsertAtBottom(&background)?;
        let icon = c.CreateSpriteVisual()?;
        let color = c.CreateColorBrushWithColor(Color {
            A: 255,
            R: 50,
            G: 100,
            B: 150,
        })?;
        icon.SetBrush(&color)?;
        popup.Children()?.InsertAtTop(&icon)?;
        // Empty sprites and shape visuals are valid siblings, not failures.
        popup.Children()?.InsertAtTop(&c.CreateSpriteVisual()?)?;
        popup.Children()?.InsertAtTop(&c.CreateShapeVisual()?)?;

        assert_eq!(gfx.refresh_backdrops(&root)?, 1);
        assert_ne!(background.Brush()?, old_brush.cast()?);
        assert_eq!(icon.Brush()?, color.cast()?);
        assert_eq!(root.Children()?.First()?.Current()?, popup.cast()?);
        assert_eq!(popup.Offset()?, Vector3::new(17.0, 31.0, 0.0));
        assert_eq!(popup.Opacity()?, 0.75);
        popup.Children()?.Remove(&background)?;
        assert_eq!(gfx.refresh_backdrops(&root)?, 0);
        assert_eq!(icon.Brush()?, color.cast()?);
        Ok(())
    }
}
