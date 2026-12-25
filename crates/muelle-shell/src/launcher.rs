//! Everything the dock asks of Windows on the user's behalf: this file sends the
//! shell's own shortcuts and opens its panels; the rest is in its modules.

mod flyouts;
mod focus;
mod hidden_icons;
mod overflow;
mod panels;
mod programs;
mod switching;
mod tooltip;

pub use focus::{PanelFocus, take_focus_from_panel};
pub use hidden_icons::{
    close_hidden_icons, follow_hidden_icons, hidden_icons_lost_focus, hidden_icons_open,
    note_menu_bar_press, opening_hidden_icons, toggle_hidden_icons,
};
pub use panels::{Origin, Side, StartAnchor, follow_panel};
pub use programs::{
    LaunchError, open, open_as_admin, open_from, open_with, process_is_elevated, reveal,
    start_folder,
};
pub(crate) use programs::{canonical_program_path, is_file_explorer};
pub use switching::{activate, close, focus_front_or_desktop, minimize};
pub use tooltip::handle_hidden_icons_tooltip;

use programs::{foreground_is_elevated, self_is_elevated, should_leave_elevated_foreground};
use switching::bring_to_front;

use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
            KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_A, VK_D, VK_LCONTROL, VK_LMENU, VK_LWIN,
            VK_N, VK_R, VK_RWIN, VK_S, VK_TAB, VK_V, VK_W,
        },
        WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, FindWindowW, PostMessageW, SC_TASKLIST,
            WM_SYSCOMMAND,
        },
    },
};

/// The dock never takes the focus, so Windows may refuse the foreground to the
/// app it starts and open it behind other windows. The click that asked for it
/// was the dock's, which lets the dock hand that right on.
pub(crate) fn allow_foreground() {
    // SAFETY: No pointers; failure only means Windows keeps its default.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

const fn key_flags(vk: VIRTUAL_KEY, keyup: bool) -> KEYBD_EVENT_FLAGS {
    let mut flags = if keyup {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    if vk.0 == VK_LWIN.0 || vk.0 == VK_RWIN.0 {
        flags.0 |= KEYEVENTF_EXTENDEDKEY.0;
    }
    flags
}

/// Sends `keys` down in order and releases them in reverse order to whichever
/// window currently holds keyboard focus, without changing focus.
///
/// Used for keystrokes aimed at the focused window itself (Space on
/// `Shell_TrayWnd` to open the hidden-icons flyout, Escape on the flyout to
/// close it): focusing the dock first would steal focus away from that target
/// whenever Explorer runs elevated (built-in Administrator, UAC off, LTSC;
/// issue #228).
fn send_keys(keys: &[VIRTUAL_KEY]) {
    let key = |vk: VIRTUAL_KEY, keyup: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: key_flags(vk, keyup),
                ..Default::default()
            },
        },
    };
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&vk| key(vk, false))
        .chain(keys.iter().rev().map(|&vk| key(vk, true)))
        .collect();
    // SAFETY: The array lives for the duration of the call.
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

/// Presses a global shell shortcut (`Win+...`) and releases it.
///
/// Windows drops simulated input from an unelevated process aimed at a program
/// running as administrator (UIPI), so with one in front the Windows key did
/// nothing. In that case only, the dock first takes the focus itself, which it
/// may because the user just clicked it, and the keys then go to an ordinary
/// process.
fn tap(keys: &[VIRTUAL_KEY]) {
    if should_leave_elevated_foreground(self_is_elevated(), foreground_is_elevated()) {
        // SAFETY: Looks up the dock's own window and focuses it.
        unsafe {
            if let Ok(dock) = FindWindowW(crate::dock_link::DOCK_WINDOW_CLASS, None) {
                bring_to_front(dock);
            }
        }
    }
    send_keys(keys);
}

/// Opens Start beside the dock icon at `anchor`, on that icon's display.
pub fn open_start_menu_from(anchor: StartAnchor) {
    panels::arm_start(anchor);
    open_start_menu();
}

/// Whether `window` is Start's own window, which Windows shows (uncloaks)
/// when Start opens and hides (cloaks) when it closes.
pub fn is_start_window(window: HWND) -> bool {
    panels::is_start_window(window)
}

/// Whether Start is showing, for a check after a show or hide event of its
/// window was missed.
pub fn start_is_shown() -> bool {
    panels::start_is_shown()
}

/// A point on the display Start shows on.
pub fn start_point() -> Option<POINT> {
    panels::start_point()
}

/// A window was hidden (`EVENT_OBJECT_CLOAKED`): Start's host goes back to
/// where Windows keeps it, if Start was opened on another display.
pub fn start_hidden(window: HWND) {
    panels::start_hidden(window);
}

/// A window was hidden (`EVENT_OBJECT_CLOAKED`): Search's host goes back
/// to where Windows keeps it, if Start moved it to another display.
pub fn search_hidden(window: HWND) {
    panels::search_hidden(window);
}

/// Puts the hosts of Start and Search back where Windows keeps them, when the
/// dock starts or exits.
pub fn restore_start_menu() {
    panels::restore_start();
}

