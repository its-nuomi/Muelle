//! Installed keyboard layouts and a nonblocking change request to the window
//! the user was typing in before opening Muelle's menu.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::{
    Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, ERROR_INVALID_WINDOW_HANDLE, HWND, LPARAM, WPARAM},
        Globalization::{GetLocaleInfoW, LOCALE_SLOCALIZEDDISPLAYNAME},
        System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        UI::{
            Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL},
            WindowsAndMessaging::{
                GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
                IsWindow, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
            },
        },
    },
    core::{HSTRING, Result, w},
};

#[derive(Clone, Copy)]
pub struct Context {
    window: isize,
    target: isize,
    thread: u32,
    pub layout: isize,
}

pub struct Layout {
    pub handle: isize,
    pub name: String,
}

/// The last window in front that was not the taskbar or Muelle itself.
static LAST_TYPING: AtomicIsize = AtomicIsize::new(0);

/// Taskbar and Muelle windows take the foreground for a click but are not
/// where the user types; their IME is usually off. Reading them would flip
/// the indicator to "A" on every click, so they stand for the last window
/// the user typed in, while it still exists.
fn typing_window(front: HWND) -> HWND {
    if front.is_invalid() || !is_shell_window(front) {
        LAST_TYPING.store(front.0 as isize, Ordering::Relaxed);
        return front;
    }
    let last = HWND(LAST_TYPING.load(Ordering::Relaxed) as *mut _);
    // SAFETY: Read-only validity check of a stored handle.
    if !last.is_invalid() && unsafe { IsWindow(Some(last)) }.as_bool() {
        last
    } else {
        front
    }
}

fn is_shell_window(window: HWND) -> bool {
    use windows::Win32::{
        System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::GetClassNameW,
    };
    let mut process = 0;
    let mut class = [0u16; 64];
    // SAFETY: Read-only queries; `class` is a valid buffer.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        if process == GetCurrentProcessId() {
            return true;
        }
        let len = usize::try_from(GetClassNameW(window, &mut class)).unwrap_or(0);
        matches!(
            String::from_utf16_lossy(&class[..len.min(class.len())]).as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow"
        ) && crate::taskbar::is_explorer_window(window)
    }
}

/// Keys go only to `window`. If the taskbar or Muelle took the foreground
/// for the click that chose the mode, `window` gets it back first; any
/// other window in front means the user moved on, and nothing is sent.
fn bring_back(window: isize) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    // SAFETY: Foreground queries; SetForegroundWindow is allowed only while
    // the foreground is the taskbar or our own window.
    unsafe {
        let front = GetForegroundWindow();
        if front.0 as isize == window {
            return Ok(());
        }
        if !is_shell_window(front)
            || !SetForegroundWindow(HWND(window as *mut _)).as_bool()
            || GetForegroundWindow().0 as isize != window
        {
            return Err(ERROR_INVALID_WINDOW_HANDLE.into());
        }
    }
    Ok(())
}

impl Context {
    #[must_use]
    pub fn current() -> Option<Self> {
        // SAFETY: Read-only queries. A missing focus window falls back to the
        // foreground window; the request validates it again before posting.
        unsafe {
            let window = typing_window(GetForegroundWindow());
            if window.is_invalid() {
                return None;
            }
            let thread = GetWindowThreadProcessId(window, None);
            if thread == 0 {
                return None;
            }
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            let target =
                if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
                    info.hwndFocus
                } else {
                    window
                };
            let thread = GetWindowThreadProcessId(target, None);
            if thread == 0 {
                return None;
            }
            Some(Self {
                window: window.0 as isize,
                target: target.0 as isize,
                thread,
                layout: GetKeyboardLayout(thread).0 as isize,
            })
        }
    }

    /// Does not activate a layout in Muelle's thread or synthesize keyboard
    /// shortcuts. The receiving application remains in control of its input.
    pub fn request(self, layout: isize) -> Result<()> {
        let window = HWND(self.window as *mut _);
        let target = HWND(self.target as *mut _);
        // SAFETY: Scalar handles are revalidated because the menu can outlive
        // its original application. UIPI refusals are returned to the caller.
        unsafe {
            if !IsWindow(Some(window)).as_bool()
                || !IsWindow(Some(target)).as_bool()
                || GetWindowThreadProcessId(target, None) != self.thread
            {
                return Err(ERROR_INVALID_WINDOW_HANDLE.into());
            }
            if !handles().contains(&layout) {
                return Err(ERROR_INVALID_PARAMETER.into());
            }
            PostMessageW(
                Some(target),
                WM_INPUTLANGCHANGEREQUEST,
                WPARAM(0),
                LPARAM(layout),
            )
        }
    }
}

