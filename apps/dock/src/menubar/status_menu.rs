//! The speaker's and the battery's menus: where the sound goes, and the
//! power mode, as macOS's menu bar offers them. The taskbar's own flyouts
//! for both are hidden with the taskbar.

use windows::Win32::Foundation::POINT;

use super::{Action, HEIGHT, MenuBar};

/// A status icon with a menu of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusMenu {
    /// The output and input devices.
    Sound,
    /// The power mode.
    Power,
    /// The user's phrases.
    Quotes,
}

impl MenuBar {
    /// The status icon with a menu under `x`, `y` on the bar, and where its
    /// menu hangs: centred under the icon, below the bar.
    pub fn status_menu_at(&self, x: f32, y: f32) -> Option<(StatusMenu, POINT)> {
        if y < 0.0 || y >= HEIGHT * self.look.as_ref().map_or(1.0, |look| look.scale) {
            return None;
        }
        self.zones
            .iter()
            .find(|(left, right, _)| x >= *left && x < *right)
            .and_then(|(left, right, action)| {
                let menu = match action {
                    Action::Sound => StatusMenu::Sound,
                    Action::Power => StatusMenu::Power,
                    Action::Quote => StatusMenu::Quotes,
                    _ => return None,
                };
                Some((
                    menu,
                    POINT {
                        x: self.bounds.left + ((left + right) * 0.5) as i32,
                        y: self.bounds.bottom + (6.0 * self.scale).round() as i32,
                    },
                ))
            })
    }
}
