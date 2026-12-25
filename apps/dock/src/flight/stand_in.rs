//! The window a minimize's stand-in thumbnail is drawn in (issue #249).
//!
//! A window whose system transition is off vanishes the instant it
//! minimizes, and the dock only hears of it afterwards: the minimize event is
//! posted as `ShowWindow` returns, and Windows asks no one else first
//! (`HSHELL_GETMINRECT` reaches only Explorer's taskbar, not a shell hook
//! window; `spike_getminrect`). Until the stand-in shows, the desktop shows,
//! and a refresh landing in that gap is a visible flash. So the gap is made as
//! short as Windows allows, by doing everything that does not depend on the
//! minimize beforehand (`spike_minflash`, median from the event to the
//! stand-in on screen, 60 Hz):
//!
//! | Before the minimize | At the minimize | Gap |
//! |---|---|---|
//! | nothing | create, register, show | 6-9 ms |
//! | window created (v0.1.42) | register, show | 3.3 ms |
//! | window shown, foreground window's thumbnail registered hidden | make it visible | 1.4 ms |
//!
//! The rest is DWM answering that one call while it processes the minimize.
//!
//! Where `crate::minimize_hook` runs, the minimizing program waits for the
//! stand-in instead, and none of this is a race any more: it only keeps that
//! wait short. It is all there is for the programs the hook cannot reach
//! (elevated ones, or when the DLL is missing).
//!
//! The host covers the dock's display and stays shown while the genie is on:
//! empty, layered, click-through and without a redirection bitmap, so DWM has
//! nothing of it to draw or hit-test (`spike_standin_cost`: no more frames
//! composed, no CPU). While it waits it leaves the display's top row out: a
//! topmost window over a whole display reads as a full-screen app to Windows,
//! which then holds back notifications (`SHQueryUserNotificationState` says
//! busy). While it holds a stand-in it covers that row too, as the flight's
//! overlay does: a maximized window reaches it, and without it the desktop
//! showed through there, on screen and in the flight's copy (issue #319). It is
//! hidden while an app is full screen there (games, video), when nothing can
//! minimize into the dock
//! anyway. The foreground window's thumbnail waits in it, invisible, from the
//! moment that window comes to the front; DWM does not draw a hidden
//! thumbnail. Any other window, or one on another display, gets the slower
//! path: a thumbnail registered on the minimize, in this host or in a window
//! of its own.

use std::cell::RefCell;

use windows::Win32::{
    Foundation::{COLORREF, HWND, RECT},
    Graphics::Dwm::{
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
        DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
        DwmUpdateThumbnailProperties,
    },
    UI::WindowsAndMessaging::{
        DestroyWindow, GetWindowRect, LWA_ALPHA, SW_HIDE, SWP_NOACTIVATE, SWP_NOZORDER,
        SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    },
};

use super::{create_window, show_overlay};

/// The thumbnail of the window most likely to minimize next, hidden.
struct Armed {
    source: isize,
    thumbnail: isize,
    /// The window's size when the thumbnail was registered, and what the
    /// thumbnail showed of it then (its invisible borders left out). Valid at
    /// the minimize while the window keeps that size.
    window_size: (i32, i32),
    source_size: Option<(i32, i32)>,
}

struct Host {
    window: HWND,
    screen: RECT,
    /// Shown while waiting; a flight can still be using it while hidden.
    shown: bool,
    /// A flight's stand-in is in it: hiding or destroying it waits for the flight.
    leased: bool,
    /// Destroy it once the flight gives it back (the genie was turned off).
    retired: bool,
    armed: Option<Armed>,
}

impl Host {
    fn disarm(&mut self) {
        if let Some(armed) = self.armed.take() {
            // SAFETY: Our own thumbnail, released once.
            unsafe {
                let _ = DwmUnregisterThumbnail(armed.thumbnail);
            }
        }
    }

    fn hide(&mut self) {
        self.disarm();
        if self.shown {
            self.shown = false;
            if self.leased {
                return;
            }
            // SAFETY: Our own window.
            unsafe {
                let _ = ShowWindow(self.window, SW_HIDE);
            }
        }
    }