/// Input mode of the IME on the captured target: direct (Latin) input in
/// half or full width, native script, or Japanese katakana in full or half
/// width. The menu offers native, katakana and direct; the menu bar shows
/// all five.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImeMode {
    Direct,
    WideDirect,
    Native,
    Katakana,
    HalfKatakana,
}

impl ImeMode {
    /// The menu choice a mode belongs to: width is not a separate choice.
    #[must_use]
    pub fn choice(self) -> Self {
        match self {
            Self::Direct | Self::WideDirect => Self::Direct,
            Self::Native => Self::Native,
            Self::Katakana | Self::HalfKatakana => Self::Katakana,
        }
    }
}

// IMM conversion-mode bits and WM_IME_CONTROL subcommands (imm.h).
const IME_CMODE_NATIVE: u32 = 0x1;
const IME_CMODE_KATAKANA: u32 = 0x2;
const IME_CMODE_FULLSHAPE: u32 = 0x8;
const IMC_GETCONVERSIONMODE: usize = 0x1;
const IMC_SETCONVERSIONMODE: usize = 0x2;
const IMC_GETOPENSTATUS: usize = 0x5;
const IMC_SETOPENSTATUS: usize = 0x6;
const WM_IME_CONTROL: u32 = 0x283;
/// The IME window lives in the target's thread; a hung target must not
/// stall the menu bar.
const IME_TIMEOUT_MS: u32 = 100;
const VK_HANGUL: u16 = 0x15;
const VK_KANJI: u16 = 0x19;
// Japanese keyboard mode keys (VK_DBE_*): what the IME does on its own keys.
const VK_DBE_KATAKANA: u16 = 0xF1;
const VK_DBE_HIRAGANA: u16 = 0xF2;
/// Up to 150 ms for the target to apply a toggle key, on an explicit click.
const IME_SETTLE_TRIES: u32 = 5;
const IME_SETTLE_MS: u64 = 30;
/// Up to 300 ms for the target to apply a requested layout.
const LAYOUT_SETTLE_TRIES: u32 = 10;

const LANG_CHINESE: u16 = 0x04;
const LANG_JAPANESE: u16 = 0x11;
const LANG_KOREAN: u16 = 0x12;

fn ime_mode_from(open: bool, conversion: u32) -> ImeMode {
    let wide = conversion & IME_CMODE_FULLSHAPE != 0;
    if !open {
        ImeMode::Direct
    } else if conversion & IME_CMODE_NATIVE == 0 {
        if wide {
            ImeMode::WideDirect
        } else {
            ImeMode::Direct
        }
    } else if conversion & IME_CMODE_KATAKANA == 0 {
        ImeMode::Native
    } else if wide {
        ImeMode::Katakana
    } else {
        ImeMode::HalfKatakana
    }
}

