//! The colour of what is on screen, read from one row of pixels.

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY, SelectObject,
};

/// The most frequent colour of the row of screen pixels starting at `x`, `y`.
/// `None` if Windows does not give the pixels (locked session, for one).
#[must_use]
pub fn row_color(x: i32, y: i32, width: i32) -> Option<[u8; 3]> {
    let len = usize::try_from(width).ok().filter(|len| *len > 0)?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: 1,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: Every handle created here is released before returning, and
    // `bits` holds `width` 32-bit pixels while the bitmap lives.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let memory = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .ok()
            .and_then(|bitmap| {
                let previous = SelectObject(memory, bitmap.into());
                let copied = BitBlt(memory, 0, 0, width, 1, Some(screen), x, y, SRCCOPY).is_ok();
                let color = (copied && !bits.is_null())
                    .then(|| dominant(std::slice::from_raw_parts(bits.cast::<u32>(), len)))
                    .flatten();
                SelectObject(memory, previous);
                let _ = DeleteObject(bitmap.into());
                color
            });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        color
    }
}

/// Whether dark content reads better than light content over `color`.
#[must_use]
pub fn is_light([r, g, b]: [u8; 3]) -> bool {
    299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 150_000
}

/// The average of the largest group of alike pixels (`0x00RRGGBB`): text and
/// icons on a title bar do not shift the colour of its background.
fn dominant(pixels: &[u32]) -> Option<[u8; 3]> {
    let mut groups = std::collections::HashMap::<u32, (u32, [u32; 3])>::new();
    for pixel in pixels {
        let [b, g, r, _] = pixel.to_le_bytes();
        let group = groups.entry(pixel & 0x00F0_F0F0).or_default();
        group.0 += 1;
        for (sum, value) in group.1.iter_mut().zip([r, g, b]) {
            *sum += u32::from(value);
        }
    }
    groups
        .into_iter()
        .max_by_key(|(key, (count, _))| (*count, *key))
        .map(|(_, (count, sums))| sums.map(|sum| (sum / count) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_wins_over_what_is_drawn_on_it() {
        let mut row = vec![0x0020_2124; 90];
        row.extend([0x00FF_FFFF; 10]);
        assert_eq!(dominant(&row), Some([0x20, 0x21, 0x24]));
        assert_eq!(dominant(&[]), None);
    }

    #[test]
    fn content_turns_dark_only_over_light_colours() {
        assert!(is_light([255, 255, 255]));
        assert!(!is_light([32, 33, 36]));
        assert!(!is_light([0, 90, 200]));
    }
}
