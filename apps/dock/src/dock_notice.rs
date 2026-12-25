//! Claude Code's notice over the Dock, for when there is no menu bar: the
//! bar's own row, with the button that opens the window it runs in.

use anyhow::Result;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::WindowsAndMessaging::{
            DefWindowProcW, MA_NOACTIVATE, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE,
        },
    },
    core::w,
};

use crate::{
    claude::Notice,
    dock_popup::{Context, Popup},
    gfx::Gfx,
    menubar::{IslandAction, NOTICE_HEIGHT, NOTICE_WIDTH, notice::draw_notice_content},
};

pub struct NoticePopup {
    popup: Popup,
    context: Context,
    notice: Notice,
}

impl NoticePopup {
    pub fn open(gfx: &Gfx, context: Context, notice: Notice) -> Result<Self> {
        let popup = Popup::new(
            gfx,
            w!("MuelleDockNotice"),
            w!("Muelle Claude Code"),
            Some(procedure),
        )?;
        let mut shown = Self {
            popup,
            context,
            notice,
        };
        shown.draw(gfx)?;
        shown.popup.show();
        Ok(shown)
    }

    pub fn update(&mut self, gfx: &Gfx, context: Context, notice: Notice) -> Result<()> {
        if self.context == context && self.notice == notice {
            return Ok(());
        }
        self.context = context;
        self.notice = notice;
        self.draw(gfx)
    }

    fn draw(&mut self, gfx: &Gfx) -> Result<()> {
        let notice = &self.notice;
        self.popup.draw(
            gfx,
            self.context,
            (NOTICE_WIDTH, NOTICE_HEIGHT),
            |layers, geometry, hits| draw_notice_content(gfx, layers, geometry, notice, hits),
        )
    }

    pub fn hwnd(&self) -> HWND {
        self.popup.hwnd()
    }

    /// The notice, when its button is at `x`, `y`.
    pub fn pressed(&self, x: f32, y: f32) -> Option<&Notice> {
        matches!(self.popup.action_at(x, y), Some(IslandAction::Notice(_))).then_some(&self.notice)
    }

    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        self.popup.refresh_backdrops(gfx)
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONUP => {
            let (x, y) = (l.0 as i16, (l.0 >> 16) as i16);
            crate::app::dock_notice_event(hwnd, f32::from(x), f32::from(y));
            LRESULT(0)
        }
        // SAFETY: Standard forwarding of unhandled messages.
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}
