use std::{fs, mem::size_of, path::Path};

use thiserror::Error;
use windows::{
    Win32::{
        Foundation::{PROPERTYKEY, S_OK, SIZE},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
            GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
        },
        Storage::Packaging::Appx::{AppxFactory, IAppxFactory},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, STGM_READ},
        UI::{
            Shell::{
                IShellItem, IShellItem2, IShellItemImageFactory, SHCreateItemFromParsingName,
                SHCreateStreamOnFileEx, SHDefExtractIconW, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT,
            },
            WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO},
        },
    },
    core::{GUID, HSTRING, Interface, PWSTR, w},
};

#[derive(Debug, Error)]
pub enum IconError {
    #[error("el shell no pudo generar el icono de `{name}`")]
    Shell {
        name: String,
        #[source]
        source: windows::core::Error,
    },
    #[error("no se pudieron leer los píxeles del icono de `{0}`")]
    Pixels(String),
}

/// Square BGRA icon with premultiplied alpha and top-to-bottom rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: This HBITMAP is owned by us (returned by GetImage or
        // GetIconInfo) and is not used afterward.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: This HICON is owned by us (extracted from a file) and is not used afterward.
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

pub fn load_icon(parsing_name: &str, size: u32) -> Result<IconImage, IconError> {
    // A program's icon comes from its own resources, as on the taskbar. The
    // shell's image factory gives a blank page instead for some valid icons:
    // one whose small sizes are PNG images, as some Electron tools write.
    if crate::tracker::is_program(parsing_name)
        && let Some(icon) = program_icon(parsing_name, size)
    {
        return Ok(icon);
    }
    // A Store app's logo as its taskbar button shows it, without its tile.
    if let Some(icon) = packaged_icon(parsing_name, size, crate::system::uses_light_theme()) {
        return Ok(icon);
    }

    let shell_error = |source| IconError::Shell {
        name: parsing_name.to_owned(),
        source,
    };
    let side = size as i32;

    // SAFETY: The strings and structures passed to each call remain alive for its duration.
    let bitmap = unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None).map_err(shell_error)?;
        OwnedBitmap(
            factory
                .GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)
                .map_err(shell_error)?,
        )
    };

    read_pixels(&bitmap).ok_or_else(|| IconError::Pixels(parsing_name.to_owned()))
}

/// `System.Tile.SmallLogoPath`: a Store app's small logo, relative to its
/// package folder (`Assets\\AppList.png`).
const SMALL_LOGO: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x86d4_0b4d_9069_443c_819a_2a54_090d_ccec),
    pid: 2,
};
/// `System.Tile.Background`: the colour of a Store app's tile, `0xAABBGGRR`.
/// Windows' blue when the app has none ("transparent"): see [`tile_colour`].
const TILE_BACKGROUND: PROPERTYKEY = PROPERTYKEY {
    fmtid: SMALL_LOGO.fmtid,
    pid: 4,
};
/// `System.AppUserModel.PackageInstallPath`: a Store app's package folder.
const PACKAGE_FOLDER: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c_2855_9f79_4b39_a8d0_e1d4_2de1_d5f3),
    pid: 15,
};

/// A Store app's logo without the tile behind it, as its taskbar button
/// shows it (issue #73): the package's `<logo>.targetsize-N_altform-unplated
/// .png` (`scale-N` on Windows 10), its `lightunplated` form on a light
/// taskbar. Windows 10's shell
/// gives the Start tile instead, the logo on a square of the app's colour.
///
/// A package without one gets, on Windows 10, its small logo as its taskbar
/// button also shows it: on the colour its manifest declares, or as drawn
/// when that is "transparent". The Start tile's logo is much smaller on the
/// same square (issue #126). Windows 11's shell already
/// gives the small logo. `None` otherwise; the shell's image is used then.
fn packaged_icon(parsing_name: &str, size: u32, light: bool) -> Option<IconImage> {
    let aumid = parsing_name.strip_prefix(crate::tracker::APPS_FOLDER)?;
    // SAFETY: Shell item and property reads; the strings are freed by the
    // helper below.
    let (folder, logo, background) = unsafe {
        let item: IShellItem2 =
            SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None).ok()?;
        (
            string_property(&item, &PACKAGE_FOLDER)?,
            string_property(&item, &SMALL_LOGO)?,
            item.GetUInt32(&TILE_BACKGROUND).ok(),
        )
    };
    let logo = Path::new(&folder).join(logo);
    let names: Vec<String> = fs::read_dir(logo.parent()?)
        .ok()?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    let stem = logo.file_stem()?.to_str()?;
    let unplated = light
        .then(|| logo_file(&names, stem, Some("lightunplated"), size))
        .flatten()
        .or_else(|| logo_file(&names, stem, Some("unplated"), size));
    if let Some(chosen) = unplated {
        let bytes = fs::read(logo.with_file_name(chosen)).ok()?;
        return crate::imagery::decode(&bytes, size, 4096 * 4096);
    }
    if crate::system::is_windows_11() {
        return None;
    }
    let chosen = logo_file(&names, stem, None, size)?;
    let bytes = fs::read(logo.with_file_name(chosen)).ok()?;
    let mut image = crate::imagery::decode(&bytes, size, 4096 * 4096)?;
    if let Some(color) = tile_colour(manifest_background(&folder, aumid), background) {
        on_tile(&mut image, color);
    }
    Some(image)
}