/// Short mode label for languages whose IME has a direct/native toggle.
/// Other languages have no IME mode to show.
#[must_use]
pub fn ime_glyph(layout: isize, mode: ImeMode) -> Option<&'static str> {
    let primary = (layout as u32 & 0x3FF) as u16;
    Some(match (primary, mode) {
        (LANG_KOREAN | LANG_JAPANESE | LANG_CHINESE, ImeMode::Direct) => "A",
        (LANG_KOREAN | LANG_JAPANESE | LANG_CHINESE, ImeMode::WideDirect) => "Ａ",
        (LANG_KOREAN, _) => "한",
        (LANG_JAPANESE, ImeMode::Native) => "あ",
        (LANG_JAPANESE, ImeMode::Katakana) => "カ",
        (LANG_JAPANESE, ImeMode::HalfKatakana) => "ｶ",
        (LANG_CHINESE, _) => "中",
        _ => return None,
    })
}

impl Context {
    fn ime_window(self) -> Option<windows::Win32::Foundation::HWND> {
        use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
        let target = HWND(self.target as *mut _);
        // SAFETY: Read-only lookup of the target thread's default IME window.
        unsafe {
            if !IsWindow(Some(target)).as_bool()
                || GetWindowThreadProcessId(target, None) != self.thread
            {
                return None;
            }
            let ime = ImmGetDefaultIMEWnd(target);
            (!ime.is_invalid()).then_some(ime)
        }
    }

