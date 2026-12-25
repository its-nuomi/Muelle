//! Persisted dock preferences, pinned apps and menu-bar coordination.

use std::{env, path::Path};

use anyhow::{Context, Result};
use muelle_config::{Config, DockGroup, MenuBarIcon};
use muelle_core::roster::{Group, Roster};
use muelle_shell::{
    pins::taskbar_pins,
    system::{monitor_at, monitor_rects, primary_monitor},
    tracker::{self, normalize_id},
};

use crate::{
    assets::fallback_name,
    menubar::{MenuBar, MenuBarWidgets},
    strings,
};

use super::{App, Role};

pub(super) fn explorer_id() -> String {
    normalize_id(&format!(
        "{}\\explorer.exe",
        env::var("WINDIR").unwrap_or_default()
    ))
}

fn is_legacy_explorer_pin(id: &str) -> bool {
    id.strip_prefix("shell:AppsFolder\\")
        .is_some_and(|aumid| aumid.eq_ignore_ascii_case(muelle_shell::pins::EXPLORER_APP_ID))
}

/// Replaces any `shell:AppsFolder\Microsoft.Windows.Explorer` pin imported by
/// older versions (whose `explorer.exe` windows never carry that AUMID) with
/// the built-in Explorer pin. Returns `(changed, enable_pin_explorer)`.
fn migrate_legacy_explorer_pin(config: &mut Config, roster: &mut Roster) -> (bool, bool) {
    let pinned_legacy: Vec<String> = roster
        .pinned_apps()
        .into_iter()
        .filter(|id| is_legacy_explorer_pin(id))
        .collect();
    let recent_legacy: Vec<String> = roster
        .recent()
        .iter()
        .filter(|id| is_legacy_explorer_pin(id))
        .cloned()
        .collect();
    if pinned_legacy.is_empty() && recent_legacy.is_empty() {
        return (false, false);
    }
    let was_pinned = !pinned_legacy.is_empty();
    for id in &pinned_legacy {
        roster.unpin(id);
    }
    for id in &recent_legacy {
        roster.forget_recent(id);
    }
    let enable = was_pinned && !config.pin_explorer;
    if enable {
        config.pin_explorer = true;
        apply_explorer_pin(roster, true);
    }
    (true, enable)
}

/// Saved settings or, on first launch, the defaults with the apps pinned to
/// the Windows taskbar.
pub(super) fn load_config() -> Config {
    let path = muelle_config::default_path();
    match muelle_config::load(&path) {
        Ok(Some(config)) => config,
        Ok(None) => {
            let pins = taskbar_pins();
            let config = Config {
                pinned: pins.clone(),
                taskbar_pins: Some(pins),
                ..Config::default()
            };
            match muelle_config::update(&path, |saved| Ok(saved.unwrap_or_else(|| config.clone())))
            {
                Ok(saved) => saved,
                Err(error) => {
                    eprintln!("muelle: {error}");
                    config
                }
            }
        }
        Err(error) => {
            // Do not overwrite it; the user may want to repair the file.
            eprintln!("muelle: {error}; se usan los valores por defecto");
            Config::default()
        }
    }
}

/// Apply only Explorer's built-in pin, preserving the order of all other apps.
pub(super) fn apply_explorer_pin(roster: &mut Roster, pinned: bool) {
    let explorer = explorer_id();
    if pinned {
        let before = roster.pinned().iter().find(|id| **id != explorer).cloned();
        roster.pin_before(&explorer, before.as_deref());
    } else {
        roster.unpin(&explorer);
        roster.forget_recent(&explorer);
    }
}

pub(super) fn roster_from(config: &Config) -> Roster {
    let explorer = explorer_id();
    let mut pinned = config.pinned.clone();
    pinned.retain(|id| *id != explorer);
    let groups = config
        .groups
        .iter()
        .map(|group| Group {
            id: group.id.clone(),
            apps: group
                .apps
                .iter()
                .filter(|id| **id != explorer)
                .cloned()
                .collect(),
        })
        .collect();
    let mut roster = Roster::new(pinned, config.recent.clone()).with_groups(groups);
    apply_explorer_pin(&mut roster, config.pin_explorer);
    roster
}

