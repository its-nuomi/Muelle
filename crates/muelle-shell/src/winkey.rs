//! Taking Windows-key shortcuts that Windows reserves: a solo tap of the
//! Windows key (for Launchpad or Start on the pointer's display) and `Win+S`
//! (for Muelle's Spotlight search).
//!
//! Windows does not let a program claim these through `RegisterHotKey`, so a
//! low-level keyboard hook watches for them on its own thread.

use std::cell::RefCell;
use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PM_NOREMOVE,
    PeekMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

/// A key no keyboard has. Windows opens Start only for a Windows key released
/// with nothing pressed in between, so this is pressed in between.
const MASK: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
const SEARCH_KEY: u16 = b'S' as u16;

/// Whether the Windows key held down is still on its own, or consumed by `Win+S`.
#[derive(Default)]
struct Tap {
    held: Option<u16>,
    alone: bool,
    swallow_search: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyAction {
    Pass,
    Suppress,
    Search,
    Tap,
}

impl Tap {
    /// A key went down. `repeat` is a key already down, `others` a modifier
    /// held along with it.
    fn press(
        &mut self,
        key: u16,
        repeat: bool,
        others: bool,
        windows_down: bool,
        watch_search: bool,
    ) -> KeyAction {
        if key == SEARCH_KEY && self.swallow_search {
            return KeyAction::Suppress;
        }
        if !is_windows(key) {
            self.alone = false;
            if key == SEARCH_KEY && watch_search && windows_down && !others {
                self.swallow_search = true;
                return KeyAction::Search;
            }
        } else if !repeat {
            // A release can go unseen, as after locking the PC, so a new
            // press starts over.
            self.swallow_search = false;
            self.alone = !others && self.held.is_none_or(|held| held == key);
            self.held = Some(key);
        }
        KeyAction::Pass
    }

    /// Tracks a key release and chooses the action, if any.
    fn release(&mut self, key: u16, watch_tap: bool) -> KeyAction {
        if key == SEARCH_KEY && self.swallow_search {
            self.swallow_search = false;
            return KeyAction::Suppress;
        }
        if self.held != Some(key) {
            return KeyAction::Pass;
        }
        self.held = None;
        if watch_tap && std::mem::take(&mut self.alone) {
            KeyAction::Tap
        } else {
            self.alone = false;
            KeyAction::Pass
        }
    }

    fn cancel_search(&mut self) {
        self.swallow_search = false;
    }

