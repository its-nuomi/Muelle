//! Thin wrappers over the Windows shell and clipboard.

use std::path::PathBuf;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Shell::{
    ILFree, IShellItem2, KF_FLAG_DEFAULT, SEE_MASK_NOASYNC, SHCreateItemFromParsingName,
    SHELLEXECUTEINFOW, SHGetKnownFolderPath, SHOpenFolderAndSelectItems, SHParseDisplayName,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, w};

/// A null-terminated UTF-16 copy of `text`.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Copies a string allocated by the shell, then frees the original.
///
/// # Safety
/// `text` must be a valid string from `CoTaskMemAlloc`, not used afterwards.
pub unsafe fn take_string(text: PWSTR) -> String {
    unsafe {
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0 as *const _));
        copy
    }
}

pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        Some(PathBuf::from(take_string(path)))
    }
}

/// Runs `action` on a new thread with COM ready, so a slow shell call (a
/// network path, say) never freezes the search window.
fn on_shell_thread(action: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        action();
    });
}

/// Opens a file, folder, app or URL the same way Explorer would.
/// Windows shows its own message if this fails.
pub fn open(target: String) {
    on_shell_thread(move || execute_open(&target));
}

/// Focuses an existing running window of the app `target` (matching macOS
/// Spotlight/Launchpad behavior, issue #244). Returns `true` if a matching
/// window on the current workspace was found and activated, or `false` if the
/// caller should launch a new instance via [`open`].
///
/// Must run on the UI thread before hiding the search/launchpad window so that
/// `SetForegroundWindow` executes while this process still holds foreground
/// rights (avoiding the focus-bounce race after `ShowWindow(SW_HIDE)`).
pub fn focus_existing_app(target: &str) -> bool {
    let target_exe = exe_for_existing_window(target);
    let windows = muelle_shell::tracker::WindowTracker::default().list();
    let matching: Vec<isize> = windows
        .iter()
        .filter(|window| matches_app_target(&window.app_id, target, target_exe.as_deref()))
        .map(|window| window.hwnd)
        .collect();
    if matching.is_empty() {
        return false;
    }
    muelle_shell::launcher::activate(&matching);
    true
}

fn execute_open(target: &str) {
    // SAFETY: Caller initialized COM on this worker thread; strings outlive the call.
    unsafe {
        let file = HSTRING::from(target);
        // Programs expect to start in their own folder, not in ours.
        let directory = std::path::Path::new(target)
            .parent()
            .filter(|p| p.is_absolute() && p.is_dir())
            .map(|p| HSTRING::from(p.as_os_str()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpFile: PCWSTR(file.as_ptr()),
            lpDirectory: directory
                .as_ref()
                .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let _ = ShellExecuteExW(&mut info);
    }
}

/// Resolves the executable behind an AppsFolder entry for focusing an existing
/// window. Returns `None` for shortcuts that carry explicit command-line
/// arguments (e.g. profile-specific or `--app=` shortcuts) so they launch their
/// own target instead of focusing an unrelated window of the same binary.
fn exe_for_existing_window(target: &str) -> Option<String> {
    // SAFETY: Shell item and property strings are owned and released here.
    let (path, has_args) = unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let path = take_string(item.GetString(&PKEY_Link_TargetParsingPath).ok()?);
        let has_args = item
            .GetString(&PKEY_Link_Arguments)
            .ok()
            .map(|raw| take_string(raw))
            .is_some_and(|args| !args.trim().is_empty());
        (path, has_args)
    };
    (!has_args && std::path::Path::new(&path).is_file()).then_some(path)
}

/// Whether a live window's tracked `app_id` belongs to the AppsFolder `target`
/// (with optional resolved desktop executable `target_exe`).
fn matches_app_target(window_app_id: &str, target: &str, target_exe: Option<&str>) -> bool {
    if window_app_id.eq_ignore_ascii_case(target) {
        return true;
    }
    if let Some(exe) = target_exe {
        if window_app_id.eq_ignore_ascii_case(exe) {
            return true;
        }
        if muelle_shell::browser_profiles::program(window_app_id)
            .is_some_and(|program| program.eq_ignore_ascii_case(exe))
        {
            return true;
        }
    } else if target.eq_ignore_ascii_case("shell:AppsFolder\\Microsoft.Windows.Explorer") {
        // Explorer's AppsFolder entry may omit PKEY_Link_TargetParsingPath on
        // some builds; match tracked `explorer.exe` folder windows cleanly.
        let lower = window_app_id.to_ascii_lowercase();
        if lower.ends_with("\\explorer.exe") {
            return true;
        }
    }
    false
}

/// The file behind a shortcut or an app in the Start menu's list, when there
/// is one that can be shown or run. Store apps have none.
pub fn file_behind(target: &str) -> Option<String> {
    // SAFETY: A shell item and one of its strings, which is freed here.
    let path = unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        take_string(item.GetString(&PKEY_Link_TargetParsingPath).ok()?)
    };
    std::path::Path::new(&path).is_file().then_some(path)
}

