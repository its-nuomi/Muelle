//! The window as the full-screen launcher.

use std::time::{Duration, Instant};

use muelle_shell::session;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowThreadProcessId, HWND_TOPMOST,
    IsWindowVisible, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    WS_EX_TOPMOST,
};
use windows::core::{BOOL, PWSTR};

use super::{Action, App};
use crate::launchpad::{self, Choice, Popup, Slot};
use crate::search::Kind;
use crate::state::{Held, Launch};
use crate::{dates, shell, uninstall};

/// Apps pinned until the user chooses: the dock's, then these of Windows.
const USUAL: [&str; 10] = [
    "Microsoft.Windows.Explorer",
    "MSEdge",
    "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
    "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
    "Microsoft.Windows.Photos_8wekyb3d8bbwe!App",
    "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
    "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
    "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App",
    "Microsoft.ScreenSketch_8wekyb3d8bbwe!App",
    "Microsoft.Paint_8wekyb3d8bbwe!App",
];

/// One notch of a mouse wheel.
const NOTCH: i32 = 120;
const TURN_PAUSE: Duration = Duration::from_millis(260);

/// The name Windows shows for the signed-in user.
fn user_name() -> String {
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    // SAFETY: The buffer and its length are passed together.
    let known = unsafe { GetUserNameExW(NameDisplay, Some(PWSTR(name.as_mut_ptr())), &mut length) };
    if known && length > 0 {
        String::from_utf16_lossy(&name[..length as usize])
    } else {
        std::env::var("USERNAME").unwrap_or_default()
    }
}

