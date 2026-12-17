//! Claiming the global keyboard shortcut.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};

use muelle_config::{Hotkey, MOD_ALT, MOD_CONTROL, MOD_SHIFT, SearchConfig};

const ID: i32 = 1;

pub fn unregister(window: HWND) {
    unsafe {
        let _ = UnregisterHotKey(Some(window), ID);
    }
}

/// The search window's shortcut, while the search window is on: with
/// Launchpad alone, the key is left to other programs.
pub fn claim(window: HWND, config: &SearchConfig) -> Option<Hotkey> {
    if config.spotlight() {
        let wanted = config.shortcut();
        if wanted == Hotkey::WINDOWS_SEARCH {
            unregister(window);
            None
        } else {
            register(window, wanted)
        }
    } else {
        unregister(window);
        None
    }
}

/// Registers `wanted`, or a fallback if another program owns it, replacing any
/// earlier registration. Returns the shortcut now in effect.
pub fn register(window: HWND, wanted: Hotkey) -> Option<Hotkey> {
    unregister(window);
    if register_one(window, wanted) {
        return Some(wanted);
    }
    fallback(window)
}

pub fn fallback(window: HWND) -> Option<Hotkey> {
    let space = |modifiers| Hotkey {
        modifiers,
        key: 0x20,
    };
    [
        space(MOD_CONTROL | MOD_ALT),
        space(MOD_CONTROL | MOD_SHIFT),
        space(MOD_ALT | MOD_SHIFT),
    ]
    .into_iter()
    .find(|hotkey| register_one(window, *hotkey))
}

fn register_one(window: HWND, hotkey: Hotkey) -> bool {
    let modifiers = HOT_KEY_MODIFIERS(hotkey.modifiers) | MOD_NOREPEAT;
    unsafe { RegisterHotKey(Some(window), ID, modifiers, hotkey.key).is_ok() }
}
