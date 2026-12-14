//! The overlay icons apps put on their taskbar buttons (issue #65), shown on
//! their dock icons: the red dot or unread count of Slack, Zoom or Teams.
//! Also the progress bars they put there: a download in a browser, a copy in
//! Explorer, an installer.
//!
//! A hidden window of ours takes the calls apps make to the taskbar (see
//! `muelle_shell::taskband`). Each overlay is copied as it arrives, as the
//! app may destroy its icon once the call returns, and kept here, outside
//! the app state: calls from other apps arrive whenever this thread pumps
//! messages, also while that state is in use. The dock is told with a
//! posted message and reads the overlays and progress when it draws its
//! badges.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use muelle_shell::{
    icons::{self, IconImage},
    taskband::{self, Progress},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HICON, PostMessageW, RegisterClassW,
        WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSW,
    },
};

/// Posted to the dock's window when an overlay or a progress bar changed.
pub const OVERLAYS_CHANGED: u32 = WM_APP + 12;

#[derive(Default)]
struct State {
    /// Our window, while it holds the taskbar's calls.
    window: Option<HWND>,
    /// The dock's window, told of changes.
    notify: Option<HWND>,
    /// Each window's overlay, by window handle.
    images: HashMap<isize, Rc<IconImage>>,
    /// Each window's progress bar, by window handle.
    progress: HashMap<isize, Progress>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Starts taking the taskbar's calls; `notify` hears of every change.
/// Does nothing if they are taken already.
pub fn start(notify: HWND) {
    STATE.with_borrow_mut(|state| {
        state.notify = Some(notify);
    });
    if STATE.with_borrow(|state| state.window.is_some()) {
        return;
    }
    let Some(window) = create_window() else {
        return;
    };
    if !taskband::claim(window) {
        // SAFETY: Our own window, created above.
        unsafe {
            let _ = DestroyWindow(window);
        }
        return;
    }
    STATE.with_borrow_mut(|state| {
        state.window = Some(window);
    });
}

/// Takes the calls again after Explorer restarted: its new taskbar points
/// the property at its own task band. Also completes deferred startup if
/// Explorer's task band was not ready when `start` first ran.
pub fn reclaim() {
    let (window, notify) = STATE.with_borrow(|state| (state.window, state.notify));
    if let Some(window) = window {
        taskband::claim(window);
    } else if let Some(notify) = notify {
        start(notify);
    }
}

/// Gives the taskbar's calls back to Explorer and forgets every overlay and
/// progress bar.
pub fn stop() {
    let window = STATE.with_borrow_mut(|state| {
        state.images.clear();
        state.progress.clear();
        state.window.take()
    });
    if let Some(window) = window {
        taskband::release(window);
        // SAFETY: Our own window.
        unsafe {
            let _ = DestroyWindow(window);
        }
    }
}

/// The overlay of the first of `windows` that has one.
pub fn image_for(mut windows: impl Iterator<Item = isize>) -> Option<Rc<IconImage>> {
    STATE.with_borrow(|state| windows.find_map(|hwnd| state.images.get(&hwnd).cloned()))
}

/// The progress bar of the first of `windows` that has one.
pub fn progress_for(mut windows: impl Iterator<Item = isize>) -> Option<Progress> {
    STATE.with_borrow(|state| windows.find_map(|hwnd| state.progress.get(&hwnd).copied()))
}

/// Drops the overlays and progress bars of windows that are gone (handles
/// are reused).
pub fn retain(alive: impl Fn(isize) -> bool) {
    STATE.with_borrow_mut(|state| {
        state.images.retain(|&hwnd, _| alive(hwnd));
        state.progress.retain(|&hwnd, _| alive(hwnd));
    });
}

fn set(hwnd: isize, image: Option<IconImage>) {
    let notify = STATE.with_borrow_mut(|state| {
        match image {
            Some(image) => {
                state.images.insert(hwnd, Rc::new(image));
            }
            None => {
                state.images.remove(&hwnd)?;
            }
        }
        state.notify
    });
    tell(notify);
}

/// Applies one progress call to `hwnd`'s bar; the dock hears only of
/// changes, as apps repeat the same value many times a second.
fn set_progress(hwnd: isize, next: impl FnOnce(Option<Progress>) -> Option<Progress>) {
    let notify = STATE.with_borrow_mut(|state| {
        let current = state.progress.get(&hwnd).copied();
        let progress = next(current);
        if progress == current {
            return None;
        }
        match progress {
            Some(progress) => state.progress.insert(hwnd, progress),
            None => state.progress.remove(&hwnd),
        };
        state.notify
    });
    tell(notify);
}

fn tell(notify: Option<HWND>) {
    if let Some(notify) = notify {
        // SAFETY: Only a payload-free notification to our own window.
        unsafe {
            let _ = PostMessageW(Some(notify), OVERLAYS_CHANGED, WPARAM(0), LPARAM(0));
        }
    }
}

fn create_window() -> Option<HWND> {
    static CLASS: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    // SAFETY: The class is registered once; the window is destroyed by
    // `stop`. Never shown: it only receives messages.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(taskband_proc),
                hInstance: instance.into(),
                lpszClassName: taskband::WINDOW_CLASS,
                ..Default::default()
            });
        });
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            taskband::WINDOW_CLASS,
            None,
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

