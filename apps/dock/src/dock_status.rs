//! System Status card for the Dock (issue #314): groups the right-side system
//! controls (Network, Volume, Control Center, Hidden Tray Icons, Input
//! Language, Battery, Bluetooth, Privacy indicators, and Notification Bell)
//! into a compact macOS Control Center bento card inside the Dock's glass.
//!
//! Date & Time already lives in its own `clock` card, so it is intentionally
//! excluded here.

pub mod volume_popup;

use anyhow::Result;
use muelle_core::frame::DockEdge;
use muelle_shell::{
    accessories::Kind as Accessory,
    status::{Network, Privacy, Volume},
    system::Battery,
};
use windows::{
    UI::Composition::{ContainerVisual, VisualCollection},
    core::Interface,
};
use windows_numerics::Vector2;

use crate::{
    gfx::{Gfx, Ink},
    menubar::{
        glyph,
        paint::{add_rounded_box, add_visual, rgba},
    },
    strings,
    weather::{Face as Paint, Key, glass_tile},
};

/// Each individual interactive tile inside the Dock Status Card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusAction {
    Network,
    Sound,
    QuickSettings,
    HiddenIcons,
    InputLanguage,
    Power,
    Bluetooth,
    Notifications,
    Microphone,
    Camera,
    /// What a mouse, keyboard or headset has left.
    Accessory(Accessory),
}

impl StatusAction {
    /// How much of a row it takes, in plain buttons.
    fn weight(self, snapshot: &StatusSnapshot) -> f32 {
        match self {
            Self::Accessory(_) => 1.6,
            Self::Power if snapshot.battery_percentage => 1.6,
            _ => 1.0,
        }
    }
}

/// Snapshot of system status rendered by the Dock Status Card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub edge: DockEdge,
    pub network: Network,
    pub volume: Option<Volume>,
    pub battery: Option<Battery>,
    pub battery_percentage: bool,
    pub input: Option<String>,
    pub bluetooth_on: bool,
    pub privacy: Privacy,
    pub notifications_enabled: bool,
    pub unread_notifications: bool,
    /// Do not disturb, or notifications off: the bell is crossed out.
    pub notifications_silenced: bool,
    pub volume_open: bool,
    /// The connected accessories and their charge, 0 to 100.
    pub accessories: [Option<(Accessory, u8)>; 3],
}

impl Default for StatusSnapshot {
    fn default() -> Self {
        Self {
            edge: DockEdge::Bottom,
            network: Network::Offline,
            volume: None,
            battery: None,
            battery_percentage: false,
            input: None,
            bluetooth_on: false,
            privacy: Privacy::default(),
            notifications_enabled: false,
            unread_notifications: false,
            notifications_silenced: false,
            volume_open: false,
            accessories: [None; 3],
        }
    }
}

/// A placed pill cell inside the card (card-local pixel coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub action: StatusAction,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Cell {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.width && py >= self.y && py < self.y + self.height
    }
}

/// Builds the two balanced rows of status items:
/// - Row 0 (primary controls): Network, Sound, Control Center, plus active
///   privacy indicator or Notification Bell.
/// - Row 1 (system utilities): Hidden Tray Icons chevron, Input Language,
///   Battery, plus Bluetooth or secondary privacy indicator.
#[must_use]
pub fn layout_rows(snapshot: &StatusSnapshot) -> (Vec<StatusAction>, Vec<StatusAction>) {
    let mut top = Vec::with_capacity(5);
    let mut bottom = Vec::with_capacity(5);

    // Primary quick controls (always present on row 0).
    top.push(StatusAction::Network);
    top.push(StatusAction::Sound);
    top.push(StatusAction::QuickSettings);

    // Secondary system area (row 1).
    bottom.push(StatusAction::HiddenIcons);
    if snapshot.input.is_some() {
        bottom.push(StatusAction::InputLanguage);
    }
    if snapshot.battery.is_some() {
        bottom.push(StatusAction::Power);
    }

    // Everything else goes to whichever row is shorter: nothing is left out,
    // the card grows instead (`columns`).
    let extras = snapshot
        .accessories
        .iter()
        .flatten()
        .map(|&(kind, _)| StatusAction::Accessory(kind))
        .chain(
            [
                (snapshot.privacy.microphone, StatusAction::Microphone),
                (snapshot.privacy.camera, StatusAction::Camera),
                (snapshot.notifications_enabled, StatusAction::Notifications),
                (snapshot.bluetooth_on, StatusAction::Bluetooth),
            ]
            .into_iter()
            .filter_map(|(on, action)| on.then_some(action)),
        );
    for extra in extras {
        if row_weight(&bottom, snapshot) < row_weight(&top, snapshot) {
            bottom.push(extra);
        } else {
            top.push(extra);
        }
    }

    // Keep desktop PCs (no battery, 1 language, no extras) as a neat 2×2 grid
    // instead of 3 on top + 1 alone on the bottom.
    if top.len() == 3 && bottom.len() == 1 {
        let cc = top.pop();
        if let Some(cc) = cc {
            bottom.push(cc);
        }
    }

    (top, bottom)
}

