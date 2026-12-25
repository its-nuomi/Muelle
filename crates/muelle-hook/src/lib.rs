//! The genie's minimize hook (issue #249): a `WH_CBT` hook procedure that the
//! dock installs on the threads of the app windows it follows while the genie
//! is on.
//!
//! With the genie on, a window's own minimize animation is off, so it
//! vanishes the instant it minimizes, and every other notice of a minimize
//! (`EVENT_SYSTEM_MINIMIZESTART`, the shell hook) comes after that. Until the
//! dock's stand-in shows, the desktop shows: a flash. `HCBT_MINMAX` is the one
//! notice that comes first, inside `ShowWindow` in the minimizing program and
//! before the window is hidden, which is why this runs there.
//!
//! It only asks the dock and waits for its answer, at most
//! [`TIMEOUT_MS`]: the dock puts the stand-in up, waits for it to reach the
//! screen and returns, and only then does Windows hide the window.
//!
//! Windows loads this DLL into the 64-bit programs that own those windows (not
//! into elevated ones); a 32-bit program cannot load it. It must never panic:
//! a panic would end the program it runs in. So it allocates nothing and
//! calls nothing that can fail but Win32, whose errors it ignores.
//!
//! Games must never be sent this DLL (#306), and it cannot see to that itself:
//! an anti-cheat may take the module out while Windows is still loading it,
//! and the game then crashes calling the entry point, before any code here
//! runs. The dock chooses which windows to hook (`muelle::minimize_hook`).

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::WindowsAndMessaging::{
            CallNextHookEx, FindWindowW, GA_ROOT, GetAncestor, GetWindowThreadProcessId,
            HCBT_MINMAX, IsIconic, IsWindowVisible, RegisterWindowMessageW, SMTO_ABORTIFHUNG,
            SMTO_NORMAL, SW_FORCEMINIMIZE, SW_MINIMIZE, SW_SHOWMINIMIZED, SW_SHOWMINNOACTIVE,
            SendMessageTimeoutW,
        },
    },
    core::{PCWSTR, w},
};

/// The dock's control window: `muelle_shell::dock_link::DOCK_WINDOW_CLASS`.
const DOCK_WINDOW_CLASS: PCWSTR = w!("MuelleWindow");
/// The message the dock waits for: `muelle::minimize_hook::MESSAGE`.
const PRE_MINIMIZE: PCWSTR = w!("Muelle.PreMinimize");
/// The longest a minimize waits for the dock. A busy dock gives up the
/// stand-in, never the minimize; a hung one is skipped at once.
const TIMEOUT_MS: u32 = 150;

/// The `WH_CBT` hook procedure.
///
/// # Safety
///
/// Called by Windows as a hook procedure, with the arguments it documents.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn muelle_cbt_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // `lParam`'s low word is the `SW_` command, `wParam` the window.
    if u32::try_from(code) == Ok(HCBT_MINMAX) && minimizes((l.0 & 0xFFFF) as i32) {
        // SAFETY: A window handle from Windows; every call tolerates a stale one.
        unsafe { tell_dock(HWND(w.0 as *mut _)) };
    }
    // SAFETY: Passes the call on unchanged.
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn minimizes(command: i32) -> bool {
    [
        SW_MINIMIZE,
        SW_SHOWMINIMIZED,
        SW_SHOWMINNOACTIVE,
        SW_FORCEMINIMIZE,
    ]
    .iter()
    .any(|minimize| minimize.0 == command)
}

/// Waits while the dock puts up `window`'s stand-in.
unsafe fn tell_dock(window: HWND) {
    // SAFETY: Read-only window queries and one bounded message.
    unsafe {
        // Only an app window on screen can flash.
        if GetAncestor(window, GA_ROOT) != window
            || IsIconic(window).as_bool()
            || !IsWindowVisible(window).as_bool()
        {
            return;
        }
        let Ok(dock) = FindWindowW(DOCK_WINDOW_CLASS, PCWSTR::null()) else {
            return;
        };
        let (mut dock_process, mut process) = (0, 0);
        GetWindowThreadProcessId(dock, Some(&raw mut dock_process));
        GetWindowThreadProcessId(window, Some(&raw mut process));
        // The dock's own windows never fly.
        if dock_process == 0 || dock_process == process {
            return;
        }
        let message = RegisterWindowMessageW(PRE_MINIMIZE);
        if message == 0 {
            return;
        }
        // `SMTO_NORMAL`: the program goes on answering messages sent to it
        // meanwhile, as with any `SendMessage`, so the dock may ask it things.
        let _ = SendMessageTimeoutW(
            dock,
            message,
            WPARAM(window.0 as usize),
            LPARAM(0),
            SMTO_NORMAL | SMTO_ABORTIFHUNG,
            TIMEOUT_MS,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_RESTORE, SW_SHOWNORMAL};

    #[test]
    fn only_minimize_commands_ask_the_dock() {
        assert!(minimizes(SW_MINIMIZE.0));
        assert!(minimizes(SW_SHOWMINNOACTIVE.0));
        assert!(minimizes(SW_FORCEMINIMIZE.0));
        assert!(!minimizes(SW_RESTORE.0));
        assert!(!minimizes(SW_SHOWNORMAL.0));
        assert!(!minimizes(SW_HIDE.0));
    }
}