pub(super) fn save_settings(roster: &Roster, config: &Config) {
    if let Err(error) = save_dock_config(&muelle_config::default_path(), roster, config, false) {
        eprintln!("muelle: {error}");
    }
}

pub(super) fn save_dock_config(
    path: &Path,
    roster: &Roster,
    config: &Config,
    toggle_hide: bool,
) -> Result<Config> {
    let saved = muelle_config::update(path, |saved| {
        let mut saved = saved.unwrap_or_else(|| config.clone());
        saved.pinned = roster.pinned().to_vec();
        saved.groups = roster
            .groups()
            .iter()
            .map(|group| DockGroup {
                id: group.id.clone(),
                apps: group.apps.clone(),
            })
            .collect();
        saved.recent = roster.recent().to_vec();
        saved.taskbar_pins.clone_from(&config.taskbar_pins);
        if toggle_hide {
            saved.auto_hide = !saved.hides_automatically();
            saved.smart_hide = false;
        }
        Ok(saved)
    })?;
    Ok(saved)
}

/// Takes the shortcuts folder out of the dock. Only that preference changes
/// on disk: Settings owns the others and may have changed them since.
pub(super) fn forget_shortcuts_folder(config: &Config) -> Result<()> {
    muelle_config::update(&muelle_config::default_path(), |saved| {
        let mut saved = saved.unwrap_or_else(|| config.clone());
        saved.shortcuts_folder = None;
        Ok(saved)
    })?;
    Ok(())
}

/// Persists only the dock-owned `pinned_folders` list without overwriting
/// preferences owned by Settings.
pub(super) fn save_pinned_folders(config: &Config) {
    if let Err(error) = muelle_config::update(&muelle_config::default_path(), |saved| {
        let mut saved = saved.unwrap_or_else(|| config.clone());
        saved.pinned_folders.clone_from(&config.pinned_folders);
        Ok(saved)
    }) {
        eprintln!("muelle: {error}");
    }
}

/// Persists only the order of the menu bar's tray icons.
pub(super) fn save_tray_order(config: &Config) {
    let order = config.menu_bar_tray_order.iter().cloned();
    let patch = serde_json::Map::from_iter([(
        "menuBarTrayOrder".to_owned(),
        serde_json::Value::from_iter(order),
    )]);
    if let Err(error) = muelle_config::update_preferences(&muelle_config::default_path(), patch) {
        muelle_shell::log::line(&format!("orden de la bandeja: {error:#}"));
    }
}

pub(super) fn fixed_item_preference(role: Role) -> Option<&'static str> {
    match role {
        Role::Start => Some("showStart"),
        Role::Folder => Some("showDownloads"),
        Role::Trash => Some("showTrash"),
        _ => None,
    }
}

/// Hides only the shortcut. No folder, file or Windows pin is removed.
pub(super) fn hide_fixed_item(path: &std::path::Path, role: Role) -> Result<Config> {
    let key = fixed_item_preference(role).context("el elemento no es un acceso fijo")?;
    let patch = serde_json::Map::from_iter([(key.to_owned(), serde_json::Value::Bool(false))]);
    Ok(muelle_config::update_preferences(path, patch)?)
}

impl App {
    /// The settings app saved a change: read it and apply what differs.
    pub(super) fn reload_config(&mut self) -> Result<()> {
        self.close_preview();
        self.close_group_view();
        self.close_folder_stack();
        let Ok(Some(saved)) = muelle_config::load(&muelle_config::default_path()) else {
            return Ok(());
        };
        self.apply_saved_config(saved)
    }

