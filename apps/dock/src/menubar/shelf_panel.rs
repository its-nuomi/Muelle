//! The island's shelf on the bar: the capsule beside the island that counts
//! what it holds, its popup of copies, the drop target that takes files
//! dragged onto the bar, and the drag that takes a copy out to another app.
//! The copies themselves are kept by `crate::shelf`.

use anyhow::Result;
use windows::{
    UI::Composition::VisualCollection,
    Win32::{
        Foundation::{POINT, POINTL},
        System::{
            Com::IDataObject,
            Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl},
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{GetSystemMetrics, PostMessageW, SM_CXDRAG, SM_CYDRAG},
        },
    },
    core::{Interface, Ref, implement},
};

use super::{
    Island, IslandAction, IslandHit, Look, MenuBar, PANEL_GAP, PANEL_RADIUS, SHELF_DRAG, Span,
    island::{IslandGeometry, bubble_surface, panel_span, popup_surface},
    paint::{add_rounded_box, add_visual, rgba},
    render::animate_island_enter,
    window::hit_zones,
};
use crate::{
    gfx::{Gfx, Ink},
    shelf::{self, Skipped, Snapshot},
    strings,
};
use muelle_shell::system;
use windows::Win32::Foundation::{LPARAM, WPARAM};

/// The popup's width and layout, in logical pixels.
pub(crate) const SHELF_WIDTH: f32 = 340.0;
const COLUMNS: usize = 4;
const HEADER: f32 = 44.0;
const TILE_HEIGHT: f32 = 84.0;
const THUMB: f32 = 44.0;
const EMPTY_ZONE: f32 = 92.0;
const NOTE: f32 = 26.0;
const INSET: f32 = 12.0;
/// The capsule on the bar: its thumbnail and the room around it.
const BADGE_THUMB: f32 = 16.0;
const BADGE_GAP: f32 = 6.0;

/// A drag over a window that takes files for the shelf, from its drop target.
pub enum ShelfDrag {
    /// Files entered the window, at a point on screen.
    Enter(Vec<String>, POINT),
    Over(POINT),
    Leave,
    /// The files were dropped.
    Drop(Vec<String>),
}

/// The popup's height for what the shelf holds.
pub(crate) fn height(shelf: &Snapshot) -> f32 {
    let body = if shelf.items.is_empty() {
        EMPTY_ZONE
    } else {
        shelf.items.len().div_ceil(COLUMNS) as f32 * TILE_HEIGHT
    };
    let note = if shelf.skipped.is_some() { NOTE } else { 0.0 };
    HEADER + body + note + INSET
}

/// Where the capsule `width` wide goes on the bar: beside the island or the
/// AI capsules, else in the middle of the bar (`middle`), always inside
/// `room` and clear of both. `None` when there is no such place.
pub(super) fn badge_span(
    room: Span,
    middle: f32,
    island: Span,
    usage: Span,
    width: f32,
    gap: f32,
) -> Option<Span> {
    let taken = [island, usage];
    let after = |span: Span| Span {
        left: span.right + gap,
        right: span.right + gap + width,
    };
    let before = |span: Span| Span {
        left: span.left - gap - width,
        right: span.left - gap,
    };
    let centred = Span {
        left: (middle - width / 2.0).round(),
        right: (middle - width / 2.0).round() + width,
    };
    let mut candidates = Vec::with_capacity(5);
    for span in taken.into_iter().filter(|span| span.width() > 0.0) {
        candidates.push(after(span));
        candidates.push(before(span));
    }
    candidates.push(centred);
    candidates.into_iter().find(|candidate| {
        candidate.left >= room.left
            && candidate.right <= room.right
            && taken
                .iter()
                .filter(|span| span.width() > 0.0)
                .all(|span| candidate.right <= span.left || candidate.left >= span.right)
    })
}