/// The colour to put a logo on: what the app's manifest declares (`declared`,
/// its `BackgroundColor`), as `0xAABBGGRR`. None for "transparent", or when
/// the manifest could not be read: the logo then shows as drawn. `shell` is
/// the tile colour Windows gives, for a colour named instead of written in
/// hex; it cannot tell "transparent", for which it gives Windows' blue.
fn tile_colour(declared: Option<String>, shell: Option<u32>) -> Option<u32> {
    let declared = declared?;
    if declared.eq_ignore_ascii_case("transparent") {
        return None;
    }
    let hex = declared.strip_prefix('#').filter(|hex| hex.len() == 6);
    match hex.and_then(|hex| u32::from_str_radix(hex, 16).ok()) {
        Some(rgb) => {
            let [blue, green, red, _] = rgb.to_le_bytes();
            Some(u32::from_le_bytes([red, green, blue, 255]))
        }
        None => shell,
    }
}

/// The `BackgroundColor` that the manifest in `folder` gives the app `aumid`.
fn manifest_background(folder: &str, aumid: &str) -> Option<String> {
    let manifest = Path::new(folder).join("AppxManifest.xml");
    // SAFETY: Read-only COM calls on objects owned here; each string the
    // reader allocates is freed by `take`.
    unsafe {
        let take = |text: PWSTR| {
            let value = text.to_string().ok();
            CoTaskMemFree(Some(text.0.cast()));
            value
        };
        let factory: IAppxFactory =
            CoCreateInstance(&AppxFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = SHCreateStreamOnFileEx(
            &HSTRING::from(manifest.as_os_str()),
            STGM_READ.0,
            0,
            false,
            None,
        )
        .ok()?;
        let applications = factory
            .CreateManifestReader(&stream)
            .ok()?
            .GetApplications()
            .ok()?;
        while applications.GetHasCurrent().ok()?.as_bool() {
            let application = applications.GetCurrent().ok()?;
            let id = take(application.GetAppUserModelId().ok()?)?;
            if id.eq_ignore_ascii_case(aumid) {
                return take(application.GetStringValue(w!("BackgroundColor")).ok()?);
            }
            let _ = applications.MoveNext().ok()?;
        }
        None
    }
}

/// Of `names` (the files beside the logo), the form of the small logo `stem`
/// closest to `size`: a `targetsize-N` one (the smallest at least as large,
/// or else the largest), or else the largest `scale-N` one, or else the file
/// with neither. `altform` asks for a form without the tile ("unplated", or
/// "lightunplated" for a light taskbar), `None` for the logo drawn for it.
/// Windows 11 packages size their unplated logos by target, Windows 10's by
/// scale only (issue #126).
fn logo_file<'a>(
    names: &'a [String],
    stem: &str,
    altform: Option<&str>,
    size: u32,
) -> Option<&'a String> {
    let stem = stem.to_lowercase();
    let ending = altform.map_or_else(|| ".png".to_owned(), |form| format!("_altform-{form}.png"));
    let qualified = |qualifier: &str| {
        let prefix = format!("{stem}.{qualifier}-");
        let ending = ending.as_str();
        names.iter().filter_map(move |name| {
            let value: u32 = name
                .to_lowercase()
                .strip_prefix(&prefix)?
                .strip_suffix(ending)?
                .parse()
                .ok()?;
            Some((value, name))
        })
    };
    let (larger, smaller): (Vec<_>, Vec<_>) =
        qualified("targetsize").partition(|(target, _)| *target >= size);
    larger
        .into_iter()
        .min_by_key(|(target, _)| *target)
        .or_else(|| smaller.into_iter().max_by_key(|(target, _)| *target))
        .or_else(|| qualified("scale").max_by_key(|(scale, _)| *scale))
        .map(|(_, name)| name)
        .or_else(|| {
            let plain = match altform {
                Some(form) => format!("{stem}.altform-{form}.png"),
                None => format!("{stem}.png"),
            };
            names.iter().find(|name| name.to_lowercase() == plain)
        })
}

