//! Opens programs, files and folders, with the right to come to the front, and
//! shows them in the file manager.

use std::{borrow::Cow, sync::OnceLock};
use thiserror::Error;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::CoTaskMemFree,
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode},
            Threading::{
                GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Shell::{
                Common::ITEMIDLIST, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
                SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW,
            },
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, SW_SHOWNORMAL},
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::{Origin, allow_foreground, flyouts};

#[derive(Debug, Error)]
#[error("no se pudo abrir `{id}` (código {code} del shell)")]
pub struct LaunchError {
    id: String,
    code: isize,
}

/// Opens `id` with its default verb, as a double-click in File Explorer does,
/// so folders, Downloads and the Recycle Bin open in the file manager the user
/// chose instead of always in File Explorer. With such a replacement, the File
/// Explorer pin opens This PC in it, falling back to File Explorer if it fails.
pub fn open(id: &str) -> Result<(), LaunchError> {
    if is_file_explorer(id)
        && crate::file_manager::is_replaced()
        && shell_execute(PCWSTR::null(), crate::file_manager::THIS_PC, None).is_ok()
    {
        return Ok(());
    }
    shell_execute(PCWSTR::null(), id, None)
}

/// Whether `id` is File Explorer's own program, as the dock pins it.
pub(crate) fn is_file_explorer(id: &str) -> bool {
    std::env::var("WINDIR")
        .is_ok_and(|windir| format!("{windir}\\explorer.exe").eq_ignore_ascii_case(id))
}

/// Opens `id` as administrator, with the UAC prompt, as the taskbar's
/// "Run as administrator" and Ctrl+Shift+click do.
pub fn open_as_admin(id: &str) -> Result<(), LaunchError> {
    shell_execute(w!("runas"), id, None)
}

fn shell_execute(verb: PCWSTR, id: &str, arguments: Option<&str>) -> Result<(), LaunchError> {
    shell_execute_from(verb, id, arguments, HWND::default())
}

/// Give Windows the actual caller without moving a window it already owns.
pub fn open_from(id: &str, origin: Origin) -> Result<(), LaunchError> {
    if is_file_explorer(id)
        && crate::file_manager::is_replaced()
        && shell_execute_from(
            PCWSTR::null(),
            crate::file_manager::THIS_PC,
            None,
            origin.window(),
        )
        .is_ok()
    {
        return Ok(());
    }
    shell_execute_from(PCWSTR::null(), id, None, origin.window())
}

fn shell_execute_from(
    verb: PCWSTR,
    id: &str,
    arguments: Option<&str>,
    owner: HWND,
) -> Result<(), LaunchError> {
    // Launches normally run in Muelle's shell worker/helper. Dismiss a shell
    // panel before asking the new process for focus, just as a taskbar click does.
    if let Some(panel) = flyouts::foreground() {
        let _ = flyouts::dismiss(panel);
    }
    let profile = crate::browser_profiles::Profile::parse(id);
    if crate::browser_profiles::is_profile(id) && profile.is_none() {
        return Err(LaunchError {
            id: id.to_owned(),
            code: windows::Win32::Foundation::E_INVALIDARG.0 as isize,
        });
    }
    let profile_arguments = profile.as_ref().map(|profile| {
        let mut selected = profile.arguments();
        if let Some(arguments) = arguments {
            selected.push(' ');
            selected.push_str(arguments);
        }
        selected
    });
    allow_foreground();
    // SAFETY: Suppresses system modal error popups (e.g. broken shell extensions or missing ordinals).
    unsafe {
        let _ = SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
    }
    let target = canonical_program_path(
        profile
            .as_ref()
            .map_or(id, |profile| profile.executable.as_str()),
    );
    let file = HSTRING::from(target.as_ref());
    let arguments = profile_arguments
        .as_deref()
        .or(arguments)
        .map(HSTRING::from);
    let directory = start_folder(target.as_ref());
    let mut request = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        hwnd: owner,
        // A disposable caller must finish activation (including DDE) before
        // its thread exits. This does not wait for the launched app to close.
        // SEE_MASK_FLAG_NO_UI suppresses shell error dialogs without hiding UAC prompts.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: arguments
            .as_ref()
            .map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr())),
        lpDirectory: directory
            .as_ref()
            .map_or(PCWSTR::null(), |value| PCWSTR(value.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: The strings live for the duration of the call.
    unsafe { ShellExecuteExW(&mut request) }.map_err(|error| LaunchError {
        id: id.to_owned(),
        code: error.code().0 as isize,
    })
}

/// Restores the on-disk casing of an absolute executable path without
/// following symlinks, junctions, or execution aliases.
///
/// Dock IDs are lowercased for deduplication (`tracker::normalize_id`).
/// Windows passes `lpFile`'s casing through to `GetModuleFileNameW`, so apps
/// that hash their own executable path case-sensitively (e.g. Telegram
/// Desktop's single-instance socket and AppUserModelID, issue #300) treat a
/// lowercased launch as a separate instance.
#[must_use]
pub(crate) fn canonical_program_path(program: &str) -> Cow<'_, str> {
    if !crate::tracker::is_program(program) {
        return Cow::Borrowed(program);
    }
    resolve_disk_casing(program).map_or(Cow::Borrowed(program), Cow::Owned)
}