/// The popup's contents, on the bar's or on the Dock's, and what each part
/// of them does when clicked.
pub(crate) fn draw_shelf_content(
    gfx: &Gfx,
    layers: &VisualCollection,
    geometry: IslandGeometry,
    shelf: &Snapshot,
    dropping: bool,
    hits: &mut Vec<IslandHit>,
) -> Result<()> {
    let px = |v| geometry.px(v);
    let c = &gfx.compositor;
    let ink = geometry.ink();
    let scale = geometry.scale;
    let text = strings::text();
    let inset = px(INSET);
    let header = px(HEADER);

    // The title, or what a drop does while files are dragged over it.
    let title = if dropping && !shelf.items.is_empty() {
        text.shelf_drop
    } else {
        text.shelf_title
    };
    let mut title_room = geometry.width - 2.0 * inset - px(4.0);
    if !shelf.items.is_empty() {
        let label = gfx.text_brush_sized(text.shelf_clear, scale, 11.5, true, ink)?;
        let (width, height) = (label.width + px(20.0), px(24.0));
        let (x, y) = (geometry.width - inset - width, (header - height) / 2.0);
        add_rounded_box(
            c,
            layers,
            x,
            y,
            width,
            height,
            height / 2.0,
            geometry.control_fill(),
            None,
        )?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            x + px(10.0),
            y + (height - label.height) / 2.0,
            label.width,
            label.height,
        )?;
        hits.push(geometry.hit(x, y, width, height, IslandAction::ShelfClear));
        title_room = x - inset - px(14.0);
    }
    let title = gfx.text_brush_fitted(title, scale, 13.0, true, ink, title_room.max(px(1.0)))?;
    add_visual(
        c,
        layers,
        &title.brush.cast()?,
        inset + px(4.0),
        (header - title.height) / 2.0,
        title.width,
        title.height,
    )?;

    let body_top = header;
    if shelf.items.is_empty() {
        // Where to drop: the zone and the limits.
        let zone = (geometry.width - 2.0 * inset, px(EMPTY_ZONE) - px(8.0));
        add_rounded_box(
            c,
            layers,
            inset,
            body_top,
            zone.0,
            zone.1,
            px(12.0),
            geometry.control_fill(),
            Some(geometry.border()),
        )?;
        let drop =
            gfx.text_brush_fitted(text.shelf_drop, scale, 12.5, true, ink, zone.0 - px(16.0))?;
        let limit =
            gfx.text_brush_fitted(text.shelf_limit, scale, 11.0, false, ink, zone.0 - px(16.0))?;
        let lines = drop.height + px(4.0) + limit.height;
        let top = body_top + (zone.1 - lines) / 2.0;
        add_visual(
            c,
            layers,
            &drop.brush.cast()?,
            inset + (zone.0 - drop.width) / 2.0,
            top,
            drop.width,
            drop.height,
        )?;
        add_visual(
            c,
            layers,
            &limit.brush.cast()?,
            inset + (zone.0 - limit.width) / 2.0,
            top + drop.height + px(4.0),
            limit.width,
            limit.height,
        )?
        .SetOpacity(0.6)?;
    }

    let tile_width = ((geometry.width - 2.0 * inset) / COLUMNS as f32).floor();
    let thumb = px(THUMB);
    let close = px(18.0);
    let cross = gfx.text_brush_sized("×", scale, 12.0, true, Ink::Light)?;
    for (index, item) in shelf.items.iter().enumerate() {
        let x = inset + (index % COLUMNS) as f32 * tile_width;
        let y = body_top + (index / COLUMNS) as f32 * px(TILE_HEIGHT);
        let thumb_x = x + (tile_width - thumb) / 2.0;
        let thumb_y = y + px(6.0);
        match item.thumbnail.as_ref() {
            Some(image) => {
                let brush = gfx.icon_brush(&image.0, thumb as u32)?;
                let visual = add_visual(c, layers, &brush.cast()?, thumb_x, thumb_y, thumb, thumb)?;
                if item.copying {
                    visual.SetOpacity(0.5)?;
                }
            }
            None => add_rounded_box(
                c,
                layers,
                thumb_x,
                thumb_y,
                thumb,
                thumb,
                px(8.0),
                geometry.control_fill(),
                Some(geometry.border()),
            )?,
        }
        let caption = if item.copying {
            text.shelf_copying
        } else {
            &item.name
        };
        let name = gfx.text_brush_fitted(caption, scale, 11.0, false, ink, tile_width - px(8.0))?;
        let label = add_visual(
            c,
            layers,
            &name.brush.cast()?,
            x + (tile_width - name.width) / 2.0,
            thumb_y + thumb + px(6.0),
            name.width,
            name.height,
        )?;
        if item.copying {
            label.SetOpacity(0.6)?;
        }
        // The remove button on the thumbnail's corner, found before the
        // tile under it.
        let (close_x, close_y) = (thumb_x + thumb - close + px(6.0), thumb_y - px(6.0));
        add_rounded_box(
            c,
            layers,
            close_x,
            close_y,
            close,
            close,
            close / 2.0,
            rgba(60, 64, 72, 235),
            Some(rgba(255, 255, 255, 60)),
        )?;
        add_visual(
            c,
            layers,
            &cross.brush.cast()?,
            close_x + (close - cross.width) / 2.0,
            close_y + (close - cross.height) / 2.0,
            cross.width,
            cross.height,
        )?;
        hits.push(geometry.hit(
            close_x - px(2.0),
            close_y - px(2.0),
            close + px(4.0),
            close + px(4.0),
            IslandAction::ShelfRemove(item.id),
        ));
        hits.push(geometry.hit(
            x,
            y,
            tile_width,
            px(TILE_HEIGHT),
            IslandAction::ShelfItem(item.id),
        ));
    }

    if let Some(skipped) = shelf.skipped {
        let message = match skipped {
            Skipped::TooLarge => text.shelf_too_large,
            Skipped::Full => text.shelf_full,
            Skipped::Folder => text.shelf_folder,
            Skipped::Failed => text.shelf_failed,
        };
        let rows = shelf.items.len().div_ceil(COLUMNS) as f32;
        let body = if shelf.items.is_empty() {
            px(EMPTY_ZONE)
        } else {
            rows * px(TILE_HEIGHT)
        };
        let note = gfx.text_brush_fitted(
            message,
            scale,
            11.0,
            false,
            ink,
            geometry.width - 2.0 * inset,
        )?;
        add_visual(
            c,
            layers,
            &note.brush.cast()?,
            inset + px(4.0),
            body_top + body + (px(NOTE) - note.height) / 2.0,
            note.width,
            note.height,
        )?
        .SetOpacity(0.7)?;
    }
    Ok(())
}

