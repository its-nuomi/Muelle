//! Building the bar's visuals from its look, and the island (notch or
//! bubbles) on it.

use anyhow::Result;
use muelle_config::{IslandPosition, IslandStyle, MenuBarIcon, PlayerStyle, UsageGauge};
use muelle_shell::{accessories::Kind as AccessoryKind, status::Network, system};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        CompositionSpriteShape, CompositionSurfaceBrush, ContainerVisual, SpriteVisual,
        VisualCollection,
    },
    Win32::Foundation::RECT,
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    appearance,
    gfx::{Gfx, Ink, LabelBrush},
    scene::Theme,
};

use super::{
    Action, CIRCLE_GAP, CIRCLE_LINE, HEIGHT, HIT_SLOP, Hint, ICON_DIP, ICON_MARGIN,
    ICON_PRESSED_INSET, ISLAND_EXPANDED_WIDTH, ITEM_GAP, Island, IslandAction, IslandHit, Look,
    MONITOR_COLUMN_GAP, MONITOR_FONT, MONITOR_TUCK, MenuBar, PANEL_GAP, PANEL_RADIUS,
    PANEL_SHADOW_MARGIN, PLAYER_CARD_WIDTH, SIDE_MARGIN, SQUARES_GAP, Span, animate_scale,
    controls::{volume_popover_layout, volume_span_under},
    glyph, icon_side, icon_time,
    island::{
        IslandGeometry, bubble_panel_span, bubble_surface, bubble_trigger_layout,
        draw_bubble_player, draw_bubble_usage, draw_compact_player, draw_compact_usage,
        island_providers, island_surface, move_triggers, panel_span, popup_surface,
        prepare_bubble_music, prepare_notch_music_width, track_title, trigger_layout_sized,
    },
    merged::{MergedClip, Reveal, content_span, merged_span, merged_surface, tint_of, tint_panel},
    network_panel::network_span_under,
    paint::{add_rounded_box, add_visual, retained_rounded_box, rgba},
    pressed_fill,
    usage_capsules::{draw_groups, draw_ring_usage, groups_width, resize_usage, usage_groups},
    window::{HitZones, set_hit_zones},
};

/// How far the app's name rises above the middle of the bar, in DIPs: the
/// letters sit about this low in their line box at the bar's 13 DIP size.
const NAME_LIFT: f32 = 1.2;
/// How long the grown notch takes to open.
const OPENING: Duration = Duration::from_millis(280);

impl MenuBar {
    /// The icon before the app's name, `side` pixels square, as it is while
    /// its menu is `open` or closed; if it `moves`, it gets there from the
    /// other state. The ring fills, Windows' squares turn, and all dip.
    fn menu_icon(
        &self,
        gfx: &Gfx,
        look: &Look,
        shown: MenuBarIcon,
        side: f32,
        open: bool,
        moves: bool,
    ) -> Result<ContainerVisual> {
        let c = &gfx.compositor;
        let scale = look.scale;
        let ink = if look.light {
            rgba(0, 0, 0, 220)
        } else {
            rgba(255, 255, 255, 240)
        };
        let middle = Vector3::new(side / 2.0, side / 2.0, 0.0);
        let icon = c.CreateContainerVisual()?;
        icon.SetSize(Vector2::new(side, side))?;
        icon.SetCenterPoint(middle)?;
        let parts = icon.Children()?;
        match shown {
            MenuBarIcon::Windows => {
                let gap = (SQUARES_GAP * scale).round().max(1.0);
                let square = ((side - gap) / 2.0).floor();
                for column in 0..2u8 {
                    for row in 0..2u8 {
                        add_rounded_box(
                            c,
                            &parts,
                            f32::from(column) * (square + gap),
                            f32::from(row) * (square + gap),
                            square,
                            square,
                            0.0,
                            ink,
                            None,
                        )?;
                    }
                }
                // A quarter turn lands on the same squares.
                if moves {
                    let turn = c.CreateScalarKeyFrameAnimation()?;
                    turn.InsertKeyFrame(0.0, if open { 0.0 } else { 90.0 })?;
                    turn.InsertKeyFrame(1.0, if open { 90.0 } else { 0.0 })?;
                    turn.SetDuration(icon_time())?;
                    icon.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
                }
            }
            MenuBarIcon::Macos => {
                let brush =
                    gfx.macos_icon_brush(side, if look.light { Ink::Dark } else { Ink::Light })?;
                add_visual(c, &parts, &brush.cast()?, 0.0, 0.0, side, side)?;
            }
            MenuBarIcon::Custom => {
                if let Some((_, image)) = &self.picture {
                    let brush = gfx.icon_brush(image, side as u32)?;
                    add_visual(c, &parts, &brush.cast()?, 0.0, 0.0, side, side)?;
                }
            }
            MenuBarIcon::Ring => {
                let line = CIRCLE_LINE * scale;
                let (ring, outline) = retained_rounded_box(
                    c,
                    &parts,
                    0.0,
                    0.0,
                    side,
                    side,
                    side / 2.0,
                    rgba(0, 0, 0, 0),
                    Some(ink),
                )?;
                // A line thicker than a border's, kept inside the circle.
                outline.SetOffset(Vector2::new(line / 2.0, line / 2.0))?;
                outline.SetSize(Vector2::new(side - line, side - line))?;
                outline.SetCornerRadius(Vector2::new((side - line) / 2.0, (side - line) / 2.0))?;
                ring.Shapes()?
                    .GetAt(0)?
                    .cast::<CompositionSpriteShape>()?
                    .SetStrokeThickness(line)?;
                // Solid while open: a disc that grows from its middle.
                let (disc, _) =
                    retained_rounded_box(c, &parts, 0.0, 0.0, side, side, side / 2.0, ink, None)?;
                disc.SetCenterPoint(middle)?;
                let rest = if open { 1.0 } else { 0.0 };
                disc.SetScale(Vector3::new(rest, rest, 1.0))?;
                if moves {
                    animate_scale(c, &disc.cast()?, &[(0.0, 1.0 - rest), (1.0, rest)])?;
                }
            }
        }
        if moves {
            animate_scale(c, &icon.cast()?, &[(0.0, 1.0), (0.4, ICON_DIP), (1.0, 1.0)])?;
        }
        Ok(icon)
    }

