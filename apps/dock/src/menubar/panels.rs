//! The island's popups: AI usage, the music player, the volume capsule and
//! the progress bar.

use anyhow::Result;
use muelle_shell::status::Volume;
use std::time::Instant;
use windows::{
    UI::Composition::{CompositionSurfaceBrush, SpriteVisual, VisualCollection},
    core::Interface,
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    gfx::{Gfx, Ink, LabelBrush, RepeatGlyph, TransportGlyph},
    media::{self, Control as MediaControl, RepeatMode, Track},
    strings,
};

use super::{
    Island, IslandAction, LibraryListHit, LibrarySearchHit, LibraryViewport, Look, MenuBar,
    PLAYER_CARD_ROW, PLAYER_SOURCE_HEIGHT, ProgressControls, Span, UsageViewport, VolumeControls,
    VolumeTrack,
    controls::virtual_window,
    glyph,
    island::{IslandGeometry, IslandProvider, track_title},
    paint::{
        add_panel_text, add_rounded_box, add_visual, draw_usage_row, retained_rounded_box, rgba,
        usage_row_height,
    },
};

/// How far from the sides of the card the source arrows sit: in line with the
/// title.
const SOURCE_ARROW_INSET: f32 = 78.0;

/// Shared mutable surface state borrowed by either `MenuBar` or the Dock's
/// standalone music popup so both draw the exact same Classic/Card player,
/// progress bar, volume controls, and virtualized local music library.
pub(crate) struct PlayerCanvas<'a> {
    pub(crate) island_hits: &'a mut Vec<IslandHit>,
    pub(crate) library_list_hit: &'a mut Option<LibraryListHit>,
    pub(crate) library_search_hit: &'a mut Option<LibrarySearchHit>,
    pub(crate) library_viewport: &'a mut Option<LibraryViewport>,
    pub(crate) library_scroll: &'a mut f32,
    pub(crate) library_dragging: bool,
    pub(crate) library_covers: &'a mut (u32, [Option<CompositionSurfaceBrush>; 12]),
    pub(crate) progress_controls: &'a mut Option<ProgressControls>,
    pub(crate) volume_controls: &'a mut Option<VolumeControls>,
    pub(crate) volume_target: Option<u8>,
    pub(crate) volume: Option<Volume>,
    pub(crate) library: &'a media::LibrarySnapshot,
    pub(crate) library_open: bool,
    pub(crate) library_search: &'a muelle_search::textfield::TextField,
    pub(crate) library_search_focused: bool,
    pub(crate) library_selected: Option<usize>,
    pub(crate) player_height: f32,
    /// `true` when anchored above a bottom Dock (chevron points down).
    pub(crate) chevron_down: bool,
}

use super::IslandHit;

/// The usage panel's natural height for `providers`, before any scrolling.
pub(crate) fn usage_panel_height(providers: &[IslandProvider<'_>]) -> f32 {
    74.0 + providers
        .iter()
        .map(|(_, usage, _)| usage_row_height(usage))
        .sum::<f32>()
}

/// The AI usage panel's surface state, borrowed by `MenuBar` or the Dock's
/// usage popup so both draw the same panel.
pub(crate) struct UsageCanvas<'a> {
    pub(crate) island_hits: &'a mut Vec<IslandHit>,
    pub(crate) usage_scroll: &'a mut f32,
    pub(crate) usage_viewport: &'a mut Option<UsageViewport>,
}

impl UsageCanvas<'_> {
    pub(crate) fn draw(
        &mut self,
        gfx: &Gfx,
        content: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        refreshing: bool,
        providers: &[IslandProvider<'_>],
    ) -> Result<()> {
        let c = &gfx.compositor;
        let scale = geometry.scale;
        let px = |v| geometry.px(v);
        let island_width = geometry.width;
        let ink = geometry.ink();
        let title = strings::text();
        add_panel_text(
            gfx,
            content,
            title.usage_title,
            px(28.0),
            px(15.0),
            scale,
            13.0,
            true,
            ink,
            0.94,
        )?;
        let button_text = if refreshing {
            title.usage_refreshing
        } else {
            title.usage_refresh
        };
        let button_label = gfx.text_brush_sized(button_text, scale, 11.5, true, ink)?;
        let button_width = button_label.width + px(20.0);
        let button_height = px(27.0);
        let button_left = island_width - px(23.0) - button_width;
        let button_top = px(8.0);
        add_rounded_box(
            c,
            content,
            button_left,
            button_top,
            button_width,
            button_height,
            px(13.5),
            geometry.control_fill(),
            Some(geometry.border()),
        )?;
        add_visual(
            c,
            content,
            &button_label.brush.cast()?,
            button_left + px(10.0),
            button_top + (button_height - button_label.height) / 2.0,
            button_label.width,
            button_label.height,
        )?;
        if !refreshing {
            self.island_hits.push(geometry.hit(
                button_left,
                button_top,
                button_width,
                button_height,
                IslandAction::Refresh,
            ));
        }
        let body_top = px(42.0);
        let body_height = (island_height - body_top - px(26.0)).max(0.0);
        let content_height = px((usage_panel_height(providers) - 68.0).max(0.0));
        let maximum = ((content_height - body_height) / scale).max(0.0);
        *self.usage_scroll = self.usage_scroll.clamp(0.0, maximum);
        let viewport = c.CreateContainerVisual()?;
        viewport.SetOffset(Vector3::new(0.0, body_top, 0.0))?;
        viewport.SetSize(Vector2::new(island_width, body_height))?;
        viewport.SetClip(&c.CreateInsetClip()?)?;
        let body = c.CreateContainerVisual()?;
        body.SetSize(Vector2::new(island_width, content_height))?;
        body.SetOffset(Vector3::new(0.0, -px(*self.usage_scroll), 0.0))?;
        viewport.Children()?.InsertAtTop(&body)?;
        content.InsertAtTop(&viewport)?;
        let rows = body.Children()?;
        let mut row_top = 6.0;
        for (index, (provider, usage, accent)) in providers.iter().enumerate() {
            let y = px(row_top);
            row_top += usage_row_height(usage);
            if index > 0 {
                let inset = px(23.0);
                add_visual(
                    c,
                    &rows,
                    &c.CreateColorBrushWithColor(geometry.border())?.cast()?,
                    inset,
                    y - px(6.0),
                    island_width - 2.0 * inset,
                    1.0,
                )?;
            }
            draw_usage_row(
                gfx,
                &rows,
                *provider,
                usage,
                *accent,
                scale,
                geometry.light,
                island_width,
                y,
            )?;
        }
        let bounds = (
            geometry.left,
            geometry.top + body_top,
            geometry.left + island_width,
            geometry.top + body_top + body_height,
        );
        if maximum > 0.0 {
            let [up, down] = [
                ('\u{E70E}', body_top + px(2.0), -1),
                ('\u{E70D}', body_top + body_height - px(22.0), 1),
            ]
            .map(|(symbol, top, direction)| -> Result<SpriteVisual> {
                let label = gfx.glyph_brush(&[(symbol, 1.0)], scale * 0.7, ink)?;
                let visual = add_visual(
                    c,
                    content,
                    &label.brush.cast()?,
                    island_width - px(22.0) + (px(18.0) - label.width) / 2.0,
                    top + (px(20.0) - label.height) / 2.0,
                    label.width,
                    label.height,
                )?;
                self.island_hits.push(geometry.hit(
                    island_width - px(22.0),
                    top,
                    px(18.0),
                    px(20.0),
                    IslandAction::ScrollUsage(direction),
                ));
                Ok(visual)
            });
            let viewport = UsageViewport {
                content: body,
                maximum,
                scale,
                bounds,
                up: up?,
                down: down?,
            };
            viewport.position(*self.usage_scroll)?;
            *self.usage_viewport = Some(viewport);
        }
        // One source-neutral timestamp must not make older observations look fresh.
        let oldest_age = providers
            .iter()
            .filter_map(|provider| provider.1.age_minutes())
            .max();
        if let Some(minutes) = oldest_age {
            let status = format!("{} {minutes} min", title.usage_updated);
            let label = gfx.text_brush_sized(&status, scale, 11.0, false, ink)?;
            add_visual(
                c,
                content,
                &label.brush.cast()?,
                (island_width - label.width) / 2.0,
                island_height - px(21.0),
                label.width,
                label.height,
            )?
            .SetOpacity(0.53)?;
        }
        Ok(())
    }
}

