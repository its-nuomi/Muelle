//! Keyboard ownership lasts only for an explicitly opened music popup.
//! Ordinary window messages, no global shortcuts or keyboard interception.

use super::{Gfx, Island, MediaControl, MenuBar};
use anyhow::Result;
use muelle_search::input::{Edit, edit_key};
use muelle_shell::launcher::{self, PanelFocus};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, SetFocus, VIRTUAL_KEY},
        WindowsAndMessaging::{
            GetForegroundWindow, GetShellWindow, IsIconic, IsWindow, IsWindowVisible,
            SetForegroundWindow,
        },
    },
};

pub(crate) struct MusicKeyboard {
    owner: HWND,
    previous: HWND,
    /// Set when a Windows panel was in front: it closes first.
    panel: Option<PanelFocus>,
}

impl MusicKeyboard {
    pub(crate) fn acquire(owner: HWND) -> Option<Self> {
        // SetForegroundWindow is allowed after the user's explicit click.
        // WS_EX_NOACTIVATE continues protecting other bar/popup interactions.
        unsafe {
            let previous = GetForegroundWindow();
            let _ = SetForegroundWindow(owner);
            if GetForegroundWindow() != owner {
                // Windows focuses the window itself once it is in front.
                let panel = launcher::take_focus_from_panel(owner.0 as isize)?;
                return Some(Self {
                    owner,
                    // The closed panel must not get the focus back.
                    previous: HWND::default(),
                    panel: Some(panel),
                });
            }
            let _ = SetFocus(Some(owner));
            Some(Self {
                owner,
                previous,
                panel: None,
            })
        }
    }
    /// Whether a Windows panel is still closing to give up the focus.
    pub(crate) fn waiting(&self) -> bool {
        self.panel.as_ref().is_some_and(PanelFocus::waiting)
    }
    pub(crate) fn owns_focus(&self) -> bool {
        unsafe { GetForegroundWindow() == self.owner }
    }
}

impl Drop for MusicKeyboard {
    fn drop(&mut self) {
        // Closing by Escape restores the former app; clicking/Alt-Tabbing to
        // another window must never activate an unrelated app over it.
        unsafe {
            if self.owns_focus() {
                let previous = self
                    .panel
                    .as_ref()
                    .and_then(PanelFocus::previous)
                    .map_or(self.previous, |window| HWND(window as *mut _));
                let target = if previous != self.owner
                    && IsWindow(Some(previous)).as_bool()
                    && IsWindowVisible(previous).as_bool()
                    && !IsIconic(previous).as_bool()
                {
                    previous
                } else {
                    GetShellWindow()
                };
                // A previous window may have closed/minimized while the popup
                // was open. Do not leave the persistent bar holding keyboard input.
                let _ = SetForegroundWindow(target);
            }
        }
    }
}

fn space_action(key: u16, repeated: bool, modified: bool) -> bool {
    key == 0x20 && !repeated && !modified
}

impl MenuBar {
    fn music_shown(&self) -> bool {
        self.panel == Some(Island::Music)
            && self.visible
            && (!self.auto_hide || self.revealed)
            && self.panel_span.width() > 0.0
    }

    pub(super) fn focus_music(&mut self) {
        if self.music_shown()
            && !self
                .keyboard
                .as_ref()
                .is_some_and(|keyboard| keyboard.owns_focus() || keyboard.waiting())
        {
            // Dropped first: a stale one would give the new focus away.
            self.keyboard = None;
            self.keyboard = MusicKeyboard::acquire(self.hwnd);
        }
    }

    pub(super) fn release_music_if_hidden(&mut self) {
        if !self.music_shown() {
            self.keyboard = None;
        }
    }

    pub fn music_focus_lost(&mut self, gfx: &Gfx) -> Result<()> {
        if self
            .keyboard
            .as_ref()
            .is_some_and(|keyboard| !keyboard.owns_focus())
        {
            self.dismiss_island(gfx)?;
        }
        Ok(())
    }