    /// Another hook injected our mask key to consume this Windows-key chord.
    fn mark_masked(&mut self) {
        self.alone = false;
    }
}

fn is_windows(key: u16) -> bool {
    key == VK_LWIN.0 || key == VK_RWIN.0
}

#[derive(Default)]
struct HookState {
    window: isize,
    tap_message: Option<u32>,
    search_message: Option<u32>,
    tap: Tap,
}

thread_local! {
    /// The window, messages to post, and key state. The hook runs on the thread
    /// that set it.
    static STATE: RefCell<HookState> = RefCell::default();
}

fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: Reads the state of one key.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn stroke(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

/// Releases the Windows key in place of the release being held back, with the
/// mask before it. Sending input also lets this process take the foreground.
fn release_masked(key: u16) -> bool {
    let inputs = [
        stroke(MASK, KEYBD_EVENT_FLAGS(0)),
        stroke(MASK, KEYEVENTF_KEYUP),
        stroke(VIRTUAL_KEY(key), KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
    ];
    // SAFETY: A slice of complete inputs and the size of one.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    sent == inputs.len() as u32
}

/// Sends a mask keystroke so releasing the Windows key after `Win+S` does not
/// open Start, and grants this process permission to take the foreground.
fn mask_chord() -> bool {
    let inputs = [
        stroke(MASK, KEYBD_EVENT_FLAGS(0)),
        stroke(MASK, KEYEVENTF_KEYUP),
    ];
    // SAFETY: A slice of complete inputs and the size of one.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent == inputs.len() as u32 {
        true
    } else {
        if sent > 0 {
            let release = [stroke(MASK, KEYEVENTF_KEYUP)];
            // SAFETY: Releases the mask if only its key-down was sent.
            unsafe {
                let _ = SendInput(&release, size_of::<INPUT>() as i32);
            }
        }
        false
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: For this hook, lparam points at the key's details.
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let key = event.vkCode as u16;
        // Windows keys sent by programs keep opening Start (including the dock's
        // Start button). An injected MASK from another hook means the current
        // Windows-key press was already consumed (e.g. `Win+S`), so clear `alone`.
        let sent = event.flags.contains(LLKHF_INJECTED);
        let message = wparam.0 as u32;
        let pressed = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        if sent && key == MASK.0 {
            if pressed {
                STATE.with_borrow_mut(|state| state.tap.mark_masked());
            }
        } else if !(sent && is_windows(key)) {
            let (action, window, target_msg) = STATE.with_borrow_mut(|state| {
                if pressed {
                    let others = [VK_CONTROL, VK_SHIFT, VK_MENU].into_iter().any(down);
                    let windows_down = down(VK_LWIN) || down(VK_RWIN);
                    let action = state.tap.press(
                        key,
                        down(VIRTUAL_KEY(key)),
                        others,
                        windows_down,
                        state.search_message.is_some(),
                    );
                    (action, state.window, state.search_message)
                } else {
                    let action = state.tap.release(key, state.tap_message.is_some());
                    (action, state.window, state.tap_message)
                }
            });
            match action {
                KeyAction::Search => {
                    if let Some(msg) = target_msg
                        && mask_chord()
                    {
                        // SAFETY: Posting to the watching window, which may be gone.
                        let posted = unsafe {
                            PostMessageW(Some(HWND(window as *mut _)), msg, WPARAM(0), LPARAM(0))
                        };
                        if posted.is_ok() {
                            return LRESULT(1);
                        }
                    }
                    STATE.with_borrow_mut(|state| state.tap.cancel_search());
                }
                KeyAction::Tap => {
                    if let Some(msg) = target_msg
                        && release_masked(key)
                    {
                        // SAFETY: Posting to the watching window, which may be gone.
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(window as *mut _)),
                                msg,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        return LRESULT(1);
                    }
                }
                KeyAction::Suppress => return LRESULT(1),
                KeyAction::Pass => {}
            }
        }
    }
    // SAFETY: Passing the event on as it came.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The hook, on a thread of its own so that nothing the window does can delay
/// typing. Dropping it gives the key back to Windows.
pub struct WinKey {
    thread: u32,
    join: Option<JoinHandle<()>>,
    tap_message: Option<u32>,
    search_message: Option<u32>,
}

impl WinKey {
    /// Posts `tap_message` to `window` for each solo Windows-key tap.
    pub fn watch(window: HWND, tap_message: u32) -> Option<Self> {
        Self::watch_with_search(window, Some(tap_message), None)
    }

    /// Watches solo Windows-key taps (`tap_message`) and/or `Win+S`
    /// (`search_message`) on one low-level keyboard hook thread.
    pub fn watch_with_search(
        window: HWND,
        tap_message: Option<u32>,
        search_message: Option<u32>,
    ) -> Option<Self> {
        if tap_message.is_none() && search_message.is_none() {
            return None;
        }
        let window = window.0 as isize;
        let (ready, started) = mpsc::channel();
        let join = std::thread::spawn(move || {
            let mut message = MSG::default();
            STATE.with_borrow_mut(|state| {
                state.window = window;
                state.tap_message = tap_message;
                state.search_message = search_message;
            });
            // SAFETY: The queue is made before the thread's id is given out,
            // and the hook is removed by the thread that set it.
            unsafe {
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let Ok(set) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else {
                    return;
                };
                let _ = ready.send(GetCurrentThreadId());
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
                let _ = UnhookWindowsHookEx(set);
            }
        });
        Some(Self {
            thread: started.recv().ok()?,
            join: Some(join),
            tap_message,
            search_message,
        })
    }

    #[must_use]
    pub fn watches(&self, tap_message: Option<u32>, search_message: Option<u32>) -> bool {
        self.tap_message == tap_message && self.search_message == search_message
    }
}

impl Drop for WinKey {
    fn drop(&mut self) {
        // SAFETY: Ends the message loop of our own thread.
        let asked = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if asked.is_ok()
            && let Some(join) = self.join.take()
        {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: u16 = VK_LWIN.0;
    const D: u16 = 0x44;

    #[test]
    fn only_a_tap_of_the_windows_key_alone_counts() {
        let mut tap = Tap::default();
        tap.press(WIN, false, false, false, false);
        tap.press(WIN, true, false, false, false);
        assert_eq!(tap.release(WIN, true), KeyAction::Tap);
        // A combination, and the release of its other key first.
        tap.press(WIN, false, false, false, false);
        tap.press(D, false, false, false, false);
        assert_eq!(tap.release(D, true), KeyAction::Pass);
        assert_eq!(tap.release(WIN, true), KeyAction::Pass);
        // Control held before it.
        tap.press(WIN, false, true, false, false);
        assert_eq!(tap.release(WIN, true), KeyAction::Pass);
        // Both Windows keys.
        tap.press(WIN, false, false, false, false);
        tap.press(VK_RWIN.0, false, false, false, false);
        assert_eq!(tap.release(VK_RWIN.0, true), KeyAction::Pass);
    }

    #[test]
    fn a_release_never_seen_does_not_spoil_the_next_tap() {
        let mut tap = Tap::default();
        tap.press(WIN, false, false, false, false);
        tap.press(0x4C, false, false, false, false);
        tap.press(WIN, false, false, false, false);
        assert_eq!(tap.release(WIN, true), KeyAction::Tap);
    }

    #[test]
    fn windows_search_chord_is_suppressed_until_the_key_is_released() {
        let mut tap = Tap::default();
        tap.press(WIN, false, false, true, true);
        assert_eq!(
            tap.press(SEARCH_KEY, false, false, true, true),
            KeyAction::Search
        );
        assert_eq!(
            tap.press(SEARCH_KEY, true, false, true, true),
            KeyAction::Suppress
        );
        assert_eq!(tap.release(SEARCH_KEY, true), KeyAction::Suppress);
        assert_eq!(tap.release(WIN, true), KeyAction::Pass);
    }

    #[test]
    fn modified_windows_search_chords_are_not_intercepted() {
        let mut tap = Tap::default();
        tap.press(WIN, false, true, true, true);
        assert_eq!(
            tap.press(SEARCH_KEY, false, true, true, true),
            KeyAction::Pass
        );
        assert_eq!(tap.release(SEARCH_KEY, true), KeyAction::Pass);
        assert_eq!(tap.release(WIN, true), KeyAction::Pass);
    }

    #[test]
    fn windows_search_is_not_intercepted_without_the_spotlight_shortcut() {
        let mut tap = Tap::default();
        tap.press(WIN, false, false, true, false);
        assert_eq!(
            tap.press(SEARCH_KEY, false, false, true, false),
            KeyAction::Pass
        );
        assert_eq!(tap.release(SEARCH_KEY, true), KeyAction::Pass);
        assert_eq!(tap.release(WIN, true), KeyAction::Pass);
    }

    #[test]
    fn injected_mask_cancels_pending_tap_in_sibling_hooks() {
        let mut tap = Tap::default();
        tap.press(WIN, false, false, true, false);
        tap.mark_masked();
        assert_eq!(tap.release(WIN, true), KeyAction::Pass);
    }
}
