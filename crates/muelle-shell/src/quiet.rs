//! Whether Windows holds notifications back: do not disturb in any of its
//! modes, or notifications turned off altogether.
//!
//! Windows 11 tells both the mode and its changes through a public API, so
//! nothing is polled. Windows 10 has no such API for its focus assist: there
//! only notifications turned off are known.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{
        ToastNotificationManager, ToastNotificationManagerForUser, ToastNotificationMode,
    },
    core::{PCWSTR, Ref, w},
};

use crate::{status, watch::RegistryWatch};

/// Holds `ToastEnabled`, 0 while the user has notifications off.
const PUSH_NOTIFICATIONS: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\PushNotifications");

/// Posts `message` to a window when notifications may have started or stopped
/// being held back; [`Watch::update`] then reads them.
pub struct Watch {
    mode: Option<ModeWatch>,
    enabled: Option<RegistryWatch>,
    silenced: bool,
}

impl Watch {
    #[must_use]
    pub fn start(window: isize, message: u32) -> Self {
        let mut watch = Self {
            mode: ModeWatch::start(window, message),
            enabled: RegistryWatch::new(PUSH_NOTIFICATIONS, false, window, message),
            silenced: false,
        };
        watch.update();
        watch
    }

    /// Reads the state again, on the message.
    pub fn update(&mut self) {
        if let Some(enabled) = &mut self.enabled {
            enabled.arm();
        }
        self.silenced = silences(
            self.mode.as_ref().is_some_and(ModeWatch::is_quiet),
            status::dword(PUSH_NOTIFICATIONS, "ToastEnabled"),
        );
    }

    #[must_use]
    pub const fn is_silenced(&self) -> bool {
        self.silenced
    }
}

/// `enabled` is absent until the user first switches notifications.
fn silences(quiet: bool, enabled: Option<u32>) -> bool {
    quiet || enabled == Some(0)
}

/// The do not disturb mode, read off the UI thread: asking Windows takes a few
/// milliseconds, more while signing in.
struct ModeWatch {
    manager: ToastNotificationManagerForUser,
    token: i64,
    quiet: Arc<AtomicBool>,
}

impl ModeWatch {
    /// `None` where Windows does not tell it.
    fn start(window: isize, message: u32) -> Option<Self> {
        let manager = ToastNotificationManager::GetDefault().ok()?;
        let quiet = Arc::new(AtomicBool::new(false));
        // One reading at a time, so an older one never overwrites a newer.
        let turn = Arc::new(Mutex::new(()));
        let shared = Arc::clone(&quiet);
        let read = move |manager: &ToastNotificationManagerForUser| {
            let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
            let Ok(mode) = manager.NotificationMode() else {
                return;
            };
            let now = mode != ToastNotificationMode::Unrestricted;
            if shared.swap(now, Ordering::AcqRel) != now {
                status::notify(window, message);
            }
        };
        let changed = read.clone();
        let token = manager
            .NotificationModeChanged(&TypedEventHandler::new(
                move |manager: Ref<ToastNotificationManagerForUser>, _| {
                    if let Some(manager) = manager.as_ref() {
                        changed(manager);
                    }
                    Ok(())
                },
            ))
            .ok()?;
        let first = manager.clone();
        // Without the thread, the first change still brings it up to date.
        let _ = std::thread::Builder::new()
            .name("muelle-quiet".into())
            .spawn(move || read(&first));
        Some(Self {
            manager,
            token,
            quiet,
        })
    }

    fn is_quiet(&self) -> bool {
        self.quiet.load(Ordering::Acquire)
    }
}

impl Drop for ModeWatch {
    fn drop(&mut self) {
        let _ = self.manager.RemoveNotificationModeChanged(self.token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn do_not_disturb_or_notifications_off_silence_the_bell() {
        assert!(!silences(false, None));
        assert!(!silences(false, Some(1)));
        assert!(silences(false, Some(0)));
        assert!(silences(true, None));
        assert!(silences(true, Some(1)));
    }

    #[test]
    #[ignore = "Reads the user's own notification mode; changes nothing"]
    fn native_watch_starts_and_stops() {
        for _ in 0..20 {
            let started = std::time::Instant::now();
            let mut watch = Watch::start(0, 0);
            println!("start {:?}", started.elapsed());
            std::thread::sleep(std::time::Duration::from_millis(60));
            watch.update();
            println!(
                "mode {} silenced {}",
                watch.mode.is_some(),
                watch.is_silenced()
            );
        }
    }
}