/// Opens the Windows Start menu, or closes it if it is open, as the Windows
/// key does. It asks the taskbar for it directly: a simulated Windows key
/// did nothing after a click on the dock with no window open, only the
/// desktop (issue #118). The key remains for when the taskbar is missing.
pub fn open_start_menu() {
    // SAFETY: A lookup and a queued system command to Explorer's taskbar,
    // which opens Start for it; nothing is read back.
    let asked = unsafe {
        crate::taskbar::explorer_taskbar().is_some_and(|taskbar| {
            PostMessageW(
                Some(taskbar),
                WM_SYSCOMMAND,
                WPARAM(SC_TASKLIST as usize),
                LPARAM(0),
            )
            .is_ok()
        })
    };
    if !asked {
        tap(&[VK_LWIN]);
    }
}

/// Opens the Windows 11 quick settings panel (network, volume, battery): Win+A.
pub fn open_quick_settings() {
    tap(&[VK_LWIN, VK_A]);
}

/// Native panels retain their controls; only a newly opened panel is anchored.
pub fn open_quick_settings_from(origin: Origin) {
    panels::arm(origin);
    open_quick_settings();
}

pub fn open_notifications_from(origin: Origin) {
    panels::arm(origin);
    open_notifications();
}

pub fn open_calendar_from(origin: Origin) {
    panels::arm(origin);
    open_calendar();
}

pub fn open_network_list_from(origin: Origin) {
    panels::arm(origin);
    if open_from("ms-availablenetworks:", origin).is_err() {
        open_quick_settings();
    }
}

pub fn open_sound_from(origin: Origin) {
    if crate::system::is_windows_11() {
        panels::arm(origin);
        open_sound();
    } else {
        let _ = open_from("ms-settings:sound", origin);
    }
}

/// Opens the notification center and calendar: Win+N on Windows 11. Windows
/// 10 keeps notifications in the Action Center, which is Win+A there.
pub fn open_notifications() {
    if crate::system::is_windows_11() {
        tap(&[VK_LWIN, VK_N]);
    } else {
        tap(&[VK_LWIN, VK_A]);
    }
}

/// Opens the calendar, as the taskbar's clock does. Windows 11 keeps it in
/// the notification center (Win+N); Windows 10 has a calendar flyout of its
/// own, Win+Alt+D, apart from the Action Center's notifications (#198).
pub fn open_calendar() {
    if crate::system::is_windows_11() {
        open_notifications();
    } else {
        tap(&[VK_LWIN, VK_LMENU, VK_D]);
    }
}

/// Windows Search, as the taskbar's search button: Win+S.
pub fn open_search() {
    tap(&[VK_LWIN, VK_S]);
}

/// Task View (open windows and virtual desktops): Win+Tab.
pub fn open_task_view() {
    tap(&[VK_LWIN, VK_TAB]);
}

/// The Widgets board: Win+W.
pub fn open_widgets() {
    tap(&[VK_LWIN, VK_W]);
}

/// The sound output page of quick settings (Windows 11 22H2+): Win+Ctrl+V.
/// Windows 10 has no shortcut for its volume flyout, so it opens the sound
/// page of Settings instead.
pub fn open_sound() {
    if crate::system::is_windows_11() {
        tap(&[VK_LWIN, VK_LCONTROL, VK_V]);
    } else {
        let _ = open("ms-settings:sound");
    }
}

/// Opens the Windows Bluetooth settings page.
pub fn open_bluetooth() {
    let _ = open("ms-settings:bluetooth");
}

/// Power & battery in Settings (Power & sleep on Windows 10), as clicking the
/// battery on macOS shows its power options (issue #55).
pub fn open_power_settings() {
    let _ = open("ms-settings:powersleep");
}

/// The list of available networks, as the Wi-Fi icon shows it on macOS,
/// instead of all of quick settings (which the control center icon already
/// opens, issue #55). Falls back to quick settings if the URI is unavailable.
pub fn open_network_list() {
    if open("ms-availablenetworks:").is_err() {
        open_quick_settings();
    }
}

/// Shows the desktop, or brings the windows back: what the taskbar's corner
/// button does (Win+D).
pub fn show_desktop() {
    tap(&[VK_LWIN, VK_D]);
}

/// Opens the Windows Run dialog (Win+R).
pub fn open_run() {
    tap(&[VK_LWIN, VK_R]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_B, VK_SPACE};

    #[test]
    fn windows_key_strokes_carry_extended_key_flag() {
        assert_eq!(key_flags(VK_LWIN, false), KEYEVENTF_EXTENDEDKEY);
        assert_eq!(
            key_flags(VK_LWIN, true),
            KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY
        );
        assert_eq!(key_flags(VK_RWIN, false), KEYEVENTF_EXTENDEDKEY);
        assert_eq!(key_flags(VK_B, false), KEYBD_EVENT_FLAGS(0));
        assert_eq!(key_flags(VK_SPACE, true), KEYEVENTF_KEYUP);
    }
}
