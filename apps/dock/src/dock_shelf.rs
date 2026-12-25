//! The shelf in the Dock (issue #314): a card that takes files dropped on it,
//! and the popup with the copies it keeps, the menu bar's own. The copies
//! themselves are kept by `crate::shelf`.

use anyhow::Result;
use windows::{
    UI::Composition::ContainerVisual,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::Ole::IDropTarget,
        UI::WindowsAndMessaging::{
            DefWindowProcW, MA_NOACTIVATE, PostMessageW, WM_ACTIVATE, WM_APP, WM_CLOSE,
            WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
            WM_MOUSEMOVE,
        },
    },
    core::{Interface, w},
};
use windows_numerics::Vector2;

use crate::{
    dock_popup::{Context, Popup},
    gfx::Gfx,
    menubar::{
        IslandAction,
        keyboard::MusicKeyboard,
        paint::add_visual,
        shelf_panel::{
            SHELF_WIDTH, draw_shelf_content, height, register_drop_target, revoke_drop_target,
        },
    },
    shelf::Snapshot,
    strings,
    weather::{Face as Paint, Key, glass_tile, moved_to_drag},
};

const FOCUS_LOST: u32 = WM_APP + 132;
const DRAG_OUT: u32 = WM_APP + 133;
/// An arrow into a tray: where files are dropped.
const TRAY: char = '\u{E896}';

/// Takes files dropped on a window for as long as it lives. Drop it before
/// the window.
pub struct DropZone {
    hwnd: HWND,
    _target: IDropTarget,
}

impl DropZone {
    pub fn new(hwnd: HWND) -> Option<Self> {
        register_drop_target(hwnd).map(|target| Self {
            hwnd,
            _target: target,
        })
    }
}

impl Drop for DropZone {
    fn drop(&mut self) {
        revoke_drop_target(self.hwnd);
    }
}

/// The card: the newest copy and how many there are, or where to drop.
pub struct ShelfFace<'a>(pub &'a Snapshot);

impl Paint for ShelfFace<'_> {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let (width, height) = (size.X, size.Y);
        let ink = glass_tile(gfx, key, root, size)?;
        let c = &gfx.compositor;
        let layers = root.Children()?;
        let compact = key.placement.compact;
        let u = if compact { width } else { height } / 48.0;
        let px = |units: f32| (units * u).round();
        let shelf = self.0;
        let side = px(if compact { 24.0 } else { 28.0 });
        // The picture over the words on a side Dock, before them below.
        let (pic_x, pic_y, text_x, room) = if compact {
            ((width - side) / 2.0, px(5.0), px(3.0), width - px(6.0))
        } else {
            let text_x = px(9.0) + side + px(7.0);
            (
                px(9.0),
                (height - side) / 2.0,
                text_x,
                width - text_x - px(6.0),
            )
        };
        let thumbnail = shelf.items.last().and_then(|item| item.thumbnail.as_ref());
        if let Some(image) = thumbnail {
            let brush = gfx.icon_brush(&image.0, side as u32)?;
            add_visual(c, &layers, &brush.cast()?, pic_x, pic_y, side, side)?;
        } else {
            let icon = gfx.glyph_brush(&[(TRAY, 1.0)], u * 1.35, ink)?;
            add_visual(
                c,
                &layers,
                &icon.brush.cast()?,
                (pic_x + (side - icon.width) / 2.0).round(),
                (pic_y + (side - icon.height) / 2.0).round(),
                icon.width,
                icon.height,
            )?
            .SetOpacity(0.85)?;
        }
        let title = gfx.text_brush_fitted(
            strings::text().shelf_title,
            u,
            if compact { 9.0 } else { 10.5 },
            shelf.items.is_empty(),
            ink,
            room.max(1.0),
        )?;
        let count = (!shelf.items.is_empty())
            .then(|| {
                gfx.text_brush_sized(
                    &shelf.items.len().to_string(),
                    u,
                    if compact { 13.0 } else { 16.0 },
                    true,
                    ink,
                )
            })
            .transpose()?;
        let lines = title.height + count.as_ref().map_or(0.0, |count| count.height);
        let mut y = if compact {
            let top = pic_y + side;
            top + ((height - top - lines) / 2.0).max(0.0)
        } else {
            (height - lines) / 2.0
        };
        let across = |line: f32| {
            if compact {
                ((width - line) / 2.0).round()
            } else {
                text_x
            }
        };
        if let Some(count) = count {
            add_visual(
                c,
                &layers,
                &count.brush.cast()?,
                across(count.width),
                y.round(),
                count.width,
                count.height,
            )?;
            y += count.height;
        }
        add_visual(
            c,
            &layers,
            &title.brush.cast()?,
            across(title.width),
            y.round(),
            title.width,
            title.height,
        )?
        .SetOpacity(0.8)?;
        Ok(())
    }

    fn caption(&self, _key: Key) -> String {
        format!("{} · {}", strings::text().shelf_title, self.0.items.len())
    }
}

pub enum PopupEvent {
    Press(f32, f32),
    /// The pointer moved, and whether the button is still down.
    Move(POINT, bool),
    Release(f32, f32),
    FocusLost,
    Close,
}

/// What the Dock does after an event.
pub enum Outcome {
    Stay,
    Close,
    /// Opens the copy with this id.
    Open(u64),
}

