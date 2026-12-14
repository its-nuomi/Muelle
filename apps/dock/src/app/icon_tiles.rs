//! A Dock item's tile color, chosen from its menu (issue #195).

use anyhow::Result;
use muelle_config::IconPlate;
use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT},
    UI::Controls::Dialogs::{CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW},
};

use super::{App, CMD_ICON_COLOR, CMD_QUIT_APP, MenuRequest, MenuTarget, Outside, Role};
use crate::{
    menu::MenuItem,
    strings::text,
    tiles::{PALETTE, swatch},
};

/// The colors' menu: its commands.
const AUTOMATIC: u32 = 1;
const MORE: u32 = 2;
const NONE: u32 = 3;
/// The first of the palette's colors, in `PALETTE` order.
const COLOR: u32 = 10;
/// A swatch's side in pixels; the menu scales it to its icons' size.
const SWATCH: u32 = 32;

/// Whether a Dock item of `role` is drawn on a tile. Start is a tile of its
/// own; a group's tile holds its apps; a window is its thumbnail.
pub(super) fn tiled(role: Role) -> bool {
    matches!(
        role,
        Role::App | Role::Folder | Role::PinnedFolder | Role::Trash | Role::Shortcuts
    )
}

/// Adds "Icon color…" to an item's menu, before quitting the app.
pub(super) fn add_item(items: &mut Vec<MenuItem>) {
    let at = items
        .iter()
        .position(|item| {
            matches!(
                item,
                MenuItem::Action {
                    command: CMD_QUIT_APP,
                    ..
                }
            )
        })
        // Before the separator above "Quit".
        .map_or(items.len(), |quit| quit.saturating_sub(1));
    items.splice(
        at..at,
        [
            MenuItem::Separator,
            MenuItem::action(CMD_ICON_COLOR, text().icon_color),
        ],
    );
}

impl App {
    /// The colors' menu for the Dock item `id`, where its menu was.
    pub(super) fn icon_color_menu(&self, id: String, anchor: POINT) -> Option<Outside> {
        let stage = self.stage.as_ref()?;
        let t = text();
        let chosen = self.config.icon_plate(&id);
        let action = |command, label: &str, checked, icon| MenuItem::Action {
            command,
            label: label.to_owned(),
            checked,
            enabled: true,
            icon,
        };
        let mut items = vec![
            action(AUTOMATIC, t.icon_color_auto, chosen.is_none(), None),
            MenuItem::Separator,
        ];
        for (index, (&color, name)) in PALETTE.iter().zip(t.tile_colors).enumerate() {
            items.push(action(
                COLOR + index as u32,
                name,
                chosen == Some(IconPlate::Color(color)),
                Some(swatch(color, SWATCH)),
            ));
        }
        let custom = matches!(chosen, Some(IconPlate::Color(color)) if !PALETTE.contains(&color));
        items.push(MenuItem::Separator);
        items.push(action(MORE, t.icon_color_more, custom, None));
        items.push(action(
            NONE,
            t.icon_color_none,
            chosen == Some(IconPlate::None),
            None,
        ));
        Some(Outside::Menu(MenuRequest {
            gfx: self.gfx.clone(),
            target: MenuTarget::IconColor { id },
            items,
            anchor,
            placement: stage.menu_placement(),
            look: crate::appearance::current(),
        }))
    }

    pub(super) fn icon_color_command(
        &mut self,
        id: String,
        command: u32,
    ) -> Result<Option<Outside>> {
        let plate = match command {
            AUTOMATIC => None,
            NONE => Some(IconPlate::None),
            MORE => {
                let initial = match self.config.icon_plate(&id) {
                    Some(IconPlate::Color(color)) => Some(color),
                    _ => None,
                };
                return Ok(Some(Outside::PickIconColor { id, initial }));
            }
            command if (COLOR..COLOR + PALETTE.len() as u32).contains(&command) => {
                Some(IconPlate::Color(PALETTE[(command - COLOR) as usize]))
            }
            _ => return Ok(None),
        };
        self.set_icon_plate(&id, plate).map(|()| None)
    }

    /// Saves the tile chosen for `id` (`None`: the automatic one) and redraws
    /// the Dock with it, as a change saved in Settings would.
    pub(super) fn set_icon_plate(&mut self, id: &str, plate: Option<IconPlate>) -> Result<()> {
        let mut colors = self.config.icon_tile_colors.clone();
        colors.retain(|key, _| !key.eq_ignore_ascii_case(id));
        if let Some(plate) = plate {
            colors.insert(id.to_owned(), plate.stored());
        }
        let patch = serde_json::Map::from_iter([(
            "iconTileColors".to_owned(),
            serde_json::to_value(colors)?,
        )]);
        let saved = muelle_config::update_preferences(&muelle_config::default_path(), patch)?;
        self.apply_saved_config(saved)
    }
}

/// Windows' color dialog, opened on `initial` with the palette among its
/// custom colors. `None` when cancelled.
pub(super) fn pick_color(owner: HWND, initial: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let colorref = |[red, green, blue]: [u8; 3]| {
        COLORREF(u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16)
    };
    let mut custom = [colorref([0xff; 3]); 16];
    for (slot, &color) in custom.iter_mut().zip(PALETTE.iter()) {
        *slot = colorref(color);
    }
    let mut choose = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: colorref(initial.unwrap_or(PALETTE[7])),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_ANYCOLOR | CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    // SAFETY: `choose` and the custom colors it points at outlive the modal
    // dialog, which returns before this function does.
    let picked = unsafe { ChooseColorW(&mut choose) }.as_bool();
    picked.then(|| {
        let value = choose.rgbResult.0;
        [value as u8, (value >> 8) as u8, (value >> 16) as u8]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_color_item_goes_before_quitting_and_at_the_end_otherwise() {
        let command = |item: &MenuItem| match item {
            MenuItem::Action { command, .. } => Some(*command),
            _ => None,
        };
        let mut running = vec![
            MenuItem::action(1, "Open"),
            MenuItem::Separator,
            MenuItem::action(CMD_QUIT_APP, "Quit"),
        ];
        add_item(&mut running);
        let commands: Vec<_> = running.iter().map(command).collect();
        assert_eq!(
            commands,
            [
                Some(1),
                None,
                Some(CMD_ICON_COLOR),
                None,
                Some(CMD_QUIT_APP)
            ]
        );
        let mut closed = vec![MenuItem::action(1, "Open")];
        add_item(&mut closed);
        assert_eq!(
            closed.iter().map(command).collect::<Vec<_>>(),
            [Some(1), None, Some(CMD_ICON_COLOR)]
        );
        assert!(tiled(Role::App) && tiled(Role::Trash) && tiled(Role::PinnedFolder));
        assert!(!tiled(Role::Start) && !tiled(Role::Group) && !tiled(Role::Window));
    }
}