impl MenuBar {
    /// The capsule beside the island while the shelf holds anything, and
    /// its popup while open. After the island, so it keeps clear of it.
    #[expect(
        clippy::too_many_arguments,
        reason = "The shelf is laid out between the measured bar items"
    )]
    pub(super) fn draw_shelf(
        &mut self,
        gfx: &Gfx,
        look: &Look,
        layers: &VisualCollection,
        width: f32,
        bar_height: f32,
        left_end: f32,
        right_start: f32,
    ) -> Result<()> {
        self.shelf_span = Span::default();
        if !look.widgets.shelf {
            return Ok(());
        }
        let px = |logical: f32| (logical * look.scale).round();
        let c = &gfx.compositor;
        if let Some(newest) = look.shelf.items.last() {
            // The island's own material and ink, as its bubble style draws it.
            let ink = if look.light { Ink::Dark } else { Ink::Light };
            let count = gfx.text_brush_sized(
                &look.shelf.items.len().to_string(),
                look.scale,
                12.0,
                true,
                ink,
            )?;
            let thumb = px(BADGE_THUMB);
            let badge = px(10.0) + thumb + px(6.0) + count.width + px(10.0);
            let room = Span {
                left: left_end + px(8.0),
                right: right_start,
            };
            if let Some(span) = badge_span(
                room,
                width / 2.0,
                self.triggers_span,
                self.usage_span,
                badge,
                px(BADGE_GAP),
            ) {
                let geometry = IslandGeometry::new(span, 0.0, look);
                let (content, pill) = bubble_surface(gfx, look, layers, geometry, bar_height)?;
                let middle = pill / 2.0;
                match newest.thumbnail.as_ref() {
                    Some(image) => {
                        let brush = gfx.icon_brush(&image.0, thumb as u32)?;
                        add_visual(
                            c,
                            &content,
                            &brush.cast()?,
                            px(10.0),
                            middle - thumb / 2.0,
                            thumb,
                            thumb,
                        )?;
                    }
                    None => add_rounded_box(
                        c,
                        &content,
                        px(10.0),
                        middle - thumb / 2.0,
                        thumb,
                        thumb,
                        px(4.0),
                        geometry.control_fill(),
                        None,
                    )?,
                }
                add_visual(
                    c,
                    &content,
                    &count.brush.cast()?,
                    px(10.0) + thumb + px(6.0),
                    middle - count.height / 2.0,
                    count.width,
                    count.height,
                )?;
                self.island_hits.push(geometry.hit(
                    0.0,
                    0.0,
                    span.width(),
                    bar_height,
                    IslandAction::Toggle(Island::Shelf),
                ));
                self.shelf_span = span;
            }
        }
        if look.panel != Some(Island::Shelf) {
            return Ok(());
        }
        // From the capsule, else from the island, else from the middle.
        let anchor = [self.shelf_span, self.triggers_span]
            .into_iter()
            .find(|span| span.width() > 0.0)
            .unwrap_or(Span {
                left: width / 2.0 - px(30.0),
                right: width / 2.0 + px(30.0),
            });
        self.panel_span = panel_span(anchor, width, px(SHELF_WIDTH));
        let geometry =
            IslandGeometry::for_island_popup(self.panel_span, bar_height + px(PANEL_GAP), look);
        let height = px(look.panel_height());
        let panel_group = c.CreateContainerVisual()?;
        let content = popup_surface(
            gfx,
            look.island_popup_theme(),
            &panel_group.Children()?,
            geometry,
            height,
            px(PANEL_RADIUS),
        )?;
        draw_shelf_content(
            gfx,
            &content,
            geometry,
            &look.shelf,
            look.shelf_dropping,
            &mut self.island_hits,
        )?;
        layers.InsertAtTop(&panel_group)?;
        let previous = self.look.as_ref().and_then(|previous| previous.panel);
        if previous != look.panel && system::animations_enabled() {
            let _ = animate_island_enter(
                gfx,
                &panel_group,
                (self.panel_span.left + self.panel_span.right) * 0.5,
                bar_height,
                px(12.0),
                previous.is_some(),
                false,
            );
        }
        self.panel_visual = Some(panel_group);
        Ok(())
    }

    /// A file dragged over this bar's window: the shelf opens as the place
    /// to drop it while the pointer is on the bar or on the open shelf.
    /// Returns whether a drop there would keep a copy.
    pub fn shelf_drag(&mut self, gfx: &Gfx, event: ShelfDrag) -> Result<bool> {
        if !self.widgets.shelf {
            return Ok(false);
        }
        match event {
            ShelfDrag::Enter(files, point) => {
                self.shelf_accepts = shelf::accepts(&files);
                self.shelf_drag_over(gfx, point)
            }
            ShelfDrag::Over(point) => self.shelf_drag_over(gfx, point),
            ShelfDrag::Leave => {
                self.shelf_accepts = false;
                if self.shelf_dropping {
                    self.close_drop_zone(gfx)?;
                }
                Ok(false)
            }
            ShelfDrag::Drop(files) => {
                let kept = self.shelf_accepts && self.shelf_dropping;
                self.shelf_accepts = false;
                self.shelf_dropping = false;
                if !kept {
                    return Ok(false);
                }
                shelf::add(files);
                // The popup stays to show the copies until the pointer leaves.
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: `track` describes our live window.
                unsafe {
                    let _ = TrackMouseEvent(&mut track);
                }
                self.refresh(gfx)?;
                Ok(true)
            }
        }
    }

    fn shelf_drag_over(&mut self, gfx: &Gfx, point: POINT) -> Result<bool> {
        if !self.shelf_accepts || self.holds_notice() {
            return Ok(false);
        }
        let inside = self.drop_zone_holds(point);
        if inside && !self.shelf_dropping {
            self.open_drop_zone(gfx)?;
        } else if !inside && self.shelf_dropping {
            // The window shrinks back, so what is under it takes the drop.
            self.close_drop_zone(gfx)?;
        }
        Ok(inside)
    }

    /// Whether `point`, on screen, is on the bar or on the open shelf.
    fn drop_zone_holds(&self, point: POINT) -> bool {
        let x = (point.x - self.bounds.left) as f32;
        let in_bar = point.x >= self.bounds.left
            && point.x < self.bounds.right
            && point.y >= self.bounds.top
            && point.y < self.bounds.bottom;
        let in_panel = self.panel == Some(Island::Shelf)
            && x >= self.panel_span.left
            && x < self.panel_span.right
            && point.y >= self.bounds.bottom
            && point.y < hit_zones(self.hwnd.0 as isize).panel_bottom;
        in_bar || in_panel
    }

    fn open_drop_zone(&mut self, gfx: &Gfx) -> Result<()> {
        self.cancel_island_hover();
        self.cancel_panel_close();
        self.shelf_dropping = true;
        self.panel = Some(Island::Shelf);
        if self.auto_hide && !self.revealed {
            self.hover(gfx, true)?;
        }
        self.refresh(gfx)
    }

    fn close_drop_zone(&mut self, gfx: &Gfx) -> Result<()> {
        self.shelf_dropping = false;
        if self.panel == Some(Island::Shelf) {
            self.dismiss_island(gfx)
        } else {
            self.refresh(gfx)
        }
    }

    /// A press on a file of the open shelf may start dragging it out.
    pub fn press_shelf(&mut self, x: f32, y: f32) {
        self.shelf_press =
            self.island_hits
                .iter()
                .find(|hit| hit.at(x, y))
                .and_then(|hit| match hit.action {
                    IslandAction::ShelfItem(id) => Some((id, x, y)),
                    _ => None,
                });
    }

    /// Past the system's drag distance with the button still down, the
    /// pressed file leaves the shelf as a drag. It starts from the window's
    /// own message, outside the dock's borrow (see `SHELF_DRAG`). Returns
    /// whether it started.
    pub(super) fn drag_shelf_item(&mut self, x: f32, y: f32, pressed: bool) -> bool {
        let Some((id, from_x, from_y)) = self.shelf_press else {
            return false;
        };
        if !pressed {
            self.shelf_press = None;
            return false;
        }
        // SAFETY: Read-only system metrics.
        let (reach_x, reach_y) = unsafe {
            (
                GetSystemMetrics(SM_CXDRAG).max(1) as f32,
                GetSystemMetrics(SM_CYDRAG).max(1) as f32,
            )
        };
        if (x - from_x).abs() <= reach_x && (y - from_y).abs() <= reach_y {
            return false;
        }
        self.shelf_press = None;
        if shelf::path(id).is_none() {
            return false;
        }
        // SAFETY: Posting a scalar id to our own live window.
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), SHELF_DRAG, WPARAM(id as usize), LPARAM(0));
        }
        true
    }
}