    pub fn music_key(&mut self, gfx: &Gfx, key: u16, repeated: bool) -> Result<()> {
        if !self.music_shown()
            || !self
                .keyboard
                .as_ref()
                .is_some_and(MusicKeyboard::owns_focus)
        {
            return Ok(());
        }
        if key == 0x1b {
            if self.library_open && !self.library_search.is_empty() {
                self.library_search.clear();
                self.library_scroll = 0.0;
                self.library_selected = None;
                return self.refresh(gfx);
            }
            if self.library_open {
                self.library_open = false;
                self.library_search_focused = false;
                self.library_selected = None;
                self.library_scroll = 0.0;
                return self.refresh(gfx);
            }
            return self.dismiss_island(gfx);
        }
        if self.library_open {
            if key == 0x26 || key == 0x28 {
                let query = self.library_search.text();
                let count = self.look.as_ref().map_or(0, |look| {
                    crate::media::filter_songs(&look.library.songs, &query).len()
                });
                if count > 0 {
                    let next = match (key, self.library_selected) {
                        (0x28, None) => 0,
                        (0x28, Some(i)) => (i + 1).min(count - 1),
                        (0x26, None) => count - 1,
                        (0x26, Some(i)) => i.saturating_sub(1),
                        _ => 0,
                    };
                    self.library_selected = Some(next);
                    self.ensure_library_row_visible(next);
                    return self.refresh(gfx);
                }
                return Ok(());
            }
            if key == 0x0d {
                let query = self.library_search.text();
                let target_id = self.look.as_ref().and_then(|look| {
                    let filtered = crate::media::filter_songs(&look.library.songs, &query);
                    let index = self
                        .library_selected
                        .filter(|&idx| idx < filtered.len())
                        .unwrap_or(0);
                    filtered.get(index).map(|song| song.id)
                });
                if let Some(id) = target_id
                    && let Some(media) = &self.media
                {
                    media.play_local(id);
                }
                return Ok(());
            }
            if key == 0x20 && self.library_search_focused {
                // Handled by WM_CHAR so space can be typed into the search query.
                return Ok(());
            }
            match edit_key(&mut self.library_search, VIRTUAL_KEY(key), self.hwnd) {
                Edit::Changed => {
                    self.library_scroll = 0.0;
                    self.library_selected = None;
                    self.library_search_focused = true;
                    return self.refresh(gfx);
                }
                Edit::Moved => {
                    self.library_search_focused = true;
                    return self.refresh(gfx);
                }
                Edit::Ignored => {}
            }
        }
        // GetKeyState reads this window's keyboard queue, only on key input.
        let modified = [0x10, 0x11, 0x12, 0x5b, 0x5c]
            .iter()
            .any(|key| unsafe { GetKeyState(*key) } < 0);
        if space_action(key, repeated, modified)
            && let Some(track) = self
                .look
                .as_ref()
                .and_then(|look| look.track.as_ref())
                .filter(|track| track.toggle)
            && let Some(media) = &self.media
        {
            media.send(track, MediaControl::PlayPause);
        }
        Ok(())
    }