/// Puts `image` (premultiplied BGRA) on its tile's colour, `0xAABBGGRR`. A
/// colour without alpha ("transparent") leaves it as it is.
fn on_tile(image: &mut IconImage, color: u32) {
    let [red, green, blue, alpha] = color.to_le_bytes();
    if alpha == 0 {
        return;
    }
    let tile = [blue, green, red, alpha]
        .map(|channel| (u32::from(channel) * u32::from(alpha) / 255) as u8);
    for pixel in image.bgra.as_chunks_mut::<4>().0 {
        let cover = 255 - u32::from(pixel[3]);
        for (channel, under) in pixel.iter_mut().zip(tile) {
            *channel = (u32::from(*channel) + u32::from(under) * cover / 255) as u8;
        }
    }
}

/// A string property of a shell item.
///
/// # Safety
/// `item` must be a live shell item.
unsafe fn string_property(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: The returned string is allocated by COM and freed here.
    unsafe {
        let value = item.GetString(key).ok()?;
        let text = value.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(value.0.cast()));
        text.filter(|text| !text.is_empty())
    }
}

/// The icon of a shell item (a file, a folder, a known folder) at `size`
/// pixels, as Explorer shows it.
#[must_use]
pub fn item_icon(item: &IShellItem, size: u32) -> Option<IconImage> {
    let side = size as i32;
    // SAFETY: The factory is the item's own; the bitmap is owned from here.
    let bitmap = unsafe {
        let factory: IShellItemImageFactory = item.cast().ok()?;
        OwnedBitmap(
            factory
                .GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)
                .ok()?,
        )
    };
    read_pixels(&bitmap)
}

/// A file's picture at up to `size` pixels, as Explorer's large icons view
/// shows it: a thumbnail of an image, a video or a document when Windows has
/// one, else its icon. Centred on a transparent square, so a wide photo keeps
/// its shape. Thumbnail handlers can be slow: call it off the UI thread, from
/// a thread with COM initialized.
#[must_use]
pub fn thumbnail(path: &str, size: u32) -> Option<IconImage> {
    let side = size as i32;
    // SAFETY: The strings passed remain alive for each call; the bitmap is
    // owned from here.
    let bitmap = unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        OwnedBitmap(
            factory
                .GetImage(SIZE { cx: side, cy: side }, SIIGBF_RESIZETOFIT)
                .ok()?,
        )
    };
    read_pixels(&bitmap).map(|image| centred_square(&image))
}

/// `image` in the middle of a transparent square as large as its longer side.
fn centred_square(image: &IconImage) -> IconImage {
    let side = image.width.max(image.height);
    if image.width == image.height || image.bgra.len() != (image.width * image.height * 4) as usize
    {
        return image.clone();
    }
    let mut bgra = vec![0; (side * side * 4) as usize];
    let (left, top) = ((side - image.width) / 2, (side - image.height) / 2);
    let row = (image.width * 4) as usize;
    for y in 0..image.height {
        let from = (y * image.width * 4) as usize;
        let to = (((top + y) * side + left) * 4) as usize;
        bgra[to..to + row].copy_from_slice(&image.bgra[from..from + row]);
    }
    IconImage {
        width: side,
        height: side,
        bgra,
    }
}

/// The first icon in a program's resources at `size` pixels; `None` when the
/// program has none, and the shell gives Windows' generic program icon.
fn program_icon(path: &str, size: u32) -> Option<IconImage> {
    icon_at(path, 0, size)
}

/// The icon at an icon location (`file,index`, as the registry writes them)
/// at `size` pixels. A negative `index` is a resource id, as in `DefaultIcon`.
pub fn load_icon_at(path: &str, index: i32, size: u32) -> Result<IconImage, IconError> {
    icon_at(path, index, size).ok_or_else(|| IconError::Pixels(format!("{path},{index}")))
}