    pub(super) fn apply_saved_config(&mut self, saved: Config) -> Result<()> {
        // Pinned and recent apps belong to the dock; the settings app only
        // changes the rest.
        let config = Config {
            pinned: self.config.pinned.clone(),
            groups: self.config.groups.clone(),
            recent: self.config.recent.clone(),
            taskbar_pins: self.config.taskbar_pins.clone(),
            ..saved
        };
        if config == self.config {
            return Ok(());
        }
        if config.weather_temperature_unit != self.config.weather_temperature_unit
            || config.weather_style != self.config.weather_style
        {
            let mut presentation = self.config.clone();
            presentation.weather_temperature_unit = config.weather_temperature_unit;
            presentation.weather_style = config.weather_style;
            if presentation == config {
                // Repaint cached weather only. Keep requests, deadlines, open
                // selections, other popups and the companion untouched.
                self.config = config;
                self.sync_weather();
                return Ok(());
            }
        }
        if config.start_icon != self.config.start_icon {
            self.redraw_start();
        }
        // Slider input affects the Dock alone. Reconfiguring and redrawing the
        // menu bar costs tens of milliseconds and queues stale preview steps.
        if dock_geometry_only(&self.config, &config) {
            self.stop_mascot();
            self.config = config;
            self.sync_dock_shimmer()?;
            return self.refresh_dock();
        }
        let appearance_changed = config.appearance != self.config.appearance
            || config.menu_bar_appearance != self.config.menu_bar_appearance;
        self.stop_mascot();
        if config.language != self.config.language {
            strings::set_language(config.language);
            // Labels are drawn text: redraw them in the new language.
            self.assets_for = None;
        }
        // The dock and the menu bar key their looks on it: `refresh` redraws both.
        crate::appearance::set(config.appearance);
        crate::appearance::set_menu_bar(config.menu_bar_appearance);
        if !config.genie {
            self.restore_transitions();
            self.snapshots.clear();
            muelle_shell::screen::release_capture_cache();
        }
        let hiding_changed = config.auto_hide != self.config.auto_hide
            || config.smart_hide != self.config.smart_hide;
        let workspaces_changed = config.show_other_workspaces != self.config.show_other_workspaces;
        // The search window shares the theme and the language.
        let search_changed = config.search != self.config.search
            || config.appearance != self.config.appearance
            || config.language != self.config.language;
        let follow_changed = config.menu_bar_dim_inactive != self.config.menu_bar_dim_inactive;
        let moved = config.dock_position != self.config.dock_position
            || config.dock_position_by_display != self.config.dock_position_by_display
            || config.dock_monitor != self.config.dock_monitor
            || config.dock_all_displays != self.config.dock_all_displays;
        apply_explorer_pin(&mut self.roster, config.pin_explorer);
        self.slide.omega = config.dock_auto_hide_speed.omega();
        // Turned always visible (or the mascot turned on with it): hello.
        let greet = config.mascot
            && config.mascot_always_visible
            && !(self.config.mascot && self.config.mascot_always_visible);
        self.config = config;
        self.sync_dock_shimmer()?;
        if search_changed {
            crate::search_worker::sync(self.config.search.enabled);
        }
        if greet {
            self.greet_companion();
        }
        if moved {
            // A hidden dock comes out of its new edge on every display.
            self.apply_edge_settings();
        }
        // Updates may have been turned on or off, and the break reminder.
        self.schedule_update();
        self.sync_break_timer();
        self.sync_taskband();
        if workspaces_changed {
            self.sync()?;
        }
        self.apply_menu_bar_setting();
        self.watch_win_key();
        self.update_menu_bar_app()?;
        self.calm_windows();
        if appearance_changed {
            self.recover_dock_backdrops()?;
        } else {
            self.refresh()?;
        }
        self.sync_thumbnails();
        if follow_changed || self.config.menu_bar_dim_inactive {
            // Turned on: dims the other displays' bars at once. Turned off:
            // brightens them.
            self.follow_focus();
            self.update_fullscreen()?;
        }
        if hiding_changed {
            // refresh has recomputed overlap for the new policy and geometry.
            self.hide_if_unused()?;
        }
        self.sync_badge_visuals()?;
        self.render()
    }