    fn ime_control(
        ime: windows::Win32::Foundation::HWND,
        command: usize,
        value: isize,
    ) -> Option<usize> {
        use windows::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW};
        let mut result = 0usize;
        // SAFETY: A bounded, abortable send to the IME window; no pointers
        // cross the process boundary.
        let sent = unsafe {
            SendMessageTimeoutW(
                ime,
                WM_IME_CONTROL,
                WPARAM(command),
                LPARAM(value),
                SMTO_ABORTIFHUNG,
                IME_TIMEOUT_MS,
                Some(&mut result),
            )
        };
        (sent.0 != 0).then_some(result)
    }

    /// `None` when the layout has no IME or the target does not answer.
    #[must_use]
    pub fn ime_mode(self) -> Option<ImeMode> {
        ime_glyph(self.layout, ImeMode::Direct)?;
        let ime = self.ime_window()?;
        let open = Self::ime_control(ime, IMC_GETOPENSTATUS, 0)? != 0;
        let conversion = Self::ime_control(ime, IMC_GETCONVERSIONMODE, 0)? as u32;
        Some(ime_mode_from(open, conversion))
    }

    /// Puts the target's IME in direct, native or (Japanese) katakana
    /// input. Korean and Japanese IMEs (TSF) report a mode set through
    /// `WM_IME_CONTROL` but keep typing in the old one, so they get their own
    /// keys, exactly as if pressed: Hangul for Korean; Kanji (on/off),
    /// Hiragana and Katakana for Japanese. Nothing else is typed. Only sent
    /// while the captured window is still in front, so it cannot reach
    /// another app. Width is left as the user last set it.
    pub fn set_ime(self, want: ImeMode) -> Result<()> {
        let invalid = || windows::core::Error::from(ERROR_INVALID_WINDOW_HANDLE);
        let want = want.choice();
        let current = self.ime_mode().ok_or_else(invalid)?;
        if current.choice() == want {
            return Ok(());
        }
        // Direct input can also be an open IME in alphanumeric mode: the
        // Kanji key would close it rather than open it.
        let closed = current == ImeMode::Direct
            && self
                .ime_window()
                .and_then(|ime| Self::ime_control(ime, IMC_GETOPENSTATUS, 0))
                .is_some_and(|open| open == 0);
        let keys: &[u16] = match ((self.layout as u32 & 0x3FF) as u16, want) {
            (LANG_KOREAN, ImeMode::Katakana) => return Err(ERROR_INVALID_PARAMETER.into()),
            (LANG_KOREAN, _) => &[VK_HANGUL],
            (LANG_JAPANESE, ImeMode::Direct) => &[VK_KANJI],
            (LANG_JAPANESE, ImeMode::Native) if closed => &[VK_KANJI, VK_DBE_HIRAGANA],
            (LANG_JAPANESE, ImeMode::Native) => &[VK_DBE_HIRAGANA],
            (LANG_JAPANESE, _) if closed => &[VK_KANJI, VK_DBE_KATAKANA],
            (LANG_JAPANESE, _) => &[VK_DBE_KATAKANA],
            (_, ImeMode::Katakana) => return Err(ERROR_INVALID_PARAMETER.into()),
            _ => return self.set_ime_by_message(want),
        };
        for &key in keys {
            let before = self.ime_mode();
            self.press(key)?;
            // The key is handled asynchronously by the target; wait briefly
            // so the next key and the menu bar see the new mode.
            for _ in 0..IME_SETTLE_TRIES {
                std::thread::sleep(std::time::Duration::from_millis(IME_SETTLE_MS));
                if self.ime_mode() != before {
                    break;
                }
            }
        }
        Ok(())
    }

    fn press(self, key: u16) -> Result<()> {
        bring_back(self.window)?;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
        };
        // SAFETY: Foreground check, then one key press and release built
        // from plain values.
        unsafe {
            let press = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(key),
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            let inputs = [press(Default::default()), press(KEYEVENTF_KEYUP)];
            if SendInput(&inputs, size_of::<INPUT>() as i32) != 2 {
                return Err(windows::core::Error::from_thread());
            }
        }
        Ok(())
    }

    /// Switches to `layout` and then, for an IME layout, to `mode`: one
    /// "language: mode" choice in the menu. The layout change is posted to
    /// the target and applied asynchronously, so the mode waits for it.
    pub fn choose(self, layout: isize, mode: Option<ImeMode>) -> Result<()> {
        let mut context = self;
        if layout != self.layout {
            self.request(layout)?;
            for _ in 0..LAYOUT_SETTLE_TRIES {
                std::thread::sleep(std::time::Duration::from_millis(IME_SETTLE_MS));
                // SAFETY: Read-only query of the captured thread's layout.
                context.layout = unsafe { GetKeyboardLayout(self.thread).0 as isize };
                if context.layout == layout {
                    break;
                }
            }
            if context.layout != layout {
                return Err(ERROR_INVALID_WINDOW_HANDLE.into());
            }
        }
        match mode {
            Some(mode) => context.set_ime(mode),
            None => Ok(()),
        }
    }

    /// Chinese IMEs: the documented IMM messages (not yet verified against
    /// every Chinese TSF IME).
    fn set_ime_by_message(self, want: ImeMode) -> Result<()> {
        let invalid = || windows::core::Error::from(ERROR_INVALID_WINDOW_HANDLE);
        let ime = self.ime_window().ok_or_else(invalid)?;
        let open = Self::ime_control(ime, IMC_GETOPENSTATUS, 0).ok_or_else(invalid)? != 0;
        let conversion =
            Self::ime_control(ime, IMC_GETCONVERSIONMODE, 0).ok_or_else(invalid)? as u32;
        let next = if want == ImeMode::Direct {
            conversion & !IME_CMODE_NATIVE
        } else {
            if !open {
                Self::ime_control(ime, IMC_SETOPENSTATUS, 1).ok_or_else(invalid)?;
            }
            conversion | IME_CMODE_NATIVE
        };
        Self::ime_control(ime, IMC_SETCONVERSIONMODE, next as isize).ok_or_else(invalid)?;
        Ok(())
    }
}

fn handles() -> Vec<isize> {
    // SAFETY: Windows writes at most the allocated number of layout handles.
    unsafe {
        let count = GetKeyboardLayoutList(None).max(0) as usize;
        let mut layouts = vec![HKL::default(); count];
        let read = GetKeyboardLayoutList(Some(&mut layouts)).max(0) as usize;
        layouts.truncate(read);
        layouts
            .into_iter()
            .map(|layout| layout.0 as isize)
            .collect()
    }
}

