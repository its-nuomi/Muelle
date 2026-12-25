//! Hides the Windows taskbar while the dock is active and restores its previous state.
//!
//! Auto-hide (which frees the work area) is combined with making the taskbar
//! window invisible and click-through. `ShowWindow(SW_HIDE)` does not work on
//! Windows 11 because Explorer shows the taskbar again.
//!
//! The original auto-hide setting is saved the first time the taskbar is taken
//! over and deleted only when it is restored. If the dock exits unexpectedly
//! and restarts, its own auto-hide setting is not mistaken for the user's.

use std::{
    env, fs,
    io::{self, Write},
    mem::size_of,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU8, Ordering},
};

use windows::{
    Win32::{
        Foundation::{COLORREF, CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            Controls::TTM_POP,
            Shell::{ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage},
            WindowsAndMessaging::{
                FindWindowExW, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetClassNameW,
                GetLayeredWindowAttributes, GetShellWindow, GetWindow, GetWindowLongPtrW,
                GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible, LWA_ALPHA,
                PostMessageW, SW_HIDE, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetLayeredWindowAttributes,
                SetWindowLongPtrW, SetWindowPos, ShowWindowAsync, WS_EX_LAYERED, WS_EX_TRANSPARENT,
            },
        },
    },
    core::{PCWSTR, PWSTR, w},
};

const PRIMARY: PCWSTR = w!("Shell_TrayWnd");
const SECONDARY: PCWSTR = w!("Shell_SecondaryTrayWnd");
const GHOST_STYLES: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;

/// The desktop shell's owner. A same-named taskbar in a different process
/// is not trusted for Shell commands or taskbar restoration.
pub fn explorer_pid() -> Option<u32> {
    static KNOWN: std::sync::Mutex<Option<(isize, u32)>> = std::sync::Mutex::new(None);
    let shell = unsafe { GetShellWindow() };
    let pid = window_pid(shell);
    if pid == 0 {
        return None;
    }
    let identity = (shell.0 as isize, pid);
    if KNOWN
        .lock()
        .ok()
        .is_some_and(|known| *known == Some(identity))
    {
        return Some(pid);
    }
    let mut path = [0u16; 32768];
    let mut len = path.len() as u32;
    // SAFETY: Query-only handle with a bounded output buffer. Always closed.
    let queried = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result
    };
    queried.ok()?;
    if !is_explorer_image(&String::from_utf16_lossy(path.get(..len as usize)?)) {
        return None;
    }
    if let Ok(mut known) = KNOWN.lock() {
        *known = Some(identity);
    }
    Some(pid)
}

fn is_explorer_image(image: &str) -> bool {
    Path::new(image)
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"))
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: The supplied PID buffer is writable.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub fn is_explorer_window(hwnd: HWND) -> bool {
    explorer_pid().is_some_and(|pid| pid == window_pid(hwnd))
}

/// Finds the primary taskbar even when an independent tray proxy is first
/// in the class lookup order.
pub fn explorer_taskbar() -> Option<HWND> {
    taskbar_windows(PRIMARY, explorer_pid()?).next()
}

fn taskbar_windows(class: PCWSTR, pid: u32) -> impl Iterator<Item = HWND> {
    let mut previous = None;
    std::iter::from_fn(move || {
        while let Ok(hwnd) = unsafe { FindWindowExW(None, previous, class, None) } {
            previous = Some(hwnd);
            if window_pid(hwnd) == pid {
                return Some(hwnd);
            }
        }
        None
    })
}

/// The user's auto-hide preference as this process first found it saved or
/// recorded it: 0 unknown, 1 off, 2 on. Another process can give the taskbar
/// back while the dock holds it (its guard, when the dock stops answering),
/// which deletes the backup; the taskbar showing then makes the dock take it
/// again at once, while auto-hide is still the dock's own. Recording that as
/// the user's preference left auto-hide on after every later quit or
/// uninstall. Within one dock this keeps the first answer.
static ORIGINAL: AtomicU8 = AtomicU8::new(0);

fn remembered() -> Option<bool> {
    match ORIGINAL.load(Ordering::Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

fn remember(original: bool) {
    ORIGINAL.store(if original { 2 } else { 1 }, Ordering::Relaxed);
}

/// The preference to keep as the user's: the backup, else what this process
/// knew, else Windows' current one, never the dock's own auto-hide.
fn original_preference(saved: Option<bool>, known: Option<bool>, current: bool) -> bool {
    saved.or(known).unwrap_or(current)
}

fn state_file() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Muelle")
        .join("taskbar-original")
}

/// Whether Windows aligns Start to the left: always on Windows 10; on Windows
/// 11, when the user chose it over the default, centred.
pub(crate) fn is_left_aligned() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    if !crate::system::is_windows_11() {
        return true;
    }
    let mut value = 1u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: `value` and `bytes` describe a valid buffer; read-only query.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("TaskbarAl"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut bytes),
        )
    };
    read.is_ok() && value == 0
}