/// Puts the dock and the menu bar back above the launcher, as Launchpad leaves
/// them on screen.
pub(super) fn raise(dock: u32) {
    unsafe extern "system" fn above(window: HWND, dock: LPARAM) -> BOOL {
        // SAFETY: Queries and a queued change of order; nothing waits on the
        // other process.
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let topmost = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            if process == dock.0 as u32 && topmost && IsWindowVisible(window).as_bool() {
                let flags = SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
                let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
        true.into()
    }
    // SAFETY: The callback only reads the number passed to it.
    unsafe {
        let _ = EnumWindows(Some(above), LPARAM(dock as isize));
    }
}

impl App {
    /// Fills the launcher for a screen of this size.
    pub(super) fn open_launch(&mut self, width: f32, height: f32) {
        let recommended = launchpad::recent_files(6)
            .into_iter()
            .map(|file| {
                let when = dates::when(&file.target, self.strings).unwrap_or_default();
                (file, when)
            })
            .collect();
        self.launch = Some(Launch {
            width,
            height,
            pinned: Vec::new(),
            recommended,
            apps: Vec::new(),
            page: 0,
            selected: None,
            popup: None,
            confirming: None,
            user: user_name(),
            show_hidden: false,
            hold: None,
        });
        self.list_apps();
    }

    /// Reads the launcher's icons before it is first opened, so they do not
    /// pop in one by one.
    pub(super) fn preload_icons(&mut self) {
        if !self.config.launchpad() {
            return;
        }
        for app in launchpad::all_apps(&self.apps) {
            let key = launchpad::large(&app.target);
            if self.icons_requested.insert(key.clone()) {
                let _ = self.icon_requests.send(key);
            }
        }
    }

    /// Brings the launcher's lists up to date with the index.
    pub(super) fn list_apps(&mut self) {
        let Some(launch) = &mut self.launch else {
            return;
        };
        launch.apps = launchpad::all_apps(&self.apps);
        if !launch.show_hidden {
            let hidden = &self.hidden;
            launch.apps.retain(|app| !hidden.contains(&app.target));
        }
        let suggested: Vec<String> = self
            .dock_pins
            .iter()
            .cloned()
            .chain(USUAL.iter().map(|id| (*id).to_string()))
            .collect();
        launch.pinned = self.pins.entries(&launch.apps, &suggested);
        // The few recommended files first, so they are not kept waiting.
        let wanted: Vec<String> = launch
            .recommended
            .iter()
            .map(|(file, _)| file)
            .chain(&launch.apps)
            .map(|entry| launchpad::large(&entry.target))
            .collect();
        for key in wanted {
            if self.icons_requested.insert(key.clone()) {
                let _ = self.icon_requests.send(key);
            }
        }
    }

    /// Whether the grid is showing, rather than a search's results.
    pub(super) fn on_grid(&self) -> bool {
        self.launch.is_some() && self.field.is_empty()
    }

    /// Turns a page once the wheel has moved a notch. Touchpads send many
    /// small steps, so each turn is given time to be seen before the next.
    pub(super) fn page_wheel(&mut self, onward: i32) -> Action {
        if self.turned.is_some_and(|at| at.elapsed() < TURN_PAUSE) {
            return Action::None;
        }
        self.wheel += onward;
        let Some(launch) = &mut self.launch else {
            return Action::None;
        };
        if self.wheel.abs() < NOTCH {
            return Action::None;
        }
        let page = launch.page;
        launch.popup = None;
        launch.turn(if self.wheel > 0 { 1 } else { -1 });
        self.wheel = 0;
        if launch.page == page {
            return Action::None;
        }
        self.turned = Some(Instant::now());
        Action::Redraw
    }

    /// Keys that move around the grid. `None` leaves the key to the search
    /// field.
    pub(super) fn grid_key(&mut self, key: VIRTUAL_KEY) -> Option<Action> {
        // Escape closes a menu first, over the grid or over results.
        if key == VK_ESCAPE
            && let Some(launch) = &mut self.launch
            && launch.popup.take().is_some()
        {
            return Some(Action::Redraw);
        }
        if !self.on_grid() {
            return None;
        }
        let launch = self.launch.as_mut()?;
        let (dx, dy) = match key {
            VK_LEFT => (-1, 0),
            VK_RIGHT => (1, 0),
            VK_UP => (0, -1),
            VK_DOWN => (0, 1),
            VK_PRIOR | VK_NEXT => {
                launch.turn(if key == VK_NEXT { 1 } else { -1 });
                return Some(Action::Redraw);
            }
            VK_ESCAPE => return Some(Action::Hide),
            VK_RETURN => {
                let slot = launch.selected;
                return Some(slot.map_or(Action::None, |slot| self.open_slot(slot)));
            }
            _ => return None,
        };
        launch.selected = launch.screen().neighbour(launch.selected, dx, dy);
        Some(Action::Redraw)
    }

    fn open_slot(&mut self, slot: Slot) -> Action {
        let Some(target) = self
            .launch
            .as_ref()
            .and_then(|launch| launch.entry(slot))
            .map(|entry| entry.target.clone())
        else {
            return Action::None;
        };
        if self.config.learn {
            self.record("", &target);
        }
        Action::Open(target)
    }

    pub(super) fn grid_moved(&mut self, x: f32, y: f32) -> Action {
        let Some(launch) = &mut self.launch else {
            return Action::None;
        };
        if let Some(popup) = &mut launch.popup {
            let hovered = popup.item_at(x, y, launch.width, launch.height);
            if popup.hovered == hovered {
                return Action::None;
            }
            popup.hovered = hovered;
            return Action::Redraw;
        }
        let over = launch
            .screen()
            .at(x, y)
            .filter(|&slot| launch.entry(slot).is_some());
        if over == launch.selected {
            return Action::None;
        }
        launch.selected = over;
        Action::Redraw
    }

    pub(super) fn grid_clicked(&mut self, x: f32, y: f32) -> Action {
        if let Some(action) = self.popup_clicked(x, y) {
            return action;
        }
        let Some(launch) = &mut self.launch else {
            return Action::None;
        };
        match launch.screen().at(x, y) {
            Some(Slot::Search) => Action::None,
            Some(Slot::Page(page)) => {
                launch.page = page;
                launch.selected = None;
                Action::Redraw
            }
            Some(Slot::User) => Action::Open("ms-settings:yourinfo".into()),
            Some(Slot::Power) => {
                launch.confirming = None;
                launch.hold = None;
                launch.popup = Some(Popup {
                    items: vec![
                        Choice::Lock,
                        Choice::Sleep,
                        Choice::SignOut,
                        Choice::Restart,
                        Choice::ShutDown,
                    ],
                    at: (x, y - 8.0),
                    hovered: None,
                });
                Action::Redraw
            }
            Some(slot) => self.open_slot(slot),
            // As in Launchpad, a click on the background closes it.
            None => Action::Hide,
        }
    }

    /// A click while a menu is open: on one of its items, or away from it.
    /// `None` when there is no menu.
    pub(super) fn popup_clicked(&mut self, x: f32, y: f32) -> Option<Action> {
        let launch = self.launch.as_mut()?;
        let popup = launch.popup.as_ref()?;
        let Some(index) = popup.item_at(x, y, launch.width, launch.height) else {
            launch.popup = None;
            return Some(Action::Redraw);
        };
        let choice = popup.items[index].clone();
        if choice.confirms() && launch.confirming != Some(index) {
            launch.confirming = Some(index);
            return Some(Action::Redraw);
        }
        launch.popup = None;
        Some(self.choose(choice))
    }

    /// The options for whatever is under the pointer: an app or file on the
    /// grid, the user, or one of a search's results.
    pub(super) fn item_menu(&mut self, x: f32, y: f32) -> Action {
        // The results may still be those of one keystroke ago.
        self.ensure_search_current();
        if self.launch.is_none() {
            return Action::None;
        }
        let found = if self.on_grid() {
            self.grid_item(x, y)
        } else {
            self.result_item(x, y)
        };
        let Some(launch) = &mut self.launch else {
            return Action::None;
        };
        launch.confirming = None;
        // The app the menu is for stays lifted while it is open.
        let on_app = launch
            .screen()
            .at(x, y)
            .filter(|slot| matches!(slot, Slot::Pinned(_) | Slot::App(_)));
        launch.hold = on_app
            .filter(|_| found.is_some() && self.field.is_empty())
            .map(|slot| (slot, Held::Open));
        launch.popup = found.map(|items| Popup {
            items,
            at: (x, y),
            hovered: None,
        });
        Action::Redraw
    }

    fn grid_item(&self, x: f32, y: f32) -> Option<Vec<Choice>> {
        let launch = self.launch.as_ref()?;
        let Some(slot) = launch.screen().at(x, y) else {
            // Away from everything: the way to what has been hidden.
            return (launch.show_hidden || !self.hidden.is_empty())
                .then(|| vec![Choice::ShowHidden(!launch.show_hidden)]);
        };
        if slot == Slot::User {
            return Some(vec![Choice::AccountSettings, Choice::Lock, Choice::SignOut]);
        }
        let entry = launch.entry(slot)?;
        // A recommended entry is Windows' shortcut to a file; the options are
        // for the file itself.
        if matches!(slot, Slot::Recommended(_)) {
            let file = shell::file_behind(&entry.target);
            return Some(self.choices(file.as_deref().unwrap_or(&entry.target), "", false));
        }
        Some(self.choices(&entry.target, &entry.name, true))
    }

    fn result_item(&mut self, x: f32, y: f32) -> Option<Vec<Choice>> {
        let (left, top) = self.launch.as_ref()?.panel_origin(self.look.width);
        let (x, y) = (x - left, y - top);
        if x < 0.0 || x >= self.look.width {
            return None;
        }
        let row = self.layout().row_at(y)?;
        let entry = &self.rows.get(row)?.entry;
        let (kind, target) = (entry.kind, entry.target.clone());
        let name = entry.name.clone();
        self.selected = row;
        match kind {
            Kind::App => Some(self.choices(&target, &name, true)),
            Kind::File | Kind::Folder => Some(self.choices(&target, &name, false)),
            _ => None,
        }
    }

    /// What can be done with `target`.
    fn choices(&self, target: &str, name: &str, app: bool) -> Vec<Choice> {
        let mut items = vec![Choice::Open(target.to_string())];
        if !app {
            if launchpad::is_runnable(target) {
                items.push(Choice::RunAsAdmin(target.to_string()));
            }
            items.push(Choice::Reveal(target.to_string()));
            items.push(Choice::CopyPath(target.to_string()));
            return items;
        }
        if let Some(path) = shell::file_behind(target) {
            if launchpad::is_runnable(&path) {
                items.push(Choice::RunAsAdmin(path.clone()));
            }
            items.push(Choice::Reveal(path));
        }
        let pinned = self
            .launch
            .as_ref()
            .is_some_and(|launch| launch.pinned.iter().any(|e| e.target == target));
        items.push(if pinned {
            Choice::Unpin(target.to_string())
        } else {
            Choice::Pin(target.to_string())
        });
        items.push(if self.hidden.contains(target) {
            Choice::Unhide(target.to_string())
        } else {
            Choice::Hide(target.to_string())
        });
        items.extend(uninstall::find(target, name).map(Choice::Uninstall));
        items
    }

    /// Lists the apps again after what is hidden has changed.
    fn relist(&mut self) -> Action {
        if let Some(launch) = &mut self.launch {
            launch.selected = None;
            launch.hold = None;
        }
        self.list_apps();
        if let Some(launch) = &mut self.launch {
            // The last page may have emptied.
            launch.turn(0);
        }
        Action::Redraw
    }

    fn choose(&mut self, choice: Choice) -> Action {
        let power: fn() -> windows::core::Result<()> = match choice {
            Choice::Lock => session::lock,
            Choice::Sleep => session::sleep,
            Choice::SignOut => session::sign_out,
            Choice::Restart => session::restart,
            Choice::ShutDown => session::shut_down,
            Choice::Pin(target) | Choice::Unpin(target) => {
                if let Some(launch) = &mut self.launch {
                    let pinned = launch.pinned.iter().any(|e| e.target == target);
                    self.pins.set(&launch.pinned, &target, !pinned);
                    launch.selected = None;
                }
                self.list_apps();
                return Action::Redraw;
            }
            Choice::Open(target) => {
                if self.config.learn {
                    self.record(&self.field.text(), &target);
                }
                self.field.clear();
                return Action::Open(target);
            }
            Choice::RunAsAdmin(path) => {
                self.field.clear();
                return Action::RunAsAdmin(path);
            }
            Choice::Reveal(path) => {
                self.field.clear();
                return Action::Reveal(path);
            }
            Choice::CopyPath(path) => {
                shell::set_clipboard(self.window, &path);
                return Action::Redraw;
            }
            Choice::Uninstall(removal) => {
                self.field.clear();
                return Action::Uninstall(removal);
            }
            Choice::Hide(target) => {
                self.hidden.set(&target, true);
                return self.relist();
            }
            Choice::Unhide(target) => {
                self.hidden.set(&target, false);
                return self.relist();
            }
            Choice::ShowHidden(show) => {
                if let Some(launch) = &mut self.launch {
                    launch.show_hidden = show;
                }
                return self.relist();
            }
            Choice::AccountSettings => return Action::Open("ms-settings:yourinfo".into()),
        };
        Action::Session(power)
    }
}