#[must_use]
pub fn layouts(fallback: &str) -> Vec<Layout> {
    handles()
        .into_iter()
        .enumerate()
        .map(|(index, handle)| {
            let name = layout_name(handle)
                .or_else(|| locale_name(handle))
                .unwrap_or_else(|| format!("{fallback} {}", index + 1));
            Layout { handle, name }
        })
        .collect()
}

fn registry_text(key: &str, value: &str) -> Option<String> {
    let path = HSTRING::from(format!(
        r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{key}"
    ));
    let value = HSTRING::from(value);
    let mut buffer = [0u16; 512];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: Read-only registry query into a bounded UTF-16 buffer.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &path,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..end]);
    (!text.is_empty()).then_some(text)
}

fn direct_key(handle: isize) -> Option<String> {
    let raw = handle as u32;
    let device = raw >> 16;
    if device & 0xF000 == 0xF000 {
        return None;
    }
    Some(format!(
        "{:08X}",
        if device == raw & 0xFFFF {
            raw & 0xFFFF
        } else {
            raw
        }
    ))
}

fn layout_name(handle: isize) -> Option<String> {
    if let Some(key) = direct_key(handle) {
        return display_name(&key);
    }
    use windows::{
        Win32::System::Registry::{HKEY, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW},
        core::PWSTR,
    };
    let mut key = HKEY::default();
    // Device identifiers Fxxx refer to a registry "Layout Id", not a KLID.
    // Enumerate only when such a variant is present, and only when opening
    // the menu. No registry work runs on mouse moves or the menu bar clock.
    unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts"),
            None,
            KEY_READ,
            &mut key,
        )
        .ok()
        .ok()?;
        let result = (|| {
            for index in 0..1024 {
                let mut name = [0u16; 32];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(
                    key,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
                .is_err()
                {
                    break;
                }
                let name = String::from_utf16_lossy(&name[..len as usize]);
                let id = u32::from_str_radix(&name, 16).ok();
                if id.is_none_or(|id| id & 0xFFFF != handle as u32 & 0xFFFF) {
                    continue;
                }
                let variant = registry_text(&name, "Layout Id")
                    .and_then(|id| u32::from_str_radix(&id, 16).ok());
                if variant == Some((handle as u32 >> 16) & 0xFFF) {
                    return display_name(&name);
                }
            }
            None
        })();
        let _ = RegCloseKey(key);
        result
    }
}

fn display_name(key: &str) -> Option<String> {
    if let Some(resource) = registry_text(key, "Layout Display Name") {
        let mut name = [0u16; 512];
        // SAFETY: Resolves a Windows MUI resource into a bounded buffer.
        if unsafe {
            windows::Win32::UI::Shell::SHLoadIndirectString(
                &HSTRING::from(resource),
                &mut name,
                None,
            )
        }
        .is_ok()
        {
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            if end > 0 {
                return Some(String::from_utf16_lossy(&name[..end]));
            }
        }
    }
    registry_text(key, "Layout Text")
}

