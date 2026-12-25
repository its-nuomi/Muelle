//! Dock composition, layout and frame rendering on the existing UI thread.

use std::time::Instant;

use anyhow::{Context, Result};
use muelle_core::{
    bounce,
    frame::{DockEdge, Frame as DockFrame},
    layout::{ItemKind, Layout, Metrics, Rect, layout},
    magnify::{Magnified, Magnifier, magnify},
    roster::is_separator_id,
    shimmer,
};
use muelle_shell::{
    appbar::Edge,
    power, recycle_bin,
    system::{animations_enabled, primary_monitor},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, HWND_TOPMOST, SWP_HIDEWINDOW,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetTimer,
    },
};

use crate::scene::{Drag, Frame, Scene, SceneInput, SlotContent, Theme};
use crate::thumbnails::Corners;
use crate::weather::{Sizes, reserve_cards};

use super::{
    App, BADGE_CORNER, BOUNCE_HEIGHT, ENTER_HALO, Entry, FLOAT_MARGIN, LABEL_ROOM, LEAVE_HALO,
    RANGE_IN_ICONS, REORDER_DURATION, REVEAL_STRIP, ReorderMotion, Role, SHADOW_ROOM,
    SIDE_LABEL_MAX, START_ID, Stage, StageKey, TRIM_DELAY_MS, TRIM_TIMER, place, window_id,
    window_of,
};