fn resolve_disk_casing(path: &str) -> Option<String> {
    use std::path::{Component, Path, Prefix};
    use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};

    let mut resolved = String::with_capacity(path.len());
    let mut components = Path::new(path).components();
    match components.next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::Disk(drive) => {
                resolved.push((drive as char).to_ascii_uppercase());
                resolved.push(':');
            }
            _ => return None,
        },
        _ => return None,
    }
    match components.next()? {
        Component::RootDir => resolved.push('\\'),
        _ => return None,
    }
    for component in components {
        let Component::Normal(segment) = component else {
            return None;
        };
        if !resolved.ends_with('\\') {
            resolved.push('\\');
        }
        let segment = segment.to_str()?;
        let keep = resolved.len();
        resolved.push_str(segment);
        let query = HSTRING::from(&resolved);
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: `query` lives for the call and `handle` is closed below.
        let handle = unsafe { FindFirstFileW(PCWSTR(query.as_ptr()), &mut data) }.ok()?;
        // SAFETY: `handle` was just returned by `FindFirstFileW`.
        let _ = unsafe { FindClose(handle) };
        let len = data
            .cFileName
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(data.cFileName.len());
        let name = String::from_utf16(&data.cFileName[..len]).ok()?;
        resolved.truncate(keep);
        resolved.push_str(&name);
    }
    Some(resolved)
}

/// The folder a program starts in when Muelle opens it: its own, as the
/// "Start in" of the shortcuts the Windows taskbar opens. Without it, the
/// program inherits Muelle's working folder, which can be Muelle's install
/// folder, and some programs look for their files relative to where they
/// start. `None` for anything but a program (`.exe`) in an existing folder:
/// folders, documents, shortcuts and Store apps choose their own.
#[must_use]
pub fn start_folder(program: &str) -> Option<HSTRING> {
    if !crate::tracker::is_program(program) {
        return None;
    }
    let folder = std::path::Path::new(program).parent()?;
    (folder.is_absolute() && folder.is_dir()).then(|| HSTRING::from(folder.as_os_str()))
}

/// Opens `files` with the executable `app`.
pub fn open_with(app: &str, files: &[String]) -> Result<(), LaunchError> {
    let arguments: Vec<String> = files
        .iter()
        .map(|file| crate::command_line::quote(file))
        .collect();
    shell_execute(w!("open"), app, Some(&arguments.join(" ")))
}

/// `true` if the window in front belongs to a program running as
/// administrator (Task Manager, an admin terminal, an installer), or to one
/// the dock cannot even inspect, which is never less privileged.
pub(super) fn foreground_is_elevated() -> bool {
    // SAFETY: Read-only queries on the foreground window.
    let pid = unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, Some(&mut pid));
        pid
    };
    process_is_elevated(pid)
}

/// See [`foreground_is_elevated`].
#[must_use]
pub fn process_is_elevated(pid: u32) -> bool {
    // SAFETY: Read-only queries; both handles are closed before returning.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true;
        };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token).is_ok();
        let _ = CloseHandle(process);
        if !opened {
            return true;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(token);
        !read || elevation.TokenIsElevated != 0
    }
}

/// Whether Muelle itself runs elevated (cached once: process elevation never
/// changes for the lifetime of the process). Fails closed to `false` so an
/// unreadable token never skips the UIPI focus workaround.
pub(super) fn self_is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| {
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle that does not
        // need closing; `token` is closed before returning.
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION::default();
            let mut size = 0u32;
            let read = GetTokenInformation(
                token,
                TokenElevation,
                Some((&raw mut elevation).cast()),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(token);
            read && elevation.TokenIsElevated != 0
        }
    })
}

/// UIPI blocks simulated input from an unelevated process only when the
/// foreground window is elevated. When Muelle itself is elevated (built-in
/// Administrator, UAC disabled, or Run as Administrator), `SendInput` already
/// reaches elevated windows without stealing focus to the dock (issue #228).
pub(super) const fn should_leave_elevated_foreground(
    self_elevated: bool,
    foreground_elevated: bool,
) -> bool {
    !self_elevated && foreground_elevated
}

pub fn reveal(path: &str) -> Result<(), LaunchError> {
    let program = crate::browser_profiles::program(path);
    let path = program.as_deref().unwrap_or(path);
    if let Some(panel) = flyouts::foreground() {
        let _ = flyouts::dismiss(panel);
    }
    with_reveal_item(path, |item| {
        allow_foreground();
        // The shell worker initializes COM. With no child array this opens
        // the parent and selects the item, including a drive root in This PC.
        unsafe { SHOpenFolderAndSelectItems(item, None, 0) }
    })
    .map_err(|error| LaunchError {
        id: path.to_owned(),
        code: error.code().0 as isize,
    })
}

