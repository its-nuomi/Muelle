//! Lightweight bounded tag and embedded artwork parsing (ID3v2, FLAC,
//! MP4/M4A): a title and artist for every song scanned, and the cover of the
//! active one.

use std::{fs::File, io::Read, path::Path, sync::Arc};

use muelle_shell::{icons::IconImage, imagery};

const MAX_TAG_READ: usize = 128 * 1024;
const MAX_COVER_READ: usize = 2 * 1024 * 1024;

pub(super) fn read_title_and_artist(path: &Path) -> (String, String) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let parsed = match ext.as_str() {
        "mp3" => read_prefix(path, MAX_TAG_READ).and_then(|buf| parse_id3v2_text(&buf)),
        "flac" => read_prefix(path, MAX_TAG_READ).and_then(|buf| parse_flac_vorbis(&buf)),
        "m4a" | "aac" => read_prefix(path, MAX_TAG_READ).and_then(|buf| parse_mp4_text(&buf)),
        _ => None,
    };
    let (fallback_artist, fallback_title) = split_filename(path);
    match parsed {
        Some((title, artist)) => (
            if title.is_empty() {
                fallback_title
            } else {
                title
            },
            if artist.is_empty() {
                fallback_artist
            } else {
                artist
            },
        ),
        None => (fallback_title, fallback_artist),
    }
}

pub(super) fn split_filename(path: &Path) -> (String, String) {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .unwrap_or_default();
    if let Some((artist, title)) = stem.split_once(" - ") {
        let artist = artist.trim();
        let title = title.trim();
        if !artist.is_empty() && !title.is_empty() {
            return (artist.to_owned(), title.to_owned());
        }
    }
    (String::new(), stem.to_owned())
}

fn read_prefix(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.by_ref()
        .take(limit as u64)
        .read_to_end(&mut buf)
        .ok()?;
    Some(buf)
}

pub(super) fn read_embedded_artwork(path: &Path) -> Option<Arc<IconImage>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let raw_bytes = match ext.as_str() {
        "mp3" => read_prefix(path, MAX_COVER_READ).and_then(|buf| parse_id3v2_apic(&buf)),
        "flac" => read_prefix(path, MAX_COVER_READ).and_then(|buf| parse_flac_picture(&buf)),
        "m4a" => read_prefix(path, MAX_COVER_READ).and_then(|buf| parse_mp4_covr(&buf)),
        _ => None,
    }?;
    if raw_bytes.is_empty() || raw_bytes.len() > MAX_COVER_READ {
        return None;
    }
    imagery::decode(&raw_bytes, 128, 16_000_000)
        .map(imagery::circular)
        .map(Arc::new)
}

fn syncsafe_u32(bytes: [u8; 4]) -> usize {
    ((usize::from(bytes[0] & 0x7F)) << 21)
        | ((usize::from(bytes[1] & 0x7F)) << 14)
        | ((usize::from(bytes[2] & 0x7F)) << 7)
        | usize::from(bytes[3] & 0x7F)
}

fn decode_id3_text(payload: &[u8]) -> String {
    let Some((&encoding, rest)) = payload.split_first() else {
        return String::new();
    };
    let text = match encoding {
        0 => rest.iter().map(|&b| char::from(b)).collect(),
        1 => decode_utf16_bom(rest),
        2 => decode_utf16_be(rest),
        3 => String::from_utf8_lossy(rest).into_owned(),
        _ => String::new(),
    };
    text.trim_matches(['\0', ' ', '\t', '\r', '\n']).to_owned()
}

fn decode_utf16_bom(bytes: &[u8]) -> String {
    if bytes.len() < 2 {
        return String::new();
    }
    match (bytes[0], bytes[1]) {
        (0xFF, 0xFE) => {
            let units: Vec<u16> = bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        (0xFE, 0xFF) => decode_utf16_be(&bytes[2..]),
        _ => decode_utf16_be(bytes),
    }
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
}

fn id3v2_frames(buf: &[u8], mut visit: impl FnMut(&[u8; 4], &[u8]) -> bool) {
    if buf.len() < 10 || &buf[0..3] != b"ID3" {
        return;
    }
    let version = buf[3];
    if version != 3 && version != 4 {
        return;
    }
    let flags = buf[5];
    let tag_size = syncsafe_u32([buf[6], buf[7], buf[8], buf[9]]);
    let end = (10 + tag_size).min(buf.len());
    let mut pos = 10;
    // Skip extended header if present.
    if flags & 0x40 != 0 && pos + 4 <= end {
        let ext_size = if version == 4 {
            syncsafe_u32([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]])
        } else {
            u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]) as usize + 4
        };
        pos = pos.saturating_add(ext_size);
    }
    while pos + 10 <= end {
        let id: [u8; 4] = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        if id == [0, 0, 0, 0] {
            break;
        }
        let size = if version == 4 {
            syncsafe_u32([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]])
        } else {
            u32::from_be_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize
        };
        pos += 10;
        if size == 0 || pos + size > end {
            break;
        }
        let payload = &buf[pos..pos + size];
        pos += size;
        if !visit(&id, payload) {
            break;
        }
    }
}

pub(super) fn parse_id3v2_text(buf: &[u8]) -> Option<(String, String)> {
    let mut title = String::new();
    let mut artist = String::new();
    id3v2_frames(buf, |id, payload| {
        if id == b"TIT2" && title.is_empty() {
            title = decode_id3_text(payload);
        } else if id == b"TPE1" && artist.is_empty() {
            artist = decode_id3_text(payload);
        }
        title.is_empty() || artist.is_empty()
    });
    (!title.is_empty() || !artist.is_empty()).then_some((title, artist))
}