    /// Migrates any legacy `shell:AppsFolder\Microsoft.Windows.Explorer` pin
    /// left by older versions to the built-in Explorer pin and persists it.
    pub(super) fn migrate_legacy_explorer_pin(&mut self) {
        let (changed, enable_pin_explorer) =
            migrate_legacy_explorer_pin(&mut self.config, &mut self.roster);
        if !changed {
            return;
        }
        save_settings(&self.roster, &self.config);
        // Settings owns this preference: only it changes on disk.
        if enable_pin_explorer
            && let Err(error) = muelle_config::update(&muelle_config::default_path(), |saved| {
                let mut saved = saved.unwrap_or_else(|| self.config.clone());
                saved.pin_explorer = true;
                Ok(saved)
            })
        {
            eprintln!("muelle: {error}");
        }
    }

    pub(super) fn toggle_hiding(&mut self) -> Result<()> {
        let saved = save_dock_config(
            &muelle_config::default_path(),
            &self.roster,
            &self.config,
            true,
        )?;
        self.config.auto_hide = saved.auto_hide;
        self.config.smart_hide = saved.smart_hide;
        self.apply_edge_settings();
        self.refresh()?;
        self.hide_if_unused()?;
        self.update_fullscreen()
    }

    /// Hides the dock while the foreground window covers the entire screen and
    /// shows it again when it no longer does.
    /// Creates or removes the menu bar to match the settings.
    pub(super) fn apply_menu_bar_setting(&mut self) {
        // Never from tests: it writes the real settings of Claude Code.
        if !cfg!(test) {
            crate::claude::sync_settings(self.config.claude_notices());
        }
        let widgets = MenuBarWidgets {
            island_style: self.config.menu_bar_island_style,
            island_hover_expand: self.config.menu_bar_island_hover_expand,
            music_visualizer: self.config.menu_bar_music_visualizer,
            notifications: self.config.menu_bar_notifications,
            system_monitor: self.config.menu_bar_system_monitor,
            circle: self.config.menu_bar_circle,
            circle_menu: self.config.menu_bar_circle_menu,
            icon: self.config.menu_bar_icon,
            window_tint: self.config.menu_bar_window_tint,
            island: self.config.menu_bar_island,
            island_position: self.config.menu_bar_island_position,
            usage_separate: self.config.menu_bar_usage_separate,
            usage_position: self.config.menu_bar_usage_position,
            usage_grouping: self.config.menu_bar_usage_grouping,
            usage_gauge: self.config.menu_bar_usage_gauge,
            player_style: self.config.menu_bar_player_style,
            icon_size: self.config.menu_bar_icon_size.clamp(12, 18),
            icon_spacing: self.config.menu_bar_icon_spacing.clamp(4, 32),
            clock_format: self.config.menu_bar_clock_format,
            clock_size: self.config.menu_bar_clock_size.clamp(11, 16),
            claude_notices: self.config.menu_bar_island_ai_notices,
            island_merged: self.config.menu_bar_island_merged,
            island_cover_tint: self.config.menu_bar_island_cover_tint,
            island_dark_popups: self.config.menu_bar_island_dark_popups,
            shelf: self.config.menu_bar_shelf,
            // With the weekly limit or without percentages the usage changes
            // width: size it by what it shows, with the usual spaces unless
            // they were set by hand.
            usage_spacing: if self.config.menu_bar_usage_manual_spacing {
                Some((
                    self.config.menu_bar_usage_spacing.min(48),
                    self.config.menu_bar_usage_inner_spacing.min(24),
                ))
            } else {
                (self.config.menu_bar_usage_weekly || !self.config.menu_bar_usage_percent)
                    .then_some((16, 6))
            },
            usage_weekly: self.config.menu_bar_usage_weekly,
            usage_percent: self.config.menu_bar_usage_percent,
        };
        // With nowhere left to drop files on, the shelf's copies go.
        if !self.config.shelf() {
            crate::shelf::clear();
        }
        // Ensure the single shared media watcher is up to date before creating
        // or updating the menu bar.
        self.sync_media_watch();
        self.sync_dock_status_watchers();
        self.sync_usage_monitor();
        self.sync_shelf_listener();
        if !self.config.menu_bar {
            self.menubar = None;
        } else if self.menubar.is_none() {
            let bar_media = self
                .config
                .menu_bar_music
                .then(|| self.dock_media.watch.clone())
                .flatten();
            self.menubar = MenuBar::create_with_media(
                &self.gfx,
                bar_media,
                self.config.menu_bar_auto_hide,
                widgets,
            )
            .inspect_err(|error| eprintln!("muelle: barra superior: {error:#}"))
            .ok();
        }
        if let Some(bar) = &mut self.menubar {
            let bar_media = self
                .config
                .menu_bar_music
                .then(|| self.dock_media.watch.clone())
                .flatten();
            let bar_usage = self
                .config
                .ai_usage
                .then(|| self.dock_usage.monitor.clone())
                .flatten();
            bar.set_clock_target(self.config.menu_bar_clock_target.as_deref());
            let quotes = crate::quote::Quotes::in_menu_bar(&self.config);
            let focus = self
                .focus
                .map(|session| session.label(std::time::Instant::now()));
            let applied = bar
                .set_tray_order(&self.gfx, &self.config.tray_order())
                .and_then(|()| bar.set_auto_hide(self.config.menu_bar_auto_hide))
                .and_then(|()| bar.set_smart_hide(self.config.menu_bar_smart_hide))
                .and_then(|()| bar.set_usage_monitor(&self.gfx, bar_usage))
                .and_then(|()| bar.set_media_watch(&self.gfx, bar_media))
                .and_then(|()| {
                    bar.set_local_music_state(
                        &self.gfx,
                        self.config.menu_bar_local_music,
                        self.config.menu_bar_music_folder.as_deref(),
                    )
                })
                .and_then(|()| bar.set_widgets(&self.gfx, widgets))
                .and_then(|()| bar.set_quotes(&self.gfx, quotes))
                .and_then(|()| bar.set_focus_label(&self.gfx, focus))
                .and_then(|()| {
                    let picture = self
                        .config
                        .menu_bar_icon_file
                        .as_deref()
                        .filter(|_| self.config.menu_bar_icon == MenuBarIcon::Custom);
                    bar.set_picture(&self.gfx, picture)
                })
                .and_then(|()| {
                    let covered = primary_monitor()
                        .is_some_and(|monitor| tracker::foreground_is_fullscreen(monitor.screen));
                    bar.set_visible(!covered)
                })
                .and_then(|()| {
                    bar.set_accessories_enabled(&self.gfx, self.config.accessory_battery)
                })
                .and_then(|()| {
                    let toasts = self
                        .app_badges
                        .as_ref()
                        .map_or_else(Default::default, muelle_shell::app_badges::Watch::toasts);
                    let silenced = self
                        .quiet
                        .as_ref()
                        .is_some_and(muelle_shell::quiet::Watch::is_silenced);
                    bar.set_notifications(&self.gfx, toasts, silenced)
                });
            if let Err(error) = applied {
                eprintln!("muelle: barra superior: {error:#}");
            }
        }
        // Whether the bar reads them for the Dock too is known only now.
        self.sync_dock_accessories();
        self.sync_dock_moments();
        self.sync_menu_bar_displays();
        self.sync_live_tray();
        self.apply_edge_settings();
    }