/// Hides the taskbar on all monitors.
///
/// Idempotent; can be called again after Explorer restarts or Windows redraws
/// the taskbar.
pub fn take_over() -> bool {
    take_over_taskbars(&taskbars(), &state_file())
}

/// Whether Explorer has restored the visibility of a taskbar window.
pub fn needs_visibility_repair() -> bool {
    taskbars().into_iter().any(|hwnd| !is_ghosted(hwnd))
}

fn take_over_taskbars(bars: &[HWND], file: &std::path::Path) -> bool {
    // A logon task or mid-restart Explorer can expose Shell_TrayWnd before the
    // desktop shell (Progman / GetShellWindow) finishes initializing. Saving an
    // absent shell's state would lose the user's original preference, and
    // mutating Shell_TrayWnd early can race Explorer's own logon bootstrap.
    if bars.is_empty() || !crate::system::shell_windows_ready() {
        return false;
    }
    let Some(autohide) = autohide_enabled() else {
        return false;
    };
    let saved = match read_original(file) {
        Ok(saved) => saved,
        Err(error) => {
            crate::log::line(&format!("respaldo de la barra no disponible: {error}"));
            return false;
        }
    };
    let preference = original_preference(saved, remembered(), autohide);
    if saved.is_none() {
        if remembered().is_some() {
            crate::log::line("respaldo de la barra borrado por otro proceso; se repone");
        }
        let original = if preference { "1" } else { "0" };
        let written = file
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| {
                let mut backup = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(file)?;
                backup.write_all(original.as_bytes())?;
                backup.sync_all()
            });
        if let Err(error) = written {
            // Never hide the system taskbar unless the guard can restore its
            // original state after a crash or hang.
            crate::log::line(&format!(
                "no se pudo guardar el estado de la barra: {error}"
            ));
            return false;
        }
    }
    remember(preference);
    if !autohide {
        crate::desktop_icons::hold();
    }
    if !autohide && !set_autohide(true) {
        return false;
    }
    let mut hidden = true;
    for &hwnd in bars {
        hidden &= is_ghosted(hwnd) || set_ghost(hwnd, true);
    }
    hidden
}

/// What the dock and its watchdog do when the dock stops: give the taskbar
/// back, except while Windows shuts down, restarts or signs out with Muelle
/// set to start again. Then the taskbar stays auto-hidden for the next
/// sign-in; given back, Windows showed it in full at every start until the
/// dock took it over again. Turning autostart off, quitting or uninstalling
/// still gives it back.
pub fn give_back_on_exit() {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    // SAFETY: Read-only system query.
    let session_ending = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
    if session_ending && crate::autostart::is_enabled() {
        return;
    }
    if !give_back() {
        crate::log::line("no se confirmó la restauración de la barra; se conserva el respaldo");
    }
}