    pub fn music_char(&mut self, gfx: &Gfx, unit: u16) -> Result<()> {
        if !self.music_shown()
            || !self.library_open
            || !self
                .keyboard
                .as_ref()
                .is_some_and(MusicKeyboard::owns_focus)
        {
            return Ok(());
        }
        let Some(text) = self.library_typing.unit(unit) else {
            return Ok(());
        };
        if text == " " && !self.library_search_focused {
            return Ok(());
        }
        if self.library_search.text().chars().count() < 64
            || self.library_search.selected_text().is_some()
        {
            self.library_search_focused = true;
            self.library_search.insert(&text);
            self.library_scroll = 0.0;
            self.library_selected = None;
            self.refresh(gfx)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_toggles_once_per_press_and_never_takes_modified_shortcuts() {
        assert!(space_action(0x20, false, false));
        assert!(!space_action(0x20, true, false));
        assert!(!space_action(0x20, false, true));
        assert!(!space_action(0x41, false, false));
    }

    #[test]
    #[ignore = "Opens Quick Settings for a moment and closes it; uses an offscreen window"]
    fn native_keyboard_arrives_once_quick_settings_gives_way() -> Result<()> {
        use std::time::{Duration, Instant};
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
                SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
            core::w,
        };
        fn pump_until(limit: Duration, done: impl Fn() -> bool) -> bool {
            let started = Instant::now();
            while !done() && started.elapsed() < limit {
                let mut msg = MSG::default();
                while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    unsafe { DispatchMessageW(&msg) };
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            done()
        }
        let before = unsafe { GetForegroundWindow() };
        let owner = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Muelle keyboard fixture"),
                WS_POPUP,
                -32000,
                -32000,
                2,
                2,
                None,
                None,
                None,
                None,
            )?
        };
        unsafe {
            let _ = ShowWindow(owner, SW_SHOWNOACTIVATE);
        }
        launcher::open_quick_settings();
        let opened = pump_until(Duration::from_secs(3), || {
            before != unsafe { GetForegroundWindow() }
        });
        pump_until(Duration::from_millis(600), || false);
        let mut class = [0u16; 64];
        let len = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetClassNameW(
                GetForegroundWindow(),
                &mut class,
            )
        };
        let front = String::from_utf16_lossy(&class[..len as usize]);
        let keyboard = MusicKeyboard::acquire(owner);
        let waited = keyboard.as_ref().is_some_and(MusicKeyboard::waiting);
        let owned = pump_until(Duration::from_secs(1), || {
            keyboard.as_ref().is_some_and(MusicKeyboard::owns_focus)
        });
        drop(keyboard);
        let restored = pump_until(Duration::from_secs(1), || {
            before == unsafe { GetForegroundWindow() }
        });
        unsafe { DestroyWindow(owner)? };
        anyhow::ensure!(opened, "Quick Settings did not open");
        assert!(waited, "in front was {front}, not Quick Settings");
        assert!(owned, "the popup never got the keyboard");
        assert!(restored, "the app in use did not get the focus back");
        Ok(())
    }

    #[test]
    #[ignore = "Requires an interactive desktop permitting foreground activation; uses only offscreen test windows and restores focus"]
    fn native_music_keyboard_restores_focus_but_never_takes_it_from_another_window() -> Result<()> {
        use windows::Win32::{
            Foundation::HMODULE,
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                DefWindowProcW, RegisterClassW, UnregisterClassW, WNDCLASSW,
            },
        };
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_POPUP,
            },
            core::w,
        };
        unsafe extern "system" fn fixture_proc(
            hwnd: HWND,
            message: u32,
            w: windows::Win32::Foundation::WPARAM,
            l: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(hwnd, message, w, l) }
        }
        let module = unsafe { GetModuleHandleW(None)? };
        let class = w!("Muelle.Music.Keyboard.Fixture");
        anyhow::ensure!(
            unsafe {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(fixture_proc),
                    hInstance: module.into(),
                    lpszClassName: class,
                    ..Default::default()
                })
            } != 0,
            "could not register fixture window class"
        );
        struct Windows {
            previous: HWND,
            owned: Vec<HWND>,
            module: HMODULE,
        }
        impl Drop for Windows {
            fn drop(&mut self) {
                unsafe {
                    let restore = self.owned.contains(&GetForegroundWindow());
                    for window in &self.owned {
                        let _ = DestroyWindow(*window);
                    }
                    let _ = UnregisterClassW(
                        w!("Muelle.Music.Keyboard.Fixture"),
                        Some(self.module.into()),
                    );
                    if restore {
                        let _ = SetForegroundWindow(self.previous);
                    }
                }
            }
        }
        let mut windows = Windows {
            previous: unsafe { GetForegroundWindow() },
            owned: Vec::new(),
            module,
        };
        for _ in 0..3 {
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class,
                    w!("Muelle keyboard fixture"),
                    WS_POPUP,
                    -32000,
                    -32000,
                    2,
                    2,
                    None,
                    None,
                    Some(module.into()),
                    None,
                )?
            };
            windows.owned.push(window);
            unsafe {
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            }
        }
        let (previous, owner, other) = (windows.owned[0], windows.owned[1], windows.owned[2]);
        anyhow::ensure!(
            unsafe { SetForegroundWindow(previous) }.as_bool(),
            "test desktop denied foreground activation"
        );
        let keyboard = MusicKeyboard::acquire(owner)
            .ok_or_else(|| anyhow::anyhow!("popup could not acquire focus"))?;
        assert!(keyboard.owns_focus());
        drop(keyboard);
        assert_eq!(unsafe { GetForegroundWindow() }, previous);
        let keyboard = MusicKeyboard::acquire(owner)
            .ok_or_else(|| anyhow::anyhow!("popup could not reacquire focus"))?;
        anyhow::ensure!(
            unsafe { SetForegroundWindow(other) }.as_bool(),
            "test focus transfer failed"
        );
        drop(keyboard);
        assert_eq!(
            unsafe { GetForegroundWindow() },
            other,
            "dismissing must not steal focus back"
        );
        Ok(())
    }
}
