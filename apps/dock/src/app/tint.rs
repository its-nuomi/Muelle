//! An always visible menu bar takes the colour of the maximized window under
//! it. The screen is read once things settle, only on window events.

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use muelle_shell::{sample, system::primary_monitor, tracker};
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

use super::App;

pub(super) const TIMER: usize = super::TINT_TIMER;
/// Long enough for a window to finish maximizing and paint.
const DELAY_MS: u32 = 250;
/// A read is on its way. Postponing it on every event would starve it while
/// a window keeps reporting changes.
static PENDING: AtomicBool = AtomicBool::new(false);

impl App {
    pub(super) fn schedule_bar_tint(&self) {
        if self.menubar.is_some() && !PENDING.swap(true, Ordering::Relaxed) {
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(Some(self.input), TIMER, DELAY_MS, None);
            }
        }
    }

    pub(super) fn update_bar_tint(&mut self) -> Result<()> {
        PENDING.store(false, Ordering::Relaxed);
        let wanted = self.config.menu_bar_window_tint
            && !self.config.menu_bar_auto_hide
            && !self.config.menu_bar_smart_hide;
        let Some(bar) = &mut self.menubar else {
            return Ok(());
        };
        let Some(monitor) = primary_monitor() else {
            return Ok(());
        };
        let listed = |hwnd: isize| self.windows.iter().any(|window| window.hwnd == hwnd);
        // Menus and the shell's own windows take the focus without covering
        // the window: keep reading the last one then.
        let front = tracker::foreground_window();
        let source = if listed(front) {
            front
        } else {
            bar.window_source()
        };
        let area = (wanted && listed(source))
            .then(|| tracker::screen_rect(source))
            .flatten()
            .filter(|(_, maximized)| *maximized)
            .and_then(|_| tracker::visible_rect(source))
            .filter(|rect| {
                let middle = rect.left + (rect.right - rect.left) / 2;
                middle >= monitor.screen.left && middle < monitor.screen.right
            });
        let Some(area) = area else {
            return bar.set_window_color(&self.gfx, 0, None);
        };
        let Some(row) = bar.tint_row(monitor.screen, monitor.scale) else {
            return Ok(());
        };
        let left = area.left.max(monitor.screen.left) + 8;
        let right = area.right.min(monitor.screen.right) - 8;
        match sample::row_color(left, row, right - left) {
            Some(color) => bar.set_window_color(&self.gfx, source, Some(color)),
            None => Ok(()),
        }
    }
}
