//! DPI/theme-aware icon and label cache; bounded shell asset delivery.

use anyhow::Result;
use muelle_config::{ExplorerIcon, IconPlate, StartIcon};
use muelle_core::frame::DockEdge;
use muelle_shell::{icons::IconImage, recycle_bin, tracker};

use crate::{assets::fallback_name, strings::text};

use super::{
    App, Asset, GROUP_LABEL_CHARS, Role, START_ID, WINDOW_TITLE_CHARS, preferences::explorer_id,
    shorten, window_of,
};

/// The Windows logo with no tile under it, as a fraction of the tile's side:
/// about as large as the art on the tiles beside it.
const LOGO_ALONE: f32 = 0.76;

impl App {
    /// `wanted` is the pixel side icons are drawn at: their magnified size.
    pub(super) fn prepare_assets(
        &mut self,
        wanted: u32,
        scale: f32,
        look: crate::appearance::Look,
        edge: DockEdge,
    ) {
        let light = look.light;
        // Loaded again, with the other picture, only when the choice changes.
        let finder = (self.config.explorer_icon == ExplorerIcon::Finder)
            .then(crate::assets::finder_icon)
            .flatten();
        self.icons.replace_icon(&explorer_id(), finder);
        let tiles = self.icon_tiles();
        // Names kept while their icons are drawn again on other tiles.
        let mut kept = std::collections::HashMap::new();
        if self.assets_for != Some((scale, look, wanted, edge)) {
            let labels_valid =
                self.assets_for
                    .is_some_and(|(prev_scale, prev_look, _, prev_edge)| {
                        prev_scale == scale && prev_look.light == light && prev_edge == edge
                    });
            if labels_valid {
                for (id, asset) in self.assets.drain() {
                    if asset.drawn_for.is_empty() && window_of(&id).is_none() {
                        kept.insert(id, (asset.label, asset.label_text));
                    }
                }
            } else {
                self.assets.clear();
                self.remove_label = None;
            }
            self.placeholder = None;
            self.assets_for = Some((scale, look, wanted, edge));
            self.tiles_for = tiles;
        } else if self.tiles_for != tiles {
            // Only the icons whose tile changed: one color chosen redraws one
            // icon, and no name.
            let changed = retiled(self.tiles_for.as_ref(), tiles.as_ref());
            self.tiles_for = tiles;
            let ids: Vec<String> = self
                .assets
                .iter()
                .filter(|(id, asset)| {
                    asset.drawn_for.is_empty()
                        && window_of(id).is_none()
                        && changed
                            .as_ref()
                            .is_none_or(|ids| ids.contains(&id.to_lowercase()))
                })
                .map(|(id, _)| id.clone())
                .collect();
            for id in ids {
                if let Some(asset) = self.assets.remove(&id) {
                    kept.insert(id, (asset.label, asset.label_text));
                }
            }
        }
        if self.remove_label.is_none() {
            self.remove_label = self.gfx.label_brush(text().remove, scale, light, edge).ok();
        }
        if self.placeholder.is_none() {
            self.placeholder = self.gfx.placeholder_brush(wanted, light).ok();
        }
        let all_entries = (self.config.dock_all_displays
            && self.config.dock_apps == muelle_config::DockApps::Display)
            .then(|| self.current_entries());
        let entries = all_entries.as_deref().unwrap_or(&self.entries);
        for entry in entries {
            // A separator is a line: no icon, no name.
            let Some(id) = entry.id.as_ref().filter(|_| entry.role != Role::Separator) else {
                continue;
            };
            if entry.role == Role::Group {
                if self
                    .assets
                    .get(id)
                    .is_some_and(|asset| asset.drawn_for == entry.members)
                {
                    continue;
                }
                // Every app is asked for, not only the four on the tile: the
                // unfolded group shows them all.
                for member in &entry.members {
                    let _ = self.icons.get(member, "");
                }
                let images: Vec<Option<&IconImage>> = entry
                    .members
                    .iter()
                    .take(4)
                    .map(|member| self.icons.peek(member, "").map(|visual| &visual.icon))
                    .collect();
                let icon = self
                    .gfx
                    .group_brush(
                        wanted,
                        &images,
                        entry.members.len(),
                        crate::scene::Theme::new(look).group_style(),
                    )
                    .inspect_err(|error| eprintln!("muelle: icono del grupo `{id}`: {error:#}"))
                    .ok()
                    .or_else(|| self.placeholder.clone());
                let names: Vec<String> = entry
                    .members
                    .iter()
                    .map(|member| {
                        self.icons
                            .peek(member, "")
                            .map_or_else(|| fallback_name(member), |visual| visual.name.clone())
                    })
                    .collect();
                let label_text = shorten(&names.join(", "), GROUP_LABEL_CHARS);
                let label = self
                    .gfx
                    .label_brush(&label_text, scale, light, edge)
                    .inspect_err(|error| eprintln!("muelle: etiqueta del grupo `{id}`: {error:#}"))
                    .ok();
                self.assets.insert(
                    id.clone(),
                    Asset {
                        icon,
                        label,
                        label_text,
                        drawn_for: entry.members.clone(),
                    },
                );
                continue;
            }
            let variant = if id == recycle_bin::PARSING_NAME {
                if self.bin_full {
                    recycle_bin::FULL
                } else {
                    recycle_bin::EMPTY
                }
            } else {
                ""
            };
            let visual = if id == START_ID || window_of(id).is_some() {
                None
            } else {
                self.icons.get(id, variant)
            };
            if self.assets.contains_key(id) {
                continue;
            }
            if let Some(hwnd) = window_of(id) {
                let title = shorten(&tracker::title(hwnd), WINDOW_TITLE_CHARS);
                let label = self.gfx.label_brush(&title, scale, light, edge).ok();
                self.assets.insert(
                    id.clone(),
                    Asset {
                        icon: None,
                        label,
                        label_text: title,
                        drawn_for: Vec::new(),
                    },
                );
                continue;
            }
            if id == START_ID {
                // While every icon is on a tile, Start's tile matches their
                // margin and inner glyph proportion.
                let (inset, logo_fraction) = if self.config.icon_tiles {
                    let inset = crate::tiles::inset_for(self.config.icon_tile_scale);
                    let tile_ratio = (1.0 - 2.0 * inset) / (1.0 - 2.0 * crate::tiles::INSET);
                    let art_factor = crate::tiles::inner_art_factor(self.config.icon_tile_scale);
                    (inset, 0.44 * tile_ratio * art_factor)
                } else {
                    (0.08, 0.44)
                };
                let icon = match self.config.start_icon {
                    StartIcon::Tile => self.gfx.start_brush(wanted, inset, logo_fraction),
                    // With no tile, the logo spans most of the tile's place.
                    StartIcon::Logo => self
                        .gfx
                        .start_logo_brush(wanted, (1.0 - 2.0 * inset) * LOGO_ALONE),
                }
                .ok();
                let (label, label_text) = kept.remove(id).unwrap_or_else(|| {
                    let label_text = text().start.to_owned();
                    (
                        self.gfx.label_brush(&label_text, scale, light, edge).ok(),
                        label_text,
                    )
                });
                self.assets.insert(
                    id.clone(),
                    Asset {
                        icon,
                        label,
                        label_text,
                        drawn_for: Vec::new(),
                    },
                );
                continue;
            }
            // A missing icon should not prevent the rest of the dock from rendering.
            let icon = visual
                .and_then(|visual| {
                    let image = visual.unbadged.as_ref().unwrap_or(&visual.icon);
                    let side = wanted.min(image.width);
                    let glyph = if self.config.icon_tiles {
                        *self
                            .glyphs
                            .entry((id.clone(), variant))
                            .or_insert_with(|| crate::tiles::Glyph::measure(image))
                    } else {
                        None
                    };
                    let tiled = tiled_icon(&self.config, id, image, glyph, side);
                    self.gfx
                        .icon_brush(tiled.as_ref().unwrap_or(image), side)
                        .inspect_err(|error| eprintln!("muelle: icono de `{id}`: {error:#}"))
                        .ok()
                })
                .or_else(|| self.placeholder.clone());
            let (label, name) = kept.remove(id).unwrap_or_else(|| {
                let name = visual.map_or_else(|| fallback_name(id), |visual| visual.name.clone());
                let label = self
                    .gfx
                    .label_brush(&name, scale, light, edge)
                    .inspect_err(|error| eprintln!("muelle: etiqueta de `{id}`: {error:#}"))
                    .ok();
                (label, name)
            });
            self.assets.insert(
                id.clone(),
                Asset {
                    icon,
                    label,
                    label_text: name,
                    drawn_for: Vec::new(),
                },
            );
        }
        self.assets
            .retain(|id, _| entries.iter().any(|entry| entry.id.as_ref() == Some(id)));
        self.glyphs
            .retain(|(id, _), _| entries.iter().any(|entry| entry.id.as_ref() == Some(id)));
        let windows = &self.windows;
        let explorer = explorer_id();
        // The apps in groups keep their icons: their group's tile and its
        // unfolded view draw them.
        self.icons.retain(|id| {
            id == explorer
                || entries.iter().any(|entry| {
                    entry.id.as_deref() == Some(id) || entry.members.iter().any(|app| app == id)
                })
                || windows.iter().any(|window| window.app_id == id)
        });
    }