fn with_reveal_item(
    path: &str,
    select: impl FnOnce(*const ITEMIDLIST) -> windows::core::Result<()>,
) -> windows::core::Result<()> {
    if path.is_empty() || path.contains('\0') {
        return Err(windows::Win32::Foundation::E_INVALIDARG.into());
    }
    struct Item(*mut ITEMIDLIST);
    impl Drop for Item {
        fn drop(&mut self) {
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
        }
    }
    let mut item = Item(std::ptr::null_mut());
    // Pass the actual path, not Explorer's separate command-line grammar.
    // Item owns the shell allocation even if parsing/selection fails.
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut item.0, 0, None) }?;
    select(item.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_starts_in_its_own_folder() -> Result<(), Box<dyn std::error::Error>> {
        let program = std::env::temp_dir().join("app.exe");
        let folder = program.parent().ok_or("no parent")?;
        let start = start_folder(&program.to_string_lossy()).ok_or("no start folder")?;
        assert_eq!(start, HSTRING::from(folder.as_os_str()));
        Ok(())
    }

    #[test]
    fn only_programs_in_existing_folders_get_a_start_folder() {
        let folder = std::env::temp_dir();
        // Documents, shortcuts and folders open through their own handlers.
        assert!(start_folder(&folder.join("notes.txt").to_string_lossy()).is_none());
        assert!(start_folder(&folder.join("app.lnk").to_string_lossy()).is_none());
        assert!(start_folder(&folder.to_string_lossy()).is_none());
        assert!(
            start_folder("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
                .is_none()
        );
        // A bare name or a missing folder leaves the choice to Windows.
        assert!(start_folder("app.exe").is_none());
        assert!(
            start_folder(
                &folder
                    .join("muelle-missing-folder")
                    .join("app.exe")
                    .to_string_lossy()
            )
            .is_none()
        );
    }

    #[test]
    fn only_windows_own_explorer_counts_as_the_file_explorer_pin() {
        let Ok(windir) = std::env::var("WINDIR") else {
            return;
        };
        // The dock stores pins lowercased; Windows reports `C:\WINDOWS`.
        assert!(is_file_explorer(
            &format!("{windir}\\explorer.exe").to_lowercase()
        ));
        assert!(is_file_explorer(&format!("{windir}\\Explorer.EXE")));
        assert!(!is_file_explorer(&format!("{windir}\\notepad.exe")));
        assert!(!is_file_explorer(r"C:\Program Files\Other\explorer.exe"));
        assert!(!is_file_explorer(crate::recycle_bin::PARSING_NAME));
    }

    #[test]
    fn uipi_focus_yield_applies_only_when_unelevated_against_elevated_foreground() {
        assert!(!should_leave_elevated_foreground(false, false));
        assert!(should_leave_elevated_foreground(false, true));
        assert!(!should_leave_elevated_foreground(true, false));
        assert!(!should_leave_elevated_foreground(true, true));
        assert_eq!(self_is_elevated(), process_is_elevated(std::process::id()));
    }

    #[test]
    fn reveal_resolves_drive_roots_and_files_without_an_explorer_command_line()
    -> Result<(), Box<dyn std::error::Error>> {
        use windows::Win32::{
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            UI::Shell::SHGetPathFromIDListW,
        };
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                unsafe {
                    CoUninitialize();
                }
            }
        }
        let _com = Com;
        let root = format!("{}\\", std::env::var("SystemDrive")?);
        for path in [std::path::PathBuf::from(root), std::env::current_exe()?] {
            with_reveal_item(&path.to_string_lossy(), |item| {
                let mut actual = [0u16; 260];
                assert!(unsafe { SHGetPathFromIDListW(item, &mut actual) }.as_bool());
                let length = actual
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(actual.len());
                let actual = std::path::PathBuf::from(String::from_utf16_lossy(&actual[..length]));
                assert_eq!(
                    std::fs::canonicalize(actual).ok(),
                    std::fs::canonicalize(&path).ok()
                );
                Ok(())
            })?;
        }
        assert!(
            with_reveal_item("", |_| panic!("invalid input must not reach selection")).is_err()
        );
        Ok(())
    }

    #[test]
    fn canonical_program_path_restores_disk_casing_without_touching_non_programs() {
        let temp = std::env::temp_dir().join(format!("muelle-case-test-{}", std::process::id()));
        let nested = temp.join("Telegram Desktop");
        let exe = nested.join("Telegram.exe");
        let _ = std::fs::remove_dir_all(&temp);
        assert!(std::fs::create_dir_all(&nested).is_ok());
        assert!(std::fs::write(&exe, b"").is_ok());

        let lower = exe.to_string_lossy().to_lowercase();
        let resolved = canonical_program_path(&lower);
        assert!(resolved.ends_with(r"\Telegram Desktop\Telegram.exe"));
        assert!(
            resolved
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_uppercase())
        );

        // Non-programs and missing paths are returned unchanged.
        let url = "https://example.com/App.exe";
        assert_eq!(
            canonical_program_path("ms-settings:display"),
            "ms-settings:display"
        );
        assert_eq!(canonical_program_path(url), url);
        let missing = r"c:\muelle-missing-dir\app.exe";
        assert_eq!(canonical_program_path(missing), missing);
        assert_eq!(canonical_program_path("taskmgr.exe"), "taskmgr.exe");

        let _ = std::fs::remove_dir_all(&temp);
    }
}