fn parse_id3v2_apic(buf: &[u8]) -> Option<Vec<u8>> {
    let mut found = None;
    id3v2_frames(buf, |id, payload| {
        if id != b"APIC" || payload.len() < 5 {
            return true;
        }
        let encoding = payload[0];
        let Some(mime_end) = payload[1..].iter().position(|&b| b == 0) else {
            return true;
        };
        let desc_start = 1 + mime_end + 1 + 1; // skip NUL + picture type byte
        if desc_start >= payload.len() {
            return true;
        }
        let img_start = match encoding {
            1 | 2 => {
                let mut idx = desc_start;
                while idx + 1 < payload.len() {
                    if payload[idx] == 0 && payload[idx + 1] == 0 {
                        idx += 2;
                        break;
                    }
                    idx += 2;
                }
                idx
            }
            _ => payload[desc_start..]
                .iter()
                .position(|&b| b == 0)
                .map_or(payload.len(), |offset| desc_start + offset + 1),
        };
        if img_start < payload.len() {
            found = Some(payload[img_start..].to_vec());
            return false;
        }
        true
    });
    found
}

fn flac_blocks(buf: &[u8], mut visit: impl FnMut(u8, &[u8]) -> bool) {
    if buf.len() < 8 || &buf[0..4] != b"fLaC" {
        return;
    }
    let mut pos = 4;
    while pos + 4 <= buf.len() {
        let header = buf[pos];
        let is_last = header & 0x80 != 0;
        let block_type = header & 0x7F;
        let len = ((usize::from(buf[pos + 1])) << 16)
            | ((usize::from(buf[pos + 2])) << 8)
            | usize::from(buf[pos + 3]);
        pos += 4;
        if pos + len > buf.len() {
            break;
        }
        let keep_going = visit(block_type, &buf[pos..pos + len]);
        pos += len;
        if is_last || !keep_going {
            break;
        }
    }
}

fn parse_flac_vorbis(buf: &[u8]) -> Option<(String, String)> {
    let mut title = String::new();
    let mut artist = String::new();
    flac_blocks(buf, |block_type, data| {
        if block_type != 4 || data.len() < 8 {
            return true;
        }
        let vendor_len = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        let mut pos = 4usize.saturating_add(vendor_len);
        if pos + 4 > data.len() {
            return false;
        }
        let count =
            u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        for _ in 0..count.min(256) {
            if pos + 4 > data.len() {
                break;
            }
            let len = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                as usize;
            pos += 4;
            if pos + len > data.len() {
                break;
            }
            if let Ok(comment) = std::str::from_utf8(&data[pos..pos + len])
                && let Some((key, value)) = comment.split_once('=')
            {
                let value = value.trim();
                if key.eq_ignore_ascii_case("title") && title.is_empty() {
                    title = value.to_owned();
                } else if key.eq_ignore_ascii_case("artist") && artist.is_empty() {
                    artist = value.to_owned();
                }
            }
            pos += len;
        }
        false
    });
    (!title.is_empty() || !artist.is_empty()).then_some((title, artist))
}

fn parse_flac_picture(buf: &[u8]) -> Option<Vec<u8>> {
    let mut found = None;
    flac_blocks(buf, |block_type, data| {
        if block_type != 6 || data.len() < 32 {
            return true;
        }
        let mut pos = 4; // skip picture type
        let mime_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos = pos.saturating_add(4).saturating_add(mime_len);
        if pos + 4 > data.len() {
            return true;
        }
        let desc_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos = pos
            .saturating_add(4)
            .saturating_add(desc_len)
            .saturating_add(16);
        if pos + 4 > data.len() {
            return true;
        }
        let img_len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        if img_len > 0 && pos + img_len <= data.len() {
            found = Some(data[pos..pos + img_len].to_vec());
            return false;
        }
        true
    });
    found
}

fn find_mp4_atom<'a>(mut buf: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
    while buf.len() >= 8 {
        let size = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        let kind = &buf[4..8];
        if size < 8 || size > buf.len() {
            break;
        }
        if kind == target {
            return Some(&buf[8..size]);
        }
        buf = &buf[size..];
    }
    None
}

fn mp4_ilst(buf: &[u8]) -> Option<&[u8]> {
    let moov = find_mp4_atom(buf, b"moov")?;
    let udta = find_mp4_atom(moov, b"udta")?;
    let meta = find_mp4_atom(udta, b"meta")?;
    // `meta` is a FullBox (4 bytes version+flags before child atoms).
    if meta.len() < 4 {
        return None;
    }
    find_mp4_atom(&meta[4..], b"ilst")
}

fn mp4_data_payload<'a>(ilst: &'a [u8], atom: &[u8; 4]) -> Option<&'a [u8]> {
    let entry = find_mp4_atom(ilst, atom)?;
    let data = find_mp4_atom(entry, b"data")?;
    (data.len() > 8).then(|| &data[8..])
}

fn parse_mp4_text(buf: &[u8]) -> Option<(String, String)> {
    let ilst = mp4_ilst(buf)?;
    let title = mp4_data_payload(ilst, b"\xA9nam")
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .unwrap_or_default();
    let artist = mp4_data_payload(ilst, b"\xA9ART")
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .unwrap_or_default();
    (!title.is_empty() || !artist.is_empty()).then_some((title, artist))
}

fn parse_mp4_covr(buf: &[u8]) -> Option<Vec<u8>> {
    let ilst = mp4_ilst(buf)?;
    mp4_data_payload(ilst, b"covr").map(<[u8]>::to_vec)
}
