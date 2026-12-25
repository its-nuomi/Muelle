//! The keyboard for a popup of Muelle's opened over a Windows panel.
//!
//! Quick Settings, the network list or the calendar keep the focus for as long
//! as they are in front: Windows refuses `SetForegroundWindow` even right after
//! a click on the popup, and the panel does not close by itself. Closing it
//! takes some 200 ms, so a short-lived thread does it and then hands over.

use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, AtomicIsize, Ordering},
};
use std::time::Duration;

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{
        GetForegroundWindow, PostMessageW, SetForegroundWindow, WM_CANCELMODE,
    },
};

use super::flyouts;

struct Request {
    waiting: AtomicBool,
    previous: AtomicIsize,
}

/// A popup waiting for the panel in front to give it the focus. Dropping it
/// withdraws the request.
pub struct PanelFocus(Arc<Request>);

impl PanelFocus {
    /// Whether the panel is still closing.
    pub fn waiting(&self) -> bool {
        self.0.waiting.load(Ordering::Acquire)
    }

    /// The window that was in front under the panel, which gets the focus back
    /// when the popup closes. `None` until the panel is gone.
    pub fn previous(&self) -> Option<isize> {
        Some(self.0.previous.load(Ordering::Acquire)).filter(|&window| window != 0)
    }
}

/// Closes the Windows panel in front, as the taskbar does when another of its
/// panels opens, and gives the focus to `window`. `None` if what is in front is
/// not such a panel: an app keeps its focus. If the panel does not give way,
/// `window` gets `WM_CANCELMODE`.
pub fn take_focus_from_panel(window: isize) -> Option<PanelFocus> {
    let panel = flyouts::foreground()?.0 as isize;
    let request = Arc::new(Request {
        waiting: AtomicBool::new(true),
        previous: AtomicIsize::new(0),
    });
    let weak = Arc::downgrade(&request);
    std::thread::Builder::new()
        .name("muelle-panel-focus".into())
        .spawn(move || {
            let released = flyouts::dismiss(HWND(panel as *mut _));
            // Nothing is in front for a moment between the panel and the app
            // under it, which is the one to remember.
            for _ in 0..20 {
                // SAFETY: Read-only query.
                if !unsafe { GetForegroundWindow() }.is_invalid() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let taken = hand_over(
                &weak,
                window,
                released,
                // SAFETY: Read-only query.
                || unsafe { GetForegroundWindow() }.0 as isize,
                // SAFETY: Fails without effect if the window is gone.
                |target| unsafe { SetForegroundWindow(HWND(target as *mut _)) }.as_bool(),
            );
            if !taken {
                // SAFETY: As above.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        WM_CANCELMODE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        })
        .map_err(|error| crate::log::line(&format!("foco tras un panel de Windows: {error}")))
        .ok()?;
    Some(PanelFocus(request))
}

/// Gives `window` the focus unless its popup closed meanwhile. Returns whether
/// it was given.
fn hand_over(
    request: &Weak<Request>,
    window: isize,
    released: bool,
    front: impl Fn() -> isize,
    mut focus: impl FnMut(isize) -> bool,
) -> bool {
    let Some(open) = request.upgrade() else {
        return false;
    };
    let previous = front();
    let taken = released && {
        open.previous.store(previous, Ordering::Release);
        focus(window)
    };
    open.waiting.store(false, Ordering::Release);
    drop(open);
    // Closed just as it got the focus: nobody else would give it back.
    if taken && request.strong_count() == 0 && front() == window && previous != window {
        focus(previous);
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const POPUP: isize = 1;
    const APP: isize = 2;

    fn request() -> Arc<Request> {
        Arc::new(Request {
            waiting: AtomicBool::new(true),
            previous: AtomicIsize::new(0),
        })
    }

    #[test]
    fn the_popup_gets_the_focus_and_remembers_the_app_under_the_panel() {
        let popup = PanelFocus(request());
        assert!(popup.waiting() && popup.previous().is_none());
        let front = Cell::new(APP);
        assert!(hand_over(
            &Arc::downgrade(&popup.0),
            POPUP,
            true,
            || front.get(),
            |window| {
                front.set(window);
                true
            },
        ));
        assert_eq!(front.get(), POPUP);
        assert_eq!(popup.previous(), Some(APP));
        assert!(!popup.waiting());
    }

    #[test]
    fn a_popup_closed_meanwhile_never_keeps_the_focus() {
        let closed = Arc::downgrade(&request());
        assert!(!hand_over(
            &closed,
            POPUP,
            true,
            || APP,
            |_| panic!("closed")
        ));

        // Closed while Windows was moving the focus.
        let open = RefCell::new(Some(request()));
        let weak = open
            .borrow()
            .as_ref()
            .map(Arc::downgrade)
            .unwrap_or_default();
        let front = Cell::new(APP);
        hand_over(
            &weak,
            POPUP,
            true,
            || front.get(),
            |window| {
                front.set(window);
                open.borrow_mut().take();
                true
            },
        );
        assert_eq!(front.get(), APP);
    }

    #[test]
    fn a_panel_that_stays_ends_the_wait_without_taking_the_focus() {
        let popup = PanelFocus(request());
        assert!(!hand_over(
            &Arc::downgrade(&popup.0),
            POPUP,
            false,
            || 3,
            |_| panic!("the panel is still in front"),
        ));
        assert!(!popup.waiting() && popup.previous().is_none());
    }
}