    pub(super) fn sync_live_tray(&mut self) {
        if let Some(bar) = &mut self.menubar {
            bar.set_live_tray(
                self.taskbar_owned && self.config.menu_bar && self.config.menu_bar_live_tray,
            );
        }
    }

    /// Copies of the menu bar on the other displays, when chosen; run again
    /// when the displays change.
    pub(super) fn sync_menu_bar_displays(&mut self) {
        let Some(bar) = &mut self.menubar else {
            return;
        };
        let primary = primary_monitor().map(|monitor| monitor.screen);
        let displays: Vec<_> = if self.config.menu_bar_all_displays {
            monitor_rects()
                .into_iter()
                .filter(|screen| Some(*screen) != primary)
                .collect()
        } else {
            Vec::new()
        };
        if let Err(error) = bar.set_displays(&self.gfx, &displays) {
            muelle_shell::log::line(&format!("barra superior en otras pantallas: {error:#}"));
        }
    }

    /// Shows the name of the app in front, as the macOS menu bar does.
    pub(super) fn update_menu_bar_app(&mut self) -> Result<()> {
        // One of Muelle's own menus holds the focus: the app in front, whose
        // name stays up as on macOS, has not changed.
        if self.menubar.is_none() || self.menu_open {
            return Ok(());
        }
        let front = tracker::foreground_window();
        let id = self
            .windows
            .iter()
            .find(|window| window.hwnd == front)
            .map_or_else(explorer_id, |window| window.app_id.clone());
        if !self.names.contains_key(&id) {
            let name = self
                .icons
                .get(&id, "")
                .map_or_else(|| fallback_name(&id), |visual| visual.name.clone());
            self.names.insert(id.clone(), name);
        }
        let name = self.names.get(&id).map_or("", String::as_str);
        // The display of the app in front: its name dims on the others.
        let display = self
            .windows
            .iter()
            .any(|window| window.hwnd == front)
            .then(|| tracker::visible_rect(front))
            .flatten()
            .and_then(|rect| {
                monitor_at(windows::Win32::Foundation::POINT {
                    x: rect.left + (rect.right - rect.left) / 2,
                    y: rect.top + (rect.bottom - rect.top) / 2,
                })
            })
            .map(|monitor| monitor.screen);
        match &mut self.menubar {
            Some(bar) => {
                bar.set_app_name(&self.gfx, name)?;
                bar.set_active_display(&self.gfx, display)
            }
            None => Ok(()),
        }
    }
}