/// The drop target of a bar's window (one per display) or of the Dock's card.
/// It only adapts the COM interface; `app::shelf_drag` finds who decides.
#[implement(IDropTarget)]
pub(super) struct ShelfDropTarget {
    pub(super) window: isize,
}

/// Copy, if the drag allows it and the bar takes it.
fn answer(effect: *mut DROPEFFECT, kept: bool) {
    if effect.is_null() {
        return;
    }
    // SAFETY: OLE passes a valid pointer holding the effects the source allows.
    unsafe {
        *effect = if kept && (*effect).0 & DROPEFFECT_COPY.0 != 0 {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        };
    }
}

fn screen(point: &POINTL) -> POINT {
    POINT {
        x: point.x,
        y: point.y,
    }
}

impl IDropTarget_Impl for ShelfDropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let files = data
            .ok()
            .map(crate::drop::dropped_files)
            .unwrap_or_default();
        let kept = crate::app::shelf_drag(self.window, ShelfDrag::Enter(files, screen(point)));
        answer(effect, kept);
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        answer(
            effect,
            crate::app::shelf_drag(self.window, ShelfDrag::Over(screen(point))),
        );
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        crate::app::shelf_drag(self.window, ShelfDrag::Leave);
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let files = data
            .ok()
            .map(crate::drop::dropped_files)
            .unwrap_or_default();
        // The last position decides, as a drag can end without moving again.
        crate::app::shelf_drag(self.window, ShelfDrag::Over(screen(point)));
        answer(
            effect,
            crate::app::shelf_drag(self.window, ShelfDrag::Drop(files)),
        );
        Ok(())
    }
}

