use windows::Win32::UI::{
    Shell::{
        NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
        NIN_SELECT,
    },
    WindowsAndMessaging::{
        WM_CONTEXTMENU, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
    },
};

const SIGNATURE: u32 = 0x3475_3423;
const PACKED_SIZE: usize = 956;
const EXTENDED_SIZE: usize = PACKED_SIZE + 520;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Identity {
    pub hwnd: u32,
    pub uid: u32,
    pub guid: Option<[u8; 16]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RectCorner {
    TopLeft = 1,
    BottomRight = 2,
}

impl RectCorner {
    pub fn pack(self, [left, top, right, bottom]: [i32; 4]) -> Option<u32> {
        let (x, y) = match self {
            Self::TopLeft => (left, top),
            // Shell32 adds this extent to TopLeft when constructing the RECT.
            Self::BottomRight => (right.checked_sub(left)?, bottom.checked_sub(top)?),
        };
        Some(pack(
            i16::try_from(x).ok()? as u16,
            i16::try_from(y).ok()? as u16,
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RectQuery {
    pub corner: RectCorner,
    pub identity: Identity,
}

impl RectQuery {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if word(bytes, 0)? != SIGNATURE {
            return None;
        }
        let offset = match (bytes.len(), word(bytes, 8)?) {
            (40, 32) => 16,
            (36, 28) => 12,
            _ => return None,
        };
        let corner = match word(bytes, 4)? {
            1 => RectCorner::TopLeft,
            2 => RectCorner::BottomRight,
            _ => return None,
        };
        let guid: [u8; 16] = bytes.get(offset + 8..offset + 24)?.try_into().ok()?;
        let hwnd = word(bytes, offset)?;
        let uid = word(bytes, offset + 4)?;
        if hwnd == 0 && guid == [0; 16] {
            return None;
        }
        Some(Self {
            corner,
            identity: Identity {
                hwnd,
                uid,
                guid: (guid != [0; 16]).then_some(guid),
            },
        })
    }

    pub fn to_wire(self) -> [u8; 40] {
        let mut bytes = [0; 40];
        bytes[..4].copy_from_slice(&SIGNATURE.to_le_bytes());
        bytes[4..8].copy_from_slice(&(self.corner as u32).to_le_bytes());
        bytes[8..12].copy_from_slice(&32u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.identity.hwnd.to_le_bytes());
        bytes[20..24].copy_from_slice(&self.identity.uid.to_le_bytes());
        if let Some(guid) = self.identity.guid {
            bytes[24..].copy_from_slice(&guid);
        }
        bytes
    }
}

pub(super) fn valid_native_extent(extent: u32) -> bool {
    (extent as i16) > 0 && ((extent >> 16) as i16) > 0
}

pub(super) fn synthetic_add_ack(
    operation: Operation,
    reply: usize,
    exists: impl FnOnce() -> bool,
) -> bool {
    operation == Operation::Add && reply == 0 && exists()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    Add,
    Modify,
    Delete,
    SetVersion(u32),
    Other(u32),
}

#[derive(Debug)]
pub(super) struct Notification<'a> {
    pub identity: Identity,
    pub operation: Operation,
    pub callback: Option<u32>,
    pub icon: Option<u32>,
    pub tooltip: Option<&'a [u8]>,
}

pub(super) fn word(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

pub(super) fn parse(bytes: &[u8]) -> Option<Notification<'_>> {
    if word(bytes, 0)? != SIGNATURE {
        return None;
    }
    let command = word(bytes, 4)?;
    let data = bytes.get(8..)?;
    // Shell32 uses a packed wire layout even with native x64 callers. Accept
    // known cbSize variants, while taking offsets only from the packed layout.
    // Known envelopes include a trailing word or a 520-byte suffix.
    // The suffix seen on build 26300 is opaque to this parser.
    let available = data.len();
    let declared = word(data, 0)?;
    let size = match (declared, available) {
        (152 | 168, 152 | PACKED_SIZE | 960 | EXTENDED_SIZE) => 152,
        (936 | 952, 936) => 936,
        (952 | 968, 952) => 952,
        (936, PACKED_SIZE | 960 | EXTENDED_SIZE) => 936,
        (952 | 968, PACKED_SIZE | 960 | EXTENDED_SIZE) => 952,
        (956 | 976, PACKED_SIZE | 960 | EXTENDED_SIZE) => PACKED_SIZE,
        _ => return None,
    };
    let data = data.get(..size)?;
    let flags = word(data, 12)?;
    let has = |mask| flags & mask != 0;
    let mut identity = Identity {
        hwnd: word(data, 4)?,
        uid: word(data, 8)?,
        guid: None,
    };
    if has(NIF_GUID.0) {
        let guid = data.get(936..952)?.try_into().ok()?;
        if guid == [0; 16] {
            return None;
        }
        identity.guid = Some(guid);
    }
    let operation = match command {
        n if n == NIM_ADD.0 => Operation::Add,
        n if n == NIM_MODIFY.0 => Operation::Modify,
        n if n == NIM_DELETE.0 => Operation::Delete,
        n if n == NIM_SETVERSION.0 => Operation::SetVersion(word(data, 800)?),
        n => Operation::Other(n),
    };
    let carries_update = matches!(operation, Operation::Add | Operation::Modify);
    let tooltip_end = if size == 152 { 152 } else { 280 };
    Some(Notification {
        identity,
        operation,
        callback: (carries_update && has(NIF_MESSAGE.0))
            .then(|| word(data, 16))
            .flatten(),
        icon: (carries_update && has(NIF_ICON.0))
            .then(|| word(data, 20))
            .flatten(),
        tooltip: (carries_update && has(NIF_TIP.0)).then_some(&data[24..tooltip_end]),
    })
}

pub(super) fn tooltip_text(bytes: &[u8]) -> String {
    char::decode_utf16(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .take_while(|&unit| unit != 0),
    )
    .map(|ch| ch.unwrap_or(char::REPLACEMENT_CHARACTER))
    .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Button {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Callback {
    pub wparam: usize,
    pub lparam: isize,
}

fn pack(low: u16, high: u16) -> u32 {
    u32::from(low) | (u32::from(high) << 16)
}

pub(super) fn callbacks(
    version: u32,
    uid: u32,
    button: Button,
    x: i16,
    y: i16,
) -> Option<impl Iterator<Item = Callback>> {
    let messages = match (version >= 4, button) {
        (false, Button::Right) => [WM_RBUTTONDOWN, WM_RBUTTONUP, 0],
        (false, Button::Left) => [WM_LBUTTONDOWN, WM_LBUTTONUP, 0],
        (true, Button::Right) => [WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        (true, Button::Left) => [WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT],
    };
    let v4_id = if version >= 4 {
        Some(u16::try_from(uid).ok()?)
    } else {
        None
    };
    Some(
        messages
            .into_iter()
            .filter(|&message| message != 0)
            .map(move |message| {
                if let Some(id) = v4_id {
                    Callback {
                        wparam: pack(x as u16, y as u16) as usize,
                        lparam: pack(message as u16, id) as isize,
                    }
                } else {
                    Callback {
                        wparam: uid as usize,
                        lparam: message as isize,
                    }
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_requests_preserve_the_guid_and_pack_an_extent() {
        let id = Identity {
            hwnd: 0,
            uid: 0,
            guid: Some([7; 16]),
        };
        let wire = RectQuery {
            corner: RectCorner::BottomRight,
            identity: id,
        }
        .to_wire();
        assert!(RectQuery::parse(&wire[..39]).is_none());
        let query = RectQuery::parse(&wire);
        assert_eq!(query.map(|query| query.identity), Some(id));
        assert_eq!(
            query.and_then(|query| query.corner.pack([-40, 0, -24, 32])),
            Some(0x0020_0010)
        );
    }

    #[test]
    fn only_an_existing_icon_can_turn_rejected_add_into_success() {
        assert!(synthetic_add_ack(Operation::Add, 0, || true));
        assert!(!synthetic_add_ack(Operation::Add, 0, || false));
        assert!(!synthetic_add_ack(Operation::Modify, 0, || true));
    }
}
