//! Dismiss a foreground Windows shell panel before handing focus to an app.
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_ESCAPE,
            },
            WindowsAndMessaging::{
                GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
            },
        },
    },
    core::PWSTR,
};

fn shell_panel(class: &str, image: &str) -> bool {
    let image = Path::new(image)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    match class {
        "ControlCenterWindow" => image.eq_ignore_ascii_case("ShellHost.exe"),
        "Windows.UI.Core.CoreWindow" => [
            "ShellExperienceHost.exe",
            "ShellHost.exe",
            "NetworkUXBroker.exe",
            "StartMenuExperienceHost.exe",
            "SearchHost.exe",
            "SearchApp.exe",
        ]
        .iter()
        .any(|name| image.eq_ignore_ascii_case(name)),
        // These are Explorer's tray overflow surfaces, not Alt+Tab's XAML host.
        "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow" => {
            image.eq_ignore_ascii_case("explorer.exe")
        }
        _ => false,
    }
}

pub(super) fn foreground() -> Option<HWND> {
    foreground_impl(shell_panel)
}

/// Placement excludes Start, Search and third-party CoreWindow applications.
pub(super) fn foreground_panel() -> Option<HWND> {
    foreground_impl(positionable)
}

/// Start's own window, in StartMenuExperienceHost: a host as large as the
/// display's work area, with the menu drawn inside it. It never comes to the
/// front, so it is matched whether or not it has the focus.
pub(super) fn is_start_host(window: HWND) -> bool {
    shell_window(window, start_host)
}

/// Search's own window, in SearchHost, which typing in Start hands over to.
pub(super) fn is_search_host(window: HWND) -> bool {
    shell_window(window, search_host)
}

fn search_host(class: &str, image: &str) -> bool {
    class == "Windows.UI.Core.CoreWindow"
        && Path::new(image)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("SearchHost.exe"))
}

fn start_host(class: &str, image: &str) -> bool {
    class == "Windows.UI.Core.CoreWindow"
        && Path::new(image)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("StartMenuExperienceHost.exe"))
}

fn positionable(class: &str, image: &str) -> bool {
    let name = Path::new(image)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    match class {
        "ControlCenterWindow" => name.eq_ignore_ascii_case("ShellHost.exe"),
        "Windows.UI.Core.CoreWindow" => [
            "ShellExperienceHost.exe",
            "ShellHost.exe",
            "NetworkUXBroker.exe",
        ]
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known)),
        _ => false,
    }
}

fn foreground_impl(accepts: fn(&str, &str) -> bool) -> Option<HWND> {
    // SAFETY: Read-only queries.
    let window = unsafe { GetForegroundWindow() };
    if !unsafe { IsWindowVisible(window) }.as_bool() || crate::tracker::is_cloaked(window) {
        return None;
    }
    shell_window(window, accepts).then_some(window)
}

/// Whether `window`'s class and process image pass `accepts`.
fn shell_window(window: HWND, accepts: fn(&str, &str) -> bool) -> bool {
    // SAFETY: Read-only queries; the process handle is always closed.
    unsafe {
        let mut class = [0u16; 128];
        let len = GetClassNameW(window, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        // Avoid opening any process at all for ordinary app windows.
        if !matches!(
            class.as_str(),
            "ControlCenterWindow"
                | "Windows.UI.Core.CoreWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "NotifyIconOverflowWindow"
        ) {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut image = [0u16; 1024];
        let mut len = image.len() as u32;
        let read = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(image.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        if read.is_err() {
            return false;
        }
        let image = String::from_utf16_lossy(&image[..len as usize]);
        accepts(&class, &image)
    }
}

/// Escape goes only to a panel still in front, never to the app being opened.
/// Shell panels can hold the foreground lock until their close animation ends.
/// Call on a launch worker, so that wait cannot stall Dock input or animation.
pub(super) fn dismiss(panel: HWND) -> bool {
    if foreground() != Some(panel) {
        // The user's click may already have dismissed it. No Escape is needed.
        return true;
    }
    let keys = [0, KEYEVENTF_KEYUP.0].map(|flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_ESCAPE,
                dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(flags),
                ..Default::default()
            },
        },
    });
    dismiss_with(
        panel,
        || unsafe { GetForegroundWindow() },
        // SAFETY: One complete key pair, sent only after rechecking the foreground.
        || unsafe { SendInput(&keys, size_of::<INPUT>() as i32) } == keys.len() as u32,
        Duration::from_millis(300),
    )
}