/// Places the Dock's own windows in one atomic `DeferWindowPos` commit, ordered
/// strictly top-to-bottom (`corner > cards > input > visual`) so `visual` never
/// momentarily covers the weather or clock card between separate calls.
fn place_dock_stack_atomically(
    visual: HWND,
    visual_zone: &RECT,
    input: HWND,
    input_zone: &RECT,
    visible: bool,
    cards_top_down: &[HWND],
    corner: Option<(HWND, RECT)>,
) -> Result<()> {
    if !visible {
        let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_HIDEWINDOW;
        // SAFETY: Both `visual` and `input` are owned by this UI thread.
        unsafe {
            let hdwp = BeginDeferWindowPos(2)?;
            let hdwp = DeferWindowPos(
                hdwp,
                visual,
                None,
                visual_zone.left,
                visual_zone.top,
                visual_zone.right - visual_zone.left,
                visual_zone.bottom - visual_zone.top,
                flags,
            )?;
            let hdwp = DeferWindowPos(
                hdwp,
                input,
                None,
                input_zone.left,
                input_zone.top,
                input_zone.right - input_zone.left,
                input_zone.bottom - input_zone.top,
                flags,
            )?;
            EndDeferWindowPos(hdwp)?;
        }
        return Ok(());
    }

    let count = 2 + cards_top_down.len() as i32 + i32::from(corner.is_some());
    // SAFETY: Every HWND in the batch is owned by this UI thread.
    unsafe {
        let mut hdwp = BeginDeferWindowPos(count)?;
        let mut after = HWND_TOPMOST;
        if let Some((corner_hwnd, rect)) = corner {
            hdwp = DeferWindowPos(
                hdwp,
                corner_hwnd,
                Some(after),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
            after = corner_hwnd;
        }
        for &card_hwnd in cards_top_down {
            hdwp = DeferWindowPos(
                hdwp,
                card_hwnd,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )?;
            after = card_hwnd;
        }
        hdwp = DeferWindowPos(
            hdwp,
            input,
            Some(after),
            input_zone.left,
            input_zone.top,
            input_zone.right - input_zone.left,
            input_zone.bottom - input_zone.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )?;
        hdwp = DeferWindowPos(
            hdwp,
            visual,
            Some(input),
            visual_zone.left,
            visual_zone.top,
            visual_zone.right - visual_zone.left,
            visual_zone.bottom - visual_zone.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )?;
        EndDeferWindowPos(hdwp)?;
    }
    Ok(())
}

/// Minimum screen-edge padding needed for open-app indicator dots when enabled.
pub(super) fn indicator_edge_padding(scale: f32, indicators: bool) -> f32 {
    if indicators {
        crate::scene::indicator_gutter(scale)
    } else {
        0.0
    }
}

/// One geometry source for every edge; the gap is already DPI-scaled by the caller.
pub(super) fn dock_origin(
    screen: RECT,
    edge: DockEdge,
    top_inset: i32,
    size: (f32, f32),
    gap: f32,
) -> (f32, f32) {
    let (length, depth) = size;
    let centred = (screen.top + top_inset) as f32
        + (((screen.bottom - screen.top - top_inset) as f32 - length) / 2.0).round();
    match edge {
        DockEdge::Bottom => (
            screen.left as f32 + (((screen.right - screen.left) as f32 - length) / 2.0).round(),
            screen.bottom as f32 - gap - depth,
        ),
        DockEdge::Left => (screen.left as f32 + gap, centred),
        DockEdge::Right => (screen.right as f32 - gap - depth, centred),
    }
}

/// Where the divider after the pinned apps goes among `apps` app icons, if
/// it shows: apps come pinned first, and it only sets apart running apps that
/// are not pinned after them.
fn pinned_divider_at(enabled: bool, pinned: usize, apps: usize) -> Option<usize> {
    (enabled && pinned > 0 && apps > pinned).then_some(pinned)
}

/// The user's separator within `reach` of `cursor`, along the dock: its line
/// is too thin to aim at, so the room around it counts. Icons come first
/// (see `Magnified::icon_at`); this only fills the space between them.
fn separator_at(entries: &[Entry], rects: &[Rect], cursor: f32, reach: f32) -> Option<usize> {
    entries.iter().zip(rects).position(|(entry, rect)| {
        entry.role == Role::Separator && (rect.x + rect.width / 2.0 - cursor).abs() <= reach
    })
}

/// What the pointer is on: an icon, or else one of the user's separators.
fn pointed_at(entries: &[Entry], state: &Magnified, stage: &Stage, cursor: f32) -> Option<usize> {
    state
        .icon_at(&stage.layout, cursor, stage.gap)
        .or_else(|| separator_at(entries, &state.rects, cursor, stage.gap))
}

/// The Dock's layout with its cards, in `available` pixels along the screen:
/// the metrics it ends up with and how long its cards are.
pub(super) fn fitted_layout(
    key: &StageKey,
    mut metrics: Metrics,
    available: f32,
) -> (Metrics, Sizes, Layout) {
    let kinds: Vec<ItemKind> = key.entries.iter().map(|entry| entry.kind).collect();
    let vertical = key.edge.is_vertical();
    let make_layout = |metrics: &Metrics, sizes| {
        let mut dock = layout(&kinds, metrics);
        reserve_cards(&mut dock, metrics, key.edge, &key.widgets, sizes);
        dock
    };
    let mut sizes = key.card_sizes;
    let mut dock = make_layout(&metrics, sizes);
    // A side dock often fills the height. Magnified, it spreads by up to
    // half its growth past each end, which would put the first icon
    // under the menu bar and the last off screen: room is kept for it.
    // It scales with the icons, so one ratio fits both exactly.
    let spread = if vertical {
        Magnifier {
            range: RANGE_IN_ICONS * (metrics.icon + metrics.gap),
            max_scale: key.max_scale,
        }
        .max_growth()
    } else {
        0.0
    };
    // The cards give way first: shorter, they say almost the same, while
    // smaller icons are harder to hit. A side Dock has no shorter cards.
    while !vertical
        && !key.widgets.is_empty()
        && dock.width + spread > available
        && sizes.tight < Sizes::TIGHTEST
    {
        sizes.tight += 1;
        dock = make_layout(&metrics, sizes);
    }
    if dock.width + spread > available {
        // Keep the roster reachable on a smaller display without changing the
        // user's saved icon size. Indicators stay crisp at display DPI, so
        // their gutter is preserved.
        let edge_padding = metrics.edge_padding;
        metrics = metrics.scaled(available / (dock.width + spread));
        metrics.edge_padding = edge_padding;
        dock = make_layout(&metrics, sizes);
    }
    (metrics, sizes, dock)
}

impl App {
    /// Whether the dock is on screen: not hidden by a fullscreen app and not fully slid away.
    /// The shimmer follows this from the frame and from the window-only transition paths.
    pub(super) fn dock_on_screen(&self) -> bool {
        match &self.stage {
            Some(stage) => {
                let slide = self.slide.value * stage.slide_distance;
                !self.fullscreen && !shimmer::slid_away(slide, stage.layout.height)
            }
            None => false,
        }
    }

    /// List of items: apps, recents, Downloads, and recycle bin, separated into
    /// sections as in macOS. Optionally, pinned apps are also set apart from
    /// running ones (`Config::separate_pinned`).
    pub(super) fn current_entries(&self) -> Vec<Entry> {
        let separator = || Entry {
            kind: ItemKind::Separator,
            id: None,
            role: Role::Folder,
            running: false,
            members: Vec::new(),
        };
        let icon = |id: &str, role: Role, running: bool| Entry {
            kind: ItemKind::Icon,
            id: Some(id.to_owned()),
            role,
            running,
            members: Vec::new(),
        };

        let mut entries: Vec<Entry> = self
            .roster
            .apps()
            .iter()
            .map(|app| match self.roster.group(&app.id) {
                Some(group) => Entry {
                    members: group.apps.clone(),
                    ..icon(&app.id, Role::Group, app.running)
                },
                // The user's own separator: drawn like the dock's dividers,
                // but it has an id, so it can be dragged and removed.
                None if is_separator_id(&app.id) => Entry {
                    id: Some(app.id.clone()),
                    role: Role::Separator,
                    ..separator()
                },
                None => icon(&app.id, Role::App, app.running),
            })
            .collect();
        if let Some(at) = pinned_divider_at(
            self.config.separate_pinned,
            self.roster.pinned().len(),
            entries.len(),
        ) {
            entries.insert(at, separator());
        }
        if self.config.show_start {
            entries.insert(0, icon(START_ID, Role::Start, false));
        }
        if self.config.show_recents && !self.roster.recent().is_empty() {
            entries.push(separator());
            entries.extend(
                self.roster
                    .recent()
                    .iter()
                    .map(|id| icon(id, Role::App, false)),
            );
        }
        entries.push(separator());
        // Unless "show minimized windows" is on, minimized windows hide in
        // their app's icon instead of getting a thumbnail here.
        if self.config.show_minimized {
            entries.extend(
                self.minimized
                    .iter()
                    .map(|&hwnd| icon(&window_id(hwnd), Role::Window, false)),
            );
        }
        if let Some(folder) = &self.config.shortcuts_folder {
            entries.push(icon(folder, Role::Shortcuts, false));
        }
        for folder in &self.config.pinned_folders {
            entries.push(icon(&folder.path, Role::PinnedFolder, false));
        }
        if self.config.show_downloads
            && let Some(downloads) = &self.downloads
        {
            entries.push(icon(downloads, Role::Folder, false));
        }
        if self.config.show_trash {
            entries.push(icon(recycle_bin::PARSING_NAME, Role::Trash, false));
        }
        // Hiding fixed items can leave a section empty. Never leave loose dividers.
        let mut previous_separator = true;
        entries.retain(|entry| {
            let separator = entry.kind == ItemKind::Separator;
            let keep = !separator || !previous_separator;
            previous_separator = separator;
            keep
        });
        while entries
            .last()
            .is_some_and(|entry| entry.kind == ItemKind::Separator)
        {
            entries.pop();
        }
        entries
    }

    /// Recalculates sizes, positions, and scene for the current state. Does
    /// nothing if the scene inputs are unchanged, since many Windows notifications
    /// do not affect the dock.
    /// Rebuilds the dock even if nothing it shows changed, and puts its
    /// windows back in place: after the displays change (see `events`).
    pub(super) fn rebuild(&mut self) -> Result<()> {
        self.close_group_view();
        self.close_folder_stack();
        self.display_apps = super::display_apps::DisplayApps::default();
        self.stage = None;
        for mirror in &mut self.dock_mirrors {
            mirror.stage = None;
        }
        self.refresh()
    }

    pub(super) fn refresh(&mut self) -> Result<()> {
        if let Some(bar) = &mut self.menubar
            && let Err(error) = bar.refresh(&self.gfx)
        {
            crate::recovery::graphics_error(&error);
            muelle_shell::log::line(&format!("actualización de la barra superior: {error:#}"));
        }
        self.refresh_dock()
    }

    /// The dock alone, without redrawing the menu bar: moving the dock to
    /// another display changes nothing on the bar, and redrawing it took
    /// 25-50 ms of that move.
    pub(super) fn refresh_dock(&mut self) -> Result<()> {
        self.sync_display_apps();
        let monitor = self
            .dock_monitor()
            .context("no se pudo consultar el monitor del dock")?;
        if self.config.dock_all_displays
            && !self.config.dock_position_by_display.is_empty()
            && !self
                .display_ids
                .iter()
                .any(|(rect, _)| *rect == monitor.screen)
        {
            self.refresh_display_ids();
        }
        let edge = self.position_on(monitor.screen);
        let key = StageKey {
            edge_gap: self.config.dock_edge_gap,
            window_gap: self.config.dock_window_gap,
            screen: monitor.screen,
            edge,
            top_inset: self.menu_bar_inset(monitor.screen, edge),
            scale: monitor.scale,
            look: crate::appearance::current(),
            bin_full: self.bin_full,
            auto_hide: self.config.auto_hide,
            smart_hide: self.config.smart_hide,
            icon_size: self.config.effective_icon_size(),
            density: self.config.dock_density,
            max_scale: self.config.max_scale(),
            indicators: self.config.show_indicators,
            widgets: self.shown_widgets(),
            card_sizes: self.card_sizes(edge),
            tiles: self.icon_tiles(),
            explorer_icon: self.config.explorer_icon,
            start_icon: self.config.start_icon,
            entries: self.entries_on_display(monitor.screen),
        };
        if self.stage.as_ref().is_some_and(|stage| stage.key == key) {
            self.sync_dock_mirrors(monitor.screen)?;
            return Ok(());
        }
        self.close_preview();
        // Retained popups belong to the material/DPI/display they opened with.
        // Close a stale group on these events, as we already do for previews;
        // ordinary roster/attention changes still keep its current visual tree.
        let popup_context_changed = self
            .stage
            .as_ref()
            .is_some_and(|stage| stage.key.screen != key.screen);
        if let Some(view) = &self.group_view
            && (popup_context_changed
                || !view.matches_context(Theme::new(key.look), key.scale, key.edge)
                || self
                    .roster
                    .group(&view.group_id)
                    .is_none_or(|group| group.apps.as_slice() != view.apps()))
        {
            self.close_group_view();
        }
        if let Some(view) = &self.folder_stack
            && (popup_context_changed
                || !view.matches_context(Theme::new(key.look), key.scale, key.edge)
                || self.pinned_folder(&view.root_folder).is_none())
        {
            self.close_folder_stack();
        }

        let scale = monitor.scale;
        let max_scale = key.max_scale;
        let (gap, padding) = key.density.spacing();
        let edge_padding = indicator_edge_padding(scale, key.indicators);
        let mut metrics = Metrics {
            icon: key.icon_size as f32,
            gap,
            padding,
            ..Metrics::DEFAULT
        }
        .scaled(scale);
        metrics.edge_padding = edge_padding;
        let theme = Theme::new(key.look);
        let px = |logical: f32| (logical * scale).round();
        let screen = monitor.screen;
        let screen_width = (screen.right - screen.left) as f32;
        // On a side, the dock runs down the height left under the menu bar.
        let span_start = (screen.top + key.top_inset) as f32;
        let length_room = if edge.is_vertical() {
            screen.bottom as f32 - span_start
        } else {
            screen_width
        };
        let available = (length_room - 2.0 * px(FLOAT_MARGIN)).max(1.0);
        let (metrics, sizes, mut dock) = fitted_layout(&key, metrics, available);
        dock.width = dock.width.round();
        if key.widgets.is_empty() {
            dock.elastic_width = dock.width;
        }
        dock.height = dock.height.round();

        self.entries = key.entries.clone();
        // Keep DWM live thumbnail registrations strictly aligned with the
        // entries shown on this display so moving the dock across monitors or
        // filtering by display never leaves orphaned thumbnails on screen (#264).
        self.sync_thumbnails();
        self.prepare_assets(
            (metrics.icon * max_scale).round().max(1.0) as u32,
            scale,
            key.look,
            edge,
        );

        let magnifier = Magnifier {
            range: RANGE_IN_ICONS * (metrics.icon + metrics.gap),
            max_scale,
        };

        let side_growth = (magnifier.max_growth() / 2.0).ceil();
        let rise = (metrics.icon * (max_scale - 1.0)).ceil();

        // Position relative to the screen, not the work area; the work area
        // already excludes the strip reserved by the dock.
        let margin = px(key.edge_gap as f32);
        let (dock_x, dock_y) = dock_origin(
            screen,
            edge,
            key.top_inset,
            (dock.width, dock.height),
            margin,
        );
        let frame = DockFrame::new(edge, (dock_x, dock_y), dock.height);
        // A hidden dock leaves the whole screen to maximized windows.
        let strip = if self.config.hides_automatically() {
            0
        } else {
            (dock.height + margin + px(key.window_gap as f32)) as i32
        };
        // The resting dock's box on screen: across the edge it is as deep as
        // the layout is tall.
        let (box_width, box_height) = if edge.is_vertical() {
            (dock.height, dock.width)
        } else {
            (dock.width, dock.height)
        };
        let (dock_right, dock_bottom) = (dock_x + box_width, dock_y + box_height);
        // Room around the dock, in its own terms: before and after it along
        // the edge, inward (where icons grow and labels show) and outward.
        // Outward never passes the screen edge: a display beyond it must not
        // receive the sliding dock or its mouse input while it slides.
        let zone = move |before: f32, inward: f32, after: f32, outward: f32| match edge {
            DockEdge::Bottom => RECT {
                left: (dock_x - before) as i32,
                top: (dock_y - inward) as i32,
                right: (dock_right + after) as i32,
                bottom: ((dock_bottom + outward) as i32).min(screen.bottom),
            },
            DockEdge::Left => RECT {
                left: ((dock_x - outward) as i32).max(screen.left),
                top: (dock_y - before) as i32,
                right: (dock_right + inward) as i32,
                bottom: (dock_bottom + after) as i32,
            },
            DockEdge::Right => RECT {
                left: (dock_x - inward) as i32,
                top: (dock_y - before) as i32,
                right: ((dock_right + outward) as i32).min(screen.right),
                bottom: (dock_bottom + after) as i32,
            },
        };

        let room = px(SHADOW_ROOM);
        // Labels show inward of the icon: above it on the bottom, beside it
        // on a side, where they need their full width.
        let label_room = if edge.is_vertical() {
            let widest = self
                .assets
                .values()
                .filter_map(|asset| asset.label.as_ref())
                .chain(&self.remove_label)
                .map(|label| label.width)
                .fold(0.0_f32, f32::max);
            px(12.0) + widest.min(px(SIDE_LABEL_MAX))
        } else {
            px(LABEL_ROOM)
        };
        let (room_x, room_top) = (room + side_growth, rise + label_room);
        let window_zone = zone(room_x, room_top, room_x, room.max(margin));
        let window_frame = DockFrame::new(
            edge,
            (
                dock_x - window_zone.left as f32,
                dock_y - window_zone.top as f32,
            ),
            dock.height,
        );
        let contents: Vec<SlotContent<'_>> = self
            .entries
            .iter()
            .map(|entry| {
                let asset = entry.id.as_ref().and_then(|id| self.assets.get(id));
                let badge = entry
                    .id
                    .as_deref()
                    .and_then(window_of)
                    .and_then(|hwnd| self.windows.iter().find(|window| window.hwnd == hwnd))
                    .and_then(|window| self.assets.get(&window.app_id))
                    .and_then(|asset| asset.icon.as_ref());
                SlotContent {
                    icon: asset.and_then(|asset| asset.icon.as_ref()),
                    label: asset.and_then(|asset| asset.label.as_ref()),
                    running: entry.running && self.config.show_indicators,
                    badge,
                }
            })
            .collect();
        let scene = Scene::build(
            &self.gfx,
            &SceneInput {
                layout: &dock,
                contents: &contents,
                theme,
                scale,
                frame: window_frame,
                shimmer_enabled: self.config.dock_shimmer,
                remove_label: self.remove_label.as_ref(),
            },
        )?;
        let reorder = self.stage.as_ref().and_then(|previous| {
            // Do not interpolate between monitors or on a theme-only rebuild.
            if self.fullscreen
                || previous.key.screen != key.screen
                || previous.key.edge != key.edge
                || previous.scale != scale
                || previous
                    .key
                    .entries
                    .iter()
                    .map(|entry| &entry.id)
                    .eq(key.entries.iter().map(|entry| &entry.id))
                || !animations_enabled()
            {
                return None;
            }
            let state = magnify(&dock, self.cursor, self.amount.value, &magnifier);
            let offsets: Vec<f32> = key
                .entries
                .iter()
                .zip(&state.rects)
                .map(|(entry, rect)| {
                    let Some(id) = entry.id.as_deref() else {
                        return 0.0;
                    };
                    if self
                        .drag
                        .as_ref()
                        .is_some_and(|drag| drag.id == id && !drag.from_group)
                    {
                        return 0.0;
                    }
                    let Some(index) = previous
                        .key
                        .entries
                        .iter()
                        .position(|entry| entry.id.as_deref() == Some(id))
                    else {
                        return 0.0;
                    };
                    // Start from the currently drawn icon, including any earlier
                    // move still in progress when the user crosses another slot.
                    let along = if edge.is_vertical() { dock_y } else { dock_x };
                    previous.scene.slot_along(index).map_or(0.0, |drawn| {
                        previous.along_origin() + drawn - along - rect.x
                    })
                })
                .collect();
            offsets
                .iter()
                .any(|offset| offset.abs() >= 0.5)
                .then(|| ReorderMotion {
                    started: Instant::now(),
                    offsets,
                })
        });
        self.target.SetRoot(&scene.root)?;

        let (enter, leave) = (px(ENTER_HALO), px(LEAVE_HALO));
        let stage = Stage {
            key,
            window_zone,
            scene,
            reorder,
            magnifier,
            icon: metrics.icon,
            gap: metrics.gap,
            scale,
            frame,
            window_frame,
            rest_zone: zone(enter, enter, enter, enter.max(margin)),
            hover_zone: zone(
                side_growth + leave,
                rise + leave,
                side_growth + leave,
                leave.max(margin),
            ),
            // The thin strip at the screen edge that reveals a hidden dock,
            // as long as the dock (plus how far its icons spread).
            edge_zone: match edge {
                DockEdge::Bottom => RECT {
                    left: (dock_x - side_growth) as i32,
                    top: screen.bottom - REVEAL_STRIP,
                    right: (dock_right + side_growth) as i32,
                    bottom: screen.bottom,
                },
                DockEdge::Left => RECT {
                    left: screen.left,
                    top: (dock_y - side_growth) as i32,
                    right: screen.left + REVEAL_STRIP,
                    bottom: (dock_bottom + side_growth) as i32,
                },
                DockEdge::Right => RECT {
                    left: screen.right - REVEAL_STRIP,
                    top: (dock_y - side_growth) as i32,
                    right: screen.right,
                    bottom: (dock_bottom + side_growth) as i32,
                },
            },
            slide_distance: dock.height + margin + room,
            places: Default::default(),
            sizes,
            layout: dock,
        };
        self.stage = Some(stage);
        self.update_smart_hiding()?;
        self.sync_badge_visuals()?;
        self.place_windows()?;
        self.schedule_trim();
        self.render()?;
        // Last: reserving space is a synchronous call to Explorer (40-60 ms
        // measured), and the dock is already on screen meanwhile.
        let automatic = self.config.hides_automatically();
        if self.edge_free
            && let Some(appbar) = &mut self.appbar
        {
            // Auto-hide reserves zero height. Moving the dock must never
            // change the destination monitor's work area.
            let reservation = if automatic {
                primary_monitor().map_or(screen, |primary| primary.screen)
            } else {
                screen
            };
            let side = match edge {
                DockEdge::Bottom => Edge::Bottom,
                DockEdge::Left => Edge::Left,
                DockEdge::Right => Edge::Right,
            };
            appbar.reserve(side, reservation, strip);
        }
        self.sync_dock_mirrors(screen)?;
        self.sync_desktop_corner();
        Ok(())
    }

    pub(super) fn place_windows(&self) -> Result<()> {
        let Some(stage) = &self.stage else {
            return Ok(());
        };
        let visible = !self.fullscreen;
        // Preserve the expanded input area if the cursor is already over the
        // dock (for example, after launching an app with a dock click).
        let input_zone = if self.hovering || self.drag.is_some() {
            &stage.hover_zone
        } else if self.config.hides_automatically() && self.slide.target == 1.0 {
            &stage.edge_zone
        } else {
            &stage.rest_zone
        };
        let corner = self
            .desktop_corner
            .as_ref()
            .and_then(crate::desktop_corner::DesktopCorner::visible_placement);
        let cards = if visible {
            self.card_hwnds_top_down()
        } else {
            Vec::new()
        };
        // Apply the entire Dock Z-order stack atomically (corner > cards >
        // input > visual) so `self.visual` never flashes above the weather or
        // clock card between separate `SetWindowPos` calls (issue #242).
        if place_dock_stack_atomically(
            self.visual,
            &stage.window_zone,
            self.input,
            input_zone,
            visible,
            &cards,
            corner,
        )
        .is_ok()
        {
            return Ok(());
        }
        place(self.visual, &stage.window_zone, visible)?;
        place(self.input, input_zone, visible)?;
        self.raise_cards();
        if let Some(corner) = &self.desktop_corner {
            corner.raise();
        }
        Ok(())
    }

    pub(super) fn schedule_trim(&self) {
        // SAFETY: `self.input` is this live window, and this call runs on its UI thread.
        unsafe { SetTimer(Some(self.input), TRIM_TIMER, TRIM_DELAY_MS, None) };
    }

    pub(super) fn trim_if_idle(&self) {
        if !self.hovering && !self.is_animating() {
            if let Err(error) = self.flush_weather_drawings() {
                crate::recovery::graphics_error(&error);
                muelle_shell::log::line(&format!("liberación gráfica del clima: {error:#}"));
            }
            muelle_shell::screen::release_capture_cache();
            power::trim_memory();
        }
    }

    pub(super) fn render(&mut self) -> Result<()> {
        self.sync_companion();
        let on_screen = self.dock_on_screen();
        let Some(stage) = &mut self.stage else {
            self.sync_weather();
            return Ok(());
        };
        let mut state = magnify(
            &stage.layout,
            self.cursor,
            self.amount.value,
            &stage.magnifier,
        );
        let now = Instant::now();
        if let Some(motion) = &stage.reorder {
            let elapsed = now.saturating_duration_since(motion.started);
            if elapsed >= REORDER_DURATION {
                stage.reorder = None;
            } else {
                let remaining = 1.0 - elapsed.as_secs_f32() / REORDER_DURATION.as_secs_f32();
                let ease = remaining * remaining;
                for (rect, offset) in state.rects.iter_mut().zip(&motion.offsets) {
                    rect.x += offset * ease;
                }
            }
        }
        self.hovered = (self.hovering || self.pointed)
            .then(|| pointed_at(&self.entries, &state, stage, self.cursor))
            .flatten();

        let lift_of = |id: &str| {
            self.bounces.get(id).map_or(0.0, |bounce| {
                let elapsed = now.duration_since(bounce.start).as_secs_f32();
                bounce::lift(elapsed, stage.icon * BOUNCE_HEIGHT)
            })
        };
        // A group bounces for any of its apps (opening, asking for attention).
        let lifts: Vec<f32> = self
            .entries
            .iter()
            .map(|entry| match entry.role {
                Role::Group => entry
                    .members
                    .iter()
                    .map(|app| lift_of(app.as_str()))
                    .fold(0.0, f32::max),
                _ => entry.id.as_deref().map_or(0.0, lift_of),
            })
            .collect();

        let drag = self.drag.as_ref().and_then(|drag| {
            Some(Drag {
                index: self
                    .entries
                    .iter()
                    .position(|entry| entry.id.as_deref() == Some(drag.id.as_str()))?,
                center: stage.to_dock(drag.point),
                removing: drag.removing,
                ghost: drag.from_group,
            })
        });
        let target = self
            .drag
            .as_ref()
            .and_then(|drag| drag.merge.as_deref())
            .and_then(|merge| {
                self.entries
                    .iter()
                    .position(|entry| entry.id.as_deref() == Some(merge))
            });
        if drag.is_some() {
            self.hovered = None;
        }
        // The open group's or folder stack's name would cover its unfolded popup.
        let open_group = self
            .group_view
            .as_ref()
            .and_then(|view| {
                self.entries
                    .iter()
                    .position(|entry| entry.id.as_deref() == Some(view.group_id.as_str()))
            })
            .or_else(|| {
                self.folder_stack.as_ref().and_then(|view| {
                    self.entries.iter().position(|entry| {
                        entry.role == Role::PinnedFolder
                            && entry.id.as_deref() == Some(view.root_folder.as_str())
                    })
                })
            });
        let at_rest = self.amount.value == 0.0
            && self.bounces.is_empty()
            && self.slide.is_settled()
            && stage.reorder.is_none()
            && drag.is_none();
        let slide = self.slide.value * stage.slide_distance;
        let places = super::clock::card_places(stage, self.clock.drag.as_ref(), state.right, slide);
        stage.places = places;
        stage.scene.apply(&Frame {
            state: &state,
            hovered: self.hovered.filter(|&index| {
                self.preview.is_none() && !self.menu_open && open_group != Some(index)
            }),
            lifts: &lifts,
            drag,
            target,
            slide,
            snap: at_rest,
            visible: on_screen,
        })?;

        let visible = !self.fullscreen;
        let window_width = (stage.window_zone.right - stage.window_zone.left) as f32;
        let window_height = (stage.window_zone.bottom - stage.window_zone.top) as f32;
        for (index, (entry, rect)) in self.entries.iter().zip(&state.rects).enumerate() {
            if let Some(hwnd) = entry.id.as_deref().and_then(window_of) {
                let box_ = stage.window_frame.rect(*rect);
                let (slide_x, slide_y) = stage.window_frame.outward(slide);
                let slot = (box_.x + slide_x, box_.y + slide_y, box_.width, box_.height);
                let in_window = slot_intersects_window(slot, window_width, window_height);
                let has_badge = self
                    .windows
                    .iter()
                    .find(|window| window.hwnd == hwnd)
                    .and_then(|window| self.assets.get(&window.app_id))
                    .is_some_and(|asset| asset.icon.is_some());
                let corners = Corners {
                    app: if has_badge { BADGE_CORNER } else { 0.0 },
                    notice: stage.scene.top_badge(index, rect.width),
                };
                let opacity = match self.flights.iter().find(|flight| flight.hwnd == hwnd) {
                    _ if !visible || !in_window => 0,
                    Some(flight) => flight.landing_opacity(now),
                    None => 255,
                };
                self.thumbnails.place(hwnd, slot, corners, opacity);
            }
        }
        self.sync_weather();
        self.render_dock_mirrors()?;
        Ok(())
    }
}

/// Whether a thumbnail's destination slot still intersects the dock visual
/// window's client area. Once the dock slides completely past the screen edge,
/// setting DWM opacity to `0` (`fVisible = FALSE`) ensures no thumbnail keeps
/// compositing off-screen (issue #264).
fn slot_intersects_window(
    (x, y, width, height): (f32, f32, f32, f32),
    window_width: f32,
    window_height: f32,
) -> bool {
    width > 0.0
        && height > 0.0
        && x + width > 0.0
        && y + height > 0.0
        && x < window_width
        && y < window_height
}

#[cfg(test)]
mod placement_tests {
    use super::*;

    #[test]
    fn dock_stack_keeps_cards_above_input_and_visual_atomically() -> Result<()> {
        use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, RegisterClassW,
            SW_SHOWNOACTIVATE, ShowWindow, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };
        use windows::core::{BOOL, w};

        unsafe extern "system" fn proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let class = w!("MuelleDockStackZOrderTest");
        let rect = RECT {
            left: -32_000,
            top: -32_000,
            right: -31_999,
            bottom: -31_999,
        };
        // SAFETY: Test-local off-screen 1x1 topmost windows destroyed before returning.
        let (visual, input, weather, clock) = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let style = WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;
            let make = || -> Result<HWND> {
                let hwnd = CreateWindowExW(
                    style,
                    class,
                    None,
                    WS_POPUP,
                    rect.left,
                    rect.top,
                    1,
                    1,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )?;
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                Ok(hwnd)
            };
            (make()?, make()?, make()?, make()?)
        };

        let placed =
            place_dock_stack_atomically(visual, &rect, input, &rect, true, &[clock, weather], None);

        let order = {
            struct Collector {
                targets: [HWND; 4],
                seen: Vec<HWND>,
            }
            unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
                let state = unsafe { &mut *(param.0 as *mut Collector) };
                if state.targets.contains(&hwnd) {
                    state.seen.push(hwnd);
                }
                true.into()
            }
            let mut state = Collector {
                targets: [clock, weather, input, visual],
                seen: Vec::with_capacity(4),
            };
            unsafe {
                let _ = EnumWindows(Some(collect), LPARAM((&raw mut state) as isize));
            }
            state.seen
        };

        unsafe {
            let _ = DestroyWindow(clock);
            let _ = DestroyWindow(weather);
            let _ = DestroyWindow(input);
            let _ = DestroyWindow(visual);
        }

        placed?;
        assert_eq!(order, vec![clock, weather, input, visual]);
        Ok(())
    }

    #[test]
    fn edge_distance_is_scaled_on_every_edge_and_negative_monitor_coordinates() {
        let screen = RECT {
            left: -1920,
            top: -1200,
            right: 0,
            bottom: 0,
        };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for logical_gap in [0.0, 8.0, 32.0] {
                let gap = logical_gap * scale;
                let size = (600.0 * scale, 64.0 * scale);
                for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                    let (x, y) = dock_origin(screen, edge, (32.0 * scale) as i32, size, gap);
                    let distance = match edge {
                        DockEdge::Bottom => screen.bottom as f32 - (y + size.1),
                        DockEdge::Left => x - screen.left as f32,
                        DockEdge::Right => screen.right as f32 - (x + size.1),
                    };
                    assert_eq!(distance, gap, "{edge:?}, scale={scale}");
                    assert!(x >= screen.left as f32 && y >= screen.top as f32);
                }
            }
        }
    }
}

