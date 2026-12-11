//! Building the bar's visuals from its look, and the island (notch or
//! bubbles) on it.

use anyhow::Result;
use muelle_config::{IslandStyle, MenuBarIcon};
use muelle_shell::{accessories::Kind as AccessoryKind, status::Network, system};
use std::sync::Arc;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{CompositionSpriteShape, ContainerVisual, SpriteVisual, VisualCollection},
    Win32::Foundation::RECT,
    core::{Interface, h},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    appearance,
    gfx::{Gfx, Ink, LabelBrush},
    media,
    scene::Theme,
};

use super::{
    Action, CIRCLE_GAP, CIRCLE_LINE, HEIGHT, HIT_SLOP, ICON_DIP, ISLAND_EXPANDED_WIDTH, ITEM_GAP,
    Island, IslandAction, IslandHit, Look, MONITOR_COLUMN_GAP, MONITOR_FONT, MONITOR_TUCK, MenuBar,
    PANEL_GAP, PANEL_RADIUS, PANEL_SHADOW_MARGIN, SIDE_MARGIN, SQUARES_GAP, Span, animate_scale,
    controls::{volume_popover_layout, volume_span_under},
    glyph, icon_side, icon_time,
    island::{
        IslandGeometry, bubble_panel_span, bubble_surface, bubble_trigger_layout,
        draw_bubble_player, draw_bubble_usage, draw_compact_player, draw_compact_usage,
        island_providers, island_surface, panel_span, popup_surface, prepare_bubble_music,
        prepare_notch_music_width, trigger_layout_sized,
    },
    paint::{add_rounded_box, add_visual, retained_rounded_box, rgba},
    pressed_fill,
    window::{HitZones, set_hit_zones},
};