fn row_weight(row: &[StatusAction], snapshot: &StatusSnapshot) -> f32 {
    row.iter().map(|action| action.weight(snapshot)).sum()
}

/// The rows of a side Dock's card: two buttons in each, and each accessory
/// in one of its own, where its figure fits.
fn side_rows(snapshot: &StatusSnapshot) -> Vec<Vec<StatusAction>> {
    let (top, bottom) = layout_rows(snapshot);
    let (wide, plain): (Vec<_>, Vec<_>) = top
        .into_iter()
        .chain(bottom)
        .partition(|action| matches!(action, StatusAction::Accessory(_)));
    plain
        .chunks(2)
        .map(<[_]>::to_vec)
        .chain(wide.into_iter().map(|action| vec![action]))
        .collect()
}

/// How long the card has to be (`weather::Sizes::status_columns`): the
/// widest row's buttons along the bottom, the rows on a side Dock.
#[must_use]
pub fn columns(snapshot: &StatusSnapshot, side: bool) -> u8 {
    if side {
        return side_rows(snapshot).len() as u8;
    }
    let (top, bottom) = layout_rows(snapshot);
    row_weight(&top, snapshot)
        .max(row_weight(&bottom, snapshot))
        .ceil() as u8
}

/// Computes exact pill rectangles in card-local pixels for both horizontal
/// (Bottom Dock) and compact vertical (Left/Right Dock) layouts.
#[must_use]
pub fn compute_cells(
    snapshot: &StatusSnapshot,
    width: f32,
    height: f32,
    compact: bool,
) -> Vec<Cell> {
    let mut cells = Vec::new();

    if compact || width <= height {
        // Side Dock: rows of two, so every glyph stays upright.
        let u = (width / 48.0).max(0.5);
        let pad = (3.0 * u).round();
        let gap = (2.5 * u).round().max(2.0);
        let rows = side_rows(snapshot);
        let count = rows.len().max(1) as f32;
        let cell_h = ((height - pad * 2.0 - gap * (count - 1.0)) / count).max(1.0);
        for (index, row) in rows.into_iter().enumerate() {
            // One alone takes the whole row.
            let across = row.len() as f32;
            let cell_w = ((width - pad * 2.0 - gap * (across - 1.0)) / across).max(1.0);
            for (column, action) in row.into_iter().enumerate() {
                cells.push(Cell {
                    action,
                    x: (pad + column as f32 * (cell_w + gap)).round(),
                    y: (pad + index as f32 * (cell_h + gap)).round(),
                    width: cell_w.round(),
                    height: cell_h.round(),
                });
            }
        }
        return cells;
    }

    let (top, bottom) = layout_rows(snapshot);
    // Horizontal Dock: 2 sleek macOS Control Center rows.
    let u = (height / 48.0).max(0.5);
    let pad = (3.5 * u).round();
    let gap_x = (3.0 * u).round().max(2.0);
    let gap_y = (3.0 * u).round().max(2.0);
    let inner_w = (width - pad * 2.0).max(1.0);
    let row_h = ((height - pad * 2.0 - gap_y) / 2.0).max(1.0);

    for (row_idx, row_items) in [top, bottom].into_iter().enumerate() {
        let count = row_items.len();
        if count == 0 {
            continue;
        }
        let y = (pad + row_idx as f32 * (row_h + gap_y)).round();
        // Those with a figure beside the glyph get more room.
        let weights: Vec<f32> = row_items
            .iter()
            .map(|action| action.weight(snapshot))
            .collect();
        let total_weight: f32 = weights.iter().sum();
        let usable_w = (inner_w - gap_x * (count.saturating_sub(1)) as f32).max(1.0);
        let mut x = pad;
        for (i, action) in row_items.into_iter().enumerate() {
            let w = if i + 1 == count {
                (pad + inner_w - x).max(1.0)
            } else {
                (usable_w * (weights[i] / total_weight)).round().max(1.0)
            };
            cells.push(Cell {
                action,
                x: x.round(),
                y,
                width: w.round(),
                height: row_h.round(),
            });
            x += w + gap_x;
        }
    }
    cells
}