fn icon_at(path: &str, index: i32, size: u32) -> Option<IconImage> {
    let mut icon = HICON::default();
    // SAFETY: The path lives for the call, which writes one icon handle we own.
    let result =
        unsafe { SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, size) };
    // S_FALSE: the file has no icon.
    if result != S_OK || icon.is_invalid() {
        return None;
    }
    let icon = OwnedIcon(icon);
    icon_image(icon.0)
}

/// The pixels of `icon`, premultiplied; `None` for a monochrome icon. The
/// caller keeps the icon and destroys it.
#[must_use]
pub fn icon_image(icon: HICON) -> Option<IconImage> {
    let mut info = ICONINFO::default();
    // SAFETY: The caller passes a valid icon; GetIconInfo creates two
    // bitmaps, owned below.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let (color, mask) = (OwnedBitmap(info.hbmColor), OwnedBitmap(info.hbmMask));
    // A monochrome icon has no color bitmap: left to the shell.
    if color.0.is_invalid() {
        return None;
    }
    let (width, height, mut bgra) = read_bits(&color)?;
    if bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0) {
        premultiply(&mut bgra);
    } else {
        // An icon without alpha: its mask tells which pixels are transparent.
        let (_, _, mask) = read_bits(&mask)?;
        if mask.len() != bgra.len() {
            return None;
        }
        for (px, bit) in bgra
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.as_chunks::<4>().0)
        {
            if bit[0] == 0 {
                px[3] = 255;
            } else {
                *px = [0; 4];
            }
        }
    }
    Some(IconImage {
        width,
        height,
        bgra,
    })
}