/// Restores and verifies the saved preference before removing the backup.
/// Without a backup, reveal the taskbar but preserve Windows' current preference.
pub fn give_back() -> bool {
    restore_saved(&state_file(), |saved| {
        let bars = taskbars();
        // SAFETY: Read-only lookup of Explorer's primary taskbar.
        if bars.is_empty() || explorer_taskbar().is_none() {
            return saved.is_none();
        }
        let mut restored = true;
        // The preference first, the taskbar shown after: shown while
        // auto-hide is still the dock's, a running dock would take it over
        // again and could read that auto-hide as the user's.
        if let Some(original) = saved.or_else(remembered) {
            if autohide_enabled() != Some(original) {
                crate::desktop_icons::hold();
            }
            restored &= set_autohide(original);
        }
        for hwnd in bars {
            restored &= set_ghost(hwnd, false);
        }
        restored
    })
}

fn read_original(file: &Path) -> io::Result<Option<bool>> {
    match fs::read_to_string(file) {
        Ok(value) => match value.trim() {
            "0" => Ok(Some(false)),
            "1" => Ok(Some(true)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid taskbar-original",
            )),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn restore_saved(file: &Path, mut restore: impl FnMut(Option<bool>) -> bool) -> bool {
    let original = match read_original(file) {
        Ok(original) => original,
        Err(_) => {
            // Recover visibility even if a corrupt record prevents restoring
            // the preference. Keep that record and report failure.
            restore(None);
            return false;
        }
    };
    if !restore(original) {
        return false;
    }
    if original.is_some()
        && let Err(error) = fs::remove_file(file)
        && error.kind() != io::ErrorKind::NotFound
    {
        return false;
    }
    true
}

/// Whether `hwnd` is a taskbar Muelle has hidden. Windows still gives it the
/// foreground when nothing else can take it (the last window closes, a
/// full-screen app ends), and its focused "^" button then shows its tooltip,
/// "Show hidden icons", in a popup of its own over the desktop (issue #48).
#[must_use]
pub fn is_hidden(hwnd: HWND) -> bool {
    hidden_root(hwnd, &taskbars()).is_some()
}

/// Whether `hwnd` is a monitor's taskbar or one of its child controls.
#[must_use]
pub fn is_taskbar(hwnd: HWND) -> bool {
    // Focus may belong to an internal taskbar control, not Shell_TrayWnd.
    // GA_ROOT follows parents only: owned flyouts remain independent windows.
    taskbars().contains(&unsafe { GetAncestor(hwnd, GA_ROOT) })
}

/// Whether the top-level window `hwnd`, as a foreground or move event gives
/// it, is a taskbar that shows on screen although Muelle hides them all while
/// it runs: Explorer drew it again, or finished starting only after the dock
/// stopped retrying, as after a cold start on Windows 10 (issue #230). Cheap
/// enough for every window move: no allocation and no window enumeration,
/// one class read (under 1 µs) for any other window.
#[must_use]
pub fn is_exposed(hwnd: HWND) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: Read-only queries; a gone window has no class and fails them.
    unsafe {
        let len = usize::try_from(GetClassNameW(hwnd, &mut class)).unwrap_or(0);
        is_taskbar_class(&class[..len]) && IsWindowVisible(hwnd).as_bool() && !is_ghosted(hwnd)
    }
}

fn is_taskbar_class(class: &[u16]) -> bool {
    // SAFETY: Both constants are valid, NUL-terminated static strings.
    unsafe { class == PRIMARY.as_wide() || class == SECONDARY.as_wide() }
}

fn hidden_root(hwnd: HWND, bars: &[HWND]) -> Option<HWND> {
    // SAFETY: Read-only lookup; invalid/destroyed handles yield no match.
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    bars.contains(&root)
        .then_some(root)
        .filter(|&bar| is_ghosted(bar))
}

/// Dismisses residual native tooltips owned by a taskbar Muelle has hidden.
/// Called on Dock entry, never per mouse move/frame. Leaves all other apps'
/// tooltips and the notification-area flyout alone; no synchronous Explorer call.
pub fn dismiss_hidden_tooltips() {
    dismiss_taskbar_tooltips(&taskbars());
}

fn dismiss_taskbar_tooltips(bars: &[HWND]) {
    if !bars.iter().any(|&bar| is_ghosted(bar)) {
        return;
    }
    // SAFETY: Read-only class/owner/PID checks, then a pointer-free asynchronous
    // standard control message. No injection, remote memory or focus changes.
    unsafe {
        let mut previous = None;
        while let Ok(tip) = FindWindowExW(None, previous, w!("tooltips_class32"), None) {
            previous = Some(tip);
            let Some(bar) = GetWindow(tip, GW_OWNER)
                .ok()
                .and_then(|owner| hidden_root(owner, bars))
            else {
                continue;
            };
            let (mut bar_pid, mut tip_pid) = (0, 0);
            GetWindowThreadProcessId(bar, Some(&mut bar_pid));
            GetWindowThreadProcessId(tip, Some(&mut tip_pid));
            if bar_pid != 0 && bar_pid == tip_pid {
                let _ = PostMessageW(Some(tip), TTM_POP, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Windows 11 draws the taskbar's tooltips in XAML popups of their own, not
/// in `tooltips_class32`. Its "^" button gets the keyboard focus back when
/// the hidden-icons flyout closes, and its "Show hidden icons" tooltip then
/// showed alone at the bottom of the screen, over the invisible taskbar.
///
/// Call when a window moves: hides such a popup of Explorer's in the lower
/// half of a display whose taskbar Muelle has hidden. Explorer's other
/// popups, such as the tooltips of the hidden-icons flyout under the menu
/// bar, stay. One class check for any other window.
pub fn hide_ghost_popup(hwnd: HWND) {
    if crate::tracker::class_name(hwnd) != XAML_POPUP_CLASS {
        return;
    }
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out parameter; a gone window fails the call.
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err()
        || rect.right <= rect.left
        || rect.bottom <= rect.top
    {
        return;
    }
    let center = POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };
    let Some(monitor) = crate::system::monitor_at(center) else {
        return;
    };
    let screen = monitor.screen;
    let process = |window: HWND| {
        let mut pid = 0;
        // SAFETY: Read-only lookup; a gone window leaves `pid` at 0.
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        pid
    };
    let popup_pid = process(hwnd);
    let over_hidden_taskbar = taskbars().into_iter().any(|bar| {
        let mut bar_rect = RECT::default();
        // SAFETY: As above.
        unsafe { GetWindowRect(bar, &mut bar_rect) }.is_ok()
            && popup_pid != 0
            && process(bar) == popup_pid
            && is_ghosted(bar)
            && contains(screen, bar_rect)
    });
    if over_hidden_taskbar && in_lower_half(screen, center) {
        // SAFETY: Asynchronous, so Explorer being busy never blocks the dock.
        unsafe {
            let _ = ShowWindowAsync(hwnd, SW_HIDE);
        }
    }
}

const XAML_POPUP_CLASS: &str = "Xaml_WindowedPopupClass";

/// Whether the centre of `window` lies on `screen`.
fn contains(screen: RECT, window: RECT) -> bool {
    let x = window.left + (window.right - window.left) / 2;
    let y = window.top + (window.bottom - window.top) / 2;
    (screen.left..screen.right).contains(&x) && (screen.top..screen.bottom).contains(&y)
}

fn in_lower_half(screen: RECT, point: POINT) -> bool {
    point.y >= screen.top + (screen.bottom - screen.top) / 2
}

fn taskbars() -> Vec<HWND> {
    let Some(pid) = explorer_pid() else {
        return Vec::new();
    };
    taskbar_windows(PRIMARY, pid)
        .take(1)
        .chain(taskbar_windows(SECONDARY, pid))
        .collect()
}

fn appbar_data() -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: explorer_taskbar().unwrap_or_default(),
        ..Default::default()
    }
}

fn autohide_enabled() -> Option<bool> {
    let mut data = appbar_data();
    // SAFETY: `data` is a valid APPBARDATA with its size initialized.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) };
    // An absent/replaced shell must not be mistaken for autohide being off.
    let present = unsafe {
        !data.hWnd.is_invalid()
            && IsWindow(Some(data.hWnd)).as_bool()
            && explorer_taskbar() == Some(data.hWnd)
    };
    present.then_some(state as u32 & ABS_AUTOHIDE != 0)
}

fn set_autohide(enabled: bool) -> bool {
    let mut data = appbar_data();
    // SAFETY: Valid output buffer, as in autohide_enabled.
    let current = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) };
    data.lParam = LPARAM(
        ((current as u32 & !ABS_AUTOHIDE) | if enabled { ABS_AUTOHIDE } else { 0 }) as isize,
    );
    // SAFETY: Same as above.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut data) };
    // SETSTATE always returns TRUE; only GETSTATE verifies the preference.
    autohide_enabled() == Some(enabled)
}

fn set_ghost(hwnd: HWND, ghost: bool) -> bool {
    // SAFETY: `hwnd` comes from FindWindow; if the window no longer exists, the calls have no effect.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ghost {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | GHOST_STYLES);
            if SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA).is_err() {
                return false;
            }
        } else if style & GHOST_STYLES != 0 {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !GHOST_STYLES);
            // Clearing WS_EX_LAYERED requires a frame-change notification so
            // DWM/Win32 flushes the cached layered style and repaints the bar.
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | SWP_FRAMECHANGED
                    | SWP_ASYNCWINDOWPOS,
            );
        }
    }
    if ghost {
        is_ghosted(hwnd)
    } else {
        // SAFETY: Read-only verification; destroyed handles must not pass.
        unsafe {
            IsWindow(Some(hwnd)).as_bool()
                && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & GHOST_STYLES == 0
        }
    }
}

