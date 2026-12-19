//! Live thumbnails of minimized windows, composed by DWM into the dock's
//! visual window (the same mechanism as taskbar previews). They cost DWM work,
//! not dock memory.

use std::collections::HashMap;

use windows::Win32::{
    Foundation::{HWND, RECT, SIZE},
    Graphics::Dwm::{
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
        DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize,
        DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    },
};

/// Fraction of the slot left empty around the thumbnail.
const INSET: f32 = 0.06;

struct Thumbnail {
    handle: isize,
    source: SIZE,
    /// Last destination applied, to skip redundant DWM calls.
    placed: Option<(RECT, u8)>,
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: `handle` came from DwmRegisterThumbnail and is released once.
        unsafe {
            let _ = DwmUnregisterThumbnail(self.handle);
        }
    }
}

pub struct Thumbnails {
    destination: HWND,
    live: HashMap<isize, Thumbnail>,
}

impl Thumbnails {
    pub fn new(destination: HWND) -> Self {
        Self {
            destination,
            live: HashMap::new(),
        }
    }

    /// Keeps one thumbnail per window in `windows`, releasing the others.
    pub fn sync(&mut self, windows: &[isize]) {
        self.live.retain(|hwnd, _| windows.contains(hwnd));
        for &hwnd in windows {
            if let Some(thumbnail) = self.live.get_mut(&hwnd) {
                // Revalidate on window events, never on the animation path.
                if let Ok(source) = unsafe { DwmQueryThumbnailSourceSize(thumbnail.handle) } {
                    thumbnail.source = source;
                }
                continue;
            }
            // SAFETY: Both windows exist; a source that just closed makes the call fail.
            if let Ok(handle) =
                unsafe { DwmRegisterThumbnail(self.destination, HWND(hwnd as *mut _)) }
            {
                self.live.insert(
                    hwnd,
                    Thumbnail {
                        handle,
                        // SAFETY: The thumbnail was registered just above.
                        source: unsafe { DwmQueryThumbnailSourceSize(handle) }.unwrap_or_default(),
                        placed: None,
                    },
                );
            }
        }
    }

    /// Fits the window's thumbnail, keeping its aspect ratio, inside `slot`
    /// (client coordinates of the destination window). DWM draws thumbnails
    /// above all of the window's own content, so the corners in `corners`
    /// are left free for the badges. `opacity` 0 hides it.
    pub fn place(
        &mut self,
        hwnd: isize,
        slot: (f32, f32, f32, f32),
        corners: Corners,
        opacity: u8,
    ) {
        let Some(thumbnail) = self.live.get_mut(&hwnd) else {
            return;
        };
        let destination = destination(thumbnail.source, slot, corners);
        thumbnail.update(destination, opacity);
    }

    /// Fits the preview with its bottom edge on the caption's common baseline.
    /// Returns the actual DWM bounds so the hover outline can follow the image.
    pub fn place_preview(&mut self, hwnd: isize, slot: RECT, opacity: u8) -> Option<RECT> {
        let thumbnail = self.live.get_mut(&hwnd)?;
        let width = (slot.right - slot.left) as f32;
        let (w, h) = thumbnail.fit(width, (slot.bottom - slot.top) as f32);
        let w = w.round().max(1.0) as i32;
        let h = h.round().max(1.0) as i32;
        let left = slot.left + ((slot.right - slot.left) - w) / 2;
        let destination = RECT {
            left,
            top: slot.bottom - h,
            right: left + w,
            bottom: slot.bottom,
        };
        thumbnail
            .update(destination, opacity)
            .then_some(destination)
    }

    #[cfg(test)]
    pub(crate) fn placed_bounds(&self, hwnd: isize) -> Option<RECT> {
        self.live.get(&hwnd)?.placed.map(|(bounds, _)| bounds)
    }
}

/// The corners of a slot its thumbnail leaves free, as fractions of the
/// slot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    /// The app's icon, a square at the bottom-right corner.
    pub app: f32,
    /// A notification badge at the top-right corner: how far it reaches in
    /// from the right edge, and down from the top.
    pub notice: Option<(f32, f32)>,
}