    pub(super) fn build(&mut self, gfx: &Gfx, look: &Look) -> Result<()> {
        self.music_bars.clear();
        let c = &gfx.compositor;
        let scale = look.scale;
        let px = |logical: f32| (logical * scale).round();
        let screen = look.screen;
        let (width, height) = ((screen.right - screen.left) as f32, px(HEIGHT));
        let panel_bottom = height + px(PANEL_GAP) + px(look.panel_height());
        let visual_height = if look.panel.is_some() {
            panel_bottom + px(PANEL_SHADOW_MARGIN)
        } else {
            height
        };
        let ink = if look.light { Ink::Dark } else { Ink::Light };

        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: width,
            Y: visual_height,
        })?;
        let layers = root.Children()?;
        // Without transparency the bar is solid, as macOS draws it with
        // "Reduce transparency".
        let theme = Theme::for_bar(appearance::Look {
            material: look.material,
            light: look.light,
            glass: look.glass,
        });
        let fills = look
            .tint
            .map_or(theme, |color| theme.tinted(color))
            .fills(gfx)?;
        for brush in &fills {
            let fill = c.CreateSpriteVisual()?;
            fill.SetSize(Vector2 {
                X: width,
                Y: height,
            })?;
            fill.SetBrush(brush)?;
            layers.InsertAtTop(&fill)?;
        }

        // `lift` raises an item above the middle of the bar.
        let place = |layers: &windows::UI::Composition::VisualCollection,
                     item: &LabelBrush,
                     left: f32,
                     lift: f32|
         -> Result<SpriteVisual> {
            let visual = c.CreateSpriteVisual()?;
            visual.SetSize(Vector2 {
                X: item.width,
                Y: item.height,
            })?;
            visual.SetOffset(Vector3 {
                X: left.round(),
                Y: ((height - item.height) / 2.0 - lift).round(),
                Z: 0.0,
            })?;
            visual.SetBrush(&item.brush)?;
            layers.InsertAtTop(&visual)?;
            Ok(visual)
        };

        self.zones.clear();
        self.tray_slots.clear();
        let mut left_end = px(if look.widgets.circle {
            ICON_MARGIN
        } else {
            SIDE_MARGIN
        });
        let slop = px(HIT_SLOP);
        // The right edge of the icon, while it shows.
        let mut icon_end = None;
        self.icon_center = None;
        if look.widgets.circle {
            let shown = if look.widgets.icon == MenuBarIcon::Custom && self.picture.is_none() {
                MenuBarIcon::Ring
            } else {
                look.widgets.icon
            };
            let side = px(icon_side(shown));
            if look.held == Some(Action::SystemMenu) {
                let inset = px(ICON_PRESSED_INSET);
                add_rounded_box(
                    c,
                    &layers,
                    left_end - inset,
                    px(3.0),
                    side + inset * 2.0,
                    height - px(6.0),
                    (height - px(6.0)) / 2.0,
                    pressed_fill(look.light),
                    None,
                )?;
            }
            let open = look.held == Some(Action::SystemMenu);
            let was_open = self
                .look
                .as_ref()
                .is_some_and(|old| old.held == Some(Action::SystemMenu));
            let moves = open != was_open && system::animations_enabled();
            let top = ((height - side) / 2.0).round();
            let icon = self.menu_icon(gfx, look, shown, side, open, moves)?;
            icon.SetOffset(Vector3::new(left_end, top, 0.0))?;
            layers.InsertAtTop(&icon)?;
            self.icon_center = Some((left_end + side / 2.0, top + side / 2.0));
            left_end += side;
            icon_end = Some(left_end);
            if !look.app_name.is_empty() {
                left_end += px(CIRCLE_GAP);
            }
        }
        if !look.app_name.is_empty() {
            let name = gfx.text_brush_fitted(
                &look.app_name,
                scale,
                13.0,
                true,
                ink,
                px(220.0).min(width * 0.22),
            )?;
            // Centring the line box leaves the letters low, under the tall
            // ascent of Segoe UI: this centres the capitals on the icon.
            let visual = place(&layers, &name, left_end, px(NAME_LIFT))?;
            if look.dim_app {
                visual.SetOpacity(0.45)?;
            }
            left_end += name.width;
        }

        if let Some(lines) = &look.monitor {
            let brushes = lines
                .iter()
                .map(|line| gfx.text_brush_sized(line, scale, MONITOR_FONT, false, ink))
                .collect::<Result<Vec<_>>>()?;
            if self.monitor_widths.0 != scale {
                self.monitor_widths = (scale, [0.0; 2]);
            }
            for (column, pair) in brushes.chunks(2).enumerate() {
                let widest = pair.iter().map(|brush| brush.width).fold(0.0, f32::max);
                self.monitor_widths.1[column] = self.monitor_widths.1[column].max(widest);
            }
            let widths = self.monitor_widths.1;
            let zone_left = left_end + px(ITEM_GAP);
            let mut left = zone_left;
            for column in 0..2 {
                for (row, brush) in brushes[column * 2..column * 2 + 2].iter().enumerate() {
                    let top = if row == 0 {
                        height / 2.0 - brush.height + px(MONITOR_TUCK)
                    } else {
                        height / 2.0 - px(MONITOR_TUCK)
                    };
                    let visual = c.CreateSpriteVisual()?;
                    visual.SetSize(Vector2 {
                        X: brush.width,
                        Y: brush.height,
                    })?;
                    visual.SetOffset(Vector3 {
                        X: left.round(),
                        Y: top.round(),
                        Z: 0.0,
                    })?;
                    visual.SetBrush(&brush.brush)?;
                    layers.InsertAtTop(&visual)?;
                }
                left += widths[column];
                if column == 0 {
                    left += px(MONITOR_COLUMN_GAP);
                }
            }
            self.zones
                .push((zone_left - slop, left + slop, Action::SystemMonitor));
            left_end = left + px(ITEM_GAP);
        }

        // Right side, from the edge inward.
        let mut right = width - px(SIDE_MARGIN);
        let status = look.status;
        // One chosen size for everything here, text included.
        let size = scale * f32::from(look.widgets.icon_size) / 15.0;
        let spacing = f32::from(look.widgets.icon_spacing);
        let gap = px(spacing);
        // Neighbouring click zones never overlap.
        let reach = slop.min((gap / 2.0).floor());
        let symbol = |layers: &[(char, f32)]| gfx.glyph_brush(layers, size, ink);
        // The bell, the headphones and the switches fill more of their box
        // than the other glyphs, and a tray bitmap less: evened out.
        let tall = |glyph: char| gfx.glyph_brush(&[(glyph, 1.0)], size * 0.87, ink);
        let mut items: Vec<(LabelBrush, Action)> = Vec::new();
        // The notification bell, when chosen, takes the very end of the bar.
        if look.widgets.notifications {
            items.push((tall(glyph::NOTIFICATIONS)?, Action::Notifications));
        }
        items.push((
            gfx.text_brush(
                &look.clock,
                scale * f32::from(look.widgets.clock_size) / 13.0,
                false,
                ink,
            )?,
            Action::Clock,
        ));
        items.push((
            gfx.control_center_brush(size * 0.82, ink)?,
            Action::QuickSettings,
        ));
        // Privacy indicators, as the Windows tray shows them: something is
        // using the microphone or camera right now.
        let privacy = status.privacy;
        for (on, glyph, action) in [
            (privacy.microphone, glyph::MICROPHONE, Action::Microphone),
            (privacy.camera, glyph::CAMERA, Action::Camera),
        ] {
            if on {
                items.push((symbol(&[(glyph, 1.0)])?, action));
            }
        }
        if status.buttons.search {
            items.push((symbol(&[(glyph::SEARCH, 1.0)])?, Action::Search));
        }
        if status.bluetooth_on {
            items.push((symbol(&[(glyph::BLUETOOTH, 1.0)])?, Action::Bluetooth));
        }
        // The control center already opens all of quick settings: the network
        // icon goes straight to the list of networks (issue #55).
        match status.network {
            Network::Wifi { bars, has_internet } => {
                items.push((
                    gfx.wifi_brush(bars, has_internet, size, ink)?,
                    Action::Network,
                ));
            }
            Network::Ethernet => {
                items.push((symbol(&[(glyph::ETHERNET, 1.0)])?, Action::Network));
            }
            Network::Offline => {
                items.push((symbol(&[(glyph::OFFLINE, 1.0)])?, Action::Network));
            }
            Network::Airplane => {
                items.push((symbol(&[(glyph::AIRPLANE, 1.0)])?, Action::Network));
            }
        }
        if let Some(volume) = status.volume {
            let speaker = if volume.muted {
                glyph::MUTE
            } else {
                glyph::VOLUME[usize::from(volume.level.min(3))]
            };
            items.push((symbol(&[(speaker, 1.0)])?, Action::Sound));
        }
        let mut battery_label = None;
        if let Some(battery) = look.battery {
            if status.battery_percentage {
                battery_label = Some((
                    items.len(),
                    gfx.text_brush(&format!("{}%", battery.percent), size, false, ink)?,
                ));
            }
            items.push((
                gfx.battery_brush(battery.percent, battery.charging, battery.saver, size, ink)?,
                Action::Power,
            ));
        }
        let mut accessory_labels = Vec::new();
        for device in look.accessories.into_iter().flatten().rev() {
            let value = device
                .percent
                .map_or_else(|| "—".to_owned(), |percent| format!("{percent}%"));
            accessory_labels.push((items.len(), gfx.text_brush(&value, size, false, ink)?));
            let icon = match device.kind {
                AccessoryKind::Mouse => glyph::MOUSE,
                AccessoryKind::Headset => glyph::HEADSET,
            };
            let item = match device.kind {
                AccessoryKind::Headset => tall(icon)?,
                AccessoryKind::Mouse => symbol(&[(icon, 1.0)])?,
            };
            items.push((item, Action::AccessoryIndicator));
        }
        if let Some(language) = &look.input {
            items.push((gfx.input_brush(language, size, ink)?, Action::InputLanguage));
        }
        for icon in look.tray.icons().iter().rev() {
            let side = (15.0 * size).round();
            items.push((
                LabelBrush {
                    brush: gfx.icon_brush(&icon.image, side as u32)?,
                    width: side,
                    height: side,
                },
                Action::TrayIcon(icon.id),
            ));
        }
        // The notification area (antivirus, OneDrive, apps in the background)
        // lives only in the hidden taskbar; this arrow opens its flyout.
        items.push((symbol(&[(glyph::HIDDEN_ICONS, 1.0)])?, Action::HiddenIcons));
        if status.buttons.task_view {
            items.push((symbol(&[(glyph::TASK_VIEW, 1.0)])?, Action::TaskView));
        }
        if status.buttons.widgets {
            items.push((symbol(&[(glyph::WIDGETS, 1.0)])?, Action::Widgets));
        }
        let mut speaker = None;
        let mut network_icon = None;
        let mut clock = None;
        let mut power = None;
        for (index, (item, action)) in items.iter().enumerate() {
            let zone_right = right;
            if let Some((_, label)) = battery_label
                .iter()
                .chain(accessory_labels.iter())
                .find(|(item_index, _)| *item_index == index)
            {
                right -= label.width;
                place(&layers, label, right, 0.0)?;
                right -= (6.0 * size).round();
            }
            let left = right - item.width;
            place(&layers, item, left, 0.0)?;
            if *action == Action::Sound {
                speaker = Some((left, left + item.width));
            }
            if let Action::TrayIcon(id) = *action {
                self.tray_slots
                    .push((id, left.round() as i32, (left + item.width).round() as i32));
            }
            if *action == Action::Network {
                network_icon = Some((left, left + item.width));
            }
            if *action == Action::Clock {
                clock = Some((left, left + item.width));
            }
            if *action == Action::Power {
                power = Some((left, zone_right));
            }
            // The battery icon and its percentage form one control.
            // Accessory readings are passive status indicators, not controls.
            if *action != Action::AccessoryIndicator {
                self.zones.push((left - reach, zone_right + reach, *action));
            }
            right = left - gap;
        }

        // From the screen's edge, as macOS's Apple menu, so a flick of the
        // pointer into the corner finds it.
        if let Some(end) = icon_end.filter(|_| look.widgets.circle_menu) {
            self.zones.push((
                0.0,
                end + px(ICON_PRESSED_INSET).max(slop),
                Action::SystemMenu,
            ));
        }

        self.island_hits.clear();
        self.volume_controls = None;
        self.progress_controls = None;
        self.usage_viewport = None;
        self.library_viewport = None;
        self.library_list_hit = None;
        self.library_search_hit = None;
        self.panel_visual = None;
        self.triggers_span = Span::default();
        self.usage_span = Span::default();
        // Where an open grown notch stands, to move on from there.
        self.previous_reveal = self.merged_clip.take().map(|clip| clip.open);
        self.panel_span = Span::default();
        self.draw_island(gfx, look, &layers, width, height, left_end, right)?;
        // Without an island to grow from, the notice hangs from the middle.
        if look.panel == Some(Island::Notice) && self.panel_span.width() <= 0.0 {
            let middle = Span {
                left: width / 2.0 - px(60.0),
                right: width / 2.0 + px(60.0),
            };
            self.closed_island = middle;
            self.draw_notice(gfx, look, &layers, width, height, middle)?;
            self.triggers_span = self.panel_span;
        }
        // The free stretches either side of the island, or the whole middle
        // without one: the widest, kept clear of the items, is the mascot's.
        let clear = px(16.0);
        let mut taken = [self.triggers_span, self.usage_span];
        taken.sort_by(|a, b| a.left.total_cmp(&b.left));
        let mut gaps = Vec::with_capacity(3);
        let mut from = left_end;
        for span in taken.into_iter().filter(|span| span.width() > 0.0) {
            gaps.push((from, span.left));
            from = span.right;
        }
        gaps.push((from, right));
        self.walk_span = gaps
            .into_iter()
            .map(|(from, to)| Span {
                left: from + clear,
                right: to - clear,
            })
            .max_by(|a, b| a.width().total_cmp(&b.width()))
            .filter(|span| span.width() >= px(120.0))
            .unwrap_or_default();
        // The icon the open panel hangs from, if it is one of the icons'.
        let icon_zone = match look.panel {
            Some(Island::Volume) => speaker.filter(|_| look.status.volume.is_some()),
            Some(Island::Network) => network_icon,
            Some(Island::Hint(Hint::Date)) => clock,
            Some(Island::Hint(Hint::Battery)) => power,
            Some(Island::Hint(Hint::Volume)) => speaker,
            _ => None,
        };
        self.icon_row_span = Span::default();
        if let Some((left, right)) = icon_zone {
            let network = look.panel == Some(Island::Network);
            let center = (left + right) / 2.0;
            let text = match look.panel {
                Some(Island::Hint(Hint::Date)) => Some(super::clock::long_date()),
                Some(Island::Hint(Hint::Battery)) => {
                    look.battery.map(|battery| format!("{}%", battery.percent))
                }
                Some(Island::Hint(Hint::Volume)) => look
                    .status
                    .volume
                    .map(|volume| format!("{}%", volume.percent)),
                _ => None,
            };
            let ink = if look.light { Ink::Dark } else { Ink::Light };
            let hint = text
                .map(|text| gfx.text_brush(&text, look.scale, false, ink))
                .transpose()?;
            let span = if network {
                network_span_under(center, width, look.scale)
            } else if let Some(label) = &hint {
                let wide = label.width + px(28.0);
                let start = (center - wide / 2.0)
                    .min(width - wide - px(8.0))
                    .max(px(8.0))
                    .round();
                Span {
                    left: start,
                    right: start + wide,
                }
            } else {
                volume_span_under(center, width, look.scale)
            };
            let geometry = IslandGeometry::new(span, height + px(PANEL_GAP), look);
            let theme = look.popup_theme();
            let panel_group = c.CreateContainerVisual()?;
            let panel_layers = panel_group.Children()?;
            let content = popup_surface(
                gfx,
                theme,
                &panel_layers,
                geometry,
                px(look.panel_height()),
                if network {
                    px(PANEL_RADIUS)
                } else if hint.is_some() {
                    px(12.0)
                } else {
                    span.width() / 2.0
                },
            )?;
            if network {
                self.draw_network_panel(gfx, &content, geometry, look)?;
            } else if let Some(label) = &hint {
                add_visual(
                    &gfx.compositor,
                    &content,
                    &label.brush.cast()?,
                    ((geometry.width - label.width) / 2.0).round(),
                    ((px(look.panel_height()) - label.height) / 2.0).round(),
                    label.width,
                    label.height,
                )?;
            } else {
                self.draw_volume_capsule(gfx, &content, geometry)?;
            }
            layers.InsertAtTop(&panel_group)?;
            let prev_panel = self.look.as_ref().and_then(|prev| prev.panel);
            if prev_panel != look.panel && system::animations_enabled() {
                let anchor_x = (span.left + span.right) * 0.5;
                let _ = animate_island_enter(
                    gfx,
                    &panel_group,
                    anchor_x,
                    height,
                    px(12.0),
                    prev_panel.is_some(),
                    true,
                );
            }
            self.panel_visual = Some(panel_group);
            self.panel_span = span;
            // A hint closes as soon as the pointer leaves its own icon.
            self.icon_row_span = if hint.is_some() {
                Span { left, right }
            } else {
                Span {
                    left: span.left.min(left),
                    right: span.right.max(right),
                }
            };
        }
        // While the slider is open, a click on the speaker reaches the bar
        // (to close it) instead of dismissing it first from the hook.
        let (speaker_left, speaker_right) = icon_zone.unwrap_or_default();
        if let Some(drag) = self.volume_drag {
            let new_span = self.island_hits.iter().find_map(|hit| match hit.action {
                IslandAction::Volume(span) => Some(span),
                _ => None,
            });
            if new_span != Some(drag) {
                self.release_volume(None)?;
            }
        }
        if let Some(gesture) = &self.seek_gesture
            && !self
                .island_hits
                .iter()
                .any(|hit| matches!(hit.action, IslandAction::Seek(span) if span == gesture.span))
        {
            self.cancel_progress();
        }
        self.surface.SetSize(Vector2 {
            X: width,
            Y: visual_height,
        })?;
        let contents = self.surface.Children()?;
        contents.RemoveAll()?;
        contents.InsertAtTop(&root)?;
        self.visual_height = if self.panel_span.width() > 0.0 {
            visual_height
        } else {
            height
        } as i32;
        self.bounds = RECT {
            bottom: screen.top + height as i32,
            ..screen
        };
        let clickable_height = if self.panel_span.width() > 0.0 {
            panel_bottom
        } else {
            height
        };
        let span = |left: f32, right: f32| (screen.left + left as i32, screen.left + right as i32);
        set_hit_zones(
            self.hwnd.0 as isize,
            Some(HitZones {
                bar_top: screen.top,
                bar_bottom: screen.top + height as i32,
                triggers: span(self.triggers_span.left, self.triggers_span.right),
                usage: span(self.usage_span.left, self.usage_span.right),
                panel: span(self.panel_span.left, self.panel_span.right),
                panel_bottom: screen.top + clickable_height as i32,
                speaker: span(speaker_left, speaker_right),
            }),
        );
        self.place()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The island is laid out between the measured bar items"
    )]
    pub(super) fn draw_island(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        width: f32,
        bar_height: f32,
        left_end: f32,
        right_start: f32,
    ) -> Result<()> {
        let px = |logical: f32| (logical * look.scale).round();
        let (cover, _) = if let Some(track) = &look.track {
            let trigger_side = px(18.0).max(1.0) as u32;
            let popup_side = px(34.0).max(1.0) as u32;
            let palette = crate::gfx::media::cover_palette_index(track_title(track), &track.artist);
            let make_key = |side: u32| match &track.artwork {
                Some(image) => super::CoverKey::Artwork(Arc::clone(image)),
                None => super::CoverKey::Gradient { palette, side },
            };
            let trigger_key = make_key(trigger_side);
            if !self
                .cover
                .as_ref()
                .is_some_and(|(cached, _)| cached.matches(&trigger_key))
            {
                let brush = match &track.artwork {
                    Some(image) => {
                        let surface = gfx.image_surface(image)?;
                        gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?
                    }
                    None => gfx.gradient_cover_brush(
                        track_title(track),
                        &track.artist,
                        trigger_side,
                        trigger_side as f32 / 2.0,
                    )?,
                };
                self.cover = Some((trigger_key, brush));
            }
            let popup_key = make_key(popup_side);
            if !self
                .popup_cover
                .as_ref()
                .is_some_and(|(cached, _)| cached.matches(&popup_key))
            {
                let brush = match &track.artwork {
                    Some(image) => {
                        let surface = gfx.image_surface(image)?;
                        gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?
                    }
                    None => gfx.gradient_cover_brush(
                        track_title(track),
                        &track.artist,
                        popup_side,
                        px(8.0),
                    )?,
                };
                self.popup_cover = Some((popup_key, brush));
            }
            (
                self.cover.as_ref().map(|(_, brush)| brush.clone()),
                self.popup_cover.as_ref().map(|(_, brush)| brush.clone()),
            )
        } else {
            self.cover = None;
            self.popup_cover = None;
            (None, None)
        };
        let separate = look.widgets.usage_separate && look.active_providers.any();
        let room = Span {
            left: left_end + px(8.0),
            right: right_start,
        };
        if look.widgets.island {
            self.draw_triggers(gfx, look, layers, width, bar_height, room, separate, cover)?;
        }
        if separate {
            self.draw_separate_usage(gfx, look, layers, width, bar_height, room)?;
        }
        Ok(())
    }

    /// The island itself: music, and AI usage unless it is `separate`.
    #[expect(
        clippy::too_many_arguments,
        reason = "The island is laid out between the measured bar items"
    )]
    fn draw_triggers(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        width: f32,
        bar_height: f32,
        room: Span,
        separate: bool,
        cover: Option<CompositionSurfaceBrush>,
    ) -> Result<()> {
        let px = |logical: f32| (logical * look.scale).round();
        let style = look.widgets.island_style;
        let popup_cover = self.popup_cover.as_ref().map(|(_, brush)| brush.clone());
        let count = if separate {
            0
        } else {
            look.active_providers.count()
        };
        let prepared_music = if style == IslandStyle::Bubble
            && let Some(track) = &look.track
        {
            Some(prepare_bubble_music(gfx, look, track)?)
        } else {
            None
        };
        let has_usage = count > 0;
        let notch_music_width = if style == IslandStyle::Notch
            && let Some(track) = &look.track
        {
            Some(prepare_notch_music_width(gfx, look, track, has_usage)?)
        } else {
            None
        };
        let position = look.widgets.island_position;
        let triggers = match style {
            IslandStyle::Notch => trigger_layout_sized(
                Span {
                    left: room.left,
                    right: room.right - px(8.0),
                },
                // The layout keeps it within the free room, so an end of the
                // bar means as far that way as it fits.
                match position {
                    IslandPosition::Left => 0.0,
                    IslandPosition::Right => width,
                    IslandPosition::Center | IslandPosition::Auto => width / 2.0,
                },
                look.scale,
                notch_music_width,
                count,
            ),
            IslandStyle::Bubble => bubble_trigger_layout(
                room,
                look.scale,
                prepared_music.as_ref().map(|music| music.width),
                count,
            ),
        };
        // Spacing set by hand sizes the usage by what it shows.
        let groups = match look.widgets.usage_spacing {
            Some((_, inner)) if count > 0 => Some(usage_groups(
                gfx,
                look,
                &island_providers(look),
                style == IslandStyle::Notch,
                px(f32::from(inner)),
            )?),
            _ => None,
        };
        let between = px(look
            .widgets
            .usage_spacing
            .map_or(0.0, |(between, _)| between.into()));
        let triggers = match &groups {
            Some(groups) => {
                let pad = if style == IslandStyle::Notch {
                    18.0
                } else {
                    10.0
                };
                let wide = groups_width(groups, between) + 2.0 * px(pad);
                let (end, middle) = match (style, position) {
                    (IslandStyle::Notch, IslandPosition::Left) => (room.right - px(8.0), 0.0),
                    (IslandStyle::Notch, IslandPosition::Right) => (room.right - px(8.0), width),
                    (IslandStyle::Notch, _) => (room.right - px(8.0), width / 2.0),
                    // As far right as it fits, by the status icons.
                    (IslandStyle::Bubble, _) => (room.right, f32::MAX),
                };
                move_triggers(
                    resize_usage(triggers, wide, (end - room.left).max(0.0)),
                    room.left,
                    end,
                    middle,
                )
            }
            None => triggers,
        };
        // The bubble is laid out against the status icons; move it from there.
        let triggers = match (style, position) {
            (IslandStyle::Bubble, IslandPosition::Left) => {
                move_triggers(triggers, room.left, room.right, 0.0)
            }
            (IslandStyle::Bubble, IslandPosition::Center) => {
                move_triggers(triggers, room.left, room.right, width / 2.0)
            }
            _ => triggers,
        };
        let [(_, music), (_, usage)] = triggers;
        let (Some(first), Some(last)) = (music.or(usage), usage.or(music)) else {
            return Ok(());
        };
        self.triggers_span = Span {
            left: first.left,
            right: last.right,
        };
        let geometry = IslandGeometry::new(self.triggers_span, 0.0, look);
        let (compact, compact_height, divider_inset) = match style {
            IslandStyle::Notch => (
                island_surface(gfx, look, layers, geometry, bar_height)?,
                bar_height,
                px(7.0),
            ),
            IslandStyle::Bubble => {
                let (surface, pill_height) =
                    bubble_surface(gfx, look, layers, geometry, bar_height)?;
                (surface, pill_height, px(5.0))
            }
        };
        // An open popup the notch grows into: the row of figures goes in a
        // layer of its own, above the grown shape.
        let merged = look.widgets.island_merged
            && style == IslandStyle::Notch
            && match look.panel {
                Some(Island::Music) => music.is_some() && look.track.is_some(),
                Some(Island::Usage) => usage.is_some(),
                _ => false,
            };
        let noticing = look.panel == Some(Island::Notice);
        let merged = merged || noticing;
        let row = if merged {
            let row = gfx.compositor.CreateContainerVisual()?;
            row.SetOffset(Vector3::new(self.triggers_span.left, 0.0, 0.0))?;
            Some(row)
        } else {
            None
        };
        let compact = match &row {
            Some(row) => row.Children()?,
            None => compact,
        };
        let row_left = self.triggers_span.left;
        self.closed_island = self.triggers_span;
        let divider = music
            .zip(usage)
            .map(|(music, usage)| ((music.right + usage.left) / 2.0).round());
        let c = &gfx.compositor;
        if let Some(x) = divider {
            add_visual(
                c,
                &compact,
                &c.CreateColorBrushWithColor(geometry.border())?.cast()?,
                x - row_left,
                divider_inset,
                px(1.0).max(1.0),
                (compact_height - 2.0 * divider_inset).max(1.0),
            )?;
        }
        let providers = island_providers(look);
        let row_span = self.triggers_span;
        let closed = Reveal {
            left: row_span.left,
            width: row_span.width(),
            height: bar_height,
        };
        for (kind, span) in triggers {
            let Some(span) = span else {
                continue;
            };
            let geometry = IslandGeometry::new(span, 0.0, look);
            let segment = c.CreateContainerVisual()?;
            segment.SetSize(Vector2::new(geometry.width, compact_height))?;
            segment.SetOffset(Vector3::new(span.left - row_left, 0.0, 0.0))?;
            let content = segment.Children()?;
            compact.InsertAtTop(&segment)?;
            match kind {
                Island::Music => {
                    if let Some(track) = &look.track {
                        match style {
                            IslandStyle::Notch => {
                                self.music_bars = draw_compact_player(
                                    gfx,
                                    &content,
                                    geometry,
                                    compact_height,
                                    track,
                                    cover.as_ref(),
                                    look,
                                )?;
                            }
                            IslandStyle::Bubble => {
                                if let Some(prepared) = &prepared_music {
                                    self.music_bars = draw_bubble_player(
                                        gfx,
                                        &content,
                                        geometry,
                                        compact_height,
                                        track,
                                        prepared,
                                        cover.as_ref(),
                                    )?;
                                }
                            }
                        }
                    }
                }
                Island::Volume | Island::Notice | Island::Network | Island::Hint(_) => {}
                Island::Usage => {
                    let anchors = match style {
                        _ if groups.is_some() => draw_groups(
                            gfx,
                            &content,
                            geometry.width,
                            compact_height,
                            groups.as_deref().unwrap_or_default(),
                            between,
                        )?,
                        _ if look.widgets.usage_gauge == UsageGauge::Ring => draw_ring_usage(
                            gfx,
                            &content,
                            geometry,
                            compact_height,
                            &providers,
                            look.widgets.usage_percent,
                        )?,
                        IslandStyle::Notch => {
                            draw_compact_usage(gfx, &content, geometry, compact_height, &providers)?
                        }
                        IslandStyle::Bubble => {
                            draw_bubble_usage(gfx, &content, geometry, compact_height, &providers)?
                        }
                    };
                    self.usage_anchors = anchors
                        .into_iter()
                        .map(|(provider, x)| (provider, look.screen.left + (span.left + x) as i32))
                        .collect();
                }
            }
            let (left, right) = match kind {
                Island::Music => (span.left, divider.unwrap_or(span.right)),
                Island::Usage => (divider.unwrap_or(span.left), span.right),
                Island::Volume | Island::Notice | Island::Network | Island::Hint(_) => {
                    (span.left, span.right)
                }
            };
            self.island_hits.push(IslandHit {
                bounds: (left, 0.0, right, bar_height),
                action: IslandAction::Toggle(kind),
            });
            if look.panel != Some(kind) {
                continue;
            }
            let card = kind == Island::Music && look.widgets.player_style == PlayerStyle::Card;
            let desired = px(match kind {
                Island::Music if card => PLAYER_CARD_WIDTH,
                Island::Music => 360.0,
                Island::Usage
                | Island::Volume
                | Island::Notice
                | Island::Network
                | Island::Hint(_) => ISLAND_EXPANDED_WIDTH,
            });
            if merged {
                let height = px(look.panel_height());
                self.panel_span = merged_span(row_span, desired, width, look.scale);
                let panel_group = c.CreateContainerVisual()?;
                let cover = look
                    .track
                    .as_ref()
                    .and_then(|track| track.artwork.as_deref());
                let (content, group, clip) = merged_surface(
                    gfx,
                    look,
                    look.popup_theme(),
                    &panel_group.Children()?,
                    self.panel_span,
                    bar_height,
                    height,
                    // Only the player takes the cover's colour; the AI usage keeps
                    // the chosen theme.
                    (look.widgets.island_cover_tint && kind == Island::Music)
                        .then(|| tint_of(cover, look.light)),
                )?;
                let inner = content_span(self.panel_span, look.scale);
                let geometry = IslandGeometry::new(inner, bar_height, look);
                match kind {
                    Island::Music => {
                        if let Some(track) = &look.track {
                            let cover = self.popup_cover.as_ref().map(|(_, brush)| brush.clone());
                            if card {
                                self.draw_player_card(
                                    gfx,
                                    &content,
                                    geometry,
                                    height,
                                    look,
                                    track,
                                    cover.as_ref(),
                                )?;
                            } else {
                                self.draw_player(
                                    gfx,
                                    &content,
                                    geometry,
                                    height,
                                    look,
                                    track,
                                    cover.as_ref(),
                                )?;
                            }
                        }
                    }
                    Island::Usage => {
                        self.draw_usage_panel(gfx, &content, geometry, height, look, &providers)?
                    }
                    Island::Volume | Island::Notice | Island::Network | Island::Hint(_) => {}
                }
                layers.InsertAtTop(&panel_group)?;
                self.animate_merged(gfx, look, &group, &clip, closed)?;
                self.merged_clip = Some(clip);
                self.panel_visual = Some(panel_group);
                continue;
            }
            self.panel_span = match style {
                IslandStyle::Notch => panel_span(span, width, desired),
                // Away from the status icons its panel opens under it.
                IslandStyle::Bubble
                    if matches!(
                        look.widgets.island_position,
                        IslandPosition::Left | IslandPosition::Center
                    ) =>
                {
                    panel_span(self.triggers_span, width, desired)
                }
                IslandStyle::Bubble => bubble_panel_span(self.triggers_span, width, desired),
            };
            let volume_span = if kind == Island::Music && !card && look.status.volume.is_some() {
                let (music, volume) = volume_popover_layout(self.panel_span, width, look.scale);
                self.panel_span = music;
                Some(volume)
            } else {
                None
            };
            let geometry = IslandGeometry::new(self.panel_span, bar_height + px(PANEL_GAP), look);
            let height = px(look.panel_height());
            let theme = look.popup_theme();
            let panel_group = c.CreateContainerVisual()?;
            let panel_layers = panel_group.Children()?;
            let content = popup_surface(
                gfx,
                theme,
                &panel_layers,
                geometry,
                height,
                px(if card { 22.0 } else { PANEL_RADIUS }),
            )?;
            if look.widgets.island_cover_tint && kind == Island::Music {
                let cover = look
                    .track
                    .as_ref()
                    .and_then(|track| track.artwork.as_deref());
                tint_panel(
                    gfx,
                    look,
                    &content,
                    Vector2::new(geometry.width, height),
                    px(if card { 22.0 } else { PANEL_RADIUS }),
                    tint_of(cover, look.light),
                )?;
            }
            match kind {
                Island::Music => {
                    if let Some(track) = &look.track {
                        if card {
                            self.draw_player_card(
                                gfx,
                                &content,
                                geometry,
                                height,
                                look,
                                track,
                                popup_cover.as_ref(),
                            )?;
                        } else {
                            self.draw_player(
                                gfx,
                                &content,
                                geometry,
                                height,
                                look,
                                track,
                                popup_cover.as_ref(),
                            )?;
                        }
                    }
                    if let Some(span) = volume_span {
                        let volume_geometry = IslandGeometry::new(span, geometry.top, look);
                        let volume_height = px(180.0).min(height);
                        let volume_content = popup_surface(
                            gfx,
                            theme,
                            &panel_layers,
                            volume_geometry,
                            volume_height,
                            span.width() / 2.0,
                        )?;
                        self.draw_volume_capsule(gfx, &volume_content, volume_geometry)?;
                        // Keep the small bridge between surfaces interactive,
                        // so moving towards the volume does not dismiss it.
                        self.panel_span.left = self.panel_span.left.min(span.left);
                        self.panel_span.right = self.panel_span.right.max(span.right);
                    }
                }
                Island::Usage => {
                    self.draw_usage_panel(gfx, &content, geometry, height, look, &providers)?
                }
                Island::Volume | Island::Notice | Island::Network | Island::Hint(_) => {}
            }
            layers.InsertAtTop(&panel_group)?;
            let prev_panel = self.look.as_ref().and_then(|prev| prev.panel);
            if prev_panel != look.panel && system::animations_enabled() {
                let anchor_x = (self.panel_span.left + self.panel_span.right) * 0.5;
                let _ = animate_island_enter(
                    gfx,
                    &panel_group,
                    anchor_x,
                    bar_height,
                    px(12.0),
                    prev_panel.is_some(),
                    false,
                );
            }
            self.panel_visual = Some(panel_group);
        }
        if noticing {
            self.draw_notice(gfx, look, layers, width, bar_height, row_span)?;
        }
        if let Some(row) = row {
            layers.InsertAtTop(&row)?;
            // The whole grown shape keeps the popup open and takes the clicks.
            self.triggers_span = self.panel_span;
        }
        Ok(())
    }

    /// Grows the notch downwards out of the island, or from the popup that
    /// was open. A redraw while it grows (the player's progress arrives right
    /// after opening) carries the movement on from where it was.
    pub(super) fn animate_merged(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        group: &ContainerVisual,
        clip: &MergedClip,
        closed: Reveal,
    ) -> Result<()> {
        if !system::animations_enabled() {
            return Ok(());
        }
        let previous = self.look.as_ref().and_then(|previous| previous.panel);
        let shown = self
            .look
            .as_ref()
            .and_then(|previous| previous.notice.as_ref());
        let fresh = previous != look.panel || shown != look.notice.as_ref();
        if fresh {
            let from = self.previous_reveal.unwrap_or(closed);
            self.opening = Some((Instant::now(), from));
        }
        let Some((started, from)) = self.opening else {
            return Ok(());
        };
        let passed = started.elapsed().as_secs_f32() / OPENING.as_secs_f32();
        if passed >= 1.0 {
            self.opening = None;
            return Ok(());
        }
        // Close to the easing curve below, to resume from the same place.
        let done = 1.0 - (1.0 - passed).powi(3);
        let c = &gfx.compositor;
        let ease =
            c.CreateCubicBezierEasingFunction(Vector2::new(0.22, 0.7), Vector2::new(0.3, 1.0))?;
        clip.animate(
            gfx,
            Some(from.towards(clip.open, done)),
            clip.open,
            TimeSpan {
                Duration: (OPENING.as_secs_f32() * (1.0 - passed) * 10_000_000.0) as i64,
            },
            &ease.cast()?,
        )?;
        if fresh && self.previous_reveal.is_none() {
            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.SetDuration(TimeSpan {
                Duration: 90 * 10_000,
            })?;
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
            group.StartAnimation(h!("Opacity"), &fade)?;
        }
        Ok(())
    }
}