pub struct ShelfPopup {
    // Before the window it is registered on.
    _zone: Option<DropZone>,
    popup: Popup,
    context: Context,
    shelf: Snapshot,
    dropping: bool,
    /// The file the button went down on, and where.
    press: Option<(u64, POINT)>,
    keyboard: Option<MusicKeyboard>,
}

impl ShelfPopup {
    /// `dropping`: opened by files dragged over the card. It then leaves the
    /// keyboard with the app they come from.
    pub fn open(gfx: &Gfx, context: Context, shelf: Snapshot, dropping: bool) -> Result<Self> {
        let popup = Popup::new(gfx, w!("MuelleDockShelf"), w!("Muelle"), Some(procedure))?;
        let mut shown = Self {
            _zone: DropZone::new(popup.hwnd()),
            popup,
            context,
            shelf,
            dropping,
            press: None,
            keyboard: None,
        };
        shown.draw(gfx)?;
        shown.popup.show();
        if !dropping {
            shown.keyboard = MusicKeyboard::acquire(shown.popup.hwnd());
        }
        Ok(shown)
    }

    pub fn update(
        &mut self,
        gfx: &Gfx,
        context: Context,
        shelf: &Snapshot,
        dropping: bool,
    ) -> Result<()> {
        if self.context == context && self.shelf == *shelf && self.dropping == dropping {
            return Ok(());
        }
        self.context = context;
        self.shelf = shelf.clone();
        self.dropping = dropping;
        self.draw(gfx)
    }

    fn draw(&mut self, gfx: &Gfx) -> Result<()> {
        let (shelf, dropping) = (&self.shelf, self.dropping);
        self.popup.draw(
            gfx,
            self.context,
            (SHELF_WIDTH, height(shelf)),
            |layers, geometry, hits| {
                draw_shelf_content(gfx, layers, geometry, shelf, dropping, hits)
            },
        )
    }

    pub fn hwnd(&self) -> HWND {
        self.popup.hwnd()
    }

    /// Closes when it loses the keyboard; without it, the Dock watches the
    /// pointer instead.
    pub fn has_keyboard(&self) -> bool {
        self.keyboard.is_some()
    }

    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        self.popup.refresh_backdrops(gfx)
    }

    pub fn handle_event(&mut self, event: PopupEvent) -> Outcome {
        match event {
            PopupEvent::Close => return Outcome::Close,
            PopupEvent::FocusLost => {
                if self.keyboard.as_ref().is_some_and(|kb| !kb.owns_focus()) {
                    return Outcome::Close;
                }
            }
            PopupEvent::Press(x, y) => {
                self.press = match self.popup.action_at(x, y) {
                    Some(IslandAction::ShelfItem(id)) => Some((
                        id,
                        POINT {
                            x: x as i32,
                            y: y as i32,
                        },
                    )),
                    _ => None,
                };
            }
            PopupEvent::Move(at, down) => {
                if let Some((id, from)) = self.press
                    && moved_to_drag(from, at)
                {
                    self.press = None;
                    if down {
                        // Posted: the drag runs its own loop, and must not
                        // find the app busy.
                        // SAFETY: Posting to our own window.
                        unsafe {
                            let _ = PostMessageW(
                                Some(self.popup.hwnd()),
                                DRAG_OUT,
                                WPARAM(id as usize),
                                LPARAM(0),
                            );
                        }
                    }
                }
            }
            PopupEvent::Release(x, y) => {
                let press = self.press.take();
                match self.popup.action_at(x, y) {
                    // The shelf tells of the change, which redraws this.
                    Some(IslandAction::ShelfRemove(id)) => crate::shelf::remove(id),
                    Some(IslandAction::ShelfClear) => {
                        crate::shelf::clear();
                        return Outcome::Close;
                    }
                    Some(IslandAction::ShelfItem(id))
                        if press.is_some_and(|(pressed, _)| pressed == id) =>
                    {
                        return Outcome::Open(id);
                    }
                    _ => {}
                }
            }
        }
        Outcome::Stay
    }
}

impl Drop for ShelfPopup {
    fn drop(&mut self) {
        // Hands the focus back while the window still has it.
        self.keyboard = None;
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = (l.0 as i16, (l.0 >> 16) as i16);
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => PopupEvent::Close,
        // As the usage panel: look again once the focus has settled.
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            // SAFETY: Posting to our own window.
            unsafe {
                let _ = PostMessageW(Some(hwnd), FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        FOCUS_LOST => PopupEvent::FocusLost,
        DRAG_OUT => {
            crate::shelf::drag_out(w.0 as u64);
            return LRESULT(0);
        }
        // Escape.
        WM_KEYDOWN if w.0 == 0x1b => PopupEvent::Close,
        WM_LBUTTONDOWN => PopupEvent::Press(f32::from(x), f32::from(y)),
        WM_MOUSEMOVE => PopupEvent::Move(
            POINT {
                x: i32::from(x),
                y: i32::from(y),
            },
            w.0 & 1 != 0,
        ),
        WM_LBUTTONUP => PopupEvent::Release(f32::from(x), f32::from(y)),
        // SAFETY: Standard forwarding of unhandled messages.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::dock_shelf_popup_event(hwnd, event);
    LRESULT(0)
}