fn dock_geometry_only(previous: &Config, next: &Config) -> bool {
    *next
        == Config {
            icon_size: next.icon_size,
            magnified_size: next.magnified_size,
            magnification: next.magnification,
            dock_density: next.dock_density,
            dock_edge_gap: next.dock_edge_gap,
            dock_window_gap: next.dock_window_gap,
            // The icons' tiles change the Dock's pictures alone (#195, #236).
            icon_tiles: next.icon_tiles,
            icon_tile_colors: next.icon_tile_colors.clone(),
            icon_tile_scale: next.icon_tile_scale,
            icon_tile_style: next.icon_tile_style,
            icon_tint: next.icon_tint.clone(),
            explorer_icon: next.explorer_icon,
            start_icon: next.start_icon,
            ..previous.clone()
        }
}

#[cfg(test)]
mod dock_preferences_tests {
    use super::super::visibility::rects_overlap;
    use super::*;
    use muelle_config::DockDensity;
    use muelle_core::{
        layout::{ItemKind, Metrics, layout},
        spring::Spring,
    };
    use windows::Win32::Foundation::RECT;

    #[test]
    fn dock_slider_changes_skip_unrelated_menu_bar_work_but_combined_changes_do_not() {
        let previous = Config::default();
        let mut next = Config {
            icon_size: 64,
            magnified_size: 96,
            dock_edge_gap: 24,
            dock_window_gap: 0,
            dock_density: DockDensity::Spacious,
            magnification: false,
            icon_tiles: true,
            icon_tile_scale: 115,
            icon_tile_colors: [("a.exe".to_owned(), "#ff0000".to_owned())].into(),
            ..previous.clone()
        };
        assert!(dock_geometry_only(&previous, &next));
        next.weather = !previous.weather;
        assert!(!dock_geometry_only(&previous, &next));
        next.weather = previous.weather;
        next.menu_bar = !previous.menu_bar;
        assert!(!dock_geometry_only(&previous, &next));
        next.menu_bar = previous.menu_bar;
        next.appearance = muelle_config::Appearance::Dark;
        assert!(!dock_geometry_only(&previous, &next));
    }