/// GPU-composited Dynamic Island style entrance animation:
/// - Opening from closed: springy bloom (`Scale` 0.84×0.68 → 1.0 with slight
///   overshoot + downward slide from `-lift_px` + crisp 140 ms fade).
/// - Switching between panels: snappy cross-scale + opacity transition with no
///   vertical jump.
pub(super) fn animate_island_enter(
    gfx: &Gfx,
    visual: &ContainerVisual,
    anchor_x: f32,
    anchor_y: f32,
    lift_px: f32,
    switching: bool,
    // The icons' popups move only up and down; the island's also widens.
    upright: bool,
) -> Result<()> {
    let c = &gfx.compositor;
    visual.SetCenterPoint(Vector3::new(anchor_x, anchor_y, 0.0))?;

    let ease_out =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.16, 1.0), Vector2::new(0.3, 1.0))?;
    let spring =
        c.CreateCubicBezierEasingFunction(Vector2::new(0.18, 0.95), Vector2::new(0.28, 1.04))?;

    if switching {
        let scale = c.CreateVector3KeyFrameAnimation()?;
        scale.SetDuration(TimeSpan {
            Duration: 170 * 10_000,
        })?;
        scale.InsertKeyFrame(
            0.0,
            Vector3::new(if upright { 1.0 } else { 0.95 }, 0.94, 1.0),
        )?;
        scale.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &ease_out)?;

        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(TimeSpan {
            Duration: 130 * 10_000,
        })?;
        fade.InsertKeyFrame(0.0, 0.35)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease_out)?;

        visual.StartAnimation(h!("Scale"), &scale)?;
        visual.StartAnimation(h!("Opacity"), &fade)?;
        return Ok(());
    }

    let motion_duration = TimeSpan {
        Duration: 240 * 10_000,
    };
    let fade_duration = TimeSpan {
        Duration: 140 * 10_000,
    };

    let scale = c.CreateVector3KeyFrameAnimation()?;
    scale.SetDuration(motion_duration)?;
    scale.InsertKeyFrame(
        0.0,
        Vector3::new(if upright { 1.0 } else { 0.84 }, 0.68, 1.0),
    )?;
    scale.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 1.0, 1.0), &spring)?;

    let slide = c.CreateScalarKeyFrameAnimation()?;
    slide.SetDuration(motion_duration)?;
    slide.InsertKeyFrame(0.0, -lift_px)?;
    slide.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease_out)?;

    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.SetDuration(fade_duration)?;
    fade.InsertKeyFrame(0.0, 0.0)?;
    fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease_out)?;

    visual.StartAnimation(h!("Scale"), &scale)?;
    visual.StartAnimation(h!("Offset.Y"), &slide)?;
    visual.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}