unsafe extern "system" fn taskband_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == taskband::SET_OVERLAY_ICON {
        // Copied now: the app may destroy its icon once this returns.
        let image = (l.0 != 0)
            .then(|| icons::icon_image(HICON(l.0 as *mut _)))
            .flatten();
        set(w.0 as isize, image);
        return LRESULT(0);
    }
    if msg == taskband::SET_PROGRESS_VALUE {
        set_progress(w.0 as isize, |current| {
            Some(Progress::with_value(current, l.0))
        });
        return LRESULT(0);
    }
    if msg == taskband::SET_PROGRESS_STATE {
        set_progress(w.0 as isize, |current| Progress::with_state(current, l.0));
        return LRESULT(0);
    }
    if taskband::CALLS.contains(&msg) {
        // Thumbnail buttons, tabs: nothing shows them while the
        // taskbar is hidden. Answered with success.
        return LRESULT(0);
    }
    // SAFETY: Default handling for our own window.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muelle_shell::taskband::ProgressState;
    use windows::Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        },
        UI::{
            Shell::{ITaskbarList3, TBPF_NOPROGRESS, TBPF_PAUSED, TaskbarList},
            WindowsAndMessaging::{
                DispatchMessageW, IDI_INFORMATION, LoadIconW, MSG, PM_REMOVE, PeekMessageW,
                SW_SHOWNOACTIVATE, ShowWindow, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
            },
        },
    };

    #[test]
    #[ignore = "Points the live taskbar's calls at the dock for a moment and back"]
    fn an_apps_overlay_icon_and_progress_reach_the_dock_and_go_back_to_explorer()
    -> anyhow::Result<()> {
        // SAFETY: Test-owned COM apartment, windows and taskbar calls.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let instance = GetModuleHandleW(None)?;
            // An app's window, with a taskbar button, far off screen.
            let app = CreateWindowExW(
                WS_EX_APPWINDOW,
                windows::core::w!("STATIC"),
                windows::core::w!("Muelle overlay test"),
                WS_OVERLAPPEDWINDOW,
                -4000,
                -4000,
                200,
                100,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let _ = ShowWindow(app, SW_SHOWNOACTIVATE);
            let notify = create_window().ok_or_else(|| anyhow::anyhow!("no window"))?;
            start(notify);
            // As Slack does: a taskbar list made after the dock started.
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            list.HrInit()?;
            let icon = LoadIconW(None, IDI_INFORMATION)?;
            list.SetOverlayIcon(app, icon, windows::core::w!("3 unread messages"))?;
            let pump = || {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            };
            pump();
            let seen = image_for(std::iter::once(app.0 as isize));
            list.SetOverlayIcon(app, HICON::default(), None)?;
            pump();
            let cleared = image_for(std::iter::once(app.0 as isize)).is_none();
            // A download's progress, as a browser reports it.
            list.SetProgressValue(app, 30, 100)?;
            pump();
            let progress = progress_for(std::iter::once(app.0 as isize));
            list.SetProgressState(app, TBPF_PAUSED)?;
            pump();
            let paused = progress_for(std::iter::once(app.0 as isize));
            list.SetProgressState(app, TBPF_NOPROGRESS)?;
            pump();
            let finished = progress_for(std::iter::once(app.0 as isize)).is_none();
            stop();
            let _ = DestroyWindow(notify);
            let _ = DestroyWindow(app);
            let image = seen.ok_or_else(|| anyhow::anyhow!("no overlay reached the dock"))?;
            assert!(image.width > 0 && image.height > 0);
            assert!(cleared, "a removed overlay stays");
            let progress =
                progress.ok_or_else(|| anyhow::anyhow!("no progress reached the dock"))?;
            assert_eq!(progress.state, ProgressState::Normal);
            assert!((progress.fraction - 0.3).abs() < 0.001);
            assert_eq!(paused.map(|p| p.state), Some(ProgressState::Paused));
            assert!(finished, "a removed progress bar stays");
        }
        Ok(())
    }
}
