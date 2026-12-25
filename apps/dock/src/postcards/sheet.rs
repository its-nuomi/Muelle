//! The bare window that an open card or the album is drawn on: it has the
//! keyboard while it is shown, and takes everything with it when it goes.

use anyhow::Result;
use windows::{
    UI::Composition::{ContainerVisual, Desktop::DesktopWindowTarget, Visual},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::WinRT::Composition::ICompositorDesktopInterop,
        UI::WindowsAndMessaging::{
            DefWindowProcW, DestroyWindow, HWND_TOPMOST, KillTimer, MA_NOACTIVATE, PostMessageW,
            SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetTimer, SetWindowPos, ShowWindow, WM_ACTIVATE,
            WM_APP, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
            WM_MOUSEWHEEL, WM_TIMER,
        },
    },
    core::{Interface, w},
};
use windows_numerics::Vector2;

use super::Scene;
use crate::{
    dock_media::popup::create_window,
    gfx::Gfx,
    mascot::companion::{Spot, Toward},
    menubar::keyboard::MusicKeyboard,
    weather::close_tree,
};

const TURN_TIMER: usize = 1;
const FOCUS_LOST: u32 = WM_APP + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Click(f32, f32),
    /// To another page: 1 forward, -1 back.
    Page(i32),
    /// Time to show the message, unless it was turned already.
    Turn,
    FocusLost,
    Close,
}

/// What an event leaves to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Stay,
    Close,
    Album,
    Show(Scene),
}

pub struct Sheet {
    pub hwnd: HWND,
    pub root: ContainerVisual,
    /// The window's corner on screen.
    pub corner: (i32, i32),
    target: DesktopWindowTarget,
    keyboard: Option<MusicKeyboard>,
}

impl Sheet {
    /// Still hidden and empty, `size` pixels, next to `from`.
    pub fn new(gfx: &Gfx, from: Spot, size: (f32, f32), screen: RECT) -> Result<Self> {
        let (width, height) = (size.0 as i32, size.1 as i32);
        let corner = place(from, (width, height), screen);
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(Vector2::new(size.0, size.1))?;
        let hwnd = create_window(w!("MuellePostcard"), w!("Muelle"), Some(procedure))?;
        // SAFETY: Our own live window; the position is only a move.
        let target = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                corner.0,
                corner.1,
                width,
                height,
                SWP_NOACTIVATE,
            )
            .map_err(anyhow::Error::from)
            .and_then(|()| {
                Ok(gfx
                    .compositor
                    .cast::<ICompositorDesktopInterop>()?
                    .CreateDesktopWindowTarget(hwnd, true)?)
            })
            .inspect_err(|_| {
                let _ = DestroyWindow(hwnd);
            })?
        };
        // From here on, dropping it closes the window.
        let sheet = Self {
            hwnd,
            root,
            corner,
            target,
            keyboard: None,
        };
        sheet.target.SetRoot(&sheet.root)?;
        Ok(sheet)
    }

    /// Shows it and takes the keyboard.
    pub fn show(&mut self) {
        // SAFETY: Our own live window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.keyboard = MusicKeyboard::acquire(self.hwnd);
    }

    pub fn lost_focus(&self) -> bool {
        self.keyboard
            .as_ref()
            .is_some_and(|keyboard| !keyboard.waiting() && !keyboard.owns_focus())
    }

    /// One `Event::Turn`, after `wait` milliseconds or never.
    pub fn turn_after(&self, wait: Option<u64>) {
        // SAFETY: A timer of our own live window, which ends with it.
        unsafe {
            match wait {
                Some(wait) => {
                    SetTimer(Some(self.hwnd), TURN_TIMER, wait as u32, None);
                }
                None => {
                    let _ = KillTimer(Some(self.hwnd), TURN_TIMER);
                }
            }
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // Hands the focus back while the window still has it.
        self.keyboard = None;
        let _ = self.target.SetRoot(None::<&Visual>);
        let _ = self.target.Close();
        close_tree(&self.root);
        // SAFETY: Our own window, on its thread; its timer goes with it.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// The window's corner: next to `from`, on the side it opens to, and inside
/// `screen`.
pub fn place(from: Spot, size: (i32, i32), screen: RECT) -> (i32, i32) {
    let fit = |at: i32, low: i32, high: i32| at.min(high).max(low);
    let (x, y) = (from.at.x, from.at.y);
    let (left, top) = match from.toward {
        Toward::Up => (x - size.0 / 2, y - size.1),
        Toward::Down => (x - size.0 / 2, y),
        Toward::Right => (x, y - size.1 / 2),
        Toward::Left => (x - size.0, y - size.1 / 2),
    };
    (
        fit(left, screen.left, screen.right - size.0),
        fit(top, screen.top, screen.bottom - size.1),
    )
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => Event::Close,
        // As the shelf: look again once the focus has settled.
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            // SAFETY: Posting to our own window.
            unsafe {
                let _ = PostMessageW(Some(hwnd), FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        FOCUS_LOST => Event::FocusLost,
        // Escape, and the arrows.
        WM_KEYDOWN if w.0 == 0x1b => Event::Close,
        WM_KEYDOWN if w.0 == 0x25 => Event::Page(-1),
        WM_KEYDOWN if w.0 == 0x27 => Event::Page(1),
        WM_MOUSEWHEEL => Event::Page(-i32::from((w.0 >> 16) as i16).signum()),
        WM_TIMER if w.0 == TURN_TIMER => Event::Turn,
        WM_LBUTTONUP => Event::Click(f32::from(l.0 as i16), f32::from((l.0 >> 16) as i16)),
        // SAFETY: Standard forwarding of unhandled messages.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::postcard_event(hwnd, event);
    LRESULT(0)
}