fn is_ghosted(hwnd: HWND) -> bool {
    // SAFETY: Read-only queries with valid outputs. A destroyed window fails the check.
    unsafe {
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & GHOST_STYLES != GHOST_STYLES {
            return false;
        }
        let mut alpha = 255;
        let mut flags = Default::default();
        GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)).is_ok()
            && alpha == 0
            && flags.contains(LWA_ALPHA)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_image_check_uses_the_exact_basename() {
        assert!(is_explorer_image(r"C:\Windows\EXPLORER.EXE"));
        assert!(!is_explorer_image(r"C:\Other\explorer.exe.backup"));
        assert!(!is_explorer_image(r"C:\Windows\TrayProxy.exe"));
        assert!(!is_explorer_window(HWND::default()));
    }

    struct Backup(PathBuf);

    impl Backup {
        fn new(value: &str) -> io::Result<Self> {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos();
            let path = env::temp_dir().join(format!(
                "muelle-taskbar-restore-{}-{unique}",
                std::process::id()
            ));
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?
                .write_all(value.as_bytes())?;
            Ok(Self(path))
        }
    }

    impl Drop for Backup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn only_popups_low_on_a_hidden_taskbars_display_are_its_tooltips() {
        let left = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        // The taskbar's "Show hidden icons" tooltip, above where it would be.
        assert!(in_lower_half(left, POINT { x: 3450, y: 2033 }));
        // The tooltips of the hidden-icons flyout, under the menu bar.
        assert!(!in_lower_half(left, POINT { x: 3200, y: 42 }));
        let taskbar = RECT {
            left: 0,
            top: 2076,
            right: 3840,
            bottom: 2160,
        };
        assert!(contains(left, taskbar));
        let right = RECT {
            left: 3840,
            top: 0,
            right: 7680,
            bottom: 2160,
        };
        assert!(!contains(right, taskbar));
    }

    #[test]
    fn restoration_verifies_both_original_preferences_before_deleting_the_backup() -> io::Result<()>
    {
        for (saved, enabled) in [("0", false), ("1", true)] {
            let backup = Backup::new(saved)?;
            assert!(restore_saved(&backup.0, |original| {
                assert!(
                    backup.0.exists(),
                    "backup must survive until verification finishes"
                );
                assert_eq!(original, Some(enabled));
                true
            }));
            assert!(!backup.0.exists());
            assert!(restore_saved(&backup.0, |original| original.is_none()));
        }
        Ok(())
    }

    #[test]
    fn a_missing_shell_or_failed_verification_keeps_the_original_for_retry() -> io::Result<()> {
        for saved in ["0", "1"] {
            let backup = Backup::new(saved)?;
            assert!(!restore_saved(&backup.0, |_| false));
            assert_eq!(fs::read_to_string(&backup.0)?, saved);
            assert!(restore_saved(&backup.0, |_| true));
        }
        Ok(())
    }

    #[test]
    fn corrupt_backups_are_kept_without_guessing_the_users_preference() -> io::Result<()> {
        for saved in ["", "2", "invalid"] {
            let backup = Backup::new(saved)?;
            let mut visibility_recovered = false;
            assert!(!restore_saved(&backup.0, |original| {
                assert_eq!(original, None);
                visibility_recovered = true;
                true
            }));
            assert!(visibility_recovered);
            assert_eq!(fs::read_to_string(&backup.0)?, saved);
        }
        Ok(())
    }

    #[test]
    fn an_absent_shell_does_not_save_a_false_original_taskbar_state() {
        let file = env::temp_dir().join(format!("muelle-absent-shell-{}.txt", std::process::id()));
        assert!(!file.exists());
        assert!(!take_over_taskbars(&[], &file));
        assert!(!file.exists());
    }

    #[test]
    fn the_docks_own_auto_hide_is_never_kept_as_the_users_preference() {
        // A first take-over: Windows' preference is the user's.
        assert!(!original_preference(None, None, false));
        assert!(original_preference(None, None, true));
        // The backup always wins.
        assert!(!original_preference(Some(false), Some(true), true));
        // Backup deleted by another process while the dock holds the taskbar,
        // auto-hide still the dock's: what the dock first found (#230 race).
        assert!(!original_preference(None, Some(false), true));
        assert!(original_preference(None, Some(true), false));
    }

    #[test]
    fn only_a_taskbar_window_can_be_exposed() {
        let wide = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        assert!(is_taskbar_class(&wide("Shell_TrayWnd")));
        assert!(is_taskbar_class(&wide("Shell_SecondaryTrayWnd")));
        for other in [
            "",
            "Shell_TrayWn",
            "Shell_TrayWnd2",
            "shell_traywnd",
            "Progman",
        ] {
            assert!(!is_taskbar_class(&wide(other)), "{other}");
        }
        // A gone window, and any window of another class, never is.
        assert!(!is_exposed(HWND::default()));
    }

    #[test]
    fn a_shown_taskbar_is_exposed_until_it_is_ghosted() -> windows::core::Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNA, ShowWindow,
            WNDCLASSW, WS_POPUP,
        };
        unsafe extern "system" fn procedure(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            // SAFETY: Default handling for this test-owned window.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        // A 1-pixel window of the secondary taskbar's class, off screen and
        // never activated: Explorer's real taskbars are not touched.
        unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: SECONDARY,
                ..Default::default()
            });
            let bar = CreateWindowExW(
                Default::default(),
                SECONDARY,
                w!(""),
                WS_POPUP,
                -32000,
                -32000,
                1,
                1,
                None,
                None,
                None,
                None,
            )?;
            let hidden_window = is_exposed(bar);
            let _ = ShowWindow(bar, SW_SHOWNA);
            let shown = is_exposed(bar);
            let ghosted = set_ghost(bar, true) && !is_exposed(bar);
            // Explorer drawing it again, as after a cold start (#230).
            SetLayeredWindowAttributes(bar, COLORREF(0), 255, LWA_ALPHA)?;
            let drawn_again = is_exposed(bar);
            let _ = DestroyWindow(bar);
            assert!(!hidden_window, "an invisible taskbar shows nothing");
            assert!(shown);
            assert!(ghosted);
            assert!(drawn_again);
        }
        Ok(())
    }

    #[test]
    fn a_destroyed_taskbar_is_not_reported_as_successfully_hidden() {
        assert!(!set_ghost(HWND::default(), true));
        assert!(!set_ghost(HWND::default(), false));
    }

    #[test]
    fn ghost_visibility_is_verified_and_can_be_restored() -> windows::core::Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};
        // A hidden test window, never the user's real taskbar.
        unsafe {
            let window = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("Muelle taskbar test"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )?;
            let initially_ghosted = is_ghosted(window);
            let hidden = set_ghost(window, true);
            SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
            let reset_was_detected = !is_ghosted(window);
            let hidden_again = set_ghost(window, true);
            let restored = set_ghost(window, false);
            let styles = GetWindowLongPtrW(window, GWL_EXSTYLE);
            let _ = DestroyWindow(window);
            assert!(!initially_ghosted);
            assert!(hidden);
            assert!(reset_was_detected);
            assert!(hidden_again);
            assert!(restored);
            assert_eq!(styles & GHOST_STYLES, 0);
        }
        Ok(())
    }

    #[test]
    fn tooltip_cleanup_targets_only_the_hidden_taskbars_owned_control() -> windows::core::Result<()>
    {
        use windows::Win32::UI::{
            Controls::{ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WS_CHILD, WS_POPUP,
            },
        };
        struct Windows(Vec<HWND>);
        impl Drop for Windows {
            fn drop(&mut self) {
                for &hwnd in self.0.iter().rev() {
                    // SAFETY: Test-owned windows only, destroyed child-first.
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
        }
        let mut owned = Windows(Vec::new());
        let mut create = |class, style, parent| -> windows::core::Result<HWND> {
            // SAFETY: Hidden offscreen test windows, never the real taskbar.
            let hwnd = unsafe {
                CreateWindowExW(
                    Default::default(),
                    class,
                    w!(""),
                    style,
                    -32000,
                    -32000,
                    1,
                    1,
                    parent,
                    None,
                    None,
                    None,
                )?
            };
            owned.0.push(hwnd);
            Ok(hwnd)
        };
        // SAFETY: Valid initialized size; registers the native tooltip class.
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            })
            .ok()?;
        }
        let bar = create(w!("STATIC"), WS_POPUP, None)?;
        let child = create(w!("STATIC"), WS_CHILD, Some(bar))?;
        let foreign = create(w!("STATIC"), WS_POPUP, None)?;
        let flyout = create(w!("STATIC"), WS_POPUP, Some(bar))?;
        let tip = create(w!("tooltips_class32"), WS_POPUP, Some(child))?;
        let foreign_tip = create(w!("tooltips_class32"), WS_POPUP, Some(foreign))?;
        let unowned_tip = create(w!("tooltips_class32"), WS_POPUP, None)?;
        let flyout_tip = create(w!("tooltips_class32"), WS_POPUP, Some(flyout))?;
        let has_pop = |hwnd| {
            // SAFETY: Reads only the test thread's messages for its own HWND.
            unsafe {
                PeekMessageW(&mut MSG::default(), Some(hwnd), TTM_POP, TTM_POP, PM_REMOVE).as_bool()
            }
        };
        assert_eq!(hidden_root(child, &[bar]), None);
        dismiss_taskbar_tooltips(&[bar]);
        assert!(!has_pop(tip));
        assert!(set_ghost(bar, true));
        assert_eq!(hidden_root(child, &[bar]), Some(bar));
        assert_eq!(hidden_root(flyout, &[bar]), None);
        assert_eq!(hidden_root(HWND::default(), &[bar]), None);
        dismiss_taskbar_tooltips(&[bar]);
        assert!(has_pop(tip));
        for untouched in [foreign_tip, unowned_tip, flyout_tip] {
            assert!(!has_pop(untouched));
        }
        assert!(set_ghost(bar, false));
        dismiss_taskbar_tooltips(&[bar]);
        assert!(!has_pop(tip));
        Ok(())
    }
}
