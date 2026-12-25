//! The life of the Dock's shelf card (issue #314). Off, it keeps no window,
//! no drop target and no copies; on, it only runs when the shelf changes or
//! files are dragged over it.

use std::time::{Duration, Instant};

use anyhow::Result;
use muelle_config::DockWidget;
use muelle_shell::launcher;
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{KillTimer, SetTimer, WindowFromPoint},
};

use super::{
    App, DOCK_SHELF_TIMER, HIDE_DELAY_MS, HIDE_TIMER, MenuItem, MenuRequest, MenuTarget, Outside,
    dock_media::cursor_pos,
};
use crate::{
    dock_popup::Context,
    dock_shelf::{DropZone, Outcome, PopupEvent, ShelfFace, ShelfPopup},
    menu,
    menubar::ShelfDrag,
    shelf::{self, Listener, Snapshot},
    shell_work::SettingsPage,
    strings,
    weather::{Card, Key, event},
};

const CMD_CLEAR: u32 = 1;
const CMD_SETTINGS: u32 = 2;
const CMD_HIDE: u32 = 3;
/// How often a popup opened by a drag looks whether the pointer left it.
const WATCH_MS: u32 = 400;
/// How long it stays after a drop, to show what was kept.
const AFTER_DROP: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(super) struct State {
    // Before the card whose window it is registered on.
    zone: Option<DropZone>,
    pub(super) card: Option<Card>,
    pub(super) popup: Option<ShelfPopup>,
    hovering: bool,
    snapshot: Snapshot,
    revision: u64,
    /// The files being dragged over it can be kept.
    accepts: bool,
    /// A popup opened by a drag stays at least until then.
    stays_until: Option<Instant>,
}

impl App {
    pub(super) fn dock_shelf_holds_open(&self) -> bool {
        self.dock_shelf.hovering || self.dock_shelf.popup.is_some()
    }

    pub(super) fn dock_shelf_model(&self) -> (u64, &Snapshot) {
        (self.dock_shelf.revision, &self.dock_shelf.snapshot)
    }

    /// Follows the shelf only while the card is on.
    pub(super) fn sync_shelf_listener(&mut self) {
        if self.config.dock_shelf {
            shelf::set_listener(Listener::Dock, self.input.0 as isize);
            self.read_shelf();
        } else {
            shelf::set_listener(Listener::Dock, 0);
            self.close_dock_shelf_popup();
            self.suspend_dock_shelf();
        }
    }

    fn read_shelf(&mut self) {
        let snapshot = shelf::snapshot();
        if self.dock_shelf.snapshot != snapshot {
            self.dock_shelf.snapshot = snapshot;
            self.dock_shelf.revision = self.dock_shelf.revision.wrapping_add(1);
        }
    }

    pub(super) fn dock_shelf_changed(&mut self) -> Result<()> {
        if self.config.dock_shelf {
            self.read_shelf();
            self.sync_dock_shelf();
        }
        Ok(())
    }

    pub(super) fn sync_dock_shelf(&mut self) {
        self.sync_main_shelf();
        self.sync_mirror_card(DockWidget::Shelf);
        self.sync_dock_shelf_popup();
    }

