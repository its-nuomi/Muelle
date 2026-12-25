use super::proxy::{find_tray, window_pid};
use anyhow::{Result, ensure};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    System::Threading::INFINITE,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            EVENT_OBJECT_FOCUS, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_REORDER,
            EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MENUEND,
            EVENT_SYSTEM_MENUSTART, GetDesktopWindow, HWND_TOPMOST, OBJID_WINDOW, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        },
    },
};

const COOLDOWN: Duration = Duration::from_millis(100);
thread_local! {
    static EVENT_SOURCE: Cell<Option<(HWND, u32)>> = const { Cell::new(None) };
    static ORDER_CHANGED: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct OrderWatch {
    hooks: Vec<HWINEVENTHOOK>,
    explorer: HWND,
    proxy: HWND,
    pid: u32,
    last_attempt: Option<Instant>,
    retry_at: Option<Instant>,
}

impl OrderWatch {
    pub fn install(explorer: HWND, proxy: HWND, pid: u32) -> Result<Self> {
        let mut watch = Self {
            hooks: Vec::new(),
            explorer,
            proxy,
            pid,
            last_attempt: None,
            retry_at: None,
        };
        EVENT_SOURCE.set(Some((explorer, pid)));
        for (event, process) in [
            (EVENT_OBJECT_REORDER, 0), // Desktop can publish its top-level reorder itself.
            (EVENT_OBJECT_SHOW, pid),
            (EVENT_OBJECT_LOCATIONCHANGE, pid),
            (EVENT_OBJECT_FOCUS, pid),
            (EVENT_SYSTEM_FOREGROUND, 0), // Cover the focus handoff from Explorer to a tray app.
            (EVENT_SYSTEM_MENUSTART, pid),
            (EVENT_SYSTEM_MENUEND, pid),
        ] {
            // SAFETY: OUTOFCONTEXT posts callbacks to this Win32 pump, without injection.
            let hook = unsafe {
                SetWinEventHook(
                    event,
                    event,
                    None,
                    Some(changed),
                    process,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            ensure!(!hook.is_invalid(), "subscribe to WinEvent {event:#x}");
            watch.hooks.push(hook);
        }
        Ok(watch)
    }

    pub fn check(&mut self) {
        let now = Instant::now();
        let changed = ORDER_CHANGED.replace(false);
        if !changed && self.retry_at.is_none_or(|deadline| now < deadline) {
            return;
        }
        self.retry_at = None;
        // Intervene only when the saved Explorer window is ahead. A different
        // shell replacement or a recycled/destroyed window is not our target.
        if find_tray() != Some(self.explorer) || window_pid(self.explorer) != self.pid {
            return;
        }
        if let Some(deadline) = self.last_attempt.map(|last| last + COOLDOWN)
            && now < deadline
        {
            self.retry_at = Some(deadline);
            return;
        }
        self.last_attempt = Some(now);
        // SAFETY: The proxy is our own hidden window. No move, resize or activation.
        let result = unsafe {
            SetWindowPos(
                self.proxy,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
        if let Err(error) = result {
            muelle_shell::log::line(&format!(
                "proxy de bandeja: no se pudo recuperar la prioridad: {error}"
            ));
        }
    }

    pub fn wait_ms(&self) -> u32 {
        self.retry_at.map_or(INFINITE, |deadline| {
            let delay = deadline.saturating_duration_since(Instant::now());
            delay.as_millis().min(COOLDOWN.as_millis()) as u32 + 1
        })
    }
}

impl Drop for OrderWatch {
    fn drop(&mut self) {
        EVENT_SOURCE.set(None);
        ORDER_CHANGED.set(false);
        for &hook in &self.hooks {
            // SAFETY: All hooks were installed on this thread by install.
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    let Some((explorer, pid)) = EVENT_SOURCE.get() else {
        return;
    };
    let relevant = match event {
        EVENT_SYSTEM_FOREGROUND
        | EVENT_OBJECT_FOCUS
        | EVENT_SYSTEM_MENUSTART
        | EVENT_SYSTEM_MENUEND => true,
        EVENT_OBJECT_SHOW | EVENT_OBJECT_LOCATIONCHANGE => {
            hwnd == explorer && object == OBJID_WINDOW.0 && child == 0
        }
        EVENT_OBJECT_REORDER => {
            hwnd.is_invalid()
                || hwnd == explorer
                || hwnd == unsafe { GetDesktopWindow() }
                || (object == OBJID_WINDOW.0 && child == 0 && window_pid(hwnd) == pid)
        }
        _ => false,
    };
    if relevant {
        // The outer pump performs Z-order changes after the hook returns.
        ORDER_CHANGED.set(true);
    }
}