/// Starts a program as administrator; Windows asks the user first.
pub fn run_as_admin(path: String) {
    on_shell_thread(move || unsafe {
        let file = HSTRING::from(path.as_str());
        let directory = std::path::Path::new(&path)
            .parent()
            .map(|p| HSTRING::from(p.as_os_str()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpDirectory: directory
                .as_ref()
                .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let _ = ShellExecuteExW(&mut info);
    });
}

/// Runs a program with arguments, as Windows does an uninstaller.
pub fn run(file: String, arguments: String) {
    on_shell_thread(move || unsafe {
        // Programs expect to start in their own folder, not in ours.
        let directory = muelle_shell::launcher::start_folder(&file);
        let file = HSTRING::from(file);
        let arguments = HSTRING::from(arguments);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC,
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(arguments.as_ptr()),
            lpDirectory: directory
                .as_ref()
                .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let _ = ShellExecuteExW(&mut info);
    });
}

/// Shows a file or folder selected in an Explorer window.
pub fn reveal(path: String) {
    on_shell_thread(move || unsafe {
        let mut item = std::ptr::null_mut();
        let name = HSTRING::from(path.as_str());
        if SHParseDisplayName(&name, None, &mut item, 0, None).is_ok() {
            let _ = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
        }
    });
}

pub fn set_clipboard(owner: HWND, text: &str) {
    let data = wide(text);
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        if EmptyClipboard().is_ok()
            && let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2)
        {
            let pointer = GlobalLock(memory) as *mut u16;
            let mut stored = false;
            if !pointer.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), pointer, data.len());
                let _ = GlobalUnlock(memory);
                // On success the clipboard owns the memory.
                stored = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).is_ok();
            }
            if !stored {
                let _ = GlobalFree(Some(memory));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn clipboard_text(owner: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32)
            .ok()
            .and_then(|handle| {
                let memory = HGLOBAL(handle.0);
                let pointer = GlobalLock(memory) as *const u16;
                if pointer.is_null() {
                    return None;
                }
                // Never read past the allocation, even without a terminator.
                let all = std::slice::from_raw_parts(pointer, GlobalSize(memory) / 2);
                let length = all.iter().position(|&c| c == 0).unwrap_or(all.len());
                let text = String::from_utf16_lossy(&all[..length]);
                let _ = GlobalUnlock(memory);
                Some(text)
            });
        let _ = CloseClipboard();
        text
    }
}

#[cfg(test)]
mod tests {
    use super::matches_app_target;

    #[test]
    fn matches_packaged_apps_and_pwas_by_aumid_case_insensitively() {
        let target = r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert!(matches_app_target(
            r"shell:AppsFolder\microsoft.windowscalculator_8wekyb3d8bbwe!app",
            target,
            None,
        ));
        assert!(!matches_app_target(
            r"shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
            target,
            None,
        ));
    }

    #[test]
    fn matches_desktop_executables_and_browser_profiles_without_hijacking_pwas() {
        let target = r"shell:AppsFolder\Chrome";
        let exe = Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe");

        // Regular Win32 window
        assert!(matches_app_target(
            r"c:\program files\google\chrome\application\chrome.exe",
            target,
            exe,
        ));
        // Browser profile window tracked by muelle-shell (`muelle:browser-profile:<hex parts>`)
        let hex = |s: &str| {
            let mut out = String::with_capacity(s.len() * 2);
            for byte in s.as_bytes() {
                use std::fmt::Write as _;
                let _ = write!(out, "{byte:02x}");
            }
            out
        };
        let profile_id = format!(
            "muelle:browser-profile:{}/{}/{}/",
            hex(r"c:\program files\google\chrome\application\chrome.exe"),
            hex("Chrome"),
            hex("Default"),
        );
        assert!(matches_app_target(&profile_id, target, exe));
        // Separate installed PWA must NOT match the main Chrome browser entry
        assert!(!matches_app_target(
            r"shell:AppsFolder\Chrome._crx_abcdefghijklmno",
            target,
            exe,
        ));
        // Unrelated app must NOT match
        assert!(!matches_app_target(
            r"c:\program files\microsoft vs code\code.exe",
            target,
            exe,
        ));
    }

    #[test]
    fn matches_file_explorer_even_without_resolved_target_path() {
        assert!(matches_app_target(
            r"c:\windows\explorer.exe",
            r"shell:AppsFolder\Microsoft.Windows.Explorer",
            None,
        ));
    }
}