    /// The Start button's picture changed: drawn again on the next refresh,
    /// on the Dock and its copies on other displays.
    pub(super) fn redraw_start(&mut self) {
        self.assets.remove(START_ID);
        for mirror in &mut self.dock_mirrors {
            mirror.stage = None;
        }
        self.stage = None;
    }

    /// The per-app tiles, when every icon is on a tile (#195).
    pub(super) fn icon_tiles(&self) -> Option<super::IconTiles> {
        self.config.icon_tiles.then(|| {
            (
                crate::tiles::Style::of(&self.config),
                self.config.icon_tile_scale,
                self.config.icon_tile_colors.clone(),
            )
        })
    }

    pub(super) fn assets_ready(&mut self) -> Result<()> {
        let loaded = self.icons.collect();
        if loaded.is_empty() {
            return Ok(());
        }
        for id in &loaded {
            self.assets.remove(id);
            self.glyphs.retain(|(key_id, _), _| key_id != id);
            self.names.remove(id);
        }
        // A group's tile and label show its apps' icons and names.
        let groups: Vec<String> = self
            .entries
            .iter()
            .filter(|entry| entry.members.iter().any(|app| loaded.contains(app)))
            .filter_map(|entry| entry.id.clone())
            .collect();
        for id in &groups {
            self.assets.remove(id);
        }
        if self.prune_duplicate_recent(std::time::Instant::now()) {
            super::preferences::save_settings(&self.roster, &self.config);
        }
        // Mirror scenes also retained the previous placeholder/brush. Their
        // entries can stay identical while an icon finishes loading.
        for mirror in &mut self.dock_mirrors {
            mirror.stage = None;
        }
        self.stage = None;
        self.refresh()?;
        self.update_menu_bar_app()
    }
}