/// Returns the clicked pill cell (action + card-local bounds), if any.
#[must_use]
pub fn hit_test(
    snapshot: &StatusSnapshot,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    compact: bool,
) -> Option<Cell> {
    compute_cells(snapshot, width, height, compact)
        .into_iter()
        .find(|cell| cell.contains(x, y))
}

/// Paintable `weather::Card` face for the Dock System Status Card.
pub struct StatusFace<'a> {
    snapshot: &'a StatusSnapshot,
}

impl<'a> StatusFace<'a> {
    pub fn new(snapshot: &'a StatusSnapshot) -> Self {
        Self { snapshot }
    }
}

impl Paint for StatusFace<'_> {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let (width, height) = (size.X, size.Y);
        let ink = glass_tile(gfx, key, root, size)?;
        let layers = root.Children()?;
        let compact = key.placement.compact || width <= height;
        let cells = compute_cells(self.snapshot, width, height, compact);

        let light = key.look.light;
        let pill_fill = if light {
            rgba(0, 0, 0, 16)
        } else {
            rgba(255, 255, 255, 22)
        };
        let pill_active_fill = if light {
            rgba(0, 103, 192, 38)
        } else {
            rgba(96, 165, 250, 52)
        };
        let pill_border = if light {
            rgba(35, 57, 83, 24)
        } else {
            rgba(255, 255, 255, 28)
        };
        let u = if compact {
            (width / 48.0).max(0.5)
        } else {
            (height / 48.0).max(0.5)
        };
        let glyph_scale = u * if compact { 0.68 } else { 0.78 };

        for cell in cells {
            let (fill, border, icon_ink) = match cell.action {
                StatusAction::Microphone => (
                    rgba(249, 115, 22, if light { 54 } else { 78 }),
                    rgba(249, 115, 22, 130),
                    ink,
                ),
                StatusAction::Camera => (
                    rgba(34, 197, 94, if light { 50 } else { 72 }),
                    rgba(34, 197, 94, 125),
                    ink,
                ),
                StatusAction::Sound if self.snapshot.volume_open => {
                    (pill_active_fill, pill_border, ink)
                }
                _ => (pill_fill, pill_border, ink),
            };
            let radius = (cell.height * 0.34).min(7.0 * u);
            add_rounded_box(
                &gfx.compositor,
                &layers,
                cell.x,
                cell.y,
                cell.width,
                cell.height,
                radius,
                fill,
                Some(border),
            )?;
            paint_cell_content(
                gfx,
                &layers,
                self.snapshot,
                cell,
                glyph_scale,
                icon_ink,
                compact,
            )?;
        }
        Ok(())
    }

    fn caption(&self, _key: Key) -> String {
        let text = strings::text();
        let mut parts = Vec::with_capacity(4);
        if let Some(volume) = self.snapshot.volume {
            if volume.muted {
                parts.push("0%".to_owned());
            } else {
                parts.push(format!("{}%", volume.percent));
            }
        }
        if let Some(battery) = self.snapshot.battery {
            parts.push(format!("{}%", battery.percent));
        }
        for (_, percent) in self.snapshot.accessories.iter().flatten() {
            parts.push(format!("{percent}%"));
        }
        if let Some(input) = &self.snapshot.input {
            parts.push(input.clone());
        }
        if parts.is_empty() {
            text.settings.to_owned()
        } else {
            parts.join(" · ")
        }
    }
}