/// Icons keep straight alpha; the dock draws premultiplied pixels.
fn premultiply(bgra: &mut [u8]) {
    for px in bgra.as_chunks_mut::<4>().0 {
        let alpha = u16::from(px[3]);
        for channel in &mut px[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
}

fn read_pixels(bitmap: &OwnedBitmap) -> Option<IconImage> {
    let (width, height, mut bgra) = read_bits(bitmap)?;
    normalize_alpha(&mut bgra);
    Some(IconImage {
        width,
        height,
        bgra,
    })
}

/// Makes the pixels of a shell bitmap premultiplied. The shell gives some
/// that way (Store apps) and others with straight alpha (icons of programs,
/// shortcuts and web apps), and does not say which. Drawn as they came, the
/// straight ones had a bright, jagged edge (issue #327).
fn normalize_alpha(bgra: &mut [u8]) {
    let pixels = bgra.as_chunks::<4>().0;
    // Legacy icons without an alpha channel have an alpha value of 0 for every pixel.
    if pixels.iter().all(|px| px[3] == 0) {
        bgra.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|px| px[3] = 255);
    // A premultiplied color never exceeds its alpha.
    } else if pixels
        .iter()
        .any(|px| px[..3].iter().any(|&channel| channel > px[3]))
    {
        premultiply(bgra);
    }
}

/// The bitmap's pixels as 32-bit BGRA, rows from top to bottom.
fn read_bits(bitmap: &OwnedBitmap) -> Option<(u32, u32, Vec<u8>)> {
    let mut desc = BITMAP::default();
    // SAFETY: `desc` has the size specified in its size field.
    let written = unsafe {
        GetObjectW(
            bitmap.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut desc).cast()),
        )
    };
    // Notification icons can be supplied by another process. Bound the DIB
    // allocation before multiplying the bitmap dimensions.
    if written == 0 || !(1..=1024).contains(&desc.bmWidth) || !(1..=1024).contains(&desc.bmHeight) {
        return None;
    }
    let (width, height) = (desc.bmWidth as u32, desc.bmHeight as u32);

    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: desc.bmWidth,
            // A negative height specifies top-down rows.
            biHeight: -desc.bmHeight,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    // SAFETY: The buffer has `width * height * 4` bytes, the amount GetDIBits writes at 32 bpp.
    let lines = unsafe {
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap.0,
            0,
            height,
            Some(bgra.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        lines
    };
    (lines != 0).then_some((width, height, bgra))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_thumbnail_is_centred_on_a_transparent_square() {
        // 4×2 opaque white: one transparent row above and one below.
        let wide = IconImage {
            width: 4,
            height: 2,
            bgra: vec![255; 4 * 2 * 4],
        };
        let square = centred_square(&wide);
        assert_eq!((square.width, square.height), (4, 4));
        let rows: Vec<bool> = square
            .bgra
            .chunks(4 * 4)
            .map(|row| row.iter().all(|&byte| byte == 255))
            .collect();
        assert_eq!(rows, [false, true, true, false]);
        assert!(square.bgra[..16].iter().all(|&byte| byte == 0));

        let tall = IconImage {
            width: 1,
            height: 3,
            bgra: vec![255; 3 * 4],
        };
        let square = centred_square(&tall);
        assert_eq!((square.width, square.height), (3, 3));
        for row in square.bgra.chunks(3 * 4) {
            assert_eq!(row, [0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0]);
        }
        assert_eq!(centred_square(&square), square);
    }

    #[test]
    fn the_unplated_logo_closest_to_the_size_is_chosen() {
        let names: Vec<String> = [
            "AppList.png",
            "AppList.scale-200.png",
            "AppList.targetsize-16_altform-unplated.png",
            "AppList.targetsize-48_altform-unplated.png",
            "AppList.targetsize-256_altform-unplated.png",
            "AppList.targetsize-256_altform-unplated_contrast-black.png",
            "AppList.targetsize-48_altform-lightunplated.png",
            "applist.targetsize-96_altform-unplated.png",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let pick = |form: &str, size: u32| {
            logo_file(&names, "AppList", Some(form), size).map(String::as_str)
        };
        // The smallest at least as large; names compare without case.
        assert_eq!(
            pick("unplated", 64),
            Some("applist.targetsize-96_altform-unplated.png")
        );
        assert_eq!(
            pick("unplated", 48),
            Some("AppList.targetsize-48_altform-unplated.png")
        );
        // None large enough: the largest; contrast variants never.
        assert_eq!(
            pick("unplated", 512),
            Some("AppList.targetsize-256_altform-unplated.png")
        );
        assert_eq!(
            pick("lightunplated", 96),
            Some("AppList.targetsize-48_altform-lightunplated.png")
        );
        // A package without that form: the shell's image instead.
        assert_eq!(logo_file(&names, "Other", Some("unplated"), 48), None);
    }

    #[test]
    fn windows_10_unplated_logos_sized_by_scale_are_found() {
        // Settings on Windows 10 (issue #126): no targetsize form at all.
        let names: Vec<String> = [
            "logo.png",
            "logo.altform-unplated.png",
            "logo.contrast-black_scale-400.png",
            "logo.scale-100.png",
            "logo.scale-400.png",
            "logo.scale-100_altform-unplated.png",
            "logo.scale-400_altform-unplated.png",
            "logo.scale-100_altform-lightunplated.png",
            "logo.scale-400_altform-lightunplated.png",
        ]
        .map(String::from)
        .to_vec();
        fn pick<'a>(names: &'a [String], form: Option<&str>) -> Option<&'a str> {
            logo_file(names, "logo", form, 48).map(String::as_str)
        }
        assert_eq!(
            pick(&names, Some("unplated")),
            Some("logo.scale-400_altform-unplated.png")
        );
        assert_eq!(
            pick(&names, Some("lightunplated")),
            Some("logo.scale-400_altform-lightunplated.png")
        );
        // The plated logo never takes an unplated or high-contrast form.
        assert_eq!(pick(&names, None), Some("logo.scale-400.png"));
        // Neither sized: the form's own file.
        assert_eq!(
            pick(&names[..2], Some("unplated")),
            Some("logo.altform-unplated.png")
        );
    }

    #[test]
    fn the_plated_small_logo_closest_to_the_size_is_chosen() {
        let names: Vec<String> = [
            "Square44x44Logo.scale-100.png",
            "Square44x44Logo.scale-200.png",
            "Square44x44Logo.targetsize-24.png",
            "Square44x44Logo.targetsize-48.png",
            "Square44x44Logo.targetsize-256_altform-unplated.png",
            "Square150x150Logo.scale-200.png",
        ]
        .map(String::from)
        .to_vec();
        let pick = |names: &[String], size| {
            logo_file(names, "Square44x44Logo", None, size).map(|name| name.as_str().to_owned())
        };
        assert_eq!(
            pick(&names, 40).as_deref(),
            Some("Square44x44Logo.targetsize-48.png")
        );
        assert_eq!(
            pick(&names, 96).as_deref(),
            Some("Square44x44Logo.targetsize-48.png")
        );
        let scaled = &names[..2];
        assert_eq!(
            pick(scaled, 48).as_deref(),
            Some("Square44x44Logo.scale-200.png")
        );
        let plain = ["square44x44logo.png".to_owned()];
        assert_eq!(pick(&plain, 48).as_deref(), Some("square44x44logo.png"));
        assert_eq!(pick(&names[5..], 48), None);
    }

    #[test]
    fn a_logo_goes_on_its_tile_colour_unless_it_is_transparent() {
        // An opaque white pixel, a transparent one, a half-covered red one.
        let logo = IconImage {
            width: 3,
            height: 1,
            bgra: vec![255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 128, 128],
        };
        let mut tiled = logo.clone();
        // #0078D4, as Windows stores it.
        on_tile(&mut tiled, 0xFFD4_7800);
        assert_eq!(
            tiled.bgra,
            vec![255, 255, 255, 255, 212, 120, 0, 255, 105, 59, 128, 255]
        );
        let mut clear = logo.clone();
        on_tile(&mut clear, 0x00D4_7800);
        assert_eq!(clear.bgra, logo.bgra);
    }

    #[test]
    fn only_a_declared_colour_puts_a_logo_on_a_tile() {
        // Windows gives its blue for every app without a colour of its own.
        let shell = Some(0xFFD4_7800);
        assert_eq!(tile_colour(Some("transparent".into()), shell), None);
        assert_eq!(tile_colour(Some("Transparent".into()), shell), None);
        assert_eq!(tile_colour(None, shell), None);
        assert_eq!(
            tile_colour(Some("#2D7D9A".into()), shell),
            Some(0xFF9A_7D2D)
        );
        // A named colour: the shell has resolved it.
        assert_eq!(
            tile_colour(Some("dimGray".into()), Some(0xFF69_6969)),
            Some(0xFF69_6969)
        );
    }

    /// Read-only: two of Windows' own apps, one with a colour, one without.
    #[test]
    #[ignore = "reads installed Store packages"]
    fn native_the_manifest_tells_a_colour_from_transparent() {
        // SAFETY: This test's own thread; never uninitialized while it runs.
        let _ = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            )
        };
        let declared = |aumid: &str| {
            let name = format!("{}{aumid}", crate::tracker::APPS_FOLDER);
            // SAFETY: Shell item and property reads.
            let folder = unsafe {
                let item: IShellItem2 =
                    SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
                string_property(&item, &PACKAGE_FOLDER)?
            };
            manifest_background(&folder, aumid)
        };
        assert_eq!(
            declared("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App").as_deref(),
            Some("#0078D4")
        );
        assert_eq!(
            declared("Microsoft.WindowsStore_8wekyb3d8bbwe!App").as_deref(),
            Some("transparent")
        );
    }

    #[test]
    fn premultiply_should_scale_colors_by_alpha() {
        let mut bgra = [200, 100, 50, 128, 10, 20, 30, 255, 90, 90, 90, 0];
        premultiply(&mut bgra);
        assert_eq!(bgra, [100, 50, 25, 128, 10, 20, 30, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn shell_bitmaps_end_up_premultiplied_whichever_way_they_come() {
        // Straight: a white edge pixel at half opacity.
        let mut straight = [255, 255, 255, 128, 10, 20, 30, 255];
        normalize_alpha(&mut straight);
        assert_eq!(straight, [128, 128, 128, 128, 10, 20, 30, 255]);
        // Already premultiplied: the same edge is not darkened again.
        let mut ready = straight;
        normalize_alpha(&mut ready);
        assert_eq!(ready, straight);
        // No alpha channel at all: opaque.
        let mut legacy = [10, 20, 30, 0, 255, 255, 255, 0];
        normalize_alpha(&mut legacy);
        assert_eq!(legacy, [10, 20, 30, 255, 255, 255, 255, 255]);
    }

    #[test]
    #[ignore = "Reads a real program's icon; run explicitly"]
    fn program_icon_should_read_an_exe_icon_with_alpha() {
        let notepad = format!(
            r"{}\System32\notepad.exe",
            std::env::var("WINDIR").unwrap_or_default()
        );
        let icon = program_icon(&notepad, 256);
        assert_eq!(
            icon.as_ref().map(|icon| (icon.width, icon.height)),
            Some((256, 256))
        );
        assert!(icon.is_some_and(|icon| icon.bgra.as_chunks::<4>().0.iter().any(|px| px[3] == 0)));
    }
}