impl MenuBar {
    pub(super) fn draw_usage_panel(
        &mut self,
        gfx: &Gfx,
        content: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        look: &Look,
        providers: &[IslandProvider<'_>],
    ) -> Result<()> {
        UsageCanvas {
            island_hits: &mut self.island_hits,
            usage_scroll: &mut self.usage_scroll,
            usage_viewport: &mut self.usage_viewport,
        }
        .draw(
            gfx,
            content,
            geometry,
            island_height,
            look.usage_refreshing,
            providers,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The music popup shares layout geometry, theme look, track state and cover brush"
    )]
    pub(super) fn draw_player(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        look: &Look,
        track: &Track,
        cover: Option<&CompositionSurfaceBrush>,
    ) -> Result<()> {
        let mut canvas = PlayerCanvas {
            island_hits: &mut self.island_hits,
            library_list_hit: &mut self.library_list_hit,
            library_search_hit: &mut self.library_search_hit,
            library_viewport: &mut self.library_viewport,
            library_scroll: &mut self.library_scroll,
            library_dragging: self.library_drag.is_some(),
            library_covers: &mut self.library_covers,
            progress_controls: &mut self.progress_controls,
            volume_controls: &mut self.volume_controls,
            volume_target: self.volume_target,
            volume: self.status.volume,
            library: &look.library,
            library_open: look.library_open,
            library_search: &look.library_search,
            library_search_focused: look.library_search_focused,
            library_selected: look.library_selected,
            player_height: look.player_height(),
            chevron_down: false,
        };
        canvas.draw_player(gfx, layers, geometry, island_height, track, cover)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The card shares layout geometry, theme look, track state and cover brush"
    )]
    pub(super) fn draw_player_card(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        look: &Look,
        track: &Track,
        cover: Option<&CompositionSurfaceBrush>,
    ) -> Result<()> {
        let mut canvas = PlayerCanvas {
            island_hits: &mut self.island_hits,
            library_list_hit: &mut self.library_list_hit,
            library_search_hit: &mut self.library_search_hit,
            library_viewport: &mut self.library_viewport,
            library_scroll: &mut self.library_scroll,
            library_dragging: self.library_drag.is_some(),
            library_covers: &mut self.library_covers,
            progress_controls: &mut self.progress_controls,
            volume_controls: &mut self.volume_controls,
            volume_target: self.volume_target,
            volume: self.status.volume,
            library: &look.library,
            library_open: look.library_open,
            library_search: &look.library_search,
            library_search_focused: look.library_search_focused,
            library_selected: look.library_selected,
            player_height: look.player_height(),
            chevron_down: false,
        };
        canvas.draw_player_card(gfx, layers, geometry, island_height, track, cover)
    }

    pub(super) fn draw_volume_capsule(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
    ) -> Result<()> {
        let empty_library = media::LibrarySnapshot::default();
        let empty_search = muelle_search::textfield::TextField::default();
        let mut canvas = PlayerCanvas {
            island_hits: &mut self.island_hits,
            library_list_hit: &mut self.library_list_hit,
            library_search_hit: &mut self.library_search_hit,
            library_viewport: &mut self.library_viewport,
            library_scroll: &mut self.library_scroll,
            library_dragging: self.library_drag.is_some(),
            library_covers: &mut self.library_covers,
            progress_controls: &mut self.progress_controls,
            volume_controls: &mut self.volume_controls,
            volume_target: self.volume_target,
            volume: self.status.volume,
            library: &empty_library,
            library_open: false,
            library_search: &empty_search,
            library_search_focused: false,
            library_selected: None,
            player_height: 180.0,
            chevron_down: false,
        };
        canvas.draw_volume_capsule(gfx, layers, geometry)
    }
}

