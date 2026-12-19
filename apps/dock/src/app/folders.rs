//! Pinned dock folders and their glass stack popup (issue #176).

use anyhow::Result;
use muelle_config::{FolderSort, FolderView, PinnedFolder};
use muelle_core::magnify::magnify;
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

use crate::{
    folder_stack_view::{FolderStackView, StackAction, StackPlacement},
    menu::{self, MenuItem},
    scene::Theme,
    strings::text,
};

use super::{
    App, CMD_OPEN, CMD_REVEAL, HIDE_DELAY_MS, HIDE_TIMER, MenuRequest, MenuTarget, Outside, Role,
    Stage, preferences::save_pinned_folders,
};

pub(super) fn normalize_folder_path(path: &str) -> Option<String> {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    let normalized = if trimmed.len() == 2 && trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_owned()
    };
    if normalized.is_empty() || normalized.chars().any(char::is_control) {
        None
    } else {
        Some(normalized)
    }
}

impl App {
    pub(super) fn pinned_folder(&self, path: &str) -> Option<&PinnedFolder> {
        self.config
            .pinned_folders
            .iter()
            .find(|folder| folder.path.eq_ignore_ascii_case(path))
    }

    pub(super) fn open_folder_stack(&mut self, path: &str) -> Result<Option<Outside>> {
        let Some(folder) = self.pinned_folder(path).cloned() else {
            return Ok(None);
        };
        if folder.view == FolderView::List {
            return self.folder_menu_sorted(folder.path, folder.sort);
        }
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        let Some(stage) = &self.stage else {
            return Ok(None);
        };
        let Some(index) = self.entries.iter().position(|entry| {
            entry.role == Role::PinnedFolder && entry.id.as_deref() == Some(path)
        }) else {
            return Ok(None);
        };
        let state = magnify(
            &stage.layout,
            self.cursor,
            self.amount.value,
            &stage.magnifier,
        );
        let Some(rect) = state.rects.get(index) else {
            return Ok(None);
        };
        let anchor = stage.screen_rect(*rect);
        let (icon, scale) = (stage.icon.round(), stage.scale);
        let theme = Theme::new(stage.key.look);
        let (screen, edge) = (stage.key.screen, stage.frame.edge);
        self.folder_stack = Some(FolderStackView::show(
            &self.gfx,
            folder.path,
            folder.view,
            folder.sort,
            &StackPlacement {
                anchor,
                screen,
                edge,
                scale,
                icon,
                theme,
                dock: self.input,
            },
        )?);
        self.render()?;
        Ok(None)
    }

    pub(super) fn close_folder_stack(&mut self) {
        if self.folder_stack.take().is_some()
            && self.config.hides_automatically()
            && !self.hovering
            && self.drag.is_none()
        {
            // SAFETY: Timer on our own input window.
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
    }

    pub(super) fn folder_stack_moved(&mut self, primary_down: bool) -> Result<Option<Outside>> {
        let Some(view) = &mut self.folder_stack else {
            return Ok(None);
        };
        if !primary_down && view.has_pressed() {
            view.cancel_press();
        } else if let Some(path) = view.drag_started(primary_down)? {
            // Release capture and dismiss the stack before entering the modal OLE drag loop.
            self.close_folder_stack();
            return Ok(Some(Outside::DragFile(path)));
        }
        view.update(&self.gfx)?;
        Ok(None)
    }

    pub(super) fn folder_stack_released(&mut self) -> Result<Option<Outside>> {
        let Some(view) = &mut self.folder_stack else {
            return Ok(None);
        };
        match view.release(&self.gfx)? {
            StackAction::Open(path) => {
                self.close_folder_stack();
                Ok(Some(Outside::Open(path)))
            }
            StackAction::Dismiss => {
                self.close_folder_stack();
                Ok(None)
            }
            StackAction::Nothing => Ok(None),
        }
    }

    pub(super) fn folder_stack_menu(&mut self) -> Result<Option<Outside>> {
        let Some(view) = &self.folder_stack else {
            return Ok(None);
        };
        let Some((path, point)) = view.right_click_item()? else {
            return Ok(None);
        };
        self.close_folder_stack();
        let placement = self
            .stage
            .as_ref()
            .map_or(menu::Placement::Above, Stage::menu_placement);
        let t = text();
        let items = vec![
            MenuItem::action(CMD_OPEN, t.open),
            MenuItem::action(CMD_REVEAL, t.show_in_explorer),
        ];
        Ok(Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::Entry {
                id: path,
                role: Role::Folder,
                windows: Vec::new(),
                end_task: None,
                jump: Vec::new(),
            },
            items,
            anchor: point,
            placement,
            look: crate::appearance::current(),
        })))
    }

    pub(super) fn folder_stack_scroll(&mut self, delta: i16) -> Result<()> {
        if let Some(view) = &mut self.folder_stack {
            view.scroll(&self.gfx, delta)?;
        }
        Ok(())
    }

    pub(super) fn pin_folder(&mut self, path: String) -> Result<()> {
        let Some(path) = normalize_folder_path(&path) else {
            return Ok(());
        };
        if self.pinned_folder(&path).is_some() {
            return Ok(());
        }
        self.config.pinned_folders.push(PinnedFolder {
            path,
            view: FolderView::Grid,
            sort: FolderSort::Name,
        });
        save_pinned_folders(&self.config);
        self.refresh()
    }

    pub(super) fn unpin_folder(&mut self, path: &str) -> Result<()> {
        if self
            .folder_stack
            .as_ref()
            .is_some_and(|view| view.root_folder.eq_ignore_ascii_case(path))
        {
            self.close_folder_stack();
        }
        let before = self.config.pinned_folders.len();
        self.config
            .pinned_folders
            .retain(|folder| !folder.path.eq_ignore_ascii_case(path));
        if self.config.pinned_folders.len() != before {
            save_pinned_folders(&self.config);
            self.refresh()?;
        }
        Ok(())
    }

    pub(super) fn set_folder_view(&mut self, path: &str, view: FolderView) -> Result<()> {
        if let Some(folder) = self
            .config
            .pinned_folders
            .iter_mut()
            .find(|folder| folder.path.eq_ignore_ascii_case(path))
        {
            folder.view = view;
            save_pinned_folders(&self.config);
        }
        Ok(())
    }

    pub(super) fn set_folder_sort(&mut self, path: &str, sort: FolderSort) -> Result<()> {
        if let Some(folder) = self
            .config
            .pinned_folders
            .iter_mut()
            .find(|folder| folder.path.eq_ignore_ascii_case(path))
        {
            folder.sort = sort;
            save_pinned_folders(&self.config);
        }
        Ok(())
    }
}
