//! What the Search page asks of the running search process.

use std::{
    env, fs, io,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use muelle_config::{Hotkey, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
use muelle_shell::search_link;
use serde::Serialize;
use tauri::{Emitter, WebviewWindow};
use webview2_com::{
    AcceleratorKeyPressedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP, COREWEBVIEW2_PHYSICAL_KEY_STATUS,
    },
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB,
};

/// The argument that opens Settings at a section, followed by its name.
pub const SECTION_ARG: &str = "--section";

/// Event emitted to the Settings webview when WebView2 intercepts an
/// accelerator key (such as `Alt+Space`) while recording a Search shortcut.
pub const SHORTCUT_EVENT: &str = "search-shortcut-recorded";

static RECORDING: AtomicBool = AtomicBool::new(false);
/// Virtual key whose immediately following key-up must be swallowed so
/// releasing `Space` or `Alt` after recording does not click the button or
/// open the native system menu.
static SWALLOW_KEYUP: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ShortcutEvent {
    Shortcut { shortcut: String },
    Rejected,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CapturedKey {
    PassThrough,
    PendingModifier,
    Cancel,
    Shortcut(String),
    Rejected,
}

/// Pure classification for a key-down captured by WebView2 while recording.
fn classify_accelerator(vk: u32, modifiers: u32) -> CapturedKey {
    if vk == u32::from(VK_TAB.0) && modifiers & (MOD_ALT | MOD_CONTROL | MOD_WIN) == 0 {
        return CapturedKey::PassThrough;
    }
    if vk == u32::from(VK_ESCAPE.0) {
        return CapturedKey::Cancel;
    }
    if is_modifier_vk(vk) {
        return CapturedKey::PendingModifier;
    }
    match Hotkey::new(modifiers, vk) {
        Some(hotkey) => CapturedKey::Shortcut(hotkey.describe()),
        None => CapturedKey::Rejected,
    }
}

const fn is_modifier_vk(vk: u32) -> bool {
    vk == VK_SHIFT.0 as u32
        || vk == VK_LSHIFT.0 as u32
        || vk == VK_RSHIFT.0 as u32
        || vk == VK_CONTROL.0 as u32
        || vk == VK_LCONTROL.0 as u32
        || vk == VK_RCONTROL.0 as u32
        || vk == VK_MENU.0 as u32
        || vk == VK_LMENU.0 as u32
        || vk == VK_RMENU.0 as u32
        || vk == VK_LWIN.0 as u32
        || vk == VK_RWIN.0 as u32
}

const fn is_alt_vk(vk: u32) -> bool {
    vk == VK_MENU.0 as u32 || vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32
}

fn current_modifiers(menu_key_down: bool) -> u32 {
    let down = |vk: u16| -> bool {
        // SAFETY: Read-only thread key-state query on the UI thread.
        unsafe { GetKeyState(i32::from(vk)) < 0 }
    };
    let mut modifiers = 0;
    if menu_key_down || down(VK_MENU.0) {
        modifiers |= MOD_ALT;
    }
    if down(VK_CONTROL.0) {
        modifiers |= MOD_CONTROL;
    }
    if down(VK_SHIFT.0) {
        modifiers |= MOD_SHIFT;
    }
    if down(VK_LWIN.0) || down(VK_RWIN.0) {
        modifiers |= MOD_WIN;
    }
    modifiers
}

pub fn set_recording(active: bool) {
    RECORDING.store(active, Ordering::SeqCst);
    if active {
        SWALLOW_KEYUP.store(0, Ordering::SeqCst);
    }
}

/// Installs a WebView2 `AcceleratorKeyPressed` handler so OS/browser
/// accelerators like `Alt+Space` (which otherwise open the native window menu
/// and blur the recorder) are captured cleanly while recording a shortcut.
pub fn install_shortcut_capture(window: &WebviewWindow) {
    let emitter = window.clone();
    let _ = window.with_webview(move |webview| {
        let controller = webview.controller();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            let mut vk = 0u32;
            let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
            // SAFETY: Valid COM pointer from WebView2 callback; out pointers are initialized.
            unsafe {
                args.KeyEventKind(&mut kind)?;
                args.VirtualKey(&mut vk)?;
                args.PhysicalKeyStatus(&mut status)?;
            }

            let is_up = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_UP
                || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_UP;
            if is_up {
                if RECORDING.load(Ordering::SeqCst) {
                    // SAFETY: Suppress Alt key-up menu activation while recording.
                    unsafe {
                        args.SetHandled(true)?;
                    }
                    return Ok(());
                }
                let swallowed = SWALLOW_KEYUP.load(Ordering::SeqCst);
                if swallowed != 0 && (vk == swallowed || is_alt_vk(vk)) {
                    if vk == swallowed {
                        SWALLOW_KEYUP.store(0, Ordering::SeqCst);
                    }
                    // SAFETY: Suppress trailing key-up from the just-recorded shortcut.
                    unsafe {
                        args.SetHandled(true)?;
                    }
                }
                return Ok(());
            }

            if !RECORDING.load(Ordering::SeqCst) {
                return Ok(());
            }

            let is_down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
            if !is_down {
                return Ok(());
            }

            let modifiers = current_modifiers(status.IsMenuKeyDown.as_bool());
            match classify_accelerator(vk, modifiers) {
                CapturedKey::PassThrough => {}
                CapturedKey::PendingModifier => {
                    // SAFETY: Prevent bare Alt from entering native menu mode while recording.
                    unsafe {
                        args.SetHandled(true)?;
                    }
                }
                CapturedKey::Cancel => {
                    RECORDING.store(false, Ordering::SeqCst);
                    SWALLOW_KEYUP.store(vk, Ordering::SeqCst);
                    // SAFETY: Mark Escape handled so WebView2 does not forward it further.
                    unsafe {
                        args.SetHandled(true)?;
                    }
                    let _ = emitter.emit(SHORTCUT_EVENT, ShortcutEvent::Cancel);
                }
                CapturedKey::Shortcut(shortcut) => {
                    RECORDING.store(false, Ordering::SeqCst);
                    SWALLOW_KEYUP.store(vk, Ordering::SeqCst);
                    // SAFETY: Prevent WebView2/Windows from executing Alt+Space system menu
                    // or browser accelerators (Ctrl+R, Ctrl+W, F5, etc.).
                    unsafe {
                        args.SetHandled(true)?;
                    }
                    let _ = emitter.emit(SHORTCUT_EVENT, ShortcutEvent::Shortcut { shortcut });
                }
                CapturedKey::Rejected => {
                    // SAFETY: Keep Settings open and show inline validation error instead of
                    // triggering browser/system accelerators like Alt+F4 while recording.
                    unsafe {
                        args.SetHandled(true)?;
                    }
                    let _ = emitter.emit(SHORTCUT_EVENT, ShortcutEvent::Rejected);
                }
            }
            Ok(())
        }));
        let mut token = 0i64;
        // SAFETY: Valid COM controller on the UI thread; lives for the window's lifetime.
        unsafe {
            let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
        }
    });
}

