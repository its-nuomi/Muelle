//! A live copy of the desktop's wallpaper, placed behind the launcher so that
//! it shows in place of whatever windows are open. Windows draws the copy, so
//! an animated wallpaper, such as Wallpaper Engine's, keeps moving in it.

use std::sync::Once;
use std::time::Instant;

use windows::Win32::Foundation::{
    COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE, DWM_TNP_VISIBLE,
    DWMWA_TRANSITIONS_FORCEDISABLED, DwmRegisterThumbnail, DwmSetWindowAttribute,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, GetWindowRect, LWA_ALPHA,
    RegisterClassW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetPropW,
    SetWindowPos, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, w};

const CLASS: PCWSTR = w!("MuelleLaunchBackdrop");

pub struct Mirror {
    window: HWND,
    thumbnail: isize,
    /// When a fade began, how long it takes and whether it is coming in.
    fade: Option<(Instant, u32, bool)>,
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: The arguments Windows passed, handed on.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

impl Mirror {
    /// Copies the part of the desktop under `area`, unseen until `place`.
    /// `None` if there is no desktop to copy.
    pub fn new(area: RECT) -> Option<Self> {
        static REGISTER: Once = Once::new();
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        // SAFETY: A window of our own class on this thread, destroyed in
        // `drop`, and a thumbnail that only that window shows.
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(None).ok()?.into();
            REGISTER.call_once(|| {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: module,
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    lpszClassName: CLASS,
                    ..Default::default()
                });
            });
            // The desktop: the wallpaper, and its icons if they are shown.
            let desktop = FindWindowW(w!("Progman"), None).ok()?;
            let mut whole = RECT::default();
            GetWindowRect(desktop, &mut whole).ok()?;
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                CLASS,
                None,
                WS_POPUP,
                area.left,
                area.top,
                width,
                height,
                None,
                None,
                Some(module),
                None,
            )
            .ok()?;
            let mut mirror = Self {
                window,
                thumbnail: 0,
                fade: None,
            };
            // As the launcher: not a full screen app, and no fade of Windows'.
            let _ = SetPropW(window, w!("NonRudeHWND"), Some(HANDLE(window.0)));
            let off = BOOL::from(true);
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&raw const off).cast(),
                size_of::<BOOL>() as u32,
            );
            mirror.set_alpha(0);
            mirror.thumbnail = DwmRegisterThumbnail(window, desktop).ok()?;
            let shown = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE,
                rcDestination: RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                // The desktop spans every screen; this is the launcher's part.
                rcSource: RECT {
                    left: area.left - whole.left,
                    top: area.top - whole.top,
                    right: area.right - whole.left,
                    bottom: area.bottom - whole.top,
                },
                fVisible: true.into(),
                ..Default::default()
            };
            DwmUpdateThumbnailProperties(mirror.thumbnail, &shown).ok()?;
            Some(mirror)
        }
    }

    /// Shows it directly behind `front`.
    pub fn place(&self, front: HWND, area: RECT) {
        // SAFETY: Ordering our own window.
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(front),
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    /// Underlying window handle for atomic Z-order placement with the launcher.
    pub fn hwnd(&self) -> HWND {
        self.window
    }

    pub fn set_alpha(&self, alpha: u8) {
        // SAFETY: Our own layered window.
        unsafe {
            let _ = SetLayeredWindowAttributes(self.window, COLORREF(0), alpha, LWA_ALPHA);
        }
    }

    /// Starts to come or go over `milliseconds`; `step` moves it on.
    pub fn fade(&mut self, milliseconds: u32, entering: bool) {
        self.fade = Some((Instant::now(), milliseconds, entering));
    }

    /// Moves a fade on. `false` once there is nothing left to do.
    pub fn step(&mut self) -> bool {
        let Some((since, milliseconds, entering)) = self.fade else {
            return false;
        };
        let done = since.elapsed().as_secs_f32() * 1000.0 / milliseconds.max(1) as f32;
        self.set_alpha(alpha_at(done, entering));
        if done >= 1.0 {
            self.fade = None;
        }
        self.fade.is_some()
    }
}

/// How solid it is when `done`, from 0 to 1, of a fade has passed: quick to
/// start and gentle to stop, as the launcher's own.
fn alpha_at(done: f32, entering: bool) -> u8 {
    let left = 1.0 - done.clamp(0.0, 1.0);
    let eased = 1.0 - left * left * left;
    let solid = if entering { eased } else { 1.0 - eased };
    (solid * 255.0).round() as u8
}

impl Drop for Mirror {
    fn drop(&mut self) {
        // SAFETY: Both are our own, and not used afterwards.
        unsafe {
            if self.thumbnail != 0 {
                let _ = DwmUnregisterThumbnail(self.thumbnail);
            }
            let _ = DestroyWindow(self.window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_runs_from_end_to_end() {
        assert_eq!((alpha_at(0.0, true), alpha_at(1.0, true)), (0, 255));
        assert_eq!((alpha_at(0.0, false), alpha_at(2.0, false)), (255, 0));
        assert!(alpha_at(0.5, true) > 128);
    }
}
