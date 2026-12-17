//! Bottom-right corner hit target that toggles Show Desktop (`Win+D`),
//! restoring Windows' native taskbar corner behavior while the taskbar is hidden
//! (issue #211).
//!
//! Uses a single tiny layered `WS_POPUP` window with no DirectComposition target,
//! no timers, no threads, and no global mouse hooks (0% idle CPU). Automatically
//! hides whenever a full-screen app covers the primary display.

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect,
                HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, RegisterClassW,
                SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
                SetWindowPos, WINDOW_EX_STYLE, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MOUSEACTIVATE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::w,
};

const CORNER_CLASS: windows::core::PCWSTR = w!("MuelleDesktopCorner");
/// Logical side of the bottom-right corner hotspot at 96 DPI. Small enough to
/// stay clear of maximized apps' bottom-right scrollbars and status bar buttons,
/// while catching Fitts's-Law corner slams effortlessly.
const CORNER_LOGICAL_PX: f32 = 6.0;
const MIN_CORNER_PX: i32 = 4;

const CORNER_EX_STYLE: WINDOW_EX_STYLE =
    WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0);

static PRESSED: AtomicBool = AtomicBool::new(false);

pub struct DesktopCorner {
    hwnd: HWND,
    rect: Option<RECT>,
    visible: bool,
}

impl DesktopCorner {
    pub fn create() -> Result<Self> {
        // SAFETY: Registers a lightweight popup class and creates an owned
        // invisible hit-target HWND on the dock UI thread.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(corner_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CORNER_CLASS,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                CORNER_EX_STYLE,
                CORNER_CLASS,
                w!("Muelle"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
            hwnd
        };
        Ok(Self {
            hwnd,
            rect: None,
            visible: false,
        })
    }

    /// Updates the corner's bounds and visibility. When `visible` is `false`
    /// (for example while a fullscreen app covers the primary display), the
    /// window is hidden so it never intercepts clicks.
    pub fn sync(&mut self, screen: RECT, scale: f32, visible: bool) -> Result<()> {
        let target = corner_rect(screen, scale);
        if self.rect == Some(target) && self.visible == visible {
            return Ok(());
        }
        if !visible {
            PRESSED.store(false, Ordering::Relaxed);
        }
        let show = if visible {
            SWP_SHOWWINDOW
        } else {
            SWP_HIDEWINDOW
        };
        // SAFETY: `self.hwnd` is owned by this struct on the UI thread.
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                target.left,
                target.top,
                target.right - target.left,
                target.bottom - target.top,
                SWP_NOACTIVATE | show,
            )?;
        }
        self.rect = Some(target);
        self.visible = visible;
        Ok(())
    }

    /// Live window and bounds when currently visible, for atomic Z-order placement.
    pub fn visible_placement(&self) -> Option<(HWND, RECT)> {
        self.visible
            .then_some(self.rect)
            .flatten()
            .map(|rect| (self.hwnd, rect))
    }

    /// Keeps the corner above sibling topmost windows after dock placement.
    pub fn raise(&self) {
        if !self.visible {
            return;
        }
        let Some(target) = self.rect else {
            return;
        };
        // SAFETY: `self.hwnd` is owned by this struct on the UI thread.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                target.left,
                target.top,
                target.right - target.left,
                target.bottom - target.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

impl Drop for DesktopCorner {
    fn drop(&mut self) {
        PRESSED.store(false, Ordering::Relaxed);
        // SAFETY: Releases capture if held by this window and destroys our HWND.
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Computes the physical-pixel bottom-right corner rectangle on `screen`.
#[must_use]
pub fn corner_rect(screen: RECT, scale: f32) -> RECT {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let width = (screen.right - screen.left).max(0);
    let height = (screen.bottom - screen.top).max(0);
    let side = ((CORNER_LOGICAL_PX * scale).round() as i32).max(MIN_CORNER_PX);
    let w = side.min(width);
    let h = side.min(height);
    RECT {
        left: screen.right - w,
        top: screen.bottom - h,
        right: screen.right,
        bottom: screen.bottom,
    }
}

fn contains(rect: RECT, point: POINT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

unsafe extern "system" fn corner_wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            PRESSED.store(true, Ordering::Relaxed);
            // SAFETY: Our own popup window on the UI thread.
            unsafe {
                SetCapture(hwnd);
            }
        }
        WM_LBUTTONUP => {
            let was_pressed = PRESSED.swap(false, Ordering::Relaxed);
            // SAFETY: Read-only queries on our own HWND and cursor position.
            let inside = unsafe {
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
                let mut rect = RECT::default();
                let mut point = POINT::default();
                GetWindowRect(hwnd, &mut rect).is_ok()
                    && GetCursorPos(&mut point).is_ok()
                    && contains(rect, point)
            };
            if was_pressed && inside {
                muelle_shell::launcher::show_desktop();
            }
        }
        WM_CAPTURECHANGED => {
            PRESSED.store(false, Ordering::Relaxed);
        }
        // SAFETY: Standard fallback for unhandled messages.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_rect_scales_with_dpi_and_stays_inside_screen() {
        let hd = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert_eq!(
            corner_rect(hd, 1.0),
            RECT {
                left: 1914,
                top: 1074,
                right: 1920,
                bottom: 1080,
            }
        );
        assert_eq!(
            corner_rect(hd, 1.5),
            RECT {
                left: 1911,
                top: 1071,
                right: 1920,
                bottom: 1080,
            }
        );
        assert_eq!(
            corner_rect(hd, 2.0),
            RECT {
                left: 1908,
                top: 1068,
                right: 1920,
                bottom: 1080,
            }
        );
        // Offset / negative monitor coordinates keep the exact bottom-right corner.
        let offset = RECT {
            left: -2560,
            top: -1440,
            right: 0,
            bottom: 0,
        };
        assert_eq!(
            corner_rect(offset, 1.25),
            RECT {
                left: -8,
                top: -8,
                right: 0,
                bottom: 0,
            }
        );
        // Tiny screen clamps gracefully without inverting coordinates.
        let tiny = RECT {
            left: 0,
            top: 0,
            right: 2,
            bottom: 2,
        };
        assert_eq!(corner_rect(tiny, 1.0), tiny);
    }

    #[test]
    fn corner_window_is_interactive_non_activating_and_layered() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_TRANSPARENT,
        };
        let corner = DesktopCorner::create()?;
        // SAFETY: Read-only style query on our live window before Drop destroys it.
        let ex_style = unsafe { GetWindowLongPtrW(corner.hwnd, GWL_EXSTYLE) as u32 };
        assert_ne!(ex_style & WS_EX_LAYERED.0, 0);
        assert_ne!(ex_style & WS_EX_TOPMOST.0, 0);
        assert_ne!(ex_style & WS_EX_TOOLWINDOW.0, 0);
        assert_ne!(ex_style & WS_EX_NOACTIVATE.0, 0);
        assert_eq!(ex_style & WS_EX_TRANSPARENT.0, 0);
        Ok(())
    }
}