/// Registers the shelf's drop target on a bar's window, or on the Dock's card.
pub(crate) fn register_drop_target(
    window: windows::Win32::Foundation::HWND,
) -> Option<IDropTarget> {
    let target: IDropTarget = ShelfDropTarget {
        window: window.0 as isize,
    }
    .into();
    // SAFETY: OLE is initialized on this UI thread, which owns `window`.
    unsafe { windows::Win32::System::Ole::RegisterDragDrop(window, &target) }
        .inspect_err(|error| {
            muelle_shell::log::line(&format!("estantería: registrar arrastrar/soltar: {error}"));
        })
        .ok()
        .map(|()| target)
}

/// Takes the drop target off a bar's window before it is destroyed.
pub(crate) fn revoke_drop_target(window: windows::Win32::Foundation::HWND) {
    // SAFETY: The target was registered on this window in this thread.
    unsafe {
        let _ = windows::Win32::System::Ole::RevokeDragDrop(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(left: f32, right: f32) -> Span {
        Span { left, right }
    }

    #[test]
    fn the_capsule_sits_beside_the_island_and_clear_of_the_ai_capsules() {
        let room = span(200.0, 1700.0);
        let none = Span::default();
        // Right after the notch.
        assert_eq!(
            badge_span(room, 960.0, span(800.0, 1100.0), none, 50.0, 6.0),
            Some(span(1106.0, 1156.0))
        );
        // AI capsules there: before the island instead.
        assert_eq!(
            badge_span(
                room,
                960.0,
                span(800.0, 1100.0),
                span(1108.0, 1300.0),
                50.0,
                6.0
            ),
            Some(span(744.0, 794.0))
        );
        // No island: in the middle of the bar.
        assert_eq!(
            badge_span(room, 960.0, none, none, 50.0, 6.0),
            Some(span(935.0, 985.0))
        );
        // An island against the right end: before it.
        assert_eq!(
            badge_span(
                span(200.0, 1100.0),
                960.0,
                span(900.0, 1100.0),
                none,
                50.0,
                6.0
            ),
            Some(span(844.0, 894.0))
        );
        // No room anywhere.
        assert_eq!(
            badge_span(
                span(800.0, 1100.0),
                960.0,
                span(800.0, 1100.0),
                none,
                50.0,
                6.0
            ),
            None
        );
    }

    #[test]
    fn the_popup_grows_a_row_for_every_four_files_and_a_line_for_a_skipped_drop() {
        let item = |id| shelf::Item {
            id,
            name: format!("{id}.png"),
            copying: false,
            thumbnail: None,
        };
        let empty = Snapshot::default();
        assert_eq!(height(&empty), HEADER + EMPTY_ZONE + INSET);
        let four = Snapshot {
            items: (0..4).map(item).collect(),
            skipped: None,
        };
        let five = Snapshot {
            items: (0..5).map(item).collect(),
            skipped: Some(Skipped::TooLarge),
        };
        assert_eq!(height(&four), HEADER + TILE_HEIGHT + INSET);
        assert_eq!(height(&five), HEADER + 2.0 * TILE_HEIGHT + NOTE + INSET);
    }
}