fn locale_name(handle: isize) -> Option<String> {
    let mut name = [0u16; 256];
    // SAFETY: Read-only locale query into a live UTF-16 buffer.
    let len = unsafe {
        GetLocaleInfoW(
            handle as u32 & 0xFFFF,
            LOCALE_SLOCALIZEDDISPLAYNAME,
            Some(&mut name),
        )
    };
    (len > 1).then(|| String::from_utf16_lossy(&name[..len as usize - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_handles_are_not_registry_identifiers() {
        assert_eq!(direct_key(0x04090409), Some("00000409".into()));
        assert_eq!(direct_key(0x080A080A), Some("0000080A".into()));
        assert_eq!(direct_key(0xE0010411), Some("E0010411".into()));
        assert_eq!(direct_key(0xF0020409), None);
    }

    #[test]
    fn ime_mode_follows_open_status_and_conversion_bits() {
        assert_eq!(ime_mode_from(false, IME_CMODE_NATIVE), ImeMode::Direct);
        assert_eq!(ime_mode_from(true, 0), ImeMode::Direct);
        assert_eq!(ime_mode_from(true, IME_CMODE_NATIVE), ImeMode::Native);
        assert_eq!(
            ime_mode_from(true, IME_CMODE_FULLSHAPE),
            ImeMode::WideDirect
        );
        assert_eq!(
            ime_mode_from(
                true,
                IME_CMODE_NATIVE | IME_CMODE_KATAKANA | IME_CMODE_FULLSHAPE
            ),
            ImeMode::Katakana
        );
        assert_eq!(
            ime_mode_from(true, IME_CMODE_NATIVE | IME_CMODE_KATAKANA),
            ImeMode::HalfKatakana
        );
        assert_eq!(ImeMode::WideDirect.choice(), ImeMode::Direct);
        assert_eq!(ImeMode::HalfKatakana.choice(), ImeMode::Katakana);
    }

    #[test]
    fn only_cjk_layouts_have_an_ime_glyph() {
        assert_eq!(ime_glyph(0x04120412, ImeMode::Native), Some("한"));
        assert_eq!(ime_glyph(0x04120412, ImeMode::Direct), Some("A"));
        assert_eq!(ime_glyph(0x04110411, ImeMode::Native), Some("あ"));
        assert_eq!(ime_glyph(0x04110411, ImeMode::Katakana), Some("カ"));
        assert_eq!(ime_glyph(0x04110411, ImeMode::HalfKatakana), Some("ｶ"));
        assert_eq!(ime_glyph(0x04110411, ImeMode::WideDirect), Some("Ａ"));
        assert_eq!(ime_glyph(0x08040804, ImeMode::Native), Some("中"));
        assert_eq!(ime_glyph(0x04040404, ImeMode::Direct), Some("A"));
        assert_eq!(ime_glyph(0x04090409, ImeMode::Native), None);
        assert_eq!(ime_glyph(0x0C0A0C0A, ImeMode::Direct), None);
    }

    #[test]
    fn a_closed_input_target_has_no_ime_mode() {
        let context = Context {
            window: 0,
            target: 0,
            thread: 0,
            layout: 0x04120412,
        };
        assert_eq!(context.ime_mode(), None);
        assert!(context.set_ime(ImeMode::Native).is_err());
    }

    #[test]
    fn installed_layouts_have_names_and_preserve_all_handles() {
        let expected = handles();
        assert!(!expected.is_empty());
        let layouts = layouts("Keyboard");
        assert_eq!(
            layouts
                .iter()
                .map(|layout| layout.handle)
                .collect::<Vec<_>>(),
            expected
        );
        assert!(layouts.iter().all(|layout| !layout.name.is_empty()));
    }

    #[test]
    fn a_closed_input_target_cannot_receive_a_layout_request() {
        let context = Context {
            window: 0,
            target: 0,
            thread: 0,
            layout: 0,
        };
        assert!(context.request(0).is_err());
    }

    #[test]
    fn layout_change_is_posted_to_the_captured_target_only() -> Result<()> {
        use windows::Win32::{
            System::Threading::GetCurrentThreadId,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WS_POPUP,
            },
        };
        // A hidden test-owned window: no foreground or keyboard is changed.
        unsafe {
            let window = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("Muelle keyboard test"),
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
            let layout = GetKeyboardLayout(0).0 as isize;
            let context = Context {
                window: window.0 as isize,
                target: window.0 as isize,
                thread: GetCurrentThreadId(),
                layout,
            };
            let result = context.request(layout);
            let mut msg = MSG::default();
            let received = PeekMessageW(
                &mut msg,
                Some(window),
                WM_INPUTLANGCHANGEREQUEST,
                WM_INPUTLANGCHANGEREQUEST,
                PM_REMOVE,
            )
            .as_bool();
            let _ = DestroyWindow(window);
            result?;
            assert!(received);
            assert_eq!(msg.lParam.0, layout);
            assert_eq!(GetKeyboardLayout(0).0 as isize, layout);
            Ok(())
        }
    }
}