/// The section asked for on a command line, if it is one others open:
/// the search window opens Search, the island's menu opens Island and the
/// phrases' menus, the menu bar or the Dock.
pub fn section_from(args: impl IntoIterator<Item = String>) -> Option<String> {
    args.into_iter()
        .skip_while(|arg| arg != SECTION_ARG)
        .nth(1)
        .filter(|section| matches!(section.as_str(), "search" | "island" | "menubar" | "dock"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchStatus {
    running: bool,
    /// The shortcut in effect, which differs from the one chosen when another
    /// program owns that one. `None` when no shortcut could be claimed.
    hotkey: Option<String>,
    dictionary: bool,
}

#[tauri::command]
pub async fn search_status() -> Result<SearchStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let reply = search_link::send(search_link::STATUS, 0);
        SearchStatus {
            running: reply.is_some(),
            hotkey: reply
                .and_then(search_link::decode_hotkey)
                .map(|hotkey| hotkey.describe()),
            dictionary: search_link::dictionary_installed(),
        }
    })
    .await
    .map_err(|error| error.to_string())
}

/// Releases the search shortcut while a new one is being typed, so that the
/// window receives it; the search process takes it back by itself if this
/// app never asks it to.
#[tauri::command]
pub async fn suspend_search_hotkey(suspend: bool) -> Result<(), String> {
    set_recording(suspend);
    tauri::async_runtime::spawn_blocking(move || {
        // Not running means nothing holds the shortcut.
        let _ = search_link::send(search_link::SUSPEND_HOTKEY, usize::from(suspend));
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn rebuild_search_index() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        search_link::send(search_link::REBUILD_INDEX, 0)
            .map(|_| ())
            .ok_or_else(|| "la búsqueda no está en marcha".to_owned())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn clear_search_history() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        // The running process holds the history in memory, so it clears it.
        if search_link::send(search_link::CLEAR_HISTORY, 0).is_some() {
            return Ok(());
        }
        if search_link::is_running() {
            return Err("la búsqueda no responde".to_owned());
        }
        let history = muelle_config::default_path().with_file_name("search-history.tsv");
        match fs::remove_file(history) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The section this app was started to show.
#[tauri::command]
pub fn initial_section() -> Option<String> {
    section_from(env::args())
}

#[cfg(test)]
mod tests {
    use super::{CapturedKey, classify_accelerator, section_from};
    use muelle_config::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};

    #[test]
    fn only_a_known_section_can_be_asked_for() {
        let args = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        for section in ["search", "island", "menubar", "dock"] {
            assert_eq!(
                section_from(args(&format!("app --section {section}"))).as_deref(),
                Some(section)
            );
        }
        for other in ["app", "app --section", "app --section other", "app search"] {
            assert_eq!(section_from(args(other)), None, "{other}");
        }
    }

    #[test]
    fn accelerator_capture_accepts_alt_space_and_valid_shortcuts_while_rejecting_unsafe_ones() {
        assert_eq!(
            classify_accelerator(0x20, MOD_ALT),
            CapturedKey::Shortcut("Alt+Space".to_owned())
        );
        assert_eq!(
            classify_accelerator(b'R' as u32, MOD_CONTROL),
            CapturedKey::Shortcut("Ctrl+R".to_owned())
        );
        assert_eq!(
            classify_accelerator(b'K' as u32, MOD_CONTROL | MOD_SHIFT),
            CapturedKey::Shortcut("Ctrl+Shift+K".to_owned())
        );
        assert_eq!(
            classify_accelerator(0x7B, MOD_WIN),
            CapturedKey::Shortcut("Win+F12".to_owned())
        );
        // Plain Tab leaves the recorder; Escape cancels; bare modifiers wait.
        assert_eq!(classify_accelerator(0x09, 0), CapturedKey::PassThrough);
        assert_eq!(
            classify_accelerator(0x09, MOD_SHIFT),
            CapturedKey::PassThrough
        );
        assert_eq!(classify_accelerator(0x1B, 0), CapturedKey::Cancel);
        assert_eq!(
            classify_accelerator(0x12, MOD_ALT),
            CapturedKey::PendingModifier
        );
        assert_eq!(
            classify_accelerator(0xA4, MOD_ALT),
            CapturedKey::PendingModifier
        );
        // Alt+F4, Shift-only, and unsupported keys are rejected.
        assert_eq!(classify_accelerator(0x73, MOD_ALT), CapturedKey::Rejected);
        assert_eq!(
            classify_accelerator(b'A' as u32, MOD_SHIFT),
            CapturedKey::Rejected
        );
        assert_eq!(classify_accelerator(0x74, 0), CapturedKey::Rejected);
        assert_eq!(classify_accelerator(0x09, MOD_ALT), CapturedKey::Rejected);
    }
}