/// The Dock items (lowercase) whose tile differs between `before` and
/// `after`; `None` for every item, when tiles were turned on or off.
fn retiled(
    before: Option<&super::IconTiles>,
    after: Option<&super::IconTiles>,
) -> Option<std::collections::BTreeSet<String>> {
    let (before, after) = (before?, after?);
    // Another style or tile scale changes every tile.
    if before.0 != after.0 || before.1 != after.1 {
        return None;
    }
    let lower = |tiles: &super::IconTiles| -> std::collections::BTreeMap<String, String> {
        tiles
            .2
            .iter()
            .map(|(id, tile)| (id.to_lowercase(), tile.clone()))
            .collect()
    };
    let (before, after) = (lower(before), lower(after));
    Some(
        before
            .keys()
            .chain(after.keys())
            .filter(|id| before.get(*id) != after.get(*id))
            .cloned()
            .collect(),
    )
}

/// `image` on its tile, `side` pixels square: the color chosen for `id`, or
/// one taken from the icon. `None` keeps the icon as it is: tiles off, or
/// this item asked to keep its own (#195).
fn tiled_icon(
    config: &muelle_config::Config,
    id: &str,
    image: &IconImage,
    glyph: Option<crate::tiles::Glyph>,
    side: u32,
) -> Option<IconImage> {
    if !config.icon_tiles {
        return None;
    }
    let chosen = match config.icon_plate(id) {
        Some(IconPlate::None) => return None,
        Some(IconPlate::Color(color)) => Some(color),
        None => None,
    };
    let glyph = glyph?;
    let style = crate::tiles::Style::of(config);
    Some(crate::tiles::compose_scaled(
        image,
        &glyph,
        side,
        chosen,
        style,
        config.icon_tile_scale,
    ))
}

#[cfg(test)]
mod tests {
    use super::retiled;

    #[test]
    fn a_color_chosen_redraws_that_icon_alone() {
        let tiles = |scale: u32, pairs: &[(&str, &str)]| -> super::super::IconTiles {
            let colors = pairs
                .iter()
                .map(|(id, tile)| ((*id).to_owned(), (*tile).to_owned()))
                .collect();
            (crate::tiles::Style::Light, scale, colors)
        };
        let before = tiles(100, &[("A.exe", "#ff0000"), ("b.exe", "none")]);
        let after = tiles(100, &[("a.exe", "#ff0000"), ("c.exe", "#00ff00")]);
        let changed = retiled(Some(&before), Some(&after));
        assert_eq!(
            changed.map(|ids| ids.into_iter().collect::<Vec<_>>()),
            Some(vec!["b.exe".to_owned(), "c.exe".to_owned()])
        );
        let scaled = tiles(115, &[("a.exe", "#ff0000"), ("c.exe", "#00ff00")]);
        assert_eq!(retiled(Some(&after), Some(&scaled)), None);
        assert_eq!(retiled(None, Some(&after)), None);
        assert_eq!(retiled(Some(&before), None), None);
    }
}