    #[test]
    fn dock_menu_toggles_the_selected_mode_without_creating_combined_policies() -> Result<()> {
        for (auto_hide, smart_hide) in [(false, false), (true, false), (false, true), (true, true)]
        {
            let path = std::env::temp_dir().join(format!(
                "muelle-hide-menu-{}-{auto_hide}-{smart_hide}.json",
                std::process::id()
            ));
            let config = Config {
                auto_hide,
                smart_hide,
                icon_size: 64,
                ..Config::default()
            };
            muelle_config::save(&path, &config)?;
            let snapshot = Config::default(); // The latest saved choice wins over a stale view.
            let saved = save_dock_config(&path, &Roster::default(), &snapshot, true)?;
            assert_eq!(
                (saved.auto_hide, saved.smart_hide),
                (!(auto_hide || smart_hide), false)
            );
            assert_eq!(saved.icon_size, 64);
            let untouched = save_dock_config(&path, &Roster::default(), &snapshot, false)?;
            assert_eq!(
                (untouched.auto_hide, untouched.smart_hide),
                (saved.auto_hide, saved.smart_hide)
            );
            std::fs::remove_file(path)?;
        }
        Ok(())
    }

    #[test]
    fn intelligent_hiding_requires_real_overlap_on_every_dock_edge() {
        let screen = RECT {
            left: -1600,
            top: -200,
            right: 0,
            bottom: 800,
        };
        for dock in [
            RECT {
                left: -1200,
                top: 710,
                right: -400,
                bottom: 790,
            },
            RECT {
                left: -1590,
                top: 0,
                right: -1510,
                bottom: 600,
            },
            RECT {
                left: -90,
                top: 0,
                right: -10,
                bottom: 600,
            },
        ] {
            assert!(rects_overlap(dock, screen));
            assert!(!rects_overlap(
                dock,
                RECT {
                    left: 10,
                    top: 0,
                    right: 810,
                    bottom: 700
                }
            ));
            assert!(!rects_overlap(
                dock,
                RECT {
                    left: dock.right,
                    top: dock.top,
                    right: dock.right + 10,
                    bottom: dock.bottom
                }
            ));
            assert!(!rects_overlap(
                dock,
                RECT {
                    left: dock.left + 1,
                    right: dock.left + 1,
                    top: dock.top,
                    bottom: dock.bottom
                }
            ));
        }
    }