    fn arm(&mut self, source: isize) {
        if self
            .armed
            .as_ref()
            .is_some_and(|armed| armed.source == source)
        {
            return;
        }
        self.disarm();
        let window = HWND(source as *mut _);
        // SAFETY: Our own host; `window` may have closed, which makes the calls fail.
        unsafe {
            let Ok(thumbnail) = DwmRegisterThumbnail(self.window, window) else {
                return;
            };
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
                opacity: 255,
                fVisible: false.into(),
                fSourceClientAreaOnly: false.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(thumbnail, &properties);
            let mut rect = RECT::default();
            let _ = GetWindowRect(window, &mut rect);
            self.armed = Some(Armed {
                source,
                thumbnail,
                window_size: (rect.right - rect.left, rect.bottom - rect.top),
                source_size: DwmQueryThumbnailSourceSize(thumbnail)
                    .ok()
                    .map(|size| (size.cx, size.cy)),
            });
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.disarm();
        // SAFETY: Our own window, destroyed once.
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

thread_local! {
    /// Flights live on the UI thread, and so does this.
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

/// Where a host for `screen` waits (see the module notes).
fn host_rect(screen: RECT) -> RECT {
    RECT {
        top: screen.top + 1,
        ..screen
    }
}

/// Moves a host over `rect`, keeping its place in the stack.
fn place(window: HWND, rect: RECT) {
    // SAFETY: Our own window.
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

/// A window to draw a stand-in thumbnail in, over `rect`.
fn create_host(rect: RECT) -> Option<HWND> {
    let window = create_window(rect)?;
    // SAFETY: The live window created above. Layered opacity set on a window
    // without a DesktopWindowTarget makes Windows 10's DWM present its
    // thumbnail at once.
    unsafe {
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
    }
    Some(window)
}

/// Readies the next minimize on `screen`: the host shown (just under
/// `behind`, the dock), and `window`, the one at the front if the dock tracks
/// it there, waiting in it as a hidden thumbnail. Cheap to repeat: nothing
/// changes while neither does.
pub fn stand_by(screen: RECT, window: Option<isize>, behind: Option<HWND>) {
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        // Made for another display, or the display changed size.
        // A flight's host is left to it.
        if host
            .as_ref()
            .is_some_and(|host| host.screen != screen && !host.leased)
        {
            *host = None;
        }
        if host.is_none() {
            *host = create_host(host_rect(screen)).map(|window| Host {
                window,
                screen,
                shown: false,
                leased: false,
                retired: false,
                armed: None,
            });
        }
        let Some(host) = host.as_mut().filter(|host| host.screen == screen) else {
            return;
        };
        host.retired = false;
        // Also restacks it under the dock, where a minimize needs it: cheap
        // once shown, and other windows may have moved in between. A flight
        // keeps it under its strips until it is done.
        if !host.leased {
            host.shown = show_overlay(host.window, behind).is_ok();
        }
        match window {
            Some(window) => host.arm(window),
            None => host.disarm(),
        }
    });
}

/// Hides the host and lets go of the waiting thumbnail (an app is full
/// screen, or the dock has no stage), keeping the window for later.
pub fn stand_down() {
    HOST.with(|host| {
        if let Some(host) = host.borrow_mut().as_mut() {
            host.hide();
        }
    });
}

/// Destroys the host (the genie or animations were turned off), once no
/// flight is using it.
pub fn release() {
    HOST.with(|host| {
        let mut host = host.borrow_mut();
        match host.as_mut() {
            Some(leased) if leased.leased => {
                leased.hide();
                leased.retired = true;
            }
            _ => *host = None,
        }
    });
}

/// Where a minimize's stand-in is drawn. The shared host stays; a window of
/// its own is destroyed after the flight.
pub(super) struct Lease {
    pub(super) window: HWND,
    /// The window's top-left corner on screen, where thumbnails are placed from.
    pub(super) origin: (i32, i32),
    shared: bool,
}

impl Lease {
    /// Gives the window back once its thumbnail is gone.
    pub(super) fn end(self) {
        if self.shared {
            HOST.with(|host| {
                let mut host = host.borrow_mut();
                let Some(mine) = host.as_mut().filter(|host| host.window == self.window) else {
                    return;
                };
                mine.leased = false;
                if mine.retired {
                    *host = None;
                    return;
                }
                if !mine.shown {
                    // A host the flight had to show goes back to how it was.
                    // SAFETY: Our own window.
                    unsafe {
                        let _ = ShowWindow(mine.window, SW_HIDE);
                    }
                }
                place(mine.window, host_rect(mine.screen));
            });
        } else {
            // SAFETY: Our own window, destroyed once.
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

/// A registered stand-in thumbnail of a window that is minimizing.
pub(super) struct StandIn {
    pub(super) lease: Lease,
    /// Released by the flight.
    pub(super) thumbnail: isize,
    /// What the thumbnail shows of the window, if already known.
    pub(super) source_size: Option<(i32, i32)>,
    /// The window it is drawn in is already on screen.
    pub(super) shown: bool,
}

/// The stand-in of `hwnd`, minimizing from `from` (its whole rectangle) on
/// `screen`: its waiting thumbnail when it was the window at the front.
pub(super) fn begin(screen: RECT, hwnd: isize, from: RECT) -> Option<StandIn> {
    let size = (from.right - from.left, from.bottom - from.top);
    let origin = (screen.left, screen.top);
    let shared = HOST.with(|host| {
        let mut host = host.borrow_mut();
        let host = host
            .as_mut()
            .filter(|host| host.screen == screen && !host.leased && !host.retired)?;
        let armed = host.armed.take_if(|armed| armed.source == hwnd);
        let (thumbnail, source_size) = match armed {
            Some(armed) => (
                armed.thumbnail,
                armed.source_size.filter(|_| armed.window_size == size),
            ),
            None => (register(host.window, hwnd)?, None),
        };
        host.leased = true;
        // The waiting thumbnail is still hidden: nothing moves on screen.
        place(host.window, screen);
        Some(StandIn {
            lease: Lease {
                window: host.window,
                origin,
                shared: true,
            },
            thumbnail,
            source_size,
            shown: host.shown,
        })
    });
    shared.or_else(|| {
        let window = create_host(screen)?;
        let Some(thumbnail) = register(window, hwnd) else {
            // SAFETY: The window created above, destroyed once.
            unsafe {
                let _ = DestroyWindow(window);
            }
            return None;
        };
        Some(StandIn {
            lease: Lease {
                window,
                origin,
                shared: false,
            },
            thumbnail,
            source_size: None,
            shown: false,
        })
    })
}

fn register(host: HWND, hwnd: isize) -> Option<isize> {
    // SAFETY: Our own host; a closed source makes the call fail.
    unsafe { DwmRegisterThumbnail(host, HWND(hwnd as *mut _)) }.ok()
}

#[cfg(test)]
mod native_tests {
    use super::*;
    use anyhow::Result;
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, IsWindow, IsWindowVisible, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WindowFromPoint,
        },
        core::w,
    };

    struct Owned(HWND);
    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: This test owns the window.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    fn host_window() -> Option<HWND> {
        HOST.with(|host| host.borrow().as_ref().map(|host| host.window))
    }

    fn armed_source() -> Option<isize> {
        HOST.with(|host| {
            host.borrow()
                .as_ref()
                .and_then(|host| host.armed.as_ref().map(|armed| armed.source))
        })
    }

    #[test]
    #[ignore = "shows an empty test-owned window and a small one on the desktop"]
    fn native_the_host_waits_shown_with_the_front_window_armed() -> Result<()> {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 640,
            bottom: 480,
        };
        // SAFETY: A small test-owned window; nothing is activated.
        let source = Owned(unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Muelle stand-in test"),
                WS_POPUP,
                100,
                100,
                120,
                80,
                None,
                None,
                None,
                None,
            )?
        });
        unsafe {
            let _ = ShowWindow(source.0, SW_SHOWNOACTIVATE);
        }
        let id = source.0.0 as isize;

        stand_by(screen, Some(id), None);
        let host = host_window().ok_or_else(|| anyhow::anyhow!("no host"))?;
        assert!(unsafe { IsWindowVisible(host) }.as_bool(), "shown ahead");
        // Not over the whole display, so it never reads as a full-screen app.
        let mut placed = RECT::default();
        unsafe { GetWindowRect(host, &mut placed) }?;
        assert_eq!(placed, host_rect(screen));
        assert_ne!(placed, screen);
        assert_eq!(armed_source(), Some(id));
        // The host takes no clicks: whatever is under it is hit instead.
        let point = windows::Win32::Foundation::POINT { x: 150, y: 130 };
        assert_ne!(unsafe { WindowFromPoint(point) }, host);
        stand_by(screen, Some(id), None);
        assert_eq!(host_window(), Some(host), "made once");

        // The minimize takes the waiting thumbnail, with its size.
        let from = RECT {
            left: 100,
            top: 100,
            right: 220,
            bottom: 180,
        };
        let stand_in = begin(screen, id, from).ok_or_else(|| anyhow::anyhow!("no stand-in"))?;
        assert!(stand_in.shown && stand_in.source_size.is_some());
        // Holding a stand-in it covers the top row too (issue #319).
        unsafe { GetWindowRect(host, &mut placed) }?;
        assert_eq!(placed, screen);
        assert_eq!(armed_source(), None);
        unsafe {
            let _ = DwmUnregisterThumbnail(stand_in.thumbnail);
        }
        stand_in.lease.end();
        assert!(
            unsafe { IsWindowVisible(host) }.as_bool(),
            "stays for the next"
        );
        unsafe { GetWindowRect(host, &mut placed) }?;
        assert_eq!(placed, host_rect(screen), "leaves the top row out again");

        // Another display gets a window of its own, destroyed after use.
        let other = RECT {
            left: 640,
            right: 1280,
            ..screen
        };
        let elsewhere = begin(other, id, from).ok_or_else(|| anyhow::anyhow!("no stand-in"))?;
        let own = elsewhere.lease.window;
        assert_ne!(own, host);
        unsafe {
            let _ = DwmUnregisterThumbnail(elsewhere.thumbnail);
        }
        elsewhere.lease.end();
        assert!(!unsafe { IsWindow(Some(own)) }.as_bool());

        stand_down();
        assert!(
            !unsafe { IsWindowVisible(host) }.as_bool(),
            "hidden for full screen"
        );
        assert_eq!(armed_source(), None);
        release();
        assert!(!unsafe { IsWindow(Some(host)) }.as_bool());
        Ok(())
    }
}
