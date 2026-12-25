//! Apps that stay open with no window on screen: closing their window hides it
//! and leaves the app in the notification area (WeChat, Discord, Steam).

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetWindow, GetWindowLongW,
            GetWindowTextLengthW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, WS_CAPTION,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        },
    },
    core::BOOL,
};

use super::{is_program, normalize_id, process_image};

/// Whether a hidden window of `app_id` means that the app is open. Windows
/// itself runs in File Explorer's program, with or without its windows.
pub(super) fn keeps_app_open(app_id: &str) -> bool {
    is_program(app_id) && !crate::launcher::is_file_explorer(app_id)
}

/// Whether the window still exists and its app hid it. One on another virtual
/// desktop is cloaked, not hidden.
pub(super) fn is_hidden(hwnd: HWND) -> bool {
    // SAFETY: Read-only queries, harmless on a destroyed handle.
    unsafe { IsWindow(Some(hwnd)).as_bool() && !IsWindowVisible(hwnd).as_bool() }
}

/// What tells an app's main window from the helper ones that most programs
/// keep hidden: a title, a title bar and no owner.
fn is_main_window(titled: bool, owned: bool, style: u32, ex_style: u32) -> bool {
    titled
        && !owned
        && style & WS_CAPTION.0 == WS_CAPTION.0
        && ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
}

fn is_hidden_main_window(hwnd: HWND) -> bool {
    // SAFETY: Read-only queries on a top-level window handle.
    is_hidden(hwnd)
        && unsafe {
            is_main_window(
                GetWindowTextLengthW(hwnd) != 0,
                GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()),
                GetWindowLongW(hwnd, GWL_STYLE) as u32,
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            )
        }
}

/// Whether the program `app_id` (see [`normalize_id`]) is open with its main
/// window hidden, also when it was already so before Muelle started.
///
/// It looks at every window and at the program of the likely ones: for when an
/// app is opened, never for the dock's thread.
#[must_use]
pub fn has_hidden_main_window(app_id: &str) -> bool {
    struct Search<'a> {
        app_id: &'a str,
        found: bool,
    }
    unsafe extern "system" fn look(hwnd: HWND, search: LPARAM) -> BOOL {
        // SAFETY: Points to the `Search` below, alive for the whole call.
        let search = unsafe { &mut *(search.0 as *mut Search<'_>) };
        if is_hidden_main_window(hwnd) {
            let mut pid = 0u32;
            // SAFETY: Writes the process id of the window.
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            search.found =
                process_image(pid).is_some_and(|image| normalize_id(&image) == search.app_id);
        }
        (!search.found).into()
    }
    if !keeps_app_open(app_id) {
        return false;
    }
    let mut search = Search {
        app_id,
        found: false,
    };
    // SAFETY: `search` outlives the synchronous enumeration. Stopping it early
    // is reported as an error, which says nothing here.
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&raw mut search as isize));
    }
    search.found
}

#[cfg(test)]
mod tests {
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_POPUP,
        },
        core::w,
    };

    use super::*;

    #[test]
    fn only_titled_unowned_windows_with_a_title_bar_are_main_windows() {
        let framed = WS_OVERLAPPEDWINDOW.0;
        assert!(is_main_window(true, false, framed, 0));
        assert!(!is_main_window(false, false, framed, 0));
        assert!(!is_main_window(true, true, framed, 0));
        assert!(!is_main_window(true, false, WS_POPUP.0, 0));
        assert!(!is_main_window(true, false, framed, WS_EX_TOOLWINDOW.0));
        assert!(!is_main_window(true, false, framed, WS_EX_NOACTIVATE.0));
    }

    #[test]
    fn file_explorer_and_packaged_apps_never_count_as_hidden() {
        let explorer = format!(
            "{}\\explorer.exe",
            std::env::var("WINDIR").unwrap_or_default().to_lowercase()
        );
        assert!(!keeps_app_open(&explorer));
        assert!(!keeps_app_open("shell:AppsFolder\\App_1!App"));
        assert!(keeps_app_open("c:\\apps\\weixin.exe"));
    }

    #[test]
    fn a_hidden_window_is_found_until_it_is_destroyed() -> windows::core::Result<()> {
        let this = normalize_id(
            &std::env::current_exe()
                .unwrap_or_default()
                .to_string_lossy(),
        );
        // SAFETY: A window of this test, never shown, destroyed below.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("Static"),
                w!("Muelle hidden window test"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                100,
                100,
                None,
                None,
                None,
                None,
            )?
        };
        let (hidden, found) = (is_hidden(window), has_hidden_main_window(&this));
        // SAFETY: The window made above, on its own thread.
        unsafe { DestroyWindow(window)? };
        assert!(hidden && found);
        assert!(!is_hidden(window));
        Ok(())
    }
}