impl PlayerCanvas<'_> {
    fn position_library_body(&mut self) -> Result<()> {
        let Some(viewport) = &self.library_viewport else {
            return Ok(());
        };
        let offset = (*self.library_scroll * viewport.scale).round();
        viewport
            .content
            .SetOffset(Vector3::new(0.0, -offset, 0.0))?;
        let thumb_y = viewport.track_top + viewport.thumb_offset(*self.library_scroll);
        viewport
            .thumb
            .SetOffset(Vector3::new(viewport.thumb_x, thumb_y, 0.0))?;
        viewport
            .thumb
            .SetOpacity(if self.library_dragging { 1.0 } else { 0.78 })?;
        Ok(())
    }

    pub(crate) fn draw_player(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        track: &Track,
        cover: Option<&CompositionSurfaceBrush>,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        let selected = track
            .players
            .iter()
            .position(|player| player.id == track.player);
        let source = selected.map(|index| {
            let name = &track.players[index].name;
            let name = if name.is_empty() {
                strings::text().media_title
            } else {
                name
            };
            if track.players.len() > 1 {
                format!("{name} · {}/{}", index + 1, track.players.len())
            } else {
                name.to_owned()
            }
        });
        let multiple = track.players.len() > 1;
        let lib_btn_w = px(28.0);
        let reserved_px = if multiple {
            px(182.0)
        } else {
            px(82.0) + lib_btn_w
        };
        let label = gfx.text_brush_fitted(
            source.as_deref().unwrap_or(strings::text().media_title),
            geometry.scale,
            12.5,
            true,
            ink,
            (geometry.width - reserved_px).max(px(40.0)),
        )?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            px(26.0),
            px(15.0),
            label.width,
            label.height,
        )?
        .SetOpacity(0.88)?;
        for (direction, glyph, right) in [(-1, '\u{E76B}', 140.0), (1, '\u{E76C}', 108.0)] {
            if let Some(id) = track.adjacent_player(direction) {
                let x = geometry.width - px(right);
                let size = px(28.0);
                add_rounded_box(
                    c,
                    layers,
                    x,
                    px(9.0),
                    size,
                    size,
                    px(7.0),
                    geometry.control_fill(),
                    Some(geometry.border()),
                )?;
                let symbol = gfx.glyph_brush(&[(glyph, 0.75)], geometry.scale, ink)?;
                add_visual(
                    c,
                    layers,
                    &symbol.brush.cast()?,
                    x + (size - symbol.width) / 2.0,
                    px(9.0) + (size - symbol.height) / 2.0,
                    symbol.width,
                    symbol.height,
                )?;
                self.island_hits.push(geometry.hit(
                    x,
                    px(9.0),
                    size,
                    size,
                    IslandAction::Player(id),
                ));
            }
        }
        self.draw_library_button(
            gfx,
            layers,
            geometry,
            self.library_open,
            (geometry.width - px(46.0) - lib_btn_w, px(9.0)),
            px(7.0),
        )?;
        let chevron_glyph = if self.chevron_down { '\u{E70D}' } else { '' };
        let chevron = gfx.glyph_brush(&[(chevron_glyph, 0.72)], geometry.scale, ink)?;
        let x = geometry.width - px(22.0) - chevron.width;
        add_visual(
            c,
            layers,
            &chevron.brush.cast()?,
            x,
            (px(46.0) - chevron.height) / 2.0,
            chevron.width,
            chevron.height,
        )?;
        self.island_hits.push(geometry.hit(
            x - px(6.0),
            px(7.0),
            chevron.width + px(12.0),
            px(32.0),
            IslandAction::Toggle(Island::Music),
        ));
        let tile = px(34.0);
        if let Some(cover) = cover {
            add_visual(c, layers, &cover.cast()?, px(25.0), px(46.0), tile, tile)?;
        }
        let available = geometry.width - px(91.0);
        let title = gfx.text_brush_fitted(
            track_title(track),
            geometry.scale,
            13.0,
            true,
            ink,
            available,
        )?;
        let title_y = if track.artist.trim().is_empty() {
            px(63.0) - title.height / 2.0
        } else {
            px(47.0)
        };
        add_visual(
            c,
            layers,
            &title.brush.cast()?,
            px(69.0),
            title_y,
            title.width,
            title.height,
        )?;
        if !track.artist.trim().is_empty() {
            let artist =
                gfx.text_brush_fitted(&track.artist, geometry.scale, 11.0, false, ink, available)?;
            add_visual(
                c,
                layers,
                &artist.brush.cast()?,
                px(69.0),
                px(65.0),
                artist.width,
                artist.height,
            )?
            .SetOpacity(0.69)?;
        }
        let center = geometry.width / 2.0;
        let [shuffle, repeat] = play_modes(gfx, track, geometry.scale, ink)?;
        let transport = [
            (shuffle.0, shuffle.1, shuffle.2, shuffle.3, -88.0),
            (
                MediaControl::Previous,
                gfx.transport_brush(TransportGlyph::Previous, geometry.scale, ink)?,
                track.previous,
                if track.previous { 1.0 } else { 0.30 },
                -44.0,
            ),
            (
                MediaControl::PlayPause,
                gfx.transport_brush(
                    if track.playing {
                        TransportGlyph::Pause
                    } else {
                        TransportGlyph::Play
                    },
                    geometry.scale,
                    ink,
                )?,
                track.toggle,
                if track.toggle { 1.0 } else { 0.30 },
                0.0,
            ),
            (
                MediaControl::Next,
                gfx.transport_brush(TransportGlyph::Next, geometry.scale, ink)?,
                track.next,
                if track.next { 1.0 } else { 0.30 },
                44.0,
            ),
            (repeat.0, repeat.1, repeat.2, repeat.3, 88.0),
        ];
        for (control, symbol, enabled, opacity, offset) in transport {
            let size = px(34.0);
            let x = (center + px(offset) - size / 2.0).round();
            let y = px(89.0);
            let main = matches!(control, MediaControl::PlayPause);
            if main {
                add_rounded_box(
                    c,
                    layers,
                    x,
                    y,
                    size,
                    size,
                    size / 2.0,
                    geometry.control_fill(),
                    Some(geometry.border()),
                )?;
            }
            add_visual(
                c,
                layers,
                &symbol.brush.cast()?,
                (x + (size - symbol.width) / 2.0).round(),
                (y + (size - symbol.height) / 2.0).round(),
                symbol.width,
                symbol.height,
            )?
            .SetOpacity(opacity)?;
            if enabled {
                self.island_hits
                    .push(geometry.hit(x, y, size, size, IslandAction::Media(control)));
            }
        }
        self.draw_progress(gfx, layers, geometry, track)?;
        if self.library_open {
            self.draw_library(gfx, layers, geometry, island_height, track, 180.0)?;
        }
        Ok(())
    }

    /// The button that opens the music library under the player, lit while
    /// it is open. Both player designs draw it 28 px square at `at`.
    fn draw_library_button(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        open: bool,
        at: (f32, f32),
        radius: f32,
    ) -> Result<()> {
        let c = &gfx.compositor;
        let side = geometry.px(28.0);
        let (x, y) = (at.0.round(), at.1.round());
        let fill = match (open, geometry.light) {
            (true, true) => rgba(0, 0, 0, 34),
            (true, false) => rgba(255, 255, 255, 48),
            (false, _) => geometry.control_fill(),
        };
        add_rounded_box(
            c,
            layers,
            x,
            y,
            side,
            side,
            radius,
            fill,
            Some(geometry.border()),
        )?;
        let symbol = gfx.library_brush(geometry.scale, geometry.ink())?;
        add_visual(
            c,
            layers,
            &symbol.brush.cast()?,
            (x + (side - symbol.width) / 2.0).round(),
            (y + (side - symbol.height) / 2.0).round(),
            symbol.width,
            symbol.height,
        )?
        .SetOpacity(if open { 1.0 } else { 0.88 })?;
        self.island_hits
            .push(geometry.hit(x, y, side, side, IslandAction::ToggleLibrary));
        Ok(())
    }

    fn library_cover_brush(
        &mut self,
        gfx: &Gfx,
        title: &str,
        artist: &str,
        side: u32,
        radius: f32,
    ) -> Result<CompositionSurfaceBrush> {
        if self.library_covers.0 != side {
            *self.library_covers = (side, std::array::from_fn(|_| None));
        }
        let palette = crate::gfx::media::cover_palette_index(title, artist);
        if let Some(brush) = &self.library_covers.1[palette] {
            return Ok(brush.clone());
        }
        let brush = gfx.gradient_cover_brush(title, artist, side, radius)?;
        self.library_covers.1[palette] = Some(brush.clone());
        Ok(brush)
    }

    /// The library drawer, from `top` (logical px, where the player ends) to
    /// the bottom of the panel.
    fn draw_library(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        track: &Track,
        top: f32,
    ) -> Result<()> {
        let c = &gfx.compositor;
        let px = |v| geometry.px(v);
        let scale = geometry.scale;
        let ink = geometry.ink();
        let text = strings::text();
        let inset = px(22.0);

        // Subtle divider separating the player controls from the library drawer.
        add_visual(
            c,
            layers,
            &c.CreateColorBrushWithColor(geometry.border())?.cast()?,
            inset,
            px(top - 4.0),
            (geometry.width - 2.0 * inset).max(1.0),
            1.0,
        )?;

        // Search input row + refresh folder button.
        let search_top = px(top + 5.0);
        let search_height = px(30.0);
        let refresh_size = px(30.0);
        let refresh_x = geometry.width - inset - refresh_size;
        let search_width = (refresh_x - inset - px(8.0)).max(px(80.0));
        let search_border = if self.library_search_focused {
            if geometry.light {
                rgba(20, 96, 210, 150)
            } else {
                rgba(110, 175, 255, 165)
            }
        } else {
            geometry.border()
        };
        add_rounded_box(
            c,
            layers,
            inset,
            search_top,
            search_width,
            search_height,
            px(9.0),
            geometry.control_fill(),
            Some(search_border),
        )?;
        let search_icon = gfx.glyph_brush(&[(glyph::SEARCH, 0.72)], scale * 0.85, ink)?;
        add_visual(
            c,
            layers,
            &search_icon.brush.cast()?,
            inset + px(8.0),
            search_top + (search_height - search_icon.height) / 2.0,
            search_icon.width,
            search_icon.height,
        )?;
        let query_left = inset + px(28.0);
        let query_text = self.library_search.text();
        let has_query = !query_text.is_empty();
        let query_right_pad = if has_query { px(26.0) } else { px(10.0) };
        let query_max = (search_width - px(28.0) - query_right_pad).max(px(24.0));
        let caret_color = if geometry.light {
            rgba(0, 0, 0, 230)
        } else {
            rgba(255, 255, 255, 240)
        };
        let mut scroll_x = 0.0f32;
        if has_query {
            let ed = gfx.editable_text_brush(
                &query_text,
                scale,
                11.5,
                ink,
                self.library_search.caret_utf16(),
                self.library_search.selection_utf16(),
            )?;
            if ed.caret_x > query_max {
                scroll_x = (ed.caret_x - query_max + px(2.0)).max(0.0);
            }
            let text_clip = c.CreateContainerVisual()?;
            text_clip.SetOffset(Vector3::new(query_left, search_top, 0.0))?;
            text_clip.SetSize(Vector2::new(query_max, search_height))?;
            text_clip.SetClip(&c.CreateInsetClip()?)?;
            layers.InsertAtTop(&text_clip)?;
            let clip_children = text_clip.Children()?;
            let text_y = (search_height - ed.height) / 2.0;

            if self.library_search_focused
                && let Some((sel_start, sel_end)) = ed.selection
            {
                let sel_fill = if geometry.light {
                    rgba(0, 103, 192, 78)
                } else {
                    rgba(64, 156, 255, 118)
                };
                add_rounded_box(
                    c,
                    &clip_children,
                    sel_start - scroll_x,
                    (text_y - px(1.0)).max(px(2.0)),
                    (sel_end - sel_start).max(px(2.0)),
                    (ed.height + px(2.0)).min(search_height - px(4.0)),
                    px(3.0),
                    sel_fill,
                    None,
                )?;
            }
            add_visual(
                c,
                &clip_children,
                &ed.brush.cast()?,
                -scroll_x,
                text_y,
                ed.width,
                ed.height,
            )?
            .SetOpacity(0.95)?;
            if self.library_search_focused && ed.selection.is_none() {
                let caret_w = px(1.5).max(1.0);
                let caret_h = ed.height.clamp(px(13.0), search_height - px(8.0));
                let caret_x = (ed.caret_x - scroll_x).clamp(0.0, (query_max - caret_w).max(0.0));
                add_visual(
                    c,
                    &clip_children,
                    &c.CreateColorBrushWithColor(caret_color)?.cast()?,
                    caret_x,
                    (search_height - caret_h) / 2.0,
                    caret_w,
                    caret_h,
                )?;
            }
        } else {
            let placeholder =
                gfx.text_brush_fitted(text.media_search, scale, 11.5, false, ink, query_max)?;
            add_visual(
                c,
                layers,
                &placeholder.brush.cast()?,
                query_left,
                search_top + (search_height - placeholder.height) / 2.0,
                placeholder.width,
                placeholder.height,
            )?
            .SetOpacity(0.48)?;
            if self.library_search_focused {
                let caret_w = px(1.5).max(1.0);
                let caret_h = px(15.0).min(search_height - px(8.0));
                add_visual(
                    c,
                    layers,
                    &c.CreateColorBrushWithColor(caret_color)?.cast()?,
                    query_left,
                    search_top + (search_height - caret_h) / 2.0,
                    caret_w,
                    caret_h,
                )?;
            }
        }
        if has_query {
            let clear_w = px(22.0);
            let clear_x = inset + search_width - clear_w - px(2.0);
            let clear_icon = gfx.glyph_brush(&[('\u{E711}', 0.75)], scale * 0.72, ink)?;
            add_visual(
                c,
                layers,
                &clear_icon.brush.cast()?,
                clear_x + (clear_w - clear_icon.width) / 2.0,
                search_top + (search_height - clear_icon.height) / 2.0,
                clear_icon.width,
                clear_icon.height,
            )?;
            self.island_hits.push(geometry.hit(
                clear_x,
                search_top,
                clear_w,
                search_height,
                IslandAction::ClearSearch,
            ));
        }
        let search_hit_w = if has_query {
            (search_width - px(24.0)).max(1.0)
        } else {
            search_width
        };
        *self.library_search_hit = Some(LibrarySearchHit {
            bounds: (
                geometry.left + inset,
                geometry.top + search_top,
                geometry.left + inset + search_hit_w,
                geometry.top + search_top + search_height,
            ),
            text_left: geometry.left + query_left,
            scroll_x,
            scale,
        });
        self.island_hits.push(geometry.hit(
            inset,
            search_top,
            search_hit_w,
            search_height,
            IslandAction::FocusSearch,
        ));

        // Refresh library folder button.
        add_rounded_box(
            c,
            layers,
            refresh_x,
            search_top,
            refresh_size,
            refresh_size,
            px(9.0),
            geometry.control_fill(),
            Some(geometry.border()),
        )?;
        let refresh_icon = gfx.glyph_brush(&[('\u{E72C}', 0.85)], scale * 0.82, ink)?;
        add_visual(
            c,
            layers,
            &refresh_icon.brush.cast()?,
            refresh_x + (refresh_size - refresh_icon.width) / 2.0,
            search_top + (refresh_size - refresh_icon.height) / 2.0,
            refresh_icon.width,
            refresh_icon.height,
        )?
        .SetOpacity(if self.library.scanning { 0.4 } else { 0.9 })?;
        if !self.library.scanning {
            self.island_hits.push(geometry.hit(
                refresh_x,
                search_top,
                refresh_size,
                refresh_size,
                IslandAction::RefreshLibrary,
            ));
        }

        // Scrollable virtualized song list viewport (uses full bottom area).
        let body_top = px(top + 41.0);
        let bottom_pad = px(12.0);
        let body_height = (island_height - body_top - bottom_pad).max(0.0);
        let filtered = crate::media::filter_songs(&self.library.songs, &query_text);
        let total_rows = filtered.len();

        if self.library.scanning && self.library.songs.is_empty() {
            let msg = gfx.text_brush_fitted(
                text.media_scanning,
                scale,
                11.5,
                false,
                ink,
                geometry.width - 2.0 * inset,
            )?;
            add_visual(
                c,
                layers,
                &msg.brush.cast()?,
                (geometry.width - msg.width) / 2.0,
                body_top + (body_height - msg.height) / 2.0,
                msg.width,
                msg.height,
            )?
            .SetOpacity(0.58)?;
        } else if filtered.is_empty() {
            let empty_text = if self.library.songs.is_empty() {
                text.media_empty
            } else {
                text.media_no_matches
            };
            let msg = gfx.text_brush_fitted(
                empty_text,
                scale,
                11.5,
                false,
                ink,
                geometry.width - 2.0 * inset,
            )?;
            add_visual(
                c,
                layers,
                &msg.brush.cast()?,
                (geometry.width - msg.width) / 2.0,
                body_top + (body_height - msg.height) / 2.0,
                msg.width,
                msg.height,
            )?
            .SetOpacity(0.58)?;
        } else {
            let row_logical = 42.0;
            let row_stride = px(row_logical);
            let row_h = px(38.0);
            let content_height = row_stride * total_rows as f32;
            let maximum = ((content_height - body_height) / scale).max(0.0);
            *self.library_scroll = self.library_scroll.clamp(0.0, maximum);
            let viewport_logical = (body_height / scale).max(row_logical);
            let (window_start, window_end) = virtual_window(
                *self.library_scroll,
                viewport_logical,
                row_logical,
                total_rows,
                6,
            );

            let viewport = c.CreateContainerVisual()?;
            viewport.SetOffset(Vector3::new(0.0, body_top, 0.0))?;
            viewport.SetSize(Vector2::new(geometry.width, body_height))?;
            viewport.SetClip(&c.CreateInsetClip()?)?;
            let body = c.CreateContainerVisual()?;
            body.SetSize(Vector2::new(geometry.width, content_height))?;
            body.SetOffset(Vector3::new(0.0, -px(*self.library_scroll), 0.0))?;
            viewport.Children()?.InsertAtTop(&body)?;
            layers.InsertAtTop(&viewport)?;
            let rows = body.Children()?;

            let row_right_inset = if maximum > 0.0 { px(22.0) } else { inset };
            let row_width = (geometry.width - inset - row_right_inset).max(px(80.0));
            let thumb_side = px(28.0).max(1.0) as u32;
            let thumb_radius = px(7.0);
            let song_ids: Vec<u64> = filtered.iter().map(|song| song.id).collect();

            for (offset, song) in filtered[window_start..window_end].iter().enumerate() {
                let index = window_start + offset;
                let row_y = index as f32 * row_stride;
                let is_active = Some(song.id) == self.library.active_id
                    && track.player == crate::media::LOCAL_PLAYER_ID;
                let is_selected = self.library_selected == Some(index);
                if is_active {
                    add_rounded_box(
                        c,
                        &rows,
                        inset,
                        row_y,
                        row_width,
                        row_h,
                        px(9.0),
                        geometry.control_fill(),
                        Some(geometry.border()),
                    )?;
                } else if is_selected {
                    let hover_fill = if geometry.light {
                        rgba(0, 0, 0, 16)
                    } else {
                        rgba(255, 255, 255, 22)
                    };
                    add_rounded_box(
                        c,
                        &rows,
                        inset,
                        row_y,
                        row_width,
                        row_h,
                        px(9.0),
                        hover_fill,
                        None,
                    )?;
                }
                let thumb = self.library_cover_brush(
                    gfx,
                    &song.title,
                    &song.artist,
                    thumb_side,
                    thumb_radius,
                )?;
                add_visual(
                    c,
                    &rows,
                    &thumb.cast()?,
                    inset + px(6.0),
                    row_y + (row_h - thumb_side as f32) / 2.0,
                    thumb_side as f32,
                    thumb_side as f32,
                )?;
                let text_x = inset + px(42.0);
                let active_badge_w = if is_active { px(22.0) } else { px(8.0) };
                let text_max = (row_width - px(42.0) - active_badge_w).max(px(24.0));
                let title_brush =
                    gfx.text_brush_fitted(&song.title, scale, 11.5, is_active, ink, text_max)?;
                let title_y = if song.artist.is_empty() {
                    row_y + (row_h - title_brush.height) / 2.0
                } else {
                    row_y + px(4.0)
                };
                add_visual(
                    c,
                    &rows,
                    &title_brush.brush.cast()?,
                    text_x,
                    title_y,
                    title_brush.width,
                    title_brush.height,
                )?
                .SetOpacity(if is_active { 1.0 } else { 0.90 })?;
                if !song.artist.is_empty() {
                    let artist_brush =
                        gfx.text_brush_fitted(&song.artist, scale, 10.0, false, ink, text_max)?;
                    add_visual(
                        c,
                        &rows,
                        &artist_brush.brush.cast()?,
                        text_x,
                        row_y + px(20.0),
                        artist_brush.width,
                        artist_brush.height,
                    )?
                    .SetOpacity(0.58)?;
                }
                if is_active {
                    let badge_glyph = if track.playing {
                        '\u{E767}'
                    } else {
                        '\u{E768}'
                    };
                    let badge = gfx.glyph_brush(&[(badge_glyph, 0.9)], scale * 0.75, ink)?;
                    add_visual(
                        c,
                        &rows,
                        &badge.brush.cast()?,
                        inset + row_width - badge.width - px(8.0),
                        row_y + (row_h - badge.height) / 2.0,
                        badge.width,
                        badge.height,
                    )?;
                }
            }

            let list_bounds = (
                geometry.left + inset,
                geometry.top + body_top,
                geometry.left + inset + row_width,
                geometry.top + body_top + body_height,
            );
            *self.library_list_hit = Some(LibraryListHit {
                bounds: list_bounds,
                row_stride,
                song_ids,
            });

            if maximum > 0.0 {
                let bounds = (
                    geometry.left,
                    geometry.top + body_top,
                    geometry.left + geometry.width,
                    geometry.top + body_top + body_height,
                );
                let thumb_w = px(4.0).max(3.0);
                let thumb_x = geometry.width - px(10.0) - thumb_w;
                let track_top = body_top + px(4.0);
                let track_height = (body_height - px(8.0)).max(px(24.0));
                let thumb_height = (track_height * (body_height / content_height))
                    .clamp(px(26.0).min(track_height), track_height)
                    .round();
                let thumb_fill = if geometry.light {
                    rgba(0, 0, 0, 105)
                } else {
                    rgba(255, 255, 255, 115)
                };
                let (thumb, _) = retained_rounded_box(
                    c,
                    layers,
                    thumb_x,
                    track_top,
                    thumb_w,
                    thumb_height,
                    thumb_w / 2.0,
                    thumb_fill,
                    None,
                )?;
                let track_bounds = (
                    geometry.left + geometry.width - px(20.0),
                    geometry.top + body_top,
                    geometry.left + geometry.width - px(2.0),
                    geometry.top + body_top + body_height,
                );
                *self.library_viewport = Some(LibraryViewport {
                    content: body,
                    thumb,
                    maximum,
                    scale,
                    bounds,
                    track_bounds,
                    thumb_x,
                    track_top,
                    track_height,
                    thumb_height,
                    window_track_top: geometry.top + track_top,
                    viewport_logical,
                    row_logical,
                    window_start,
                    window_end,
                    total_rows,
                });
                self.position_library_body()?;
            }
        }
        Ok(())
    }

    /// The player as a compact card: round artwork, title, progress and
    /// transport in one row; under it the library, the volume, shuffle and
    /// repeat; then a player switcher when there are several, and the
    /// library while it is open.
    pub(crate) fn draw_player_card(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        island_height: f32,
        track: &Track,
        cover: Option<&CompositionSurfaceBrush>,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        let row = px(PLAYER_CARD_ROW);
        let several = track.players.len() > 1;
        // With several players their switcher goes on top, so the song's
        // buttons and timeline stay below it.
        let shift = if several {
            px(PLAYER_SOURCE_HEIGHT)
        } else {
            0.0
        };
        let accent = rgba(37, 99, 235, 255);
        let art = px(46.0);
        let (art_x, art_y) = (px(18.0), shift + ((row - art) / 2.0).round());
        if let Some(cover) = cover {
            let image = add_visual(c, layers, &cover.cast()?, art_x, art_y, art, art)?;
            let circle = c.CreateRoundedRectangleGeometry()?;
            circle.SetSize(Vector2::new(art, art))?;
            circle.SetCornerRadius(Vector2::new(art / 2.0, art / 2.0))?;
            image.SetClip(&c.CreateGeometricClipWithGeometry(&circle)?)?;
            add_rounded_box(
                c,
                layers,
                art_x,
                art_y,
                art,
                art,
                art / 2.0,
                rgba(0, 0, 0, 0),
                Some(geometry.border()),
            )?;
        } else {
            add_rounded_box(c, layers, art_x, art_y, art, art, art / 2.0, accent, None)?;
            let note = gfx.glyph_brush(&[('\u{E8D6}', 1.2)], geometry.scale, Ink::Light)?;
            add_visual(
                c,
                layers,
                &note.brush.cast()?,
                (art_x + (art - note.width) / 2.0).round(),
                (art_y + (art - note.height) / 2.0).round(),
                note.width,
                note.height,
            )?;
        }
        if several {
            self.draw_card_sources(gfx, layers, geometry, track, px(10.0))?;
        }

        // Controls from the right edge: next, play (filled), previous.
        let small = px(30.0);
        let large = px(36.0);
        let next_x = (geometry.width - px(16.0) - small).round();
        let play_x = (next_x - px(6.0) - large).round();
        let previous_x = (play_x - px(6.0) - small).round();
        for (control, glyph, enabled, x, size) in [
            (
                MediaControl::Previous,
                TransportGlyph::Previous,
                track.previous,
                previous_x,
                small,
            ),
            (
                MediaControl::PlayPause,
                if track.playing {
                    TransportGlyph::Pause
                } else {
                    TransportGlyph::Play
                },
                track.toggle,
                play_x,
                large,
            ),
            (
                MediaControl::Next,
                TransportGlyph::Next,
                track.next,
                next_x,
                small,
            ),
        ] {
            let y = shift + ((row - size) / 2.0).round();
            let main = matches!(control, MediaControl::PlayPause);
            if main {
                add_rounded_box(c, layers, x, y, size, size, size / 2.0, accent, None)?;
            }
            let ink = if main { Ink::Light } else { ink };
            let label = gfx.transport_brush(glyph, geometry.scale, ink)?;
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                (x + (size - label.width) / 2.0).round(),
                (y + (size - label.height) / 2.0).round(),
                label.width,
                label.height,
            )?
            .SetOpacity(if enabled { 1.0 } else { 0.30 })?;
            if enabled {
                self.island_hits
                    .push(geometry.hit(x, y, size, size, IslandAction::Media(control)));
            }
        }

        let text_x = art_x + art + px(14.0);
        let width = (previous_x - px(10.0) - text_x).max(px(1.0));
        let has_artist = !track.artist.trim().is_empty();
        let title =
            gfx.text_brush_fitted(track_title(track), geometry.scale, 13.0, true, ink, width)?;
        let title_y = shift
            + if has_artist {
                px(17.0)
            } else if track.timeline.is_some() {
                px(26.0)
            } else {
                ((row - title.height) / 2.0).round()
            };
        add_visual(
            c,
            layers,
            &title.brush.cast()?,
            text_x,
            title_y,
            title.width,
            title.height,
        )?;
        if has_artist {
            let artist =
                gfx.text_brush_fitted(&track.artist, geometry.scale, 11.0, false, ink, width)?;
            add_visual(
                c,
                layers,
                &artist.brush.cast()?,
                text_x,
                shift + px(36.0),
                artist.width,
                artist.height,
            )?
            .SetOpacity(0.65)?;
        }

        // The second row: the library under the artwork, the volume under
        // the track, shuffle and repeat under previous and next.
        let modes_y = shift + px(79.0);
        let button = px(28.0);
        self.draw_library_button(
            gfx,
            layers,
            geometry,
            self.library_open,
            (
                (art_x + (art - button) / 2.0).round(),
                (modes_y + (small - button) / 2.0).round(),
            ),
            button / 2.0,
        )?;
        let [shuffle, repeat] = play_modes(gfx, track, geometry.scale, ink)?;
        for ((control, symbol, enabled, opacity), x) in [(shuffle, previous_x), (repeat, next_x)] {
            add_visual(
                c,
                layers,
                &symbol.brush.cast()?,
                (x + (small - symbol.width) / 2.0).round(),
                (modes_y + (small - symbol.height) / 2.0).round(),
                symbol.width,
                symbol.height,
            )?
            .SetOpacity(opacity)?;
            if enabled {
                self.island_hits.push(geometry.hit(
                    x,
                    modes_y,
                    small,
                    small,
                    IslandAction::Media(control),
                ));
            }
        }
        self.draw_card_volume(gfx, layers, geometry, text_x, width, modes_y + small / 2.0)?;
        if self.library_open {
            let player_height = self.player_height;
            self.draw_library(gfx, layers, geometry, island_height, track, player_height)?;
        }

        let Some(timeline) = track.timeline else {
            return Ok(());
        };
        let top = shift + px(61.0);
        if track.seekable() {
            self.island_hits.push(geometry.hit(
                text_x,
                top - px(8.0),
                width,
                px(20.0),
                IslandAction::Seek(Span {
                    left: geometry.left + text_x,
                    right: geometry.left + text_x + width,
                }),
            ));
        }
        add_rounded_box(
            c,
            layers,
            text_x,
            top,
            width,
            px(4.0),
            px(2.0),
            geometry.control_fill(),
            None,
        )?;
        let (_, fill) = retained_rounded_box(
            c,
            layers,
            text_x,
            top,
            width,
            px(4.0),
            px(2.0),
            rgba(56, 189, 248, 255),
            None,
        )?;
        // The card shows no times: the labels the controls update stay unseen.
        let blank = c.CreateSpriteVisual()?;
        blank.SetOpacity(0.0)?;
        let total = c.CreateSpriteVisual()?;
        total.SetOpacity(0.0)?;
        layers.InsertAtTop(&blank)?;
        layers.InsertAtTop(&total)?;
        let mut controls = ProgressControls {
            fill,
            elapsed: blank,
            total,
            geometry,
            width,
            elapsed_seconds: None,
            total_seconds: None,
        };
        controls.paint(gfx, timeline, Instant::now())?;
        *self.progress_controls = Some(controls);
        Ok(())
    }

    /// `‹ name · 1/2 ›` on top of the card: which player it shows, and the arrows
    /// that change it.
    fn draw_card_sources(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        track: &Track,
        top: f32,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        let Some(index) = track
            .players
            .iter()
            .position(|player| player.id == track.player)
        else {
            return Ok(());
        };
        let name = match track.players[index].name.as_str() {
            "" => strings::text().media_title,
            name => name,
        };
        let label = gfx.text_brush_fitted(
            &format!("{name} · {}/{}", index + 1, track.players.len()),
            geometry.scale,
            11.0,
            true,
            ink,
            // Between the two arrows, which stay put whatever the name.
            geometry.width - (px(SOURCE_ARROW_INSET) + px(22.0) + px(10.0)) * 2.0,
        )?;
        let size = px(22.0);
        let y = top - px(2.0);
        let left = (geometry.width - label.width) / 2.0;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            left,
            y + (size - label.height) / 2.0,
            label.width,
            label.height,
        )?
        .SetOpacity(0.8)?;
        for (direction, glyph, x) in [
            (-1, '\u{E76B}', px(SOURCE_ARROW_INSET)),
            (
                1,
                '\u{E76C}',
                geometry.width - px(SOURCE_ARROW_INSET) - size,
            ),
        ] {
            let Some(id) = track.adjacent_player(direction) else {
                continue;
            };
            add_rounded_box(
                c,
                layers,
                x,
                y,
                size,
                size,
                size / 2.0,
                geometry.control_fill(),
                None,
            )?;
            let symbol = gfx.glyph_brush(&[(glyph, 0.65)], geometry.scale, ink)?;
            add_visual(
                c,
                layers,
                &symbol.brush.cast()?,
                x + (size - symbol.width) / 2.0,
                y + (size - symbol.height) / 2.0,
                symbol.width,
                symbol.height,
            )?;
            self.island_hits
                .push(geometry.hit(x, y, size, size, IslandAction::Player(id)));
        }
        Ok(())
    }

    /// The card's volume: the speaker, which mutes, then a slider from `left`
    /// that ends where the progress bar does, centred on `center_y`. The same
    /// output volume as the speaker's capsule; nothing without an output.
    fn draw_card_volume(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        left: f32,
        width: f32,
        center_y: f32,
    ) -> Result<()> {
        let Some(volume) = self.volume else {
            return Ok(());
        };
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let symbol = if volume.muted {
            glyph::MUTE
        } else {
            glyph::VOLUME[volume.level.min(3) as usize]
        };
        let speaker = gfx.glyph_brush(&[(symbol, 1.0)], geometry.scale, geometry.ink())?;
        // The glyph starts in line with the title; its button reaches around it.
        let button = px(28.0);
        let button_x = left - (button - speaker.width) / 2.0;
        add_visual(
            c,
            layers,
            &speaker.brush.cast()?,
            left.round(),
            (center_y - speaker.height / 2.0).round(),
            speaker.width,
            speaker.height,
        )?
        .SetOpacity(0.88)?;
        self.island_hits.push(geometry.hit(
            button_x,
            center_y - button / 2.0,
            button,
            button,
            IslandAction::Mute,
        ));
        let start = (left + speaker.width + px(10.0)).round();
        let length = (left + width - start).max(px(1.0));
        let top = (center_y - px(2.0)).round();
        add_rounded_box(
            c,
            layers,
            start,
            top,
            length,
            px(4.0),
            px(2.0),
            geometry.control_fill(),
            None,
        )?;
        let (_, fill) = retained_rounded_box(
            c,
            layers,
            start,
            top,
            length,
            px(4.0),
            px(2.0),
            if geometry.light {
                rgba(40, 48, 58, 220)
            } else {
                rgba(240, 244, 250, 235)
            },
            None,
        )?;
        let percent = self.volume_target.unwrap_or(volume.percent);
        let mut controls = VolumeControls {
            fill,
            value: None,
            geometry,
            length,
            horizontal: true,
            position_percent: None,
            label_percent: percent,
        };
        controls.move_to(percent)?;
        *self.volume_controls = Some(controls);
        self.island_hits.push(geometry.hit(
            start - px(4.0),
            center_y - px(10.0),
            length + px(8.0),
            px(20.0),
            IslandAction::Volume(VolumeTrack {
                start: geometry.left + start,
                end: geometry.left + start + length,
                across: geometry.top + center_y,
                horizontal: true,
            }),
        ));
        Ok(())
    }

    pub(crate) fn draw_volume_capsule(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        if let Some(volume) = self.volume {
            let symbol = if volume.muted {
                glyph::MUTE
            } else {
                glyph::VOLUME[volume.level.min(3) as usize]
            };
            let label = gfx.glyph_brush(&[(symbol, 1.0)], geometry.scale, ink)?;
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                (geometry.width - label.width) / 2.0,
                px(155.0) - label.height / 2.0,
                label.width,
                label.height,
            )?;
            self.island_hits.push(geometry.hit(
                (geometry.width - px(28.0)) / 2.0,
                px(141.0),
                px(28.0),
                px(28.0),
                IslandAction::Mute,
            ));
            let left = (geometry.width - px(4.0)) / 2.0;
            let top = px(34.0);
            let height = px(96.0);
            let percent = self.volume_target.unwrap_or(volume.percent);
            add_rounded_box(
                c,
                layers,
                left,
                top,
                px(4.0),
                height,
                px(2.0),
                geometry.control_fill(),
                None,
            )?;
            let (_, fill) = retained_rounded_box(
                c,
                layers,
                left,
                top,
                px(4.0),
                height,
                px(2.0),
                if geometry.light {
                    rgba(40, 48, 58, 220)
                } else {
                    rgba(240, 244, 250, 235)
                },
                None,
            )?;
            let label =
                gfx.text_brush_sized(&format!("{percent}%"), geometry.scale, 10.5, false, ink)?;
            let value = add_visual(
                c,
                layers,
                &label.brush.cast()?,
                (geometry.width - label.width) / 2.0,
                px(12.0),
                label.width,
                label.height,
            )?;
            value.SetOpacity(0.8)?;
            let mut controls = VolumeControls {
                fill,
                value: Some(value),
                geometry,
                length: height,
                horizontal: false,
                position_percent: None,
                label_percent: percent,
            };
            controls.move_to(percent)?;
            *self.volume_controls = Some(controls);
            self.island_hits.push(geometry.hit(
                (geometry.width - px(28.0)) / 2.0,
                top - px(8.0),
                px(28.0),
                height + px(16.0),
                IslandAction::Volume(VolumeTrack {
                    start: geometry.top + top + height,
                    end: geometry.top + top,
                    across: geometry.left + geometry.width / 2.0,
                    horizontal: false,
                }),
            ));
        }
        Ok(())
    }

    pub(super) fn draw_progress(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        track: &Track,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let width = (geometry.width - px(52.0)).max(px(1.0));
        let Some(timeline) = track.timeline else {
            let text = if self.volume.is_some() {
                strings::text().media_no_progress
            } else {
                strings::text().media_no_output
            };
            let label =
                gfx.text_brush_fitted(text, geometry.scale, 11.0, false, geometry.ink(), width)?;
            add_visual(
                c,
                layers,
                &label.brush.cast()?,
                px(26.0),
                px(135.0),
                label.width,
                label.height,
            )?
            .SetOpacity(0.55)?;
            return Ok(());
        };
        if track.seekable() {
            self.island_hits.push(geometry.hit(
                px(26.0),
                px(130.0),
                width,
                px(20.0),
                IslandAction::Seek(Span {
                    left: geometry.left + px(26.0),
                    right: geometry.left + px(26.0) + width,
                }),
            ));
        }
        add_rounded_box(
            c,
            layers,
            px(26.0),
            px(139.0),
            width,
            px(4.0),
            px(2.0),
            geometry.control_fill(),
            None,
        )?;
        let (_, fill) = retained_rounded_box(
            c,
            layers,
            px(26.0),
            px(139.0),
            width,
            px(4.0),
            px(2.0),
            if geometry.light {
                rgba(40, 48, 58, 220)
            } else {
                rgba(240, 244, 250, 235)
            },
            None,
        )?;
        let label = gfx.text_brush_sized("0:00", geometry.scale, 10.0, false, geometry.ink())?;
        let elapsed = add_visual(
            c,
            layers,
            &label.brush.cast()?,
            px(26.0),
            px(148.0),
            label.width,
            label.height,
        )?;
        let total = add_visual(
            c,
            layers,
            &label.brush.cast()?,
            px(26.0),
            px(148.0),
            label.width,
            label.height,
        )?;
        elapsed.SetOpacity(0.6)?;
        total.SetOpacity(0.6)?;
        let mut controls = ProgressControls {
            fill,
            elapsed,
            total,
            geometry,
            width,
            elapsed_seconds: None,
            total_seconds: None,
        };
        controls.paint(gfx, timeline, Instant::now())?;
        *self.progress_controls = Some(controls);
        Ok(())
    }
}

/// Shuffle and repeat as both players draw them: the control, its icon,
/// whether the source lets it change, and how lit it is (dim when the source
/// cannot change it, full while on).
fn play_modes(
    gfx: &Gfx,
    track: &Track,
    scale: f32,
    ink: Ink,
) -> Result<[(MediaControl, LabelBrush, bool, f32); 2]> {
    let opacity = |enabled: bool, on: bool| match (enabled, on) {
        (false, _) => 0.30,
        (true, true) => 1.0,
        (true, false) => 0.72,
    };
    let repeat = match track.repeat {
        RepeatMode::Off => RepeatGlyph::Off,
        RepeatMode::All => RepeatGlyph::All,
        RepeatMode::One => RepeatGlyph::One,
    };
    Ok([
        (
            MediaControl::Shuffle,
            gfx.shuffle_brush(track.shuffle, scale, ink)?,
            track.shuffle_enabled,
            opacity(track.shuffle_enabled, track.shuffle),
        ),
        (
            MediaControl::Repeat,
            gfx.repeat_brush(repeat, scale, ink)?,
            track.repeat_enabled,
            opacity(track.repeat_enabled, track.repeat != RepeatMode::Off),
        ),
    ])
}