#[cfg(test)]
mod pinned_divider_tests {
    use super::pinned_divider_at;

    #[test]
    fn the_pinned_divider_only_sets_running_apps_apart_when_chosen() {
        // Off by default, as macOS.
        assert_eq!(pinned_divider_at(false, 2, 4), None);
        // Between the pinned apps and the running ones.
        assert_eq!(pinned_divider_at(true, 2, 4), Some(2));
        // Nothing to set apart: only pinned apps, or none pinned.
        assert_eq!(pinned_divider_at(true, 2, 2), None);
        assert_eq!(pinned_divider_at(true, 0, 3), None);
    }
}

#[cfg(test)]
mod separator_tests {
    use muelle_core::layout::{ItemKind, Rect};

    use super::{Entry, Role, separator_at};

    fn entry(kind: ItemKind, role: Role, id: Option<&str>) -> Entry {
        Entry {
            kind,
            id: id.map(str::to_owned),
            role,
            running: false,
            members: Vec::new(),
        }
    }

    fn line(x: f32) -> Rect {
        Rect {
            x,
            y: 0.0,
            width: 1.0,
            height: 48.0,
        }
    }

    #[test]
    fn only_the_users_separators_are_aimed_at_and_the_room_around_them_counts() {
        let entries = [
            entry(ItemKind::Separator, Role::Folder, None),
            entry(
                ItemKind::Separator,
                Role::Separator,
                Some("muelle:separator:1"),
            ),
        ];
        let rects = [line(100.0), line(200.0)];
        // The dock's own dividers are not items.
        assert_eq!(separator_at(&entries, &rects, 100.5, 12.0), None);
        // Within reach on either side of the line, not beyond.
        assert_eq!(separator_at(&entries, &rects, 189.0, 12.0), Some(1));
        assert_eq!(separator_at(&entries, &rects, 212.0, 12.0), Some(1));
        assert_eq!(separator_at(&entries, &rects, 213.0, 12.0), None);
    }

    #[test]
    fn thumbnails_stay_visible_while_sliding_and_hide_once_clear_of_the_dock_window() {
        use super::slot_intersects_window;

        // Resting inside a 600x120 visual window.
        assert!(slot_intersects_window(
            (200.0, 40.0, 48.0, 48.0),
            600.0,
            120.0
        ));
        // Still partially on screen mid-slide (bottom edge).
        assert!(slot_intersects_window(
            (200.0, 110.0, 48.0, 48.0),
            600.0,
            120.0
        ));
        // Fully slid past bottom, left, or right edge.
        assert!(!slot_intersects_window(
            (200.0, 120.0, 48.0, 48.0),
            600.0,
            120.0
        ));
        assert!(!slot_intersects_window(
            (-48.0, 40.0, 48.0, 48.0),
            600.0,
            120.0
        ));
        assert!(!slot_intersects_window(
            (600.0, 40.0, 48.0, 48.0),
            600.0,
            120.0
        ));
    }
}