/// Where the thumbnail of a window whose size is `source` goes in `slot`:
/// either the band between the badges, across the slot, or the band to
/// their left, whichever gives the larger thumbnail.
fn destination(source: SIZE, slot: (f32, f32, f32, f32), corners: Corners) -> RECT {
    let (x, y, width, height) = slot;
    let fit = |width: f32, height: f32| fit(source, width.max(1.0), height.max(1.0));
    let inner_width = width * (1.0 - 2.0 * INSET);
    let inner_height = height * (1.0 - 2.0 * INSET);
    let (notice_width, notice_height) = corners.notice.unwrap_or_default();
    let band_top = notice_height.max(INSET);
    let band_bottom = if corners.app > 0.0 {
        corners.app
    } else {
        INSET
    };
    let between = fit(inner_width, height * (1.0 - band_top - band_bottom));
    let beside = fit(
        width * (1.0 - corners.app.max(notice_width) - INSET),
        inner_height,
    );
    let free = corners.app <= 0.0 && corners.notice.is_none();
    let use_beside = !free && beside.0 * beside.1 > between.0 * between.1;
    let (fit_width, fit_height) = if free {
        fit(inner_width, inner_height)
    } else if use_beside {
        beside
    } else {
        between
    };
    // Centered horizontally unless it sits beside the badges.
    let (left, top) = if use_beside {
        (x + width * INSET, y + height * INSET)
    } else {
        (
            x + width * INSET + (inner_width - fit_width) / 2.0,
            y + height * band_top,
        )
    };
    RECT {
        left: left.round() as i32,
        top: top.round() as i32,
        right: (left + fit_width).round() as i32,
        bottom: (top + fit_height).round() as i32,
    }
}

/// The largest size with `source`'s proportions inside `width` by `height`.
fn fit(source: SIZE, width: f32, height: f32) -> (f32, f32) {
    let ratio = if source.cx > 0 && source.cy > 0 {
        source.cx as f32 / source.cy as f32
    } else {
        1.0
    };
    if ratio >= width / height {
        (width, width / ratio)
    } else {
        (height * ratio, height)
    }
}

impl Thumbnail {
    fn fit(&self, width: f32, height: f32) -> (f32, f32) {
        fit(self.source, width, height)
    }

    fn update(&mut self, destination: RECT, opacity: u8) -> bool {
        if self.placed == Some((destination, opacity))
            || (opacity == 0 && self.placed.is_some_and(|(_, prev)| prev == 0))
        {
            return true;
        }

        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: destination,
            opacity,
            fVisible: (opacity > 0).into(),
            fSourceClientAreaOnly: false.into(),
            ..Default::default()
        };
        // SAFETY: Valid handle and properties structure.
        if unsafe { DwmUpdateThumbnailProperties(self.handle, &properties) }.is_err() {
            return false;
        }
        self.placed = Some((destination, opacity));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: SIZE = SIZE { cx: 1600, cy: 900 };
    const SLOT: (f32, f32, f32, f32) = (0.0, 0.0, 100.0, 100.0);

    fn overlaps(rect: RECT, left: f32, top: f32, right: f32, bottom: f32) -> bool {
        (rect.left as f32) < right
            && (rect.right as f32) > left
            && (rect.top as f32) < bottom
            && (rect.bottom as f32) > top
    }

    #[test]
    fn a_thumbnail_without_badges_fills_its_slot() {
        let rect = destination(WIDE, SLOT, Corners::default());
        assert_eq!((rect.left, rect.right), (6, 94));
    }

    #[test]
    fn the_notification_badge_stays_in_front_of_the_thumbnail() {
        // A count as wide as two badges and the app's icon below it.
        let corners = Corners {
            app: 0.36,
            notice: Some((0.6, 0.36)),
        };
        let rect = destination(WIDE, SLOT, corners);
        assert!(!overlaps(rect, 40.0, 0.0, 100.0, 36.0), "{rect:?}");
        assert!(!overlaps(rect, 64.0, 64.0, 100.0, 100.0), "{rect:?}");
        assert!(rect.right > rect.left && rect.bottom > rect.top);
    }

    #[test]
    fn a_tall_window_sits_beside_its_badges() {
        let tall = SIZE { cx: 600, cy: 1000 };
        let corners = Corners {
            app: 0.36,
            notice: Some((0.36, 0.36)),
        };
        let rect = destination(tall, SLOT, corners);
        assert!(rect.right <= 64, "{rect:?}");
        assert_eq!(rect.top, 6);
    }
}