fn paint_cell_content(
    gfx: &Gfx,
    layers: &VisualCollection,
    snapshot: &StatusSnapshot,
    cell: Cell,
    scale: f32,
    ink: Ink,
    compact: bool,
) -> Result<()> {
    let c = &gfx.compositor;
    let center = |w: f32, h: f32| {
        (
            (cell.x + (cell.width - w) / 2.0).round(),
            (cell.y + (cell.height - h) / 2.0).round(),
        )
    };

    match cell.action {
        StatusAction::Network => {
            let label = match snapshot.network {
                Network::Wifi { bars, has_internet } => {
                    gfx.wifi_brush(bars, has_internet, scale, ink)?
                }
                Network::Ethernet => gfx.glyph_brush(&[(glyph::ETHERNET, 1.0)], scale, ink)?,
                Network::Offline => gfx.glyph_brush(&[(glyph::OFFLINE, 1.0)], scale, ink)?,
                Network::Airplane => gfx.glyph_brush(&[(glyph::AIRPLANE, 1.0)], scale, ink)?,
            };
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
        StatusAction::Sound => {
            let symbol = match snapshot.volume {
                Some(volume) if volume.muted => glyph::MUTE,
                Some(volume) => glyph::VOLUME[usize::from(volume.level.min(3))],
                None => glyph::MUTE,
            };
            let label = gfx.glyph_brush(&[(symbol, 1.0)], scale, ink)?;
            let (x, y) = center(label.width, label.height);
            let visual = add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
            if snapshot.volume.is_none() {
                visual.SetOpacity(0.45)?;
            }
        }
        StatusAction::QuickSettings => {
            let label = gfx.control_center_brush(scale * 0.88, ink)?;
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
        StatusAction::HiddenIcons => {
            // Arrow points away from the Dock's screen edge (up on bottom Dock).
            let chevron = match snapshot.edge {
                DockEdge::Bottom => '\u{E70E}',
                DockEdge::Left => '\u{E76C}',
                DockEdge::Right => '\u{E76B}',
            };
            let label = gfx.glyph_brush(&[(chevron, 0.92)], scale * 0.88, ink)?;
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
        StatusAction::InputLanguage => {
            if let Some(language) = &snapshot.input {
                let label = gfx.input_brush(language, scale * 0.92, ink)?;
                let (x, y) = center(label.width, label.height);
                add_visual(
                    c,
                    layers,
                    &label.brush.cast()?,
                    x,
                    y,
                    label.width,
                    label.height,
                )?;
            }
        }
        StatusAction::Power => {
            if let Some(battery) = snapshot.battery {
                let icon = gfx.battery_brush(
                    battery.percent,
                    battery.charging,
                    battery.saver,
                    scale * 0.95,
                    ink,
                )?;
                if !compact
                    && snapshot.battery_percentage
                    && cell.width >= icon.width + 22.0 * scale
                {
                    let pct = gfx.text_brush_sized(
                        &format!("{}%", battery.percent),
                        scale,
                        10.0,
                        true,
                        ink,
                    )?;
                    let gap = (3.0 * scale).round();
                    let total = icon.width + gap + pct.width;
                    let left = (cell.x + (cell.width - total) / 2.0).round();
                    add_visual(
                        c,
                        layers,
                        &icon.brush.cast()?,
                        left,
                        (cell.y + (cell.height - icon.height) / 2.0).round(),
                        icon.width,
                        icon.height,
                    )?;
                    add_visual(
                        c,
                        layers,
                        &pct.brush.cast()?,
                        left + icon.width + gap,
                        (cell.y + (cell.height - pct.height) / 2.0).round(),
                        pct.width,
                        pct.height,
                    )?;
                } else {
                    let (x, y) = center(icon.width, icon.height);
                    add_visual(
                        c,
                        layers,
                        &icon.brush.cast()?,
                        x,
                        y,
                        icon.width,
                        icon.height,
                    )?;
                }
            }
        }
        StatusAction::Accessory(kind) => {
            let percent = snapshot
                .accessories
                .iter()
                .flatten()
                .find(|(shown, _)| *shown == kind)
                .map_or(0, |(_, percent)| *percent);
            let symbol = match kind {
                Accessory::Mouse => glyph::MOUSE,
                Accessory::Headset => glyph::HEADSET,
                Accessory::Keyboard => glyph::KEYBOARD,
            };
            let icon = gfx.glyph_brush(&[(symbol, 1.0)], scale * 0.86, ink)?;
            let figure = gfx.text_brush_sized(&format!("{percent}%"), scale, 10.0, true, ink)?;
            let gap = (3.0 * scale).round();
            let left = (cell.x + (cell.width - icon.width - gap - figure.width) / 2.0).round();
            for (x, label) in [(left, &icon), (left + icon.width + gap, &figure)] {
                add_visual(
                    c,
                    layers,
                    &label.brush.cast()?,
                    x,
                    (cell.y + (cell.height - label.height) / 2.0).round(),
                    label.width,
                    label.height,
                )?;
            }
        }
        StatusAction::Bluetooth => {
            let label = gfx.glyph_brush(&[(glyph::BLUETOOTH, 1.0)], scale * 0.92, ink)?;
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
        StatusAction::Notifications => {
            let label = gfx.notification_bell_brush(
                glyph::bell(snapshot.notifications_silenced),
                scale * 0.92,
                ink,
                snapshot.unread_notifications,
            )?;
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
        StatusAction::Microphone => {
            let label = gfx.glyph_brush(&[(glyph::MICROPHONE, 1.0)], scale * 0.92, ink)?;
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
        StatusAction::Camera => {
            let label = gfx.glyph_brush(&[(glyph::CAMERA, 1.0)], scale * 0.92, ink)?;
            let (x, y) = center(label.width, label.height);
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                x,
                y,
                label.width,
                label.height,
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop_snapshot() -> StatusSnapshot {
        StatusSnapshot {
            edge: DockEdge::Bottom,
            network: Network::Wifi {
                bars: 3,
                has_internet: true,
            },
            volume: Some(Volume {
                percent: 65,
                level: 2,
                muted: false,
            }),
            battery: Some(Battery {
                percent: 84,
                charging: true,
                saver: false,
            }),
            battery_percentage: false,
            input: Some("ES".to_owned()),
            bluetooth_on: false,
            privacy: Privacy::default(),
            notifications_enabled: false,
            unread_notifications: false,
            notifications_silenced: false,
            volume_open: false,
            accessories: [None; 3],
        }
    }

    #[test]
    fn desktop_pc_balances_into_compact_2x2_grid() {
        let snap = StatusSnapshot::default();
        let (top, bottom) = layout_rows(&snap);
        assert_eq!(top, [StatusAction::Network, StatusAction::Sound]);
        assert_eq!(
            bottom,
            [StatusAction::HiddenIcons, StatusAction::QuickSettings]
        );
    }

    #[test]
    fn laptop_with_input_and_battery_forms_balanced_3x2_bento_grid() {
        let snap = laptop_snapshot();
        let (top, bottom) = layout_rows(&snap);
        assert_eq!(
            top,
            [
                StatusAction::Network,
                StatusAction::Sound,
                StatusAction::QuickSettings
            ]
        );
        assert_eq!(
            bottom,
            [
                StatusAction::HiddenIcons,
                StatusAction::InputLanguage,
                StatusAction::Power
            ]
        );
    }

    #[test]
    fn everything_at_once_is_shown_and_the_card_grows_for_it() {
        let snap = StatusSnapshot {
            bluetooth_on: true,
            privacy: Privacy {
                microphone: true,
                camera: true,
            },
            notifications_enabled: true,
            battery_percentage: true,
            accessories: [
                Some((Accessory::Mouse, 80)),
                Some((Accessory::Headset, 100)),
                Some((Accessory::Keyboard, 5)),
            ],
            ..laptop_snapshot()
        };
        let (top, bottom) = layout_rows(&snap);
        assert_eq!(top.len() + bottom.len(), 13);
        assert!((row_weight(&top, &snap) - row_weight(&bottom, &snap)).abs() <= 1.6);
        assert_eq!(columns(&laptop_snapshot(), false), 3);
        assert!(columns(&snap, false) >= 7);
        assert_eq!(columns(&snap, true), 8);
        for (w, h, compact) in [(300.0, 48.0, false), (48.0, 238.0, true)] {
            let cells = compute_cells(&snap, w, h, compact);
            assert_eq!(cells.len(), 13);
            for (at, a) in cells.iter().enumerate() {
                assert!(a.x + a.width <= w + 1.0 && a.y + a.height <= h + 1.0);
                for b in &cells[at + 1..] {
                    assert!(
                        !b.contains(a.x + a.width / 2.0, a.y + a.height / 2.0),
                        "{a:?} {b:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn hit_test_resolves_every_cell_without_overlap_in_horizontal_and_compact_modes() {
        let snap = laptop_snapshot();
        for (w, h, compact) in [(134.0, 48.0, false), (48.0, 100.0, true)] {
            let cells = compute_cells(&snap, w, h, compact);
            assert_eq!(cells.len(), 6);
            for cell in &cells {
                assert!(cell.x >= 0.0 && cell.y >= 0.0);
                assert!(cell.x + cell.width <= w + 1.0);
                assert!(cell.y + cell.height <= h + 1.0);
                let hit = hit_test(
                    &snap,
                    cell.x + cell.width / 2.0,
                    cell.y + cell.height / 2.0,
                    w,
                    h,
                    compact,
                );
                assert_eq!(hit.map(|c| c.action), Some(cell.action));
            }
        }
    }
}
