//! Keeps the dock's apps in step with Windows: pins and unpins made on the
//! Windows taskbar, and apps that were uninstalled.
//!
//! Reading that resolves every taskbar shortcut and looks for every app, which
//! can take many seconds at sign-in, with the disk busy and the shell still
//! starting (21 s on one computer, #321). A thread reads it all, and the
//! interface only applies the result.

use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use muelle_config::Config;
use muelle_core::roster::Roster;
use muelle_shell::pins::{app_exists, taskbar_pins_if_readable};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::PostMessageW,
};

use super::{
    App, PINS_READ, QueryGate,
    preferences::{apply_explorer_pin, save_settings},
};

static QUERY: QueryGate = QueryGate::new();
/// The latest reading, until the interface takes it.
static READING: Mutex<Option<Reading>> = Mutex::new(None);
/// Slower than this is worth a line in the log.
const SLOW: Duration = Duration::from_secs(1);

struct Reading {
    /// Apps of the dock that are no longer installed.
    missing: Vec<String>,
    /// The Windows taskbar's pins; `None` when they cannot be read.
    taskbar: Option<Vec<String>>,
}

/// Drops `missing` apps from the dock, as the Windows taskbar does (issue
/// #25), pinned (in groups too) or recent. Returns whether any was there.
fn forget(roster: &mut Roster, missing: &[String]) -> bool {
    let mut changed = false;
    let pinned = roster.pinned_apps();
    for id in missing {
        if pinned.contains(id) {
            roster.unpin(id);
            changed = true;
        }
        if roster.recent().contains(id) {
            roster.forget_recent(id);
            changed = true;
        }
    }
    changed
}

/// Brings pins and unpins made on the Windows taskbar to the dock, as if it
/// were the taskbar: what was pinned there is pinned here, what was unpinned
/// there is unpinned here. Apps pinned only in the dock stay. Windows offers
/// no way to do the reverse (pin to the taskbar). Returns whether anything
/// changed.
fn follow_taskbar(config: &mut Config, roster: &mut Roster, current: Vec<String>) -> bool {
    let Some(previous) = config.taskbar_pins.replace(current.clone()) else {
        // First look since this feature: keep the dock as the user left it,
        // but add the Store apps pinned in Windows. Versions before 0.1.7
        // could not import them, so their absence was never a choice; on
        // Windows 10 most default pins (Store, Mail) are Store apps.
        for id in current
            .iter()
            .filter(|id| id.starts_with("shell:AppsFolder\\"))
        {
            roster.pin(id);
        }
        return true;
    };
    if previous == current {
        return false;
    }
    for id in current.iter().filter(|id| !previous.contains(id)) {
        roster.pin(id);
    }
    for id in previous.iter().filter(|id| !current.contains(id)) {
        roster.unpin(id);
    }
    apply_explorer_pin(roster, config.pin_explorer);
    true
}

impl App {
    /// Reads the taskbar's pins and looks for the dock's apps on a background
    /// thread; `PINS_READ` brings the result. Asked again meanwhile, that
    /// thread reads once more when it ends.
    pub(super) fn read_pins(&self) {
        if !QUERY.request() {
            return;
        }
        let window = self.input.0 as isize;
        let mut apps = self.roster.pinned_apps();
        apps.extend(self.roster.recent().iter().cloned());
        let spawned = thread::Builder::new()
            .name("muelle-pins".into())
            .spawn(move || {
                // SAFETY: COM is initialized and released on this thread.
                let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                loop {
                    QUERY.begin_pass();
                    let started = Instant::now();
                    let reading = Reading {
                        missing: apps.iter().filter(|id| !app_exists(id)).cloned().collect(),
                        taskbar: taskbar_pins_if_readable(),
                    };
                    if started.elapsed() >= SLOW {
                        muelle_shell::log::line(&format!(
                            "apps fijadas: leídas en segundo plano en {} ms",
                            started.elapsed().as_millis()
                        ));
                    }
                    *READING.lock().unwrap_or_else(PoisonError::into_inner) = Some(reading);
                    // SAFETY: Harmless if the window no longer exists.
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(window as *mut _)),
                            PINS_READ,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                    if !QUERY.needs_another_pass() {
                        break;
                    }
                }
                if com.is_ok() {
                    // SAFETY: Balances the successful call above.
                    unsafe { CoUninitialize() };
                }
            });
        if let Err(error) = spawned {
            QUERY.reset();
            muelle_shell::log::line(&format!("apps fijadas: no se pudieron leer: {error}"));
        }
    }

    pub(super) fn apply_pins(&mut self) -> Result<()> {
        let reading = READING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(reading) = reading else {
            return Ok(());
        };
        let mut changed = forget(&mut self.roster, &reading.missing);
        if let Some(current) = reading.taskbar {
            changed |= follow_taskbar(&mut self.config, &mut self.roster, current);
        }
        if !changed {
            return Ok(());
        }
        save_settings(&self.roster, &self.config);
        self.refresh()
    }

    /// An app found to be uninstalled when it was clicked leaves the dock.
    pub(super) fn forget_missing_app(&mut self, id: String) -> Result<()> {
        if !forget(&mut self.roster, &[id]) {
            return Ok(());
        }
        save_settings(&self.roster, &self.config);
        self.refresh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn uninstalled_apps_leave_the_dock_and_others_stay() {
        let mut roster = Roster::new(ids(&["a", "b"]), ids(&["c", "d"]));
        // "x" left the dock while the thread was reading.
        assert!(forget(&mut roster, &ids(&["b", "c", "x"])));
        assert_eq!(roster.pinned_apps(), ids(&["a"]));
        assert_eq!(roster.recent(), ids(&["d"]));
        assert!(!forget(&mut roster, &ids(&["b", "x"])));
    }

    #[test]
    fn only_what_changed_on_the_taskbar_changes_in_the_dock() {
        let mut config = Config {
            pin_explorer: false,
            taskbar_pins: Some(ids(&["a", "b"])),
            ..Config::default()
        };
        // "b" was unpinned from the dock alone, "own" pinned only there.
        let mut roster = Roster::new(ids(&["a", "own"]), Vec::new());
        assert!(!follow_taskbar(&mut config, &mut roster, ids(&["a", "b"])));
        assert_eq!(roster.pinned_apps(), ids(&["a", "own"]));
        assert!(follow_taskbar(&mut config, &mut roster, ids(&["b", "new"])));
        assert_eq!(roster.pinned_apps(), ids(&["own", "new"]));
        assert_eq!(config.taskbar_pins, Some(ids(&["b", "new"])));
    }

    #[test]
    fn the_first_look_adds_only_store_apps() {
        let mut config = Config {
            taskbar_pins: None,
            ..Config::default()
        };
        let mut roster = Roster::new(ids(&["a"]), Vec::new());
        let store = "shell:AppsFolder\\Store_8wekyb3d8bbwe!App";
        assert!(follow_taskbar(&mut config, &mut roster, ids(&["b", store])));
        assert_eq!(roster.pinned_apps(), ids(&["a", store]));
    }
}