/// How far the app's name rises above the middle of the bar, in DIPs: the
/// letters sit about this low in their line box at the bar's 13 DIP size.
const NAME_LIFT: f32 = 1.2;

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
        let fills = Theme::for_bar(appearance::Look {
            material: look.material,
            light: look.light,
            glass: look.glass,
        })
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
        let mut left_end = px(SIDE_MARGIN);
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
                let inset = px(8.0);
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
        let symbol = |layers: &[(char, f32)]| gfx.glyph_brush(layers, scale, ink);
        let mut items: Vec<(LabelBrush, Action)> = Vec::new();
        // The notification bell, when chosen, takes the very end of the bar.
        if look.widgets.notifications {
            items.push((
                symbol(&[(glyph::NOTIFICATIONS, 1.0)])?,
                Action::Notifications,
            ));
        }
        items.push((
            gfx.text_brush(&look.clock, scale, false, ink)?,
            Action::Clock,
        ));
        items.push((gfx.control_center_brush(scale, ink)?, Action::QuickSettings));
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
                    gfx.wifi_brush(bars, has_internet, scale, ink)?,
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
                    gfx.text_brush(&format!("{}%", battery.percent), scale, false, ink)?,
                ));
            }
            items.push((
                gfx.battery_brush(battery.percent, battery.charging, battery.saver, scale, ink)?,
                Action::Power,
            ));
        }
        let mut accessory_labels = Vec::new();
        for device in look.accessories.into_iter().flatten().rev() {
            let value = device
                .percent
                .map_or_else(|| "—".to_owned(), |percent| format!("{percent}%"));
            accessory_labels.push((items.len(), gfx.text_brush(&value, scale, false, ink)?));
            let icon = match device.kind {
                AccessoryKind::Mouse => glyph::MOUSE,
                AccessoryKind::Headset => glyph::HEADSET,
            };
            items.push((symbol(&[(icon, 1.0)])?, Action::AccessoryIndicator));
        }
        if let Some(language) = &look.input {
            items.push((
                gfx.input_brush(language, scale, ink)?,
                Action::InputLanguage,
            ));
        }
        for icon in look.tray.icons().iter().rev() {
            let side = px(16.0);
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
        for (index, (item, action)) in items.iter().enumerate() {
            let zone_right = right;
            if let Some((_, label)) = battery_label
                .iter()
                .chain(accessory_labels.iter())
                .find(|(item_index, _)| *item_index == index)
            {
                right -= label.width;
                place(&layers, label, right, 0.0)?;
                right -= px(6.0);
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
            // The battery icon and its percentage form one control.
            // Accessory readings are passive status indicators, not controls.
            if *action != Action::AccessoryIndicator {
                self.zones.push((left - slop, zone_right + slop, *action));
            }
            right = left - px(ITEM_GAP);
        }

        // From the screen's edge, as macOS's Apple menu, so a flick of the
        // pointer into the corner finds it.
        if let Some(end) = icon_end.filter(|_| look.widgets.circle_menu) {
            self.zones.push((0.0, end + slop, Action::SystemMenu));
        }

        self.island_hits.clear();
        self.volume_controls = None;
        self.progress_controls = None;
        self.usage_viewport = None;
        self.panel_visual = None;
        self.triggers_span = Span::default();
        self.panel_span = Span::default();
        self.draw_island(gfx, look, &layers, width, height, left_end, right)?;
        // The free stretches either side of the island, or the whole middle
        // without one: the widest, kept clear of the items, is the mascot's.
        let clear = px(16.0);
        let gaps = if self.triggers_span.width() > 0.0 {
            [
                (left_end, self.triggers_span.left),
                (self.triggers_span.right, right),
            ]
        } else {
            [(left_end, right), (0.0, 0.0)]
        };
        self.walk_span = gaps
            .into_iter()
            .map(|(from, to)| Span {
                left: from + clear,
                right: to - clear,
            })
            .max_by(|a, b| a.width().total_cmp(&b.width()))
            .filter(|span| span.width() >= px(120.0))
            .unwrap_or_default();
        let speaker_zone = speaker.filter(|_| look.panel == Some(Island::Volume));
        self.volume_row_span = Span::default();
        if let Some((left, right)) = speaker_zone
            && look.status.volume.is_some()
        {
            let span = volume_span_under((left + right) / 2.0, width, look.scale);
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
                span.width() / 2.0,
            )?;
            self.draw_volume_capsule(gfx, &content, geometry)?;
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
                );
            }
            self.panel_visual = Some(panel_group);
            self.panel_span = span;
            self.volume_row_span = Span {
                left: span.left.min(left),
                right: span.right.max(right),
            };
        }
        // While the slider is open, a click on the speaker reaches the bar
        // (to close it) instead of dismissing it first from the hook.
        let (speaker_left, speaker_right) = speaker_zone.unwrap_or_default();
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
        let style = look.widgets.island_style;
        let cover = if let Some(track) = &look.track {
            let cached =
                self.cover
                    .as_ref()
                    .is_some_and(|(source, _)| match (source, &track.artwork) {
                        (Some(old), Some(new)) => Arc::ptr_eq(old, new),
                        (None, None) => true,
                        _ => false,
                    });
            if !cached {
                self.cover = media::artwork(track)
                    .map(|image| {
                        let surface = gfx.image_surface(image)?;
                        Ok::<_, anyhow::Error>((
                            track.artwork.clone(),
                            gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?,
                        ))
                    })
                    .transpose()?;
            }
            self.cover.as_ref().map(|(_, brush)| brush.clone())
        } else {
            self.cover = None;
            None
        };
        let prepared_music = if style == IslandStyle::Bubble
            && let Some(track) = &look.track
        {
            Some(prepare_bubble_music(gfx, look, track)?)
        } else {
            None
        };
        let has_usage = look.active_providers.any();
        let notch_music_width = if style == IslandStyle::Notch
            && let Some(track) = &look.track
        {
            Some(prepare_notch_music_width(gfx, look, track, has_usage)?)
        } else {
            None
        };
        let triggers = match style {
            IslandStyle::Notch => trigger_layout_sized(
                Span {
                    left: left_end + px(8.0),
                    right: right_start - px(8.0),
                },
                width / 2.0,
                look.scale,
                notch_music_width,
                look.active_providers.count(),
            ),
            IslandStyle::Bubble => bubble_trigger_layout(
                Span {
                    left: left_end + px(8.0),
                    right: right_start,
                },
                look.scale,
                prepared_music.as_ref().map(|music| music.width),
                look.active_providers.count(),
            ),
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
        let divider = music
            .zip(usage)
            .map(|(music, usage)| ((music.right + usage.left) / 2.0).round());
        let c = &gfx.compositor;
        if let Some(x) = divider {
            add_visual(
                c,
                &compact,
                &c.CreateColorBrushWithColor(geometry.border())?.cast()?,
                x - self.triggers_span.left,
                divider_inset,
                px(1.0).max(1.0),
                (compact_height - 2.0 * divider_inset).max(1.0),
            )?;
        }
        let providers = island_providers(look);
        for (kind, span) in triggers {
            let Some(span) = span else {
                continue;
            };
            let geometry = IslandGeometry::new(span, 0.0, look);
            let segment = c.CreateContainerVisual()?;
            segment.SetSize(Vector2::new(geometry.width, compact_height))?;
            segment.SetOffset(Vector3::new(span.left - self.triggers_span.left, 0.0, 0.0))?;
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
                Island::Volume => {}
                Island::Usage => {
                    let anchors = match style {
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
                Island::Volume => (span.left, span.right),
            };
            self.island_hits.push(IslandHit {
                bounds: (left, 0.0, right, bar_height),
                action: IslandAction::Toggle(kind),
            });
            if look.panel != Some(kind) {
                continue;
            }
            let desired = px(match kind {
                Island::Music => 360.0,
                Island::Usage | Island::Volume => ISLAND_EXPANDED_WIDTH,
            });
            self.panel_span = match style {
                IslandStyle::Notch => panel_span(span, width, desired),
                IslandStyle::Bubble => bubble_panel_span(self.triggers_span, width, desired),
            };
            let volume_span = if kind == Island::Music && look.status.volume.is_some() {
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
                px(PANEL_RADIUS),
            )?;
            match kind {
                Island::Music => {
                    if let Some(track) = &look.track {
                        self.draw_player(gfx, &content, geometry, track, cover.as_ref())?;
                    }
                    if let Some(span) = volume_span {
                        let volume_geometry = IslandGeometry::new(span, geometry.top, look);
                        let volume_content = popup_surface(
                            gfx,
                            theme,
                            &panel_layers,
                            volume_geometry,
                            height,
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
                Island::Volume => {}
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
                );
            }
            self.panel_visual = Some(panel_group);
        }
        Ok(())
    }
}

/// GPU-composited Dynamic Island style entrance animation:
/// - Opening from closed: springy bloom (`Scale` 0.84×0.68 → 1.0 with slight
///   overshoot + downward slide from `-lift_px` + crisp 140 ms fade).
/// - Switching between panels: snappy cross-scale + opacity transition with no
///   vertical jump.
fn animate_island_enter(
    gfx: &Gfx,
    visual: &ContainerVisual,
    anchor_x: f32,
    anchor_y: f32,
    lift_px: f32,
    switching: bool,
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
        scale.InsertKeyFrame(0.0, Vector3::new(0.95, 0.94, 1.0))?;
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
    scale.InsertKeyFrame(0.0, Vector3::new(0.84, 0.68, 1.0))?;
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