fn dismiss_with(
    panel: HWND,
    current: impl Fn() -> HWND,
    escape: impl FnOnce() -> bool,
    timeout: Duration,
) -> bool {
    if current() != panel {
        return true;
    }
    if !escape() {
        return false;
    }
    let started = Instant::now();
    while current() == panel {
        if started.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_excludes_start_search_and_unrelated_core_windows() {
        assert!(positionable(
            "ControlCenterWindow",
            "C:\\Windows\\SystemApps\\ShellHost.exe"
        ));
        assert!(positionable(
            "Windows.UI.Core.CoreWindow",
            "NetworkUXBroker.exe"
        ));
        for image in [
            "StartMenuExperienceHost.exe",
            "SearchHost.exe",
            "Video.UI.exe",
            "brave.exe",
        ] {
            assert!(!positionable("Windows.UI.Core.CoreWindow", image));
        }
        assert!(!positionable("Chrome_WidgetWin_1", "ShellHost.exe"));
    }

    #[test]
    fn start_is_only_its_own_host() {
        assert!(start_host(
            "Windows.UI.Core.CoreWindow",
            "C:\\Windows\\SystemApps\\StartMenuExperienceHost.exe"
        ));
        assert!(!start_host("Windows.UI.Core.CoreWindow", "SearchHost.exe"));
        assert!(!start_host(
            "ControlCenterWindow",
            "StartMenuExperienceHost.exe"
        ));
    }

    #[test]
    fn panel_must_release_focus_before_activation_and_never_sends_escape_to_another_app() {
        use std::cell::Cell;
        // Synthetic identities only; no real window or input is touched.
        let identities = [0u8; 2];
        let panel = HWND(std::ptr::from_ref(&identities[0]).cast_mut().cast());
        let app = HWND(std::ptr::from_ref(&identities[1]).cast_mut().cast());
        let current = Cell::new(panel);
        assert!(dismiss_with(
            panel,
            || current.get(),
            || {
                current.set(app);
                true
            },
            Duration::ZERO
        ));
        assert!(dismiss_with(
            panel,
            || app,
            || panic!("Escape must not reach the app"),
            Duration::ZERO
        ));
        assert!(
            !dismiss_with(panel, || panel, || true, Duration::ZERO),
            "an undismissed panel still blocks activation"
        );
        assert!(
            !dismiss_with(panel, || panel, || false, Duration::ZERO),
            "failed input must not start an activation wait"
        );
    }

    #[test]
    fn only_known_shell_panels_are_dismissed_independent_of_localized_titles() {
        for (class, image) in [
            ("ControlCenterWindow", "ShellHost.exe"),
            ("Windows.UI.Core.CoreWindow", "ShellExperienceHost.exe"),
            ("Windows.UI.Core.CoreWindow", "StartMenuExperienceHost.exe"),
            ("Windows.UI.Core.CoreWindow", "SearchHost.exe"),
            ("NotifyIconOverflowWindow", "explorer.exe"),
        ] {
            assert!(shell_panel(class, image));
        }
        for (class, image) in [
            ("Windows.UI.Core.CoreWindow", "Video.UI.exe"),
            ("ControlCenterWindow", "brave.exe"),
            ("Chrome_WidgetWin_1", "brave.exe"),
            ("XamlExplorerHostIslandWindow", "explorer.exe"),
            ("Shell_TrayWnd", "explorer.exe"),
            ("#32770", "ShellHost.exe"),
        ] {
            assert!(!shell_panel(class, image));
        }
    }
}