    fn sync_main_shelf(&mut self) {
        let shown = self.config.dock_shelf && self.cards_allowed();
        let key = self
            .stage
            .as_ref()
            .filter(|_| shown)
            .and_then(|stage| {
                Some(Key {
                    placement: stage.places.get(DockWidget::Shelf)?,
                    screen: stage.key.screen,
                    look: stage.key.look,
                    scale: stage.scale,
                    revision: self.dock_shelf.revision,
                    language: strings::language(),
                    temperature_unit: self.config.weather_temperature_unit,
                    style: muelle_config::WeatherStyle::Glass,
                })
            })
            .filter(|key| key.visible_bounds().is_some());
        let Some(key) = key else {
            self.suspend_dock_shelf();
            return;
        };
        let state = &mut self.dock_shelf;
        let face = ShelfFace(&state.snapshot);
        let moved = state
            .card
            .as_ref()
            .is_some_and(|card| card.key.same_surface(key));
        let result = match &mut state.card {
            Some(card) if moved => card.reposition(key),
            Some(card) => card.update(&self.gfx, key, &face),
            None => Card::new(&self.gfx, key, &face).map(|card| {
                state.zone = DropZone::new(card.hwnd());
                state.card = Some(card);
            }),
        };
        if let Err(error) = result {
            self.suspend_dock_shelf();
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("tarjeta de la estantería: {error:#}"));
            return;
        }
        if !moved {
            self.queue_weather_graphics_trim();
        }
    }

    fn sync_dock_shelf_popup(&mut self) {
        if self.dock_shelf.popup.is_none() {
            return;
        }
        let Some(context) = self.dock_shelf_context() else {
            return self.close_dock_shelf_popup();
        };
        // Files dragged over the Dock are what it is open for.
        if self.menu_open || self.drag.is_some() {
            return self.close_dock_shelf_popup();
        }
        let state = &mut self.dock_shelf;
        if let Some(popup) = &mut state.popup
            && let Err(error) = popup.update(&self.gfx, context, &state.snapshot, state.accepts)
        {
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("estantería del dock: {error:#}"));
            self.close_dock_shelf_popup();
        }
    }

    fn suspend_dock_shelf(&mut self) {
        self.dock_shelf.zone = None;
        let card = self.dock_shelf.card.take();
        let popup = self
            .popup_screen
            .is_none()
            .then(|| self.dock_shelf.popup.take())
            .flatten();
        if card.is_some() || popup.is_some() {
            self.queue_weather_graphics_trim();
        }
        self.clock.drag = self
            .clock
            .drag
            .take()
            .filter(|drag| drag.widget != DockWidget::Shelf);
        if std::mem::take(&mut self.dock_shelf.hovering) {
            self.hide_dock_after_shelf();
        }
    }

    fn hide_dock_after_shelf(&self) {
        if self.config.hides_automatically() {
            // SAFETY: A one-shot timer on our own window.
            unsafe {
                SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None);
            }
        }
    }

    pub(super) fn dock_shelf_after_menu(&mut self, pointer: HWND) {
        self.dock_shelf.hovering = self
            .dock_shelf
            .card
            .as_ref()
            .is_some_and(|card| card.track_after_menu(pointer == card.hwnd()));
    }

    pub(super) fn refresh_dock_shelf_backdrops(&self) -> Result<()> {
        if let Some(card) = &self.dock_shelf.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        if let Some(popup) = &self.dock_shelf.popup {
            popup.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    fn dock_shelf_context(&self) -> Option<Context> {
        self.popup_context(DockWidget::Shelf)
    }

    /// Opens the popup over the card; `dropping` when files dragged over it
    /// open it.
    fn open_dock_shelf(&mut self, dropping: bool) -> Result<()> {
        let Some(context) = self.dock_shelf_context() else {
            return Ok(());
        };
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        self.close_card_popups();
        self.suspend_companion();
        if !dropping {
            self.on_mouse_leave()?;
            self.hovering = false;
            self.hovered = None;
            self.amount.target = 0.0;
        }
        match ShelfPopup::open(
            &self.gfx,
            context,
            self.dock_shelf.snapshot.clone(),
            dropping,
        ) {
            Ok(popup) => {
                if !popup.has_keyboard() {
                    // SAFETY: A timer on our own window, ended on closing.
                    unsafe {
                        SetTimer(Some(self.input), DOCK_SHELF_TIMER, WATCH_MS, None);
                    }
                }
                self.dock_shelf.popup = Some(popup);
            }
            Err(error) => {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("abrir estantería del dock: {error:#}"));
            }
        }
        self.render()
    }

    pub(super) fn close_dock_shelf_popup(&mut self) {
        if self.dock_shelf.popup.take().is_none() {
            return;
        }
        self.dock_shelf.stays_until = None;
        // SAFETY: A timer on our own window; reads the window under the pointer.
        let pointer = unsafe {
            let _ = KillTimer(Some(self.input), DOCK_SHELF_TIMER);
            WindowFromPoint(cursor_pos())
        };
        self.queue_weather_graphics_trim();
        self.dock_shelf_after_menu(pointer);
        self.hide_dock_after_shelf();
    }

    /// Closes a popup that has no keyboard to lose once the pointer is
    /// neither on it nor on its card.
    pub(super) fn dock_shelf_tick(&mut self) -> Result<()> {
        // SAFETY: Reads the window under the pointer.
        let pointer = unsafe { WindowFromPoint(cursor_pos()) };
        let over = self
            .dock_shelf
            .popup
            .as_ref()
            .is_some_and(|popup| popup.hwnd() == pointer)
            || self
                .site_card(DockWidget::Shelf)
                .is_some_and(|card| card.hwnd() == pointer);
        let stays = self
            .dock_shelf
            .stays_until
            .is_some_and(|until| Instant::now() < until);
        if over || stays || self.dock_shelf.accepts {
            return Ok(());
        }
        self.close_dock_shelf_popup();
        self.render()
    }

    /// Whether `window` is one of the Dock's that keeps the files dropped on it.
    pub(super) fn takes_shelf_files(&self, window: isize) -> bool {
        self.shelf_card_site(window).is_some()
            || self
                .dock_shelf
                .popup
                .as_ref()
                .is_some_and(|popup| popup.hwnd().0 as isize == window)
    }

    /// Files dragged over the card or its popup. Returns whether a drop there
    /// would keep a copy.
    pub(super) fn dock_shelf_drag(&mut self, window: isize, event: ShelfDrag) -> Result<bool> {
        match event {
            ShelfDrag::Enter(files, _) => {
                self.dock_shelf.accepts = shelf::accepts(&files);
                if !self.dock_shelf.accepts {
                    return Ok(false);
                }
                if let Some(site) = self.shelf_card_site(window)
                    && (self.dock_shelf.popup.is_none() || self.popup_screen != site)
                {
                    self.close_card_popups();
                    self.popup_screen = site;
                    self.open_dock_shelf(true)?;
                } else {
                    self.sync_dock_shelf_popup();
                }
                Ok(true)
            }
            ShelfDrag::Over(_) => Ok(self.dock_shelf.accepts),
            ShelfDrag::Leave => {
                self.dock_shelf.accepts = false;
                self.sync_dock_shelf_popup();
                Ok(false)
            }
            ShelfDrag::Drop(files) => {
                let kept = std::mem::take(&mut self.dock_shelf.accepts);
                if kept {
                    self.dock_shelf.stays_until = Some(Instant::now() + AFTER_DROP);
                    shelf::add(files);
                }
                self.sync_dock_shelf_popup();
                Ok(kept)
            }
        }
    }

    pub(super) fn handle_dock_shelf_popup_event(
        &mut self,
        hwnd: HWND,
        event: PopupEvent,
    ) -> Result<()> {
        let Some(popup) = self
            .dock_shelf
            .popup
            .as_mut()
            .filter(|popup| popup.hwnd() == hwnd)
        else {
            return Ok(());
        };
        match popup.handle_event(event) {
            Outcome::Stay => return Ok(()),
            Outcome::Close => {}
            Outcome::Open(id) => {
                let Some(path) = shelf::path(id) else {
                    return Ok(());
                };
                let at = cursor_pos();
                let origin = launcher::Origin {
                    hwnd: hwnd.0 as isize,
                    x: at.x,
                    y: at.y,
                };
                if let Err(error) = launcher::open_from(&path.to_string_lossy(), origin) {
                    muelle_shell::log::line(&format!(
                        "estantería: abrir `{}`: {error}",
                        path.display()
                    ));
                }
            }
        }
        self.close_dock_shelf_popup();
        self.render()
    }

    pub(super) fn dock_shelf_card_event(&mut self, ev: usize) -> Result<Option<Outside>> {
        if ev <= event::ENTER {
            self.dock_shelf.hovering = ev == event::ENTER;
            self.card_hover(ev == event::ENTER)?;
            return Ok(None);
        }
        if self.drag.is_some() || self.drag_over || self.switching {
            return Ok(None);
        }
        if ev == event::CLICK {
            if self.dock_shelf.popup.is_some() {
                self.close_dock_shelf_popup();
                self.render()?;
            } else {
                self.open_dock_shelf(false)?;
            }
            return Ok(None);
        }
        if ev != event::MENU {
            return Ok(None);
        }
        self.close_dock_shelf_popup();
        let Some(context) = self.dock_shelf_context() else {
            return Ok(None);
        };
        let text = strings::text();
        let mut items = vec![
            MenuItem::Header(text.shelf_title.to_owned()),
            MenuItem::Separator,
        ];
        if !self.dock_shelf.snapshot.items.is_empty() {
            items.push(MenuItem::action(CMD_CLEAR, text.shelf_clear));
        }
        items.extend([
            MenuItem::action(CMD_SETTINGS, text.settings),
            MenuItem::Separator,
            MenuItem::action(CMD_HIDE, text.remove_from_dock),
        ]);
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Shelf,
            items,
            anchor: POINT {
                x: (context.anchor.left + context.anchor.right) / 2,
                y: context.anchor.top,
            },
            placement: self
                .site_stage()
                .map_or(menu::Placement::Above, super::Stage::menu_placement),
            look: context.look,
        })))
    }

    pub(super) fn dock_shelf_command(
        &mut self,
        command: u32,
        point: POINT,
    ) -> Result<Option<Outside>> {
        match command {
            CMD_CLEAR => shelf::clear(),
            CMD_SETTINGS => {
                return Ok(Some(Outside::OpenSettings {
                    page: SettingsPage::Any,
                    point,
                }));
            }
            CMD_HIDE => {
                muelle_config::update_preferences(
                    &muelle_config::default_path(),
                    serde_json::Map::from_iter([("dockShelf".to_owned(), false.into())]),
                )?;
                self.config.dock_shelf = false;
                self.sync_shelf_listener();
                if !self.config.shelf() {
                    shelf::clear();
                }
                self.refresh_dock()?;
                self.hide_if_unused()?;
            }
            _ => {}
        }
        Ok(None)
    }
}
