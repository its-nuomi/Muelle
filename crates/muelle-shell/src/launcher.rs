mod flyouts;
mod overflow;
mod panels;
pub use panels::{Origin, Side, StartAnchor, follow_panel};

use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use thiserror::Error;
use windows::{
    Win32::{
        Foundation::{COLORREF, CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::CoTaskMemFree,
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode},
            Threading::{
                GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
                KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_A, VK_B, VK_D,
                VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LWIN, VK_N, VK_RWIN, VK_S, VK_SPACE, VK_TAB,
                VK_V, VK_W,
            },
            Shell::{
                Common::ITEMIDLIST, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
                SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, FindWindowW, GA_ROOT, GUI_INMENUMODE,
                GUI_POPUPMENUMODE, GUITHREADINFO, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
                GetForegroundWindow, GetGUIThreadInfo, GetShellWindow, GetWindowLongPtrW,
                GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow,
                IsWindowVisible, LWA_ALPHA, PostMessageW, SC_TASKLIST, SMTO_ABORTIFHUNG, SW_HIDE,
                SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
                SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
                ShowWindowAsync, SwitchToThisWindow, WM_CLOSE, WM_NULL, WM_SYSCOMMAND, WS_CAPTION,
                WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

#[derive(Debug, Error)]
#[error("no se pudo abrir `{id}` (código {code} del shell)")]
pub struct LaunchError {
    id: String,
    code: isize,
}

/// The dock never takes the focus, so Windows may refuse the foreground to the
/// app it starts and open it behind other windows. The click that asked for it
/// was the dock's, which lets the dock hand that right on.
pub(crate) fn allow_foreground() {
    // SAFETY: No pointers; failure only means Windows keeps its default.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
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
fn is_file_explorer(id: &str) -> bool {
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
    let target = profile
        .as_ref()
        .map_or(id, |profile| profile.executable.as_str());
    let file = HSTRING::from(target);
    let arguments = profile_arguments
        .as_deref()
        .or(arguments)
        .map(HSTRING::from);
    let directory = start_folder(target);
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
fn foreground_is_elevated() -> bool {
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
fn self_is_elevated() -> bool {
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
const fn should_leave_elevated_foreground(self_elevated: bool, foreground_elevated: bool) -> bool {
    !self_elevated && foreground_elevated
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

/// Puts Start's host back where Windows keeps it, when the dock starts or
/// exits.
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

/// Minimum settle time after Win+B before sending Space so the taskbar's
/// notification area has keyboard focus even if the taskbar was already
/// foreground before the click.
const HIDDEN_ICONS_SETTLE: Duration = Duration::from_millis(50);
/// If a cold Windows 11 XAML taskbar was still moving keyboard focus to the
/// chevron when the first Space arrived, send one retry once it settles.
const HIDDEN_ICONS_RETRY: Duration = Duration::from_millis(220);
/// How long Win+B may take to give the taskbar the focus at all; past it the
/// key that opens the flyout is not sent, since it would reach another app.
const HIDDEN_ICONS_FOCUS_WAIT: Duration = Duration::from_millis(800);
/// How long the flyout is kept under the arrow while Windows finishes
/// opening it (it may place it again during its animation).
const HIDDEN_ICONS_HOLD: Duration = Duration::from_millis(1200);
/// Space kept between the flyout and the sides of the display, in physical
/// pixels. It hangs from the menu bar itself, as a macOS menu does.
const HIDDEN_ICONS_MARGIN: i32 = 6;
/// Clear space Windows 11 leaves around the flyout inside its window, for
/// its shadow, in pixels at 96 DPI: measured on 25H2, 21 pixels at 175%.
const HIDDEN_ICONS_INSET: i32 = 12;
/// How long the flyout stays invisible once it appears. Windows opens it
/// sliding up from where the taskbar would be, the wrong way under the menu
/// bar; it slides unseen, already under the arrow.
const HIDDEN_ICONS_VEIL: Duration = Duration::from_millis(100);
/// Then it fades in where it stays, over the end of that slide.
const HIDDEN_ICONS_FADE: Duration = Duration::from_millis(70);

fn hidden_icons_timings(animations: bool) -> (Duration, Duration) {
    if animations {
        (HIDDEN_ICONS_VEIL, HIDDEN_ICONS_FADE)
    } else {
        (Duration::ZERO, Duration::ZERO)
    }
}

fn should_retry_hidden_icons(
    appeared: bool,
    retried: bool,
    closing: bool,
    elapsed: Duration,
    taskbar_focused: bool,
) -> bool {
    !appeared && !retried && !closing && elapsed >= HIDDEN_ICONS_RETRY && taskbar_focused
}
/// The notification area's hidden icons, the taskbar's "^" button: Win+B
/// moves the focus to that button and Space opens it. Not Enter: the button
/// opens on Enter's key-down, the flyout then puts the focus on its first
/// icon, and Enter's key-up started that app (issue #52). Space opens it on
/// its key-up, once the key is over. The taskbar itself
/// stays invisible while Muelle runs; only its flyout shows.
///
/// Windows opens the flyout at the bottom of the screen, above where the
/// taskbar would be, so it is then moved under the arrow that opened it:
/// `anchor` is the arrow's centre and the bottom of the menu bar.
///
/// A second click closes it, as with the taskbar's own button. Win+B with the
/// flyout open would instead move the focus, and the pointer, to its first
/// icon.
pub fn toggle_hidden_icons(anchor: (i32, i32)) {
    let was_open = OVERFLOW_OPEN_AT_PRESS.swap(false, Ordering::Relaxed);
    if let Some(flyout) = open_overflow() {
        OPENING_GENERATION.fetch_add(1, Ordering::AcqRel);
        OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
        dismiss_overflow(flyout);
        return;
    }
    if was_open {
        // The press itself already dismissed it.
        return;
    }
    // Publish the new anchor before opening can generate show/location events.
    let generation = OPENING_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    HELD_FLYOUT.store(0, Ordering::Relaxed);
    clear_overflow_origin();
    HELD_ANCHOR.store(pack(anchor), Ordering::Relaxed);
    CLOSING_FLYOUT.store(false, Ordering::Relaxed);
    FLYOUT_FOCUSED.store(false, Ordering::Relaxed);
    OPENING_HIDDEN_ICONS.store(true, Ordering::Release);
    // The rest runs on its own short-lived thread so the dock never blocks on
    // UIA or sleeps on the UI thread.
    std::thread::spawn(move || {
        let is_current = || OPENING_GENERATION.load(Ordering::Acquire) == generation;
        let uia = overflow::UiaSession::new();
        // Prefer invoking the taskbar chevron directly via UI Automation: no
        // simulated Win+B / Space keys, so a cold Windows 11 XAML taskbar whose
        // initial focus is StartButton can never open the Start menu (#273).
        let invoked_via_uia = uia
            .as_ref()
            .is_some_and(overflow::UiaSession::invoke_chevron);
        let space_sent = if invoked_via_uia {
            Instant::now()
        } else {
            if !is_current() {
                return;
            }
            // Fallback when UIA cannot find the chevron: Win+B + Space,
            // guarded so Space is never sent while StartButton holds focus.
            tap(&[VK_LWIN, VK_B]);
            let pressed = Instant::now();
            let taskbar = loop {
                if !is_current() {
                    return;
                }
                // SAFETY: Read-only lookup of the foreground window.
                let front = unsafe { GetForegroundWindow() };
                if crate::taskbar::is_taskbar(front) {
                    break front;
                }
                if pressed.elapsed() >= HIDDEN_ICONS_FOCUS_WAIT {
                    if is_current() {
                        OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            // Let the taskbar thread finish processing Win+B's focus transition.
            // SAFETY: Bounded ping on a live window handle; no pointers cross processes.
            unsafe {
                let _ = SendMessageTimeoutW(
                    taskbar,
                    WM_NULL,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    100,
                    None,
                );
            }
            std::thread::sleep(HIDDEN_ICONS_SETTLE.saturating_sub(pressed.elapsed()));
            loop {
                if !is_current() {
                    return;
                }
                let focus = uia.as_ref().map_or(
                    overflow::FocusCheck::Unknown,
                    overflow::UiaSession::focus_check,
                );
                if focus != overflow::FocusCheck::UnsafeTaskbarControl {
                    break;
                }
                if pressed.elapsed() >= HIDDEN_ICONS_FOCUS_WAIT {
                    if is_current() {
                        OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            // Send Space directly to the focused taskbar without stealing focus to
            // the dock (which would break elevated Explorer / LTSC / UAC-off).
            send_keys(&[VK_SPACE]);
            Instant::now()
        };
        let mut retried_space = invoked_via_uia;
        let (veil_duration, fade_duration) =
            hidden_icons_timings(crate::system::animations_enabled());
        let until = Instant::now() + HIDDEN_ICONS_HOLD;
        let mut appeared = None;
        let mut faded = false;
        while Instant::now() < until {
            if !is_current() {
                return;
            }
            if CLOSING_FLYOUT.load(Ordering::Relaxed) {
                // Closed while opening: `veil_closing` ends the veil.
                faded = true;
                break;
            }
            if let Some(flyout) = open_overflow() {
                // `follow_hidden_icons` may have veiled it already, as soon
                // as Windows placed it. Once only: veiling it again after
                // the fade blinked it out for a frame.
                if appeared.is_none() {
                    veil(flyout);
                }
                HELD_FLYOUT.store(flyout.0 as isize, Ordering::Relaxed);
                keep_under(flyout, anchor);
                appeared.get_or_insert_with(Instant::now);
            } else if should_retry_hidden_icons(
                appeared.is_some(),
                retried_space,
                CLOSING_FLYOUT.load(Ordering::Relaxed),
                space_sent.elapsed(),
                // SAFETY: Read-only foreground check so Space never reaches another app.
                crate::taskbar::is_taskbar(unsafe { GetForegroundWindow() })
                    && uia.as_ref().map_or(
                        overflow::FocusCheck::Unknown,
                        overflow::UiaSession::focus_check,
                    ) != overflow::FocusCheck::UnsafeTaskbarControl,
            ) {
                retried_space = true;
                send_keys(&[VK_SPACE]);
            }
            // Once faded in, the veil is no longer this opening's: closing
            // the flyout veils it again (`veil_closing`), and must stay so.
            if !faded
                && !CLOSING_FLYOUT.load(Ordering::Relaxed)
                && let Some(at) = appeared
                && let Some(shown) = at.elapsed().checked_sub(veil_duration)
            {
                let done = if fade_duration.is_zero() {
                    1.0
                } else {
                    (shown.as_secs_f32() / fade_duration.as_secs_f32()).min(1.0)
                };
                fade_veiled(done);
                faded = done >= 1.0;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if is_current() {
            if !faded {
                unveil();
            }
            OPENING_HIDDEN_ICONS.store(false, Ordering::Relaxed);
        }
    });
}

/// Closes `flyout` as Escape does, which it hears only in front.
fn dismiss_overflow(flyout: HWND) -> bool {
    // SAFETY: Focuses the flyout so that Escape reaches it and not the app
    // the user was working in.
    unsafe {
        if GetForegroundWindow() != flyout {
            bring_to_front(flyout);
        }
        if GetForegroundWindow() != flyout {
            return false;
        }
    }
    veil_closing(flyout);
    send_keys(&[VK_ESCAPE]);
    true
}

/// Closes the hidden-icons flyout, if open, before the menu bar opens
/// another menu or panel, as one taskbar flyout closes another. The flyout
/// never loses the focus to the menu bar, which takes none, so it would stay
/// open behind. Waits, a few frames at most, until it is gone: the Escape
/// that closes it must not reach the menu opening next.
pub fn close_hidden_icons() {
    let Some(flyout) = open_overflow() else {
        return;
    };
    if !dismiss_overflow(flyout) {
        return;
    }
    let started = Instant::now();
    // SAFETY: Read-only check of a window that may be gone.
    while unsafe { IsWindowVisible(flyout) }.as_bool() && started.elapsed() < HIDDEN_ICONS_DISMISS {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The most `close_hidden_icons` waits for the flyout to go.
const HIDDEN_ICONS_DISMISS: Duration = Duration::from_millis(150);

/// The hidden-icons flyout Muelle opened, and the arrow it hangs under.
static HELD_FLYOUT: AtomicIsize = AtomicIsize::new(0);
static HELD_ANCHOR: AtomicI64 = AtomicI64::new(0);
static HELD_ORIGIN: Mutex<Option<OverflowOrigin>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverflowOrigin {
    hwnd: isize,
    dpi: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverflowPlacement {
    left: i32,
    top: i32,
    size: Option<(i32, i32)>,
}

fn clear_overflow_origin() {
    *HELD_ORIGIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

fn record_overflow_origin(
    hwnd: isize,
    dpi: i32,
    width: i32,
    height: i32,
) -> Option<OverflowOrigin> {
    if width <= 0 || height <= 0 || dpi <= 0 {
        return None;
    }
    let mut guard = HELD_ORIGIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.is_none_or(|origin| origin.hwnd != hwnd) {
        *guard = Some(OverflowOrigin {
            hwnd,
            dpi,
            width,
            height,
        });
    }
    *guard
}

fn scale_dimension(value: i32, from_dpi: i32, to_dpi: i32) -> i32 {
    if value <= 0 || from_dpi <= 0 || to_dpi <= 0 || from_dpi == to_dpi {
        return value;
    }
    ((i64::from(value) * i64::from(to_dpi) + i64::from(from_dpi) / 2) / i64::from(from_dpi))
        .clamp(1, i64::from(i32::MAX)) as i32
}

/// Computes the target position (and optional DPI-corrected size) for the
/// hidden-icons flyout under `anchor` on `screen` at `target_scale`.
///
/// Moving `TopLevelWindowForOverflowXamlIsland` across displays with different
/// DPI scales using `SWP_NOSIZE` rescales its XAML Island content without
/// resizing its host HWND, clipping the right column and bottom edge (#234).
/// To avoid `WM_DPICHANGED` double-scaling, the first move crosses displays
/// with `SWP_NOSIZE` positioned for the expected scaled size; once the window's
/// DPI matches the target display, if Explorer left the HWND stuck at the
/// origin DPI's dimensions, it is resized in place to match the target DPI.
fn overflow_layout(
    rect: RECT,
    current_dpi: i32,
    origin: Option<OverflowOrigin>,
    screen: RECT,
    target_scale: f32,
    (center, anchor_top): (i32, i32),
    is_xaml_island: bool,
) -> Option<OverflowPlacement> {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return None;
    }
    let target_dpi = (target_scale * 96.0).round().max(96.0) as i32;
    let (layout_size, resize_to) = match origin {
        Some(origin)
            if is_xaml_island
                && origin.dpi > 0
                && origin.dpi != target_dpi
                && (width, height) == (origin.width, origin.height) =>
        {
            let scaled = (
                scale_dimension(origin.width, origin.dpi, target_dpi),
                scale_dimension(origin.height, origin.dpi, target_dpi),
            );
            if current_dpi == target_dpi && scaled != (width, height) {
                (scaled, Some(scaled))
            } else {
                (scaled, None)
            }
        }
        _ => ((width, height), None),
    };
    let inset = if is_xaml_island {
        (HIDDEN_ICONS_INSET * target_dpi + 48) / 96
    } else {
        0
    };
    let margin = (HIDDEN_ICONS_MARGIN * target_dpi + 48) / 96;
    let (left, top) = panels::position(screen, layout_size, (center, anchor_top - inset), margin);
    if (rect.left, rect.top) == (left, top) && resize_to.is_none() {
        return None;
    }
    Some(OverflowPlacement {
        left,
        top,
        size: resize_to,
    })
}

fn pack((center, top): (i32, i32)) -> i64 {
    (i64::from(center) << 32) | i64::from(top as u32)
}

fn unpack(packed: i64) -> (i32, i32) {
    ((packed >> 32) as i32, packed as i32)
}

/// Call when a window shows, moves or resizes. Windows places the hidden-icons
/// flyout again, above where the taskbar would be, whenever its icons change
/// while it is open: an app quit from it took the flyout to the bottom of the
/// screen. This puts it back under the arrow. One comparison for any other
/// window.
pub fn follow_hidden_icons(window: HWND) {
    let held = HELD_FLYOUT.load(Ordering::Relaxed);
    if held == 0 && OPENING_HIDDEN_ICONS.load(Ordering::Acquire) && is_overflow(window) {
        // Just opened: out of sight before it draws its first frame at the
        // bottom of the screen, and under the arrow at once.
        veil(window);
        HELD_FLYOUT.store(window.0 as isize, Ordering::Relaxed);
        keep_under(window, unpack(HELD_ANCHOR.load(Ordering::Relaxed)));
        return;
    }
    if held == 0 || window.0 as isize != held {
        return;
    }
    // SAFETY: Read-only check of a window that may be gone.
    if unsafe { IsWindowVisible(window) }.as_bool() {
        keep_under(window, unpack(HELD_ANCHOR.load(Ordering::Relaxed)));
    } else {
        HELD_FLYOUT.store(0, Ordering::Relaxed);
        clear_overflow_origin();
        FLYOUT_FOCUSED.store(false, Ordering::Relaxed);
    }
}

/// What to do with Explorer's hover tooltip while the hidden-icons flyout
/// hangs under the menu bar (see `handle_hidden_icons_tooltip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TooltipAction {
    /// It does not cover the flyout; leave it where Explorer put it.
    Leave,
    /// Move it to this top-left corner, below the flyout.
    Move { left: i32, top: i32 },
    /// It covers the flyout and cannot fit below it on this screen.
    Hide,
}

/// Explorer places the flyout's hover tooltip where it would sit above the
/// taskbar, which is over the flyout itself once Muelle has moved the flyout
/// under the menu bar: the tooltip then covers the icon and eats its click
/// (issue #258). Below the flyout is where it belongs, `gap` pixels under
/// its bottom edge and inside `screen`; a tooltip already clear of the
/// flyout is left alone, so moving one never retriggers a move.
fn tooltip_action(tooltip: RECT, flyout: RECT, screen: RECT, gap: i32) -> TooltipAction {
    let width = tooltip.right - tooltip.left;
    let height = tooltip.bottom - tooltip.top;
    let overlaps = tooltip.left < flyout.right
        && tooltip.right > flyout.left
        && tooltip.top < flyout.bottom
        && tooltip.bottom > flyout.top;
    if width <= 0 || height <= 0 || !overlaps {
        return TooltipAction::Leave;
    }
    let left = tooltip
        .left
        .clamp(screen.left, (screen.right - width).max(screen.left));
    let below = flyout.bottom + gap.max(0);
    if below + height <= screen.bottom {
        TooltipAction::Move { left, top: below }
    } else if screen.bottom - height >= flyout.bottom {
        // Not room for the full gap: sit flush with the screen's bottom
        // edge, still clear of the flyout.
        TooltipAction::Move {
            left,
            top: screen.bottom - height,
        }
    } else {
        TooltipAction::Hide
    }
}

/// Whether `class` is a window class Explorer uses for the flyout's hover
/// tooltip: the XAML popup on Windows 11, the classic tooltip control on
/// Windows 10 (whose overflow flyout Muelle already recognises).
fn is_tooltip_class(class: &str) -> bool {
    matches!(class, "Xaml_WindowedPopupClass" | "tooltips_class32")
}

/// Whether a tooltip-class popup is Explorer's hover tooltip rather than an
/// interactive context menu. On Windows 11 the menu shares the XAML class;
/// the tooltip of issue #258 eats clicks, so it is by definition not
/// click-through and `WS_EX_TRANSPARENT` cannot be required of it; it is
/// instead the popup that never activates — marked `WS_EX_NOACTIVATE` and
/// never the foreground window — while a context menu activates and takes
/// the foreground, so menus stay untouched. The classic Windows 10 tooltip
/// class is never a menu (menus are `#32768`), so there not being the
/// foreground window is enough, whatever styles that build sets.
fn is_tooltip_popup(
    classic: bool,
    transparent: bool,
    noactivate: bool,
    is_foreground: bool,
) -> bool {
    transparent || (!is_foreground && (classic || noactivate))
}

/// What the tooltip handler should do about the flyout it works against:
/// the held one may be stale (the flyout was opened straight from Explorer,
/// or Explorer recreated it), while a visible overflow window is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlyoutAdoption {
    /// The held flyout is the open one; work against it as before.
    Held,
    /// Adopt the visible flyout as held, and forget any stale closing veil:
    /// it cannot belong to a flyout that is open now.
    Adopt,
    /// No flyout is open; there is nothing for a tooltip to cover.
    None,
}

fn flyout_adoption(held_is_open: bool, visible_overflow: bool) -> FlyoutAdoption {
    if held_is_open {
        FlyoutAdoption::Held
    } else if visible_overflow {
        FlyoutAdoption::Adopt
    } else {
        FlyoutAdoption::None
    }
}

/// Delays before each delayed tooltip re-check, in milliseconds. Explorer
/// may announce its tooltip before placing it, and on a slower machine (or
/// with animations on) one re-check can still be too early; the stages land
/// about 120, 300 and 600 ms after the event. Bounded, and each re-check is
/// a no-op once the tooltip sits clear of the flyout.
const TOOLTIP_RECHECK_DELAYS_MS: [u64; 3] = [120, 180, 300];

fn tooltip_recheck_delay(stage: usize) -> Option<u64> {
    TOOLTIP_RECHECK_DELAYS_MS.get(stage).copied()
}

/// Whether a failed attempt to move the tooltip below the flyout should
/// hide it instead: a tooltip left covering the icon eats its click, which
/// is the bug; a hidden one only loses its text.
fn hide_after_failed_move(move_succeeded: bool) -> bool {
    !move_succeeded
}

/// The tooltip window with a re-check chain already running, so the stream
/// of location-change events a hover raises cannot spawn a thread each.
static TOOLTIP_RECHECK_PENDING: AtomicIsize = AtomicIsize::new(0);

/// Schedules the next re-check stage for `window`, unless one is already
/// pending for it or the stages are exhausted.
fn schedule_tooltip_recheck(window: HWND, stage: usize) {
    let Some(delay) = tooltip_recheck_delay(stage) else {
        return;
    };
    let hwnd = window.0 as isize;
    if TOOLTIP_RECHECK_PENDING
        .compare_exchange(0, hwnd, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(delay));
        TOOLTIP_RECHECK_PENDING.store(0, Ordering::Relaxed);
        // SAFETY: Read-only validity check; the handler re-validates.
        if unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool() {
            handle_hidden_icons_tooltip_inner(HWND(hwnd as *mut _), stage + 1);
        }
    });
}

/// Call when a window shows, moves, resizes or changes name. Space leaves
/// the keyboard focus on the flyout's first icon, and Windows then shows
/// that icon's tooltip over the menu bar, a moment after the flyout
/// opened; that one is hidden. A hover tooltip shown later is moved below
/// the flyout instead, where Explorer would have put it above the taskbar
/// (issue #258).
pub fn handle_hidden_icons_tooltip(window: HWND) {
    handle_hidden_icons_tooltip_inner(window, 0);
}

fn handle_hidden_icons_tooltip_inner(window: HWND, stage: usize) {
    // Every path below that can still turn into a tooltip covering the
    // flyout — announced before it is placed, styles not settled yet, the
    // flyout not adopted yet — schedules the next re-check stage first, so
    // an early return is never the last word. Paths that cannot (another
    // window class, another process, a context menu) return for good.
    let class = crate::tracker::class_name(window);
    if !is_tooltip_class(&class) {
        return;
    }
    let held = HELD_FLYOUT.load(Ordering::Relaxed);
    if window.0 as isize == held {
        return;
    }
    // The held flyout is only trusted while it is the visible overflow
    // window. One opened straight from Explorer (Win+B, the taskbar) or
    // recreated by Explorer was never adopted; adopt the visible one here
    // so its tooltip is handled too, and drop a closing veil left over
    // from an earlier flyout, which would otherwise disable handling for
    // good. Adoption only records the window; it is not moved.
    let held_window = HWND(held as *mut _);
    // SAFETY: Read-only checks of windows that may be gone.
    let held_is_open =
        held != 0 && unsafe { IsWindowVisible(held_window) }.as_bool() && is_overflow(held_window);
    let visible = if held_is_open { None } else { open_overflow() };
    let flyout = match (flyout_adoption(held_is_open, visible.is_some()), visible) {
        (FlyoutAdoption::Held, _) => held_window,
        (FlyoutAdoption::Adopt, Some(flyout)) => {
            if flyout.0 as isize == window.0 as isize {
                return;
            }
            HELD_FLYOUT.store(flyout.0 as isize, Ordering::Relaxed);
            CLOSING_FLYOUT.store(false, Ordering::Relaxed);
            flyout
        }
        (FlyoutAdoption::None, _) | (FlyoutAdoption::Adopt, None) => {
            // The flyout may still be opening; look again shortly.
            if OPENING_HIDDEN_ICONS.load(Ordering::Relaxed) {
                schedule_tooltip_recheck(window, stage);
            }
            return;
        }
    };
    // SAFETY: Read-only window style and foreground queries.
    let exstyle = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    let transparent = exstyle & WS_EX_TRANSPARENT.0 as isize != 0;
    let noactivate = exstyle & WS_EX_NOACTIVATE.0 as isize != 0;
    let is_foreground = unsafe { GetForegroundWindow() } == window;
    if !is_tooltip_popup(
        class == "tooltips_class32",
        transparent,
        noactivate,
        is_foreground,
    ) {
        // A context menu stays untouched for good; but a tooltip announced
        // before its styles settled, or momentarily in the foreground,
        // deserves the next stage. The re-check re-reads the styles, and a
        // menu that still looks like a menu is still left alone.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    let process = |window: HWND| {
        let mut pid = 0;
        // SAFETY: Read-only lookup; a gone window leaves `pid` at 0.
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        pid
    };
    let pid = process(window);
    if pid == 0 || pid != process(flyout) {
        return;
    }
    if OPENING_HIDDEN_ICONS.load(Ordering::Relaxed) {
        // SAFETY: Asynchronous, so Explorer being busy never blocks the dock.
        unsafe {
            let _ = ShowWindowAsync(window, SW_HIDE);
        }
        // Explorer reuses this window for the first hover tooltip; if it
        // shows it again without a fresh event, the re-check moves it.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    if CLOSING_FLYOUT.load(Ordering::Relaxed) {
        // The veil belongs to the held flyout closing; if it is still
        // open after all, `veil_closing` clears the flag and a later
        // stage handles the tooltip.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    let _dpi = panels::PhysicalCoordinates::new();
    let mut tooltip = RECT::default();
    let mut flyout_rect = RECT::default();
    // SAFETY: Read-only checks and rect queries on windows that may be gone.
    let placed = unsafe {
        IsWindowVisible(window).as_bool()
            && IsWindowVisible(flyout).as_bool()
            && GetWindowRect(window, &mut tooltip).is_ok()
            && GetWindowRect(flyout, &mut flyout_rect).is_ok()
    };
    if !placed {
        // Announced before it was placed: look again once it settles.
        schedule_tooltip_recheck(window, stage);
        return;
    }
    let Some(monitor) = crate::system::monitor_at(POINT {
        x: (flyout_rect.left + flyout_rect.right) / 2,
        y: flyout_rect.top,
    }) else {
        schedule_tooltip_recheck(window, stage);
        return;
    };
    let gap = (HIDDEN_ICONS_MARGIN as f32 * monitor.scale).round() as i32;
    match tooltip_action(tooltip, flyout_rect, monitor.screen, gap) {
        TooltipAction::Leave => {}
        TooltipAction::Move { left, top } => {
            // SAFETY: Moves a window of the same user session without taking
            // the focus or changing its z-order. Synchronous (no
            // SWP_ASYNCWINDOWPOS) so Explorer cannot silently drop the
            // request; the location change this raises finds the tooltip
            // clear of the flyout and leaves it.
            let moved = unsafe {
                SetWindowPos(
                    window,
                    None,
                    left,
                    top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            if hide_after_failed_move(moved.is_ok()) {
                // The move was refused (for example across an integrity
                // boundary): hiding beats leaving the tooltip over the
                // icon, eating its click.
                // SAFETY: Asynchronous, as above.
                unsafe {
                    let _ = ShowWindowAsync(window, SW_HIDE);
                }
            }
        }
        TooltipAction::Hide => {
            // SAFETY: Asynchronous, as above.
            unsafe {
                let _ = ShowWindowAsync(window, SW_HIDE);
            }
        }
    }
    // Explorer reuses its tooltip window across hovers, changing its text
    // and place without a fresh SHOW, and may place it a beat after the
    // event that announced it. The delayed re-check stages catch that;
    // each is a no-op once the tooltip sits clear of the flyout.
    schedule_tooltip_recheck(window, stage);
}

struct ForegroundContext<'a> {
    class: &'a str,
    visible: bool,
    in_menu: bool,
    style: u32,
    ex_style: u32,
    is_shell_desktop: bool,
    covers_monitor: bool,
}

/// Whether the new foreground window belongs to a tray icon's context menu
/// (an active Win32 menu loop, a hidden tray owner window, an Explorer XAML
/// popup, or a custom popup/toolwindow menu) rather than the desktop or a
/// normal app taking focus away from the hidden-icons flyout.
fn is_tray_context_foreground(ctx: &ForegroundContext<'_>) -> bool {
    if ctx.is_shell_desktop || matches!(ctx.class, "Progman" | "WorkerW" | "CabinetWClass") {
        return false;
    }
    if ctx.in_menu {
        return true;
    }
    if matches!(
        ctx.class,
        "#32768"
            | "Xaml_WindowedPopupClass"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "TopLevelWindowForOverflowXamlIsland"
            | "NotifyIconOverflowWindow"
    ) {
        return true;
    }
    if !ctx.visible {
        return true;
    }
    let tool = ctx.ex_style & WS_EX_TOOLWINDOW.0 != 0;
    let app = ctx.ex_style & WS_EX_APPWINDOW.0 != 0;
    let popup_without_caption =
        ctx.style & WS_POPUP.0 != 0 && ctx.style & WS_CAPTION.0 == 0 && !app && !ctx.covers_monitor;
    tool || popup_without_caption
}

fn foreground_is_tray_context(front: HWND) -> bool {
    if front.0.is_null() {
        return true;
    }
    let class = crate::tracker::class_name(front);
    if matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        && !crate::taskbar::is_explorer_window(front)
    {
        return false;
    }
    // SAFETY: Read-only Win32 queries on a live or transiently destroyed HWND.
    let (visible, in_menu, style, ex_style, is_shell_desktop, covers_monitor) = unsafe {
        let visible = IsWindowVisible(front).as_bool();
        let thread = GetWindowThreadProcessId(front, None);
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let in_menu = thread != 0
            && GetGUIThreadInfo(thread, &mut gui).is_ok()
            && (gui.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0) != 0);
        let style = GetWindowLongW(front, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(front, GWL_EXSTYLE) as u32;
        let is_shell_desktop = front == GetShellWindow();
        let mut rect = RECT::default();
        let covers_monitor = visible
            && GetWindowRect(front, &mut rect).is_ok()
            && crate::system::window_screen(front.0 as isize).is_some_and(|screen| {
                rect.left <= screen.left
                    && rect.top <= screen.top
                    && rect.right >= screen.right
                    && rect.bottom >= screen.bottom
            });
        (
            visible,
            in_menu,
            style,
            ex_style,
            is_shell_desktop,
            covers_monitor,
        )
    };
    is_tray_context_foreground(&ForegroundContext {
        class: &class,
        visible,
        in_menu,
        style,
        ex_style,
        is_shell_desktop,
        covers_monitor,
    })
}

/// Call when another window comes to the front. The flyout closes when it
/// loses the focus, sliding down towards where the taskbar would be, away
/// from the menu bar it hangs from: it goes at once instead.
///
/// Right-clicking an icon inside the flyout gives foreground focus to that
/// app's hidden tray owner or context menu while the flyout stays open: leave
/// the flyout visible and keep focus armed so its real dismissal still veils.
pub fn hidden_icons_lost_focus() {
    let held = HELD_FLYOUT.load(Ordering::Relaxed);
    if held == 0 {
        return;
    }
    // What is in front now, not what the event named: these events arrive
    // late, and the flyout's own content window comes to the front too.
    // SAFETY: Read-only lookups.
    let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) };
    if front.0 as isize == held {
        FLYOUT_FOCUSED.store(true, Ordering::Relaxed);
        return;
    }
    if foreground_is_tray_context(front) {
        return;
    }
    // While it opens, the taskbar still has the focus it gave the flyout.
    if !FLYOUT_FOCUSED.swap(false, Ordering::Relaxed) {
        return;
    }
    let flyout = HWND(held as *mut _);
    // SAFETY: Read-only check of a window that may be gone.
    if unsafe { IsWindowVisible(flyout) }.as_bool() {
        veil_closing(flyout);
    }
}

/// Whether the flyout has had the focus since it opened: losing it then
/// closes it.
static FLYOUT_FOCUSED: AtomicBool = AtomicBool::new(false);

/// Set while the flyout is veiled as it closes (`veil_closing`), until the
/// next opening.
static CLOSING_FLYOUT: AtomicBool = AtomicBool::new(false);

/// How long a flyout veiled as it closes may stay on screen before it is
/// taken for still open (an app's menu over it) and shown again.
const HIDDEN_ICONS_CLOSE: Duration = Duration::from_millis(600);

/// Makes the closing `flyout` invisible until Windows has hidden it, then
/// gives its window its own look back for the next opening.
fn veil_closing(flyout: HWND) {
    let raw = flyout.0 as isize;
    if CLOSING_FLYOUT.swap(true, Ordering::Relaxed) {
        return;
    }
    // Still veiled if it closes while it opens; the opening then stops.
    veil(flyout);
    if VEILED.load(Ordering::Relaxed) != raw {
        return;
    }
    // SAFETY: As in `veil`.
    unsafe {
        let _ = SetLayeredWindowAttributes(flyout, COLORREF(0), 0, LWA_ALPHA);
    }
    std::thread::spawn(move || {
        let started = Instant::now();
        // SAFETY: Read-only check of a window that may be gone.
        while unsafe { IsWindowVisible(HWND(raw as *mut _)) }.as_bool()
            && started.elapsed() < HIDDEN_ICONS_CLOSE
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        if VEILED.load(Ordering::Relaxed) == raw {
            unveil();
        }
        // Still open after all: its next close veils it again.
        // SAFETY: As above.
        if unsafe { IsWindowVisible(HWND(raw as *mut _)) }.as_bool() {
            CLOSING_FLYOUT.store(false, Ordering::Relaxed);
        }
    });
}

/// From Win+B until the hidden-icons flyout has had time to open.
static OPENING_HIDDEN_ICONS: AtomicBool = AtomicBool::new(false);
/// Monotonic counter so a newer click on the hidden-icons button supersedes any
/// earlier worker thread before it can clear `OPENING_HIDDEN_ICONS` or unveil.
static OPENING_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Whether the taskbar has the focus because Muelle is opening its
/// hidden-icons flyout (see `toggle_hidden_icons`).
#[must_use]
pub fn opening_hidden_icons() -> bool {
    OPENING_HIDDEN_ICONS.load(Ordering::Relaxed)
}

/// Whether the hidden-icons flyout opened from the menu bar is currently
/// visible on screen. While it is open, transient focus on `Shell_TrayWnd`
/// (e.g. from Explorer's own tray context menu) must not be stolen away.
#[must_use]
pub fn hidden_icons_open() -> bool {
    let held = HWND(HELD_FLYOUT.load(Ordering::Relaxed) as *mut _);
    // SAFETY: Read-only check of a window that may be gone.
    !held.0.is_null() && unsafe { IsWindowVisible(held) }.as_bool() && is_overflow(held)
}

/// Gives the focus to the first of `windows` (front to back) that is on
/// screen, or to the desktop when none is, as a click on it would.
pub fn focus_front_or_desktop(windows: &[isize]) {
    // SAFETY: Read-only checks and one focus request; they have no effect on
    // a window that is gone, or when Windows refuses the request.
    unsafe {
        let front = windows
            .iter()
            .map(|&raw| HWND(raw as *mut _))
            .find(|&hwnd| {
                IsWindowVisible(hwnd).as_bool()
                    && !IsIconic(hwnd).as_bool()
                    && !crate::tracker::is_cloaked(hwnd)
            })
            .unwrap_or_else(|| GetShellWindow());
        if !front.is_invalid() {
            bring_to_front(front);
        }
    }
}

/// Whether the hidden-icons flyout was open when the mouse button went down
/// on the menu bar: if that press dismissed it, the click must not reopen it.
static OVERFLOW_OPEN_AT_PRESS: AtomicBool = AtomicBool::new(false);

/// Call on mouse-button down over the menu bar, before its click.
pub fn note_menu_bar_press() {
    panels::cancel();
    OVERFLOW_OPEN_AT_PRESS.store(open_overflow().is_some(), Ordering::Relaxed);
}

/// Whether `window` is the hidden-icons flyout, by its class.
fn is_overflow(window: HWND) -> bool {
    let class = crate::tracker::class_name(window);
    [
        "TopLevelWindowForOverflowXamlIsland",
        "NotifyIconOverflowWindow",
    ]
    .contains(&class.as_str())
}

/// The flyout made invisible while it opens (`veil`), and its own extended
/// style, to give back once it shows.
static VEILED: AtomicIsize = AtomicIsize::new(0);
static VEILED_STYLE: AtomicIsize = AtomicIsize::new(0);

/// Makes `flyout` invisible, as Muelle makes the taskbar (see `taskbar`).
/// Once per opening, from whichever thread sees it first.
fn veil(flyout: HWND) {
    if VEILED
        .compare_exchange(0, flyout.0 as isize, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    // SAFETY: Style and opacity of a window of the same session; the calls
    // have no effect on a window that is gone.
    unsafe {
        let style = GetWindowLongPtrW(flyout, GWL_EXSTYLE);
        VEILED_STYLE.store(style, Ordering::Relaxed);
        SetWindowLongPtrW(flyout, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(flyout, COLORREF(0), 0, LWA_ALPHA);
    }
}

/// Shows the veiled flyout `done` (0 to 1) of the way.
fn fade_veiled(done: f32) {
    let veiled = VEILED.load(Ordering::Relaxed);
    if veiled == 0 {
        return;
    }
    if done >= 1.0 {
        unveil();
        return;
    }
    // SAFETY: As in `veil`.
    unsafe {
        let _ = SetLayeredWindowAttributes(
            HWND(veiled as *mut _),
            COLORREF(0),
            (done * 255.0) as u8,
            LWA_ALPHA,
        );
    }
}

/// Gives the veiled flyout, if any, its full opacity and own style back.
fn unveil() {
    let veiled = VEILED.swap(0, Ordering::Relaxed);
    if veiled == 0 {
        return;
    }
    let flyout = HWND(veiled as *mut _);
    let style = VEILED_STYLE.load(Ordering::Relaxed);
    // SAFETY: As in `veil`.
    unsafe {
        let _ = SetLayeredWindowAttributes(flyout, COLORREF(0), 255, LWA_ALPHA);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            SetWindowLongPtrW(flyout, GWL_EXSTYLE, style);
        }
    }
}

/// The hidden-icons flyout, if it is open.
fn open_overflow() -> Option<HWND> {
    let held = HWND(HELD_FLYOUT.load(Ordering::Relaxed) as *mut _);
    if !held.0.is_null() && unsafe { IsWindowVisible(held) }.as_bool() && is_overflow(held) {
        return Some(held);
    }
    // FindWindow returns only the first instance, which can be a hidden panel
    // retained for another monitor. Select the visible instance instead.
    unsafe extern "system" fn find(window: HWND, data: LPARAM) -> windows::core::BOOL {
        if unsafe { IsWindowVisible(window) }.as_bool() && is_overflow(window) {
            unsafe {
                *(data.0 as *mut HWND) = window;
            }
            return windows::core::BOOL(0);
        }
        windows::core::BOOL(1)
    }
    let mut found = HWND::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
            Some(find),
            LPARAM((&raw mut found) as isize),
        );
    }
    (!found.0.is_null()).then_some(found)
}

/// Moves `flyout` so it hangs centred under `anchor`, inside the display of
/// that menu bar, rescaling its host window if Explorer kept the primary
/// monitor's pixel dimensions after moving to a display with a different DPI.
fn keep_under(flyout: HWND, (center, top): (i32, i32)) {
    let _dpi = panels::PhysicalCoordinates::new();
    // The bar's last row of pixels: `top` is its bottom edge.
    let Some(monitor) = crate::system::monitor_at(POINT {
        x: center,
        y: top - 1,
    }) else {
        return;
    };
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out parameter.
    if unsafe { GetWindowRect(flyout, &mut rect) }.is_err() {
        return;
    }
    // SAFETY: Read-only; 0 for a window that is gone.
    let current_dpi = unsafe { GetDpiForWindow(flyout) } as i32;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let origin = record_overflow_origin(flyout.0 as isize, current_dpi, width, height);
    let is_xaml_island =
        crate::tracker::class_name(flyout) == "TopLevelWindowForOverflowXamlIsland";
    let Some(placement) = overflow_layout(
        rect,
        current_dpi,
        origin,
        monitor.screen,
        monitor.scale,
        (center, top),
        is_xaml_island,
    ) else {
        return;
    };
    let (cx, cy, flags) = match placement.size {
        Some((w, h)) => (w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS),
        None => (
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        ),
    };
    // SAFETY: Moves (and, when crossing mixed-DPI displays, DPI-rescales) a
    // window of the same user session; its z-order stays as Windows set it.
    unsafe {
        let _ = SetWindowPos(flyout, None, placement.left, placement.top, cx, cy, flags);
    }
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

/// Asks the windows to close, as the close button does; each app can prompt
/// the user to save changes.
pub fn close(windows: &[isize]) {
    for &hwnd in windows {
        // SAFETY: Only a message is sent; if the window no longer exists, the call has no effect.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Brings an app's windows to the foreground. `windows` is ordered from front
/// to back; the first window receives focus.
///
/// If all windows are minimized, restores only the first one, as macOS does.
pub fn activate(windows: &[isize]) {
    if let Some(panel) = flyouts::foreground() {
        let panel = panel.0 as isize;
        let windows = windows.to_vec();
        // A panel may lock activation during its close animation. Wait only on
        // this short-lived worker; the UI and the restore flight keep running.
        if let Err(error) = std::thread::Builder::new()
            .name("muelle-dismiss-panel".into())
            .spawn(move || {
                let _ = flyouts::dismiss(HWND(panel as *mut _));
                // Restoration still works if Windows refuses dismissal/focus.
                // Request activation once, respecting its normal foreground lock.
                activate_with(&windows, |front| unsafe { bring_to_front(front) });
            })
        {
            crate::log::line(&format!("cerrar panel de Windows: {error}"));
        }
        return;
    }
    activate_with(windows, |front| {
        // SAFETY: The activation helper validates the handle before calling us.
        unsafe { bring_to_front(front) }
    });
}

fn activate_with(windows: &[isize], request_focus: impl FnOnce(HWND) -> bool) {
    let handles = || windows.iter().map(|&raw| HWND(raw as *mut _));
    // SAFETY: Requests targeting another process are queued, so its hung UI
    // cannot block the dock. Calls on a closed window fail without effect.
    unsafe {
        let valid = |hwnd: HWND| IsWindow(Some(hwnd)).as_bool() && IsWindowVisible(hwnd).as_bool();
        let Some(front) = handles()
            .find(|&hwnd| {
                valid(hwnd) && !IsIconic(hwnd).as_bool() && !crate::tracker::is_cloaked(hwnd)
            })
            .or_else(|| handles().find(|&hwnd| valid(hwnd) && !IsIconic(hwnd).as_bool()))
            .or_else(|| handles().find(|&hwnd| valid(hwnd)))
        else {
            return;
        };
        if IsIconic(front).as_bool() && !ShowWindowAsync(front, SW_RESTORE).as_bool() {
            // As in native Alt+Tab, this also restores elevated applications.
            SwitchToThisWindow(front, true);
        }
        // Restoration and focus are separate requests. A transient shell
        // flyout can reject activation, but must not leave the app minimized.
        if !request_focus(front) {
            return;
        }
        // Foreground activation is asynchronous across input queues. Wait
        // briefly for it to settle; never stack background peers on refusal.
        if SendMessageTimeoutW(
            front,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            100,
            None,
        )
        .0 == 0
        {
            return;
        }
        stack_group_behind(front, windows, || GetForegroundWindow());
    }
}

/// Requests focus once. A later user action, such as Alt+Tab, must win over
/// this request; synthetic mouse input must not force it back.
unsafe fn bring_to_front(hwnd: HWND) -> bool {
    // SAFETY: Calls on another window; they fail without effect if it is gone.
    unsafe { SetForegroundWindow(hwnd).as_bool() }
}

/// Stack peers beneath the confirmed foreground window, never above it.
/// This also keeps all peers behind the next app when native Alt+Tab wins.
fn stack_group_behind(front: HWND, windows: &[isize], foreground: impl Fn() -> HWND) {
    // SAFETY: Read-only checks and queued positioning of live top-level windows.
    unsafe {
        if foreground() != front || GetWindowLongW(front, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
        {
            return;
        }
        let mut previous = front;
        for &raw in windows {
            let hwnd = HWND(raw as *mut _);
            if foreground() != front {
                break;
            }
            if hwnd == front
                || !IsWindow(Some(hwnd)).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
                || IsIconic(hwnd).as_bool()
                || crate::tracker::is_cloaked(hwnd)
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
            {
                continue;
            }
            if SetWindowPos(
                hwnd,
                Some(previous),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
            )
            .is_ok()
            {
                previous = hwnd;
            }
        }
    }
}

/// Minimizes an app's windows, as clicking the active app's taskbar button
/// does. Asynchronous, so an app that is not responding cannot block the dock.
pub fn minimize(windows: &[isize]) {
    for &raw in windows {
        let hwnd = HWND(raw as *mut _);
        // SAFETY: Calls on another window; they fail without effect if it is gone.
        unsafe {
            if IsWindowVisible(hwnd).as_bool()
                && !IsIconic(hwnd).as_bool()
                && !crate::tracker::is_cloaked(hwnd)
            {
                let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
            }
        }
    }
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
    fn the_flyout_anchor_survives_being_stored() {
        for anchor in [(0, 0), (1890, 36), (-1700, 28), (i32::MAX, i32::MIN)] {
            assert_eq!(unpack(pack(anchor)), anchor);
        }
    }

    #[test]
    fn hidden_icons_skip_veil_and_fade_when_animations_are_off() {
        assert_eq!(
            hidden_icons_timings(false),
            (Duration::ZERO, Duration::ZERO)
        );
        assert_eq!(
            hidden_icons_timings(true),
            (HIDDEN_ICONS_VEIL, HIDDEN_ICONS_FADE)
        );
    }

    #[test]
    fn hidden_icons_retries_space_once_only_while_taskbar_stays_focused() {
        assert!(!should_retry_hidden_icons(
            false,
            false,
            false,
            Duration::from_millis(100),
            true,
        ));
        assert!(should_retry_hidden_icons(
            false,
            false,
            false,
            HIDDEN_ICONS_RETRY,
            true,
        ));
        // Never retry if the flyout already appeared, already retried, closing,
        // or the user focused another window.
        assert!(!should_retry_hidden_icons(
            true,
            false,
            false,
            HIDDEN_ICONS_RETRY,
            true,
        ));
        assert!(!should_retry_hidden_icons(
            false,
            true,
            false,
            HIDDEN_ICONS_RETRY,
            true,
        ));
        assert!(!should_retry_hidden_icons(
            false,
            false,
            true,
            HIDDEN_ICONS_RETRY,
            true,
        ));
        assert!(!should_retry_hidden_icons(
            false,
            false,
            false,
            HIDDEN_ICONS_RETRY,
            false,
        ));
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

    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, EnumWindows, HWND_TOP, HWND_TOPMOST, SW_SHOWNOACTIVATE,
            ShowWindow, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
        },
        core::BOOL,
    };

    struct Desktop {
        windows: Vec<HWND>,
    }

    impl Desktop {
        fn new() -> windows::core::Result<Self> {
            let mut desktop = Self {
                windows: Vec::new(),
            };
            // Only test-owned windows are moved or activated. The third covers
            // both side-by-side peers, like a maximized browser.
            for (index, (x, width)) in [(40, 240), (280, 240), (40, 480)].into_iter().enumerate() {
                let hwnd = unsafe {
                    CreateWindowExW(
                        WS_EX_TOOLWINDOW,
                        w!("STATIC"),
                        &HSTRING::from(format!("Muelle stacking test {index}")),
                        WS_OVERLAPPEDWINDOW,
                        x,
                        40,
                        width,
                        240,
                        None,
                        None,
                        None,
                        None,
                    )?
                };
                desktop.windows.push(hwnd);
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            Ok(desktop)
        }

        fn order(&self) -> windows::core::Result<Vec<isize>> {
            unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
                // SAFETY: The vector outlives the synchronous enumeration.
                unsafe {
                    (*(data.0 as *mut Vec<isize>)).push(hwnd.0 as isize);
                }
                true.into()
            }
            let mut order: Vec<isize> = Vec::new();
            unsafe {
                EnumWindows(Some(collect), LPARAM(&raw mut order as isize))?;
            }
            order.retain(|raw| self.windows.iter().any(|hwnd| hwnd.0 as isize == *raw));
            Ok(order)
        }
    }

    impl Drop for Desktop {
        fn drop(&mut self) {
            unsafe {
                for &hwnd in &self.windows {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
    }

    #[test]
    #[ignore = "requires a Windows desktop; cloaks only a test-owned window without taking focus"]
    fn native_workspace_activation_prefers_visible_peers_and_preserves_background_cloaks()
    -> windows::core::Result<()> {
        use std::cell::Cell;
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};

        let desktop = Desktop::new()?;
        let [cloaked, visible, _] = desktop.windows[..] else {
            unreachable!("three test windows");
        };
        let cloak = windows::core::BOOL::from(true);
        // SAFETY: Only the fixture's own window is cloaked, never user apps.
        unsafe {
            DwmSetWindowAttribute(
                cloaked,
                DWMWA_CLOAK,
                (&raw const cloak).cast(),
                size_of::<windows::core::BOOL>() as u32,
            )?;
        }
        assert!(crate::tracker::is_cloaked(cloaked));
        let group = [cloaked.0 as isize, visible.0 as isize];
        let selected = Cell::new(HWND::default());
        activate_with(&group, |target| {
            selected.set(target);
            false // Record the request without changing the user's foreground.
        });
        assert_eq!(selected.get(), visible);
        activate_with(&group[..1], |target| {
            selected.set(target);
            false
        });
        assert_eq!(
            selected.get(),
            cloaked,
            "a remote-only window remains activatable"
        );
        let before = desktop.order()?;
        stack_group_behind(visible, &group, || visible);
        assert_eq!(desktop.order()?, before, "do not reposition a cloaked peer");
        minimize(&group[..1]);
        assert!(!unsafe { IsIconic(cloaked) }.as_bool());
        assert!(crate::tracker::is_cloaked(cloaked));
        Ok(())
    }

    #[test]
    #[ignore = "Requires a Windows desktop; briefly restores only a test-owned window"]
    fn native_minimized_window_restores_even_when_the_focus_request_is_refused()
    -> windows::core::Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWMINNOACTIVE,
        };
        let desktop = Desktop::new()?;
        let target = desktop.windows[0];
        // SAFETY: Minimize only a window this fixture owns without activating it.
        unsafe {
            let _ = ShowWindow(target, SW_SHOWMINNOACTIVE);
        }
        assert!(unsafe { IsIconic(target) }.as_bool());
        activate_with(&[target.0 as isize], |_| false);
        let deadline = Instant::now() + Duration::from_millis(300);
        let mut message = MSG::default();
        // SAFETY: Drain this test thread's queue so asynchronous restoration
        // can complete. All windows are destroyed by the fixture afterwards.
        while unsafe { IsIconic(target) }.as_bool() && Instant::now() < deadline {
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            std::thread::yield_now();
        }
        assert!(!unsafe { IsIconic(target) }.as_bool());
        Ok(())
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop; positions only test-owned windows"]
    fn native_group_should_not_restack_after_foreground_changes() -> windows::core::Result<()> {
        let desktop = Desktop::new()?;
        let [left, right, cover] = desktop.windows[..] else {
            unreachable!("three test windows");
        };
        let group = [right.0 as isize, left.0 as isize];
        // Inject the foreground identity to exercise the real native stacking
        // without fighting the foreground lock or interrupting the user's app.
        unsafe {
            SetWindowPos(
                right,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        stack_group_behind(right, &group, || right);
        assert_eq!(
            desktop.order()?,
            [right.0 as isize, left.0 as isize, cover.0 as isize]
        );
        // The next app's position must cover both side-by-side peers.
        unsafe {
            SetWindowPos(
                cover,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        let order = desktop.order()?;
        assert_eq!(order[0], cover.0 as isize);
        // A stale activation must not restack the old group over the browser.
        stack_group_behind(right, &group, || cover);
        assert_eq!(desktop.order()?, order);
        // An app's explicit always-on-top choice must not spread to peers.
        unsafe {
            SetWindowPos(
                left,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        stack_group_behind(left, &[left.0 as isize, right.0 as isize], || left);
        assert_eq!(
            unsafe { GetWindowLongW(right, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0,
            0
        );
        Ok(())
    }

    #[test]
    fn tray_context_menus_keep_hidden_icons_flyout_open_while_apps_and_desktop_close_it() {
        let app_window = ForegroundContext {
            class: "ApplicationFrameWindow",
            visible: true,
            in_menu: false,
            style: WS_CAPTION.0,
            ex_style: 0,
            is_shell_desktop: false,
            covers_monitor: false,
        };
        // Right-click menu cases: must keep the overflow flyout visible.
        assert!(is_tray_context_foreground(&ForegroundContext {
            class: "HiddenTrayOwner",
            visible: false,
            in_menu: true,
            style: 0,
            ex_style: 0,
            is_shell_desktop: false,
            covers_monitor: false,
        }));
        assert!(is_tray_context_foreground(&ForegroundContext {
            class: "HiddenTrayOwner",
            visible: false,
            in_menu: false,
            style: 0,
            ex_style: 0,
            is_shell_desktop: false,
            covers_monitor: false,
        }));
        assert!(is_tray_context_foreground(&ForegroundContext {
            class: "Xaml_WindowedPopupClass",
            visible: true,
            in_menu: false,
            style: WS_POPUP.0,
            ex_style: 0,
            is_shell_desktop: false,
            covers_monitor: false,
        }));
        assert!(is_tray_context_foreground(&ForegroundContext {
            class: "#32768",
            visible: true,
            in_menu: true,
            style: WS_POPUP.0,
            ex_style: WS_EX_TOOLWINDOW.0,
            is_shell_desktop: false,
            covers_monitor: false,
        }));
        assert!(is_tray_context_foreground(&ForegroundContext {
            class: "Shell_TrayWnd",
            visible: true,
            in_menu: false,
            style: WS_POPUP.0,
            ex_style: WS_EX_TOOLWINDOW.0,
            is_shell_desktop: false,
            covers_monitor: false,
        }));
        assert!(is_tray_context_foreground(&ForegroundContext {
            class: "Chrome_WidgetWin_2",
            visible: true,
            in_menu: false,
            style: WS_POPUP.0,
            ex_style: WS_EX_TOOLWINDOW.0,
            is_shell_desktop: false,
            covers_monitor: false,
        }));

        // Genuine dismissal cases: desktop, normal apps, File Explorer, borderless fullscreen.
        assert!(!is_tray_context_foreground(&app_window));
        assert!(!is_tray_context_foreground(&ForegroundContext {
            class: "Progman",
            is_shell_desktop: true,
            ..app_window
        }));
        assert!(!is_tray_context_foreground(&ForegroundContext {
            class: "WorkerW",
            ..app_window
        }));
        assert!(!is_tray_context_foreground(&ForegroundContext {
            class: "CabinetWClass",
            ..app_window
        }));
        assert!(!is_tray_context_foreground(&ForegroundContext {
            class: "FullscreenGame",
            visible: true,
            in_menu: false,
            style: WS_POPUP.0,
            ex_style: 0,
            is_shell_desktop: false,
            covers_monitor: true,
        }));
    }

    #[test]
    fn overflow_layout_rescales_stuck_xaml_flyout_on_mixed_dpi_secondary_monitor() {
        let secondary = RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        let anchor = (3200, 42); // 150% DPI secondary monitor (144 DPI)
        let origin = Some(OverflowOrigin {
            hwnd: 1,
            dpi: 96,
            width: 184,
            height: 152,
        });
        // Step 1: still on 96 DPI primary monitor -> move without resizing yet
        // (avoids WM_DPICHANGED double-scaling), centered for 150% size (276x228).
        let primary_rect = RECT {
            left: 1700,
            top: 900,
            right: 1884,
            bottom: 1052,
        };
        let step1 = OverflowPlacement {
            left: 3200 - 276 / 2,
            top: 42 - 18, // 12 * 1.5 = 18 px shadow inset
            size: None,
        };
        assert_eq!(
            overflow_layout(primary_rect, 96, origin, secondary, 1.5, anchor, true),
            Some(step1)
        );

        // Step 2: arrived on 144 DPI secondary monitor, Explorer left HWND at 184x152 ->
        // resize in place to 276x228.
        let stuck_rect = RECT {
            left: step1.left,
            top: step1.top,
            right: step1.left + 184,
            bottom: step1.top + 152,
        };
        let step2 = OverflowPlacement {
            left: step1.left,
            top: step1.top,
            size: Some((276, 228)),
        };
        assert_eq!(
            overflow_layout(stuck_rect, 144, origin, secondary, 1.5, anchor, true),
            Some(step2)
        );

        // Step 3: now at 276x228 on 144 DPI -> already settled (no-op).
        let settled = RECT {
            left: step2.left,
            top: step2.top,
            right: step2.left + 276,
            bottom: step2.top + 228,
        };
        assert_eq!(
            overflow_layout(settled, 144, origin, secondary, 1.5, anchor, true),
            None
        );

        // If Explorer already resized the window itself on WM_DPICHANGED, keep its size.
        let self_resized = RECT {
            left: step1.left,
            top: step1.top,
            right: step1.left + 272,
            bottom: step1.top + 224,
        };
        assert_eq!(
            overflow_layout(self_resized, 144, origin, secondary, 1.5, anchor, true),
            Some(OverflowPlacement {
                left: 3200 - 272 / 2,
                top: step1.top,
                size: None,
            })
        );

        // Same-DPI move never resizes.
        assert_eq!(
            overflow_layout(primary_rect, 96, origin, secondary, 1.0, anchor, true),
            Some(OverflowPlacement {
                left: 3200 - 184 / 2,
                top: 42 - 12,
                size: None,
            })
        );
    }

    #[test]
    fn a_click_eating_tooltip_is_told_from_a_context_menu() {
        // The keyboard-focus tooltip is click-through.
        assert!(is_tooltip_popup(false, true, false, false));
        // The hover tooltip of issue #258 eats clicks, so it is not
        // transparent; it is no-activate and never the foreground.
        assert!(is_tooltip_popup(false, false, true, false));
        // A context menu activates and takes the foreground: untouched,
        // even if it carries the no-activate style.
        assert!(!is_tooltip_popup(false, false, true, true));
        assert!(!is_tooltip_popup(false, false, false, false));
        assert!(!is_tooltip_popup(false, false, false, true));
        // The classic Windows 10 tooltip class is never a menu, so it
        // needs no particular style — but a foreground one is still left
        // alone.
        assert!(is_tooltip_popup(true, false, false, false));
        assert!(!is_tooltip_popup(true, false, false, true));
    }

    #[test]
    fn tooltip_classes_cover_windows_10_and_11() {
        assert!(is_tooltip_class("Xaml_WindowedPopupClass"));
        assert!(is_tooltip_class("tooltips_class32"));
        // Context menus and the flyout itself are not tooltips.
        assert!(!is_tooltip_class("#32768"));
        assert!(!is_tooltip_class("TopLevelWindowForOverflowXamlIsland"));
        assert!(!is_tooltip_class("NotifyIconOverflowWindow"));
    }

    #[test]
    fn a_visible_flyout_is_adopted_when_the_held_one_is_stale() {
        assert_eq!(flyout_adoption(true, true), FlyoutAdoption::Held);
        assert_eq!(flyout_adoption(true, false), FlyoutAdoption::Held);
        // Opened straight from Explorer, or recreated by it.
        assert_eq!(flyout_adoption(false, true), FlyoutAdoption::Adopt);
        assert_eq!(flyout_adoption(false, false), FlyoutAdoption::None);
    }

    #[test]
    fn tooltip_rechecks_are_bounded_and_spread_out() {
        assert_eq!(tooltip_recheck_delay(0), Some(120));
        assert_eq!(tooltip_recheck_delay(1), Some(180));
        assert_eq!(tooltip_recheck_delay(2), Some(300));
        // No fourth stage: the chain always ends.
        assert_eq!(tooltip_recheck_delay(3), None);
        assert_eq!(tooltip_recheck_delay(usize::MAX), None);
    }

    #[test]
    fn a_refused_move_hides_the_tooltip_instead() {
        assert!(!hide_after_failed_move(true));
        assert!(hide_after_failed_move(false));
    }

    #[test]
    fn a_tooltip_covering_the_flyout_moves_below_it() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        // The flyout hangs under the menu bar; Explorer put the tooltip over
        // the icon it describes, inside the flyout (issue #258).
        let flyout = RECT {
            left: 1600,
            top: 42,
            right: 1840,
            bottom: 242,
        };
        let tooltip = RECT {
            left: 1650,
            top: 120,
            right: 1800,
            bottom: 150,
        };
        assert_eq!(
            tooltip_action(tooltip, flyout, screen, 6),
            TooltipAction::Move {
                left: 1650,
                top: 248,
            }
        );
        // Already below the flyout, as after a move: left alone, so the
        // location change a move raises never moves it again.
        let below = RECT {
            top: 248,
            bottom: 278,
            ..tooltip
        };
        assert_eq!(
            tooltip_action(below, flyout, screen, 6),
            TooltipAction::Leave
        );
        // Clear of the flyout sideways, and a degenerate rect: untouched.
        let beside = RECT {
            left: 1300,
            right: 1450,
            ..tooltip
        };
        assert_eq!(
            tooltip_action(beside, flyout, screen, 6),
            TooltipAction::Leave
        );
        let empty = RECT {
            right: tooltip.left,
            ..tooltip
        };
        assert_eq!(
            tooltip_action(empty, flyout, screen, 6),
            TooltipAction::Leave
        );
    }

    #[test]
    fn a_moved_tooltip_stays_on_its_screen() {
        let screen = RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        // Near the right edge: clamped back inside the screen.
        let flyout = RECT {
            left: 3560,
            top: 42,
            right: 3800,
            bottom: 242,
        };
        let tooltip = RECT {
            left: 3700,
            top: 120,
            right: 3900,
            bottom: 150,
        };
        assert_eq!(
            tooltip_action(tooltip, flyout, screen, 6),
            TooltipAction::Move {
                left: 3840 - 200,
                top: 248,
            }
        );
        // Near the bottom: the gap shrinks before the tooltip leaves the
        // screen, as long as it still clears the flyout.
        let low_flyout = RECT {
            left: 3000,
            top: 820,
            right: 3240,
            bottom: 1040,
        };
        let low_tooltip = RECT {
            left: 3050,
            top: 900,
            right: 3200,
            bottom: 940,
        };
        assert_eq!(
            tooltip_action(low_tooltip, low_flyout, screen, 6),
            TooltipAction::Move {
                left: 3050,
                top: 1080 - 40,
            }
        );
        // No room below at all: hidden rather than left over the icon.
        let tall_flyout = RECT {
            bottom: 1060,
            ..low_flyout
        };
        assert_eq!(
            tooltip_action(low_tooltip, tall_flyout, screen, 6),
            TooltipAction::Hide
        );
    }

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