    #[test]
    fn removing_fixed_shortcuts_preserves_folders_pins_and_other_preferences() -> Result<()> {
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
                let _ = std::fs::remove_file(self.0.with_extension("json.lock"));
            }
        }
        let file = Fixture(env::temp_dir().join(format!(
            "muelle-fixed-shortcuts-{}.json",
            std::process::id()
        )));
        let initial = Config {
            pinned: vec!["editor".into()],
            shortcuts_folder: Some("C:\\Projects".into()),
            mascot: false,
            ..Config::default()
        };
        muelle_config::save(&file.0, &initial)?;
        let downloads = hide_fixed_item(&file.0, Role::Folder)?;
        assert!(!downloads.show_downloads);
        assert!(downloads.show_trash && downloads.show_start);
        hide_fixed_item(&file.0, Role::Trash)?;
        let saved = hide_fixed_item(&file.0, Role::Start)?;
        assert!(!saved.show_downloads && !saved.show_trash && !saved.show_start);
        assert_eq!(saved.pinned, initial.pinned);
        assert_eq!(saved.shortcuts_folder, initial.shortcuts_folder);
        assert!(!saved.mascot);
        let before = std::fs::read(&file.0)?;
        assert!(hide_fixed_item(&file.0, Role::App).is_err());
        assert_eq!(std::fs::read(&file.0)?, before);
        Ok(())
    }

    #[test]
    fn migrate_legacy_explorer_pin_replaces_apps_folder_entry_with_builtin_pin() {
        let explorer = explorer_id();
        let legacy = "shell:AppsFolder\\Microsoft.Windows.Explorer";

        // Case 1: pin_explorer was disabled (e.g. user hid the duplicate) while
        // the broken taskbar-imported Explorer pin stayed.
        let mut config = Config {
            pinned: vec!["chrome.exe".into(), legacy.into()],
            recent: vec![legacy.into()],
            pin_explorer: false,
            ..Config::default()
        };
        let mut roster = roster_from(&config);
        let (changed, enabled) = migrate_legacy_explorer_pin(&mut config, &mut roster);
        assert!(changed && enabled);
        assert!(config.pin_explorer);
        assert_eq!(roster.pinned(), [explorer.as_str(), "chrome.exe"]);
        assert!(roster.recent().is_empty());

        // Case 2: pin_explorer was already enabled alongside the legacy pin.
        let mut config = Config {
            pinned: vec![legacy.into(), "chrome.exe".into()],
            pin_explorer: true,
            ..Config::default()
        };
        let mut roster = roster_from(&config);
        let (changed, enabled) = migrate_legacy_explorer_pin(&mut config, &mut roster);
        assert!(changed && !enabled);
        assert_eq!(roster.pinned(), [explorer.as_str(), "chrome.exe"]);

        // Case 3: no legacy pin; user's pin_explorer: false choice is preserved.
        let mut config = Config {
            pinned: vec!["chrome.exe".into()],
            pin_explorer: false,
            ..Config::default()
        };
        let mut roster = roster_from(&config);
        let (changed, enabled) = migrate_legacy_explorer_pin(&mut config, &mut roster);
        assert!(!changed && !enabled);
        assert!(!config.pin_explorer);
        assert_eq!(roster.pinned(), ["chrome.exe"]);
    }

    #[test]
    fn explorer_preference_preserves_other_pins_and_follows_open_windows() {
        let explorer = explorer_id();
        let config = Config {
            pinned: vec!["editor".into(), explorer.clone(), "browser".into()],
            pin_explorer: false,
            ..Config::default()
        };
        let mut roster = roster_from(&config);
        assert_eq!(roster.pinned(), ["editor", "browser"]);
        assert!(!roster.apps().iter().any(|app| app.id == explorer));
        roster.sync(["editor", explorer.as_str()]);
        assert!(roster.is_running(&explorer) && !roster.is_pinned(&explorer));
        apply_explorer_pin(&mut roster, true);
        assert_eq!(roster.pinned(), [explorer.as_str(), "editor", "browser"]);
        apply_explorer_pin(&mut roster, false);
        assert!(roster.is_running(&explorer) && !roster.is_pinned(&explorer));
        roster.sync(["editor"]);
        apply_explorer_pin(&mut roster, false);
        assert!(!roster.apps().iter().any(|app| app.id == explorer));
        assert!(!roster.recent().contains(&explorer));
    }

    #[test]
    fn density_changes_dimensions_without_changing_icon_size() {
        let mut widths = Vec::new();
        for density in [
            DockDensity::Compact,
            DockDensity::Normal,
            DockDensity::Spacious,
        ] {
            let (gap, padding) = density.spacing();
            let metrics = Metrics {
                icon: 64.0,
                gap,
                padding,
                ..Metrics::DEFAULT
            };
            let result = layout(&[ItemKind::Icon; 3], &metrics);
            assert!(result.slots.iter().all(|slot| slot.rect.width == 64.0));
            widths.push(result.width);
        }
        assert!(widths.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn auto_hide_presets_are_ordered_and_new_docks_start_fast() {
        use muelle_config::DockAutoHideSpeed;
        let progress = |speed: DockAutoHideSpeed| {
            let mut spring = Spring::at(1.0, speed.omega());
            spring.target = 0.0;
            for _ in 0..12 {
                spring.step(1.0 / 120.0);
            }
            spring.value
        };
        assert!(progress(DockAutoHideSpeed::Smooth) > progress(DockAutoHideSpeed::Normal));
        assert!(progress(DockAutoHideSpeed::Normal) > progress(DockAutoHideSpeed::Fast));
        // Normal keeps the original slide; new installs start with Fast.
        assert_eq!(DockAutoHideSpeed::Normal.omega(), 24.0);
        assert_eq!(DockAutoHideSpeed::default(), DockAutoHideSpeed::Fast);
    }
}
