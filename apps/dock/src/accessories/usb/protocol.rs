//! Read-only protocol facts, independently implemented. References and device
//! limits live in ACCESSORIES.md. No settings, pairing or firmware commands.

use anyhow::{Context, Result, bail, ensure};
use muelle_shell::accessories::Kind;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub vendor: u16,
    pub product: u16,
    pub page: u16,
    pub usage: u16,
    pub model: Model,
    /// Paired device slots to query; zero denotes a direct headset protocol.
    pub slots: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Logitech,
    LogitechHeadset,
    ProX2,
    NovaDiscrete,
    NovaPercent,
    Nova5,
    CloudAlpha,
    Cloud2Kingston,
    /// Razer BlackShark V3 Pro HyperSpeed dongle: 64-byte settings reports,
    /// unrelated to the 90-byte feature protocol of `Razer`.
    BlackSharkV3,
    /// Compx 2.4 GHz receivers (VID 3554) used by several gaming mice.
    Compx,
    /// Razer 90-byte HID feature-report receivers/mice (VID 1532).
    Razer,
    /// Yichip / RongYuan 2.4 GHz 0xF7 feature-report dongles (VID 3151).
    Yichip,
}

impl Model {
    fn interface(self) -> Option<u8> {
        match self {
            Self::NovaDiscrete | Self::NovaPercent | Self::Nova5 | Self::ProX2 => Some(3),
            Self::Compx => Some(1),
            Self::BlackSharkV3 => Some(5),
            _ => None,
        }
    }
}

impl Profile {
    /// How long a dongle that has just appeared is left alone before its first
    /// query. The BlackShark V3 Pro's can go silent when read about a second
    /// after it is plugged in, until it drops off the bus and comes back.
    pub fn settle(self) -> Duration {
        match self.model {
            Model::BlackSharkV3 => Duration::from_secs(10),
            _ => Duration::ZERO,
        }
    }

    /// Whether this protocol talks over HID Feature reports (`HidD_SetFeature` /
    /// `HidD_GetFeature`) rather than interrupt Output/Input reports.
    pub fn uses_feature_report(self) -> bool {
        matches!(self.model, Model::Razer | Model::Yichip)
    }

    /// Maximum HID collections grouped under one receiver entry.
    pub fn max_collections(self) -> usize {
        match self.model {
            // Every collection of the device must fit: Windows announces them
            // in no fixed order, and the DeathAdder V3 HyperSpeed exposes 12
            // with its one 91-byte feature collection (MI_00) arriving last
            // (issue #263). Sixteen real paths stay well inside the 4 KiB
            // request to the query process.
            Model::Razer => 16,
            Model::Logitech => 2,
            _ => 1,
        }
    }

    /// Reject unrelated collections before opening them for data access.
    pub fn accepts_collection(
        self,
        page: u16,
        usage: u16,
        input: usize,
        output: usize,
        feature: usize,
    ) -> bool {
        match self.model {
            Model::Logitech => {
                page == self.page && matches!((usage, input, output), (1, 7, 7) | (2, 20, 20))
            }
            Model::LogitechHeadset => {
                page == self.page && usage == self.usage && input == 20 && output == 20
            }
            Model::ProX2 | Model::BlackSharkV3 => {
                page == self.page && usage == self.usage && input == 64 && output == 64
            }
            Model::CloudAlpha => {
                page >= 0xff00 && (4..=64).contains(&input) && matches!(output, 31 | 32)
            }
            Model::Cloud2Kingston => page >= 0xff00 && (8..=64).contains(&input) && output == 62,
            Model::Compx => {
                page == self.page
                    && usage == self.usage
                    && input == COMPX_LEN
                    && output == COMPX_LEN
            }
            Model::Razer => feature == RAZER_REPORT_LEN,
            Model::Yichip => {
                page == self.page && usage == self.usage && feature == YICHIP_REPORT_LEN
            }
            Model::NovaDiscrete | Model::NovaPercent | Model::Nova5 => {
                page == self.page
                    && usage == self.usage
                    && (8..=129).contains(&input)
                    && (2..=65).contains(&output)
            }
        }
    }

    pub fn output_report(self, output: usize) -> u8 {
        match self.model {
            Model::Logitech if output == 7 => 0x10,
            Model::Logitech | Model::LogitechHeadset => 0x11,
            Model::ProX2 => 0x51,
            Model::CloudAlpha => 0x21,
            Model::Cloud2Kingston => 6,
            Model::BlackSharkV3 => 2,
            Model::Compx => COMPX_REPORT,
            _ => 0,
        }
    }
}

const fn headset(vendor: u16, product: u16, page: u16, usage: u16, model: Model) -> Profile {
    Profile {
        vendor,
        product,
        page,
        usage,
        model,
        slots: 0,
    }
}

const fn logitech_receiver(product: u16, slots: u8) -> Profile {
    Profile {
        vendor: 0x046d,
        product,
        page: 0xff00,
        usage: 2,
        model: Model::Logitech,
        slots,
    }
}

// Receiver identities from Solaar's base_usb.py. Battery support is discovered
// on the paired device, never inferred from a marketing name or a PID range.
pub const PROFILES: &[Profile] = &[
    logitech_receiver(0xc52b, 6), // Unifying
    logitech_receiver(0xc532, 6),
    logitech_receiver(0xc548, 6), // Bolt
    logitech_receiver(0xc52e, 1), // Nano; HID++ 2.0 devices only
    logitech_receiver(0xc52f, 1),
    logitech_receiver(0xc531, 1),
    logitech_receiver(0xc534, 2),
    logitech_receiver(0xc537, 1),
    logitech_receiver(0xc539, 1), // Lightspeed
    logitech_receiver(0xc53a, 1),
    logitech_receiver(0xc53d, 1),
    logitech_receiver(0xc53f, 1), // G305 / G304
    logitech_receiver(0xc541, 1),
    logitech_receiver(0xc545, 1),
    logitech_receiver(0xc547, 1),
    logitech_receiver(0xc54d, 1),
    headset(0x046d, 0x0aa7, 0xff43, 0x0202, Model::LogitechHeadset),
    headset(0x046d, 0x0aaa, 0xff43, 0x0202, Model::LogitechHeadset),
    headset(0x046d, 0x0aba, 0xff43, 0x0202, Model::LogitechHeadset),
    headset(0x046d, 0x0afb, 0xff43, 0x0202, Model::LogitechHeadset),
    headset(0x046d, 0x0afc, 0xff43, 0x0202, Model::LogitechHeadset),
    headset(0x046d, 0x0a66, 0xff43, 0x0202, Model::LogitechHeadset),
    headset(0x046d, 0x0ac4, 0xff43, 0x0202, Model::LogitechHeadset), // G535 LIGHTSPEED
    headset(0x046d, 0x0af7, 0xffa0, 1, Model::ProX2),
    headset(0x1038, 0x2232, 0xffc0, 1, Model::Nova5),
    headset(0x1038, 0x2253, 0xffc0, 1, Model::Nova5),
    headset(0x1038, 0x2206, 0xffc0, 1, Model::NovaDiscrete),
    headset(0x1038, 0x220a, 0xffc0, 1, Model::NovaDiscrete),
    headset(0x1038, 0x223a, 0xffc0, 1, Model::NovaDiscrete),
    headset(0x1038, 0x227a, 0xffc0, 1, Model::NovaDiscrete),
    headset(0x1038, 0x22a4, 0xffc0, 1, Model::NovaDiscrete),
    headset(0x1038, 0x2258, 0xffc0, 1, Model::NovaPercent),
    headset(0x1038, 0x229e, 0xffc0, 1, Model::NovaPercent),
    headset(0x1038, 0x22ad, 0xffc0, 1, Model::NovaPercent),
    headset(0x1038, 0x22a9, 0xffc0, 1, Model::NovaPercent),
    headset(0x1038, 0x22a5, 0xffc0, 1, Model::NovaPercent),
    headset(0x1038, 0x22a7, 0xffc0, 1, Model::NovaPercent),
    headset(0x1038, 0x2298, 0xffc0, 1, Model::NovaPercent),
    // These revisions do not publish a stable usage in their protocol notes.
    // Discovery stays VID/PID + vendor-page filtered. Native validation also
    // requires the exact output length and report ID before any request.
    headset(0x03f0, 0x098d, 0, 0, Model::CloudAlpha),
    headset(0x0951, 0x1718, 0, 0, Model::Cloud2Kingston),
    headset(0x1532, 0x0577, 0xff14, 1, Model::BlackSharkV3), // issue #316
    Profile {
        vendor: 0x1038,
        product: 0x2202,
        page: 0xffc0,
        usage: 1,
        model: Model::NovaDiscrete,
        slots: 0,
    },
    Profile {
        vendor: 0x1038,
        product: 0x22a1,
        page: 0xffc0,
        usage: 1,
        model: Model::NovaPercent,
        slots: 0,
    },
    Profile {
        vendor: 0x1038,
        product: 0x227e,
        page: 0xffc0,
        usage: 1,
        model: Model::NovaPercent,
        slots: 0,
    },
    // Redragon M916 PRO 1K receiver. Interface 1, vendor collection FF02:0002.
    Profile {
        vendor: 0x3554,
        product: 0xf5d5,
        page: 0xff02,
        usage: 2,
        model: Model::Compx,
        slots: 1,
    },
    // Razer DeathAdder V3 HyperSpeed wireless receiver. 90-byte feature report
    // (91 bytes with report ID 0x00), transaction ID 0x1F (issue #263).
    Profile {
        vendor: 0x1532,
        product: 0x00c5,
        page: 0,
        usage: 0,
        model: Model::Razer,
        slots: 1,
    },
    // Attack Shark X68 PRO HE 2.4 GHz dongle (Yichip/RongYuan). Vendor
    // collection FFFF:0002, 64-byte feature report 0xF7 (issue #263).
    Profile {
        vendor: 0x3151,
        product: 0x5026,
        page: 0xffff,
        usage: 2,
        model: Model::Yichip,
        slots: 1,
    },
];

pub fn profile_path(path: &str) -> Option<Profile> {
    if path.len() > 1024 || path.contains('\0') {
        return None;
    }
    let path = path.to_ascii_lowercase();
    if !path.starts_with(r"\\?\hid#vid_") {
        return None;
    }
    PROFILES.iter().copied().find(|profile| {
        let prefix = format!(
            r"\\?\hid#vid_{:04x}&pid_{:04x}&",
            profile.vendor, profile.product
        );
        path.starts_with(&prefix)
            && profile.model.interface().is_none_or(|interface| {
                let expected = format!("mi_{interface:02x}");
                path.split('#')
                    .nth(1)
                    .is_some_and(|hardware| hardware.split('&').any(|part| part == expected))
            })
    })
}

/// Windows exposes short and long HID++ reports as separate collections.
/// Strip only their collection ordinal, preserving the physical USB instance
/// and interface so identical receivers never share a query or battery state.
pub fn receiver_key(path: &str) -> Option<String> {
    let profile = profile_path(path)?;
    let normalized = path.to_ascii_lowercase();
    if profile.model == Model::Razer {
        // Razer receivers expose multiple HID interfaces/collections, only one
        // of which carries the 90-byte feature report. Group them so one probe
        // validates descriptors and talks only to the feature collection.
        return Some(format!(
            r"\\?\hid#vid_{:04x}&pid_{:04x}&razer",
            profile.vendor, profile.product
        ));
    }
    if profile.model != Model::Logitech {
        return Some(normalized);
    }
    let parts: Vec<_> = normalized.split('#').collect();
    if parts.len() != 4 {
        return Some(normalized);
    }
    let mut hardware = Vec::new();
    let mut collection = false;
    for part in parts[1].split('&') {
        if let Some(ordinal) = part.strip_prefix("col") {
            if collection || ordinal.len() != 2 || !ordinal.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            collection = true;
        } else {
            hardware.push(part);
        }
    }
    let Some((instance, ordinal)) = parts[2].rsplit_once('&') else {
        return Some(normalized);
    };
    if !collection || ordinal.len() != 4 || !ordinal.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(normalized);
    }
    Some(format!(
        "{}#{}#{}#{}",
        parts[0],
        hardware.join("&"),
        instance,
        parts[3]
    ))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub slot: u8,
    pub kind: Kind,
    pub percent: Option<u8>,
}

pub trait Wire {
    fn exchange(&mut self, request: &[u8], matches: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>>;
}

pub trait FeatureWire {
    fn set_feature(&mut self, report: &[u8]) -> Result<()>;
    fn get_feature(&mut self, report_id: u8, len: usize) -> Result<Vec<u8>>;
    fn wait(&mut self, duration: Duration) -> Result<()>;
}

const SOFTWARE: u8 = 0x0c;
pub fn hidpp_request(slot: u8, feature: u8, function: u8, parameters: &[u8]) -> [u8; 20] {
    let mut packet = [0; 20];
    packet[..4].copy_from_slice(&[0x11, slot, feature, function << 4 | SOFTWARE]);
    let count = parameters.len().min(16);
    packet[4..4 + count].copy_from_slice(&parameters[..count]);
    packet
}
fn hidpp_call(
    wire: &mut impl Wire,
    slot: u8,
    feature: u8,
    function: u8,
    parameters: &[u8],
) -> Result<Vec<u8>> {
    let request = hidpp_request(slot, feature, function, parameters);
    let reply = wire
        .exchange(&request, |reply| hidpp_matches(&request, reply))
        .with_context(|| format!("HID++ feature {feature:02x}, function {function:02x}"))?;
    ensure!(hidpp_matches(&request, &reply), "invalid HID++ response");
    ensure!(reply[2] == feature, "HID++ query rejected");
    Ok(reply[4..].to_vec())
}
pub fn hidpp_matches(request: &[u8; 20], reply: &[u8]) -> bool {
    matches!(
        (reply.len(), reply.first()),
        (7, Some(0x10)) | (20, Some(0x11))
    ) && reply[1] == request[1]
        && ((reply[2] == request[2] && reply[3] == request[3])
            || (matches!(reply[2], 0x8f | 0xff)
                && reply[3] == request[2]
                && reply[4] == request[3]))
}
fn feature(wire: &mut impl Wire, slot: u8, id: u16) -> Result<u8> {
    let answer = hidpp_call(wire, slot, 0, 0, &id.to_be_bytes())?;
    Ok(if answer[1] & 0x80 == 0 { answer[0] } else { 0 })
}

pub fn logitech(wire: &mut impl Wire, slot: u8, nonce: u8) -> Result<Option<Reading>> {
    let ping = hidpp_call(wire, slot, 0, 1, &[0, 0, nonce])?;
    ensure!(ping[0] >= 2 && ping[2] == nonce, "invalid HID++ ping");
    let name_feature = feature(wire, slot, 0x0005)?;
    if name_feature == 0 {
        return Ok(None);
    }
    let device_type = hidpp_call(wire, slot, name_feature, 2, &[])?;
    let kind = match device_type[0] {
        0 => Kind::Keyboard,
        3..=5 => Kind::Mouse,
        8 => Kind::Headset,
        _ => return Ok(None),
    };
    Ok(Some(Reading {
        slot,
        kind,
        percent: logitech_percent(wire, slot)?,
    }))
}

fn logitech_percent(wire: &mut impl Wire, slot: u8) -> Result<Option<u8>> {
    let battery = feature(wire, slot, 0x1004)?;
    let mut percent = if battery != 0 {
        let capabilities = hidpp_call(wire, slot, battery, 0, &[])?;
        let status = hidpp_call(wire, slot, battery, 1, &[])?;
        unified_percent(&capabilities, &status)
    } else {
        None
    };
    if percent.is_none() {
        let battery = feature(wire, slot, 0x1000)?;
        if battery != 0 {
            percent = battery_status_percent(&hidpp_call(wire, slot, battery, 0, &[])?);
        }
    }
    Ok(percent)
}

/// G535 (046D:0AC4) Li-Ion discharge calibration (millivolts -> percent),
/// matching HeadsetControl's `LOGITECH_G535` curve. Descending by voltage.
const G535_VOLTAGE_CURVE: &[(u16, u8)] = &[
    (4175, 100),
    (3817, 50),
    (3766, 30),
    (3730, 20),
    (3664, 5),
    (3310, 0),
];

fn logitech_voltage_curve(product: u16) -> Option<&'static [(u16, u8)]> {
    match product {
        0x0ac4 => Some(G535_VOLTAGE_CURVE),
        _ => None,
    }
}

/// Piecewise linear voltage-to-percentage lookup on a descending `(mV, %)` table.
/// Returns `None` below the table's minimum voltage (headset offline/invalid).
pub fn voltage_percent(mv: u16, curve: &[(u16, u8)]) -> Option<u8> {
    let &(max_mv, max_pct) = curve.first()?;
    let &(min_mv, min_pct) = curve.last()?;
    if mv < min_mv {
        return None;
    }
    if mv >= max_mv {
        return Some(max_pct.min(100));
    }
    for pair in curve.windows(2) {
        let (hi_mv, hi_pct) = pair[0];
        let (lo_mv, lo_pct) = pair[1];
        if mv >= lo_mv && hi_mv > lo_mv {
            let span_mv = u32::from(hi_mv - lo_mv);
            let span_pct = u32::from(hi_pct.saturating_sub(lo_pct));
            let offset = u32::from(mv - lo_mv);
            let pct = u32::from(lo_pct) + (offset * span_pct + span_mv / 2) / span_mv;
            return Some((pct.min(100)) as u8);
        }
    }
    Some(min_pct.min(100))
}

pub fn logitech_headset(wire: &mut impl Wire, nonce: u8, product: u16) -> Result<Option<Reading>> {
    let ping = hidpp_call(wire, 0xff, 0, 1, &[0, 0, nonce])?;
    ensure!(ping[0] >= 2 && ping[2] == nonce, "invalid headset ping");
    let mut percent = logitech_percent(wire, 0xff)?;
    if percent.is_none() {
        let adc = feature(wire, 0xff, 0x1f20)?;
        if adc == 0 {
            return Ok(None);
        }
        let status = hidpp_call(wire, 0xff, adc, 0, &[])?;
        let voltage = u16::from_be_bytes([status[0], status[1]]);
        if !(2500..=5000).contains(&voltage) || !matches!(status[2], 1 | 3 | 7 | 15) {
            return Ok(None);
        }
        if let Some(curve) = logitech_voltage_curve(product) {
            let Some(calibrated) = voltage_percent(voltage, curve) else {
                return Ok(None);
            };
            percent = Some(calibrated);
        }
    }
    Ok(Some(Reading {
        slot: 0,
        kind: Kind::Headset,
        percent,
    }))
}

pub fn battery_status_percent(status: &[u8]) -> Option<u8> {
    // 0x1000 returns the device's own percentage (potentially coarse steps).
    // Zero means unavailable in this older feature, unlike 0x1004 with SoC.
    let &[level, _, charging, ..] = status else {
        return None;
    };
    (charging <= 4 && (1..=100).contains(&level)).then_some(level)
}

pub fn unified_percent(capabilities: &[u8], status: &[u8]) -> Option<u8> {
    // Bit 1 advertises an actual state of charge. Level flags are not percent.
    (capabilities.get(1)? & 2 != 0 && status.len() >= 3 && status[2] <= 3)
        .then(|| status[0])
        .filter(|level| *level <= 100)
}

pub fn nova(model: Model, raw: &[u8]) -> Option<Reading> {
    let body = if raw.first() == Some(&0) {
        &raw[1..]
    } else {
        raw
    };
    if body.len() < 7 || body[0] != 0xb0 {
        return None;
    }
    let percent = match model {
        Model::Nova5 if body.len() >= 16 && matches!(body[1], 0 | 1) && body[3] <= 100 => {
            Some(body[3])
        }
        Model::NovaPercent if matches!(body[3], 1..=3) && body[2] <= 100 => Some(body[2]),
        Model::NovaDiscrete if matches!(body[3], 1..=3) && body[2] <= 4 => None,
        _ => return None,
    };
    Some(Reading {
        slot: 0,
        kind: Kind::Headset,
        percent,
    })
}

// Compx frames are 17 bytes: report 08, command, zeros and a checksum that
// makes the whole frame add up to 0x55. Commands 03 (link) and 04 (battery)
// only read state; the vendor driver logs them as DeviceOnLine/BatteryLevel.
const COMPX_LEN: usize = 17;
const COMPX_REPORT: u8 = 0x08;
const COMPX_ONLINE: u8 = 0x03;
const COMPX_BATTERY: u8 = 0x04;

fn compx_checksum(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0x55, |sum: u8, byte| sum.wrapping_sub(*byte))
}

pub fn compx_request(command: u8) -> [u8; COMPX_LEN] {
    let mut packet = [0; COMPX_LEN];
    packet[0] = COMPX_REPORT;
    packet[1] = command;
    packet[COMPX_LEN - 1] = compx_checksum(&packet[..COMPX_LEN - 1]);
    packet
}

/// The receiver also sends unsolicited status frames; only a checksummed
/// echo of the same command is a reply.
pub fn compx_matches(command: u8, reply: &[u8]) -> bool {
    reply.len() == COMPX_LEN
        && reply[0] == COMPX_REPORT
        && reply[1] == command
        && reply[COMPX_LEN - 1] == compx_checksum(&reply[..COMPX_LEN - 1])
}

fn compx_call(wire: &mut impl Wire, command: u8) -> Result<Vec<u8>> {
    let request = compx_request(command);
    let reply = wire
        .exchange(&request, |reply| compx_matches(command, reply))
        .with_context(|| format!("Compx command {command:02x}"))?;
    ensure!(compx_matches(command, &reply), "invalid Compx response");
    Ok(reply)
}

/// A sleeping mouse does not answer the battery query, so the link state is
/// read first. Like a receiver slot, its last reading is kept while it sleeps.
pub fn compx(wire: &mut impl Wire) -> Result<Option<Reading>> {
    let link = compx_call(wire, COMPX_ONLINE)?;
    match link[6] {
        0 => return Ok(None),
        1 => {}
        _ => bail!("unknown Compx link state"),
    }
    // Byte 6 is the mouse's own percentage (byte 7 flags charging and bytes
    // 8–9 carry millivolts, both unused here).
    let battery = compx_call(wire, COMPX_BATTERY)?;
    ensure!(battery[6] <= 100, "invalid Compx battery level");
    Ok(Some(Reading {
        slot: 1,
        kind: Kind::Mouse,
        percent: Some(battery[6]),
    }))
}

// Razer 90-byte HID feature report (91 bytes with leading report ID 0x00),
// documented by OpenRazer (driver/razerchromacommon.c). Read-only battery
// query: command class 0x07 (power/misc), command ID 0x80 (get battery level).
pub const RAZER_PAYLOAD_LEN: usize = 90;
pub const RAZER_REPORT_LEN: usize = RAZER_PAYLOAD_LEN + 1;
const RAZER_CLASS_MISC: u8 = 0x07;
const RAZER_CMD_BATTERY: u8 = 0x80;
const RAZER_STATUS_NEW: u8 = 0x00;
const RAZER_STATUS_BUSY: u8 = 0x01;
const RAZER_STATUS_OK: u8 = 0x02;
const RAZER_STATUS_FAILURE: u8 = 0x03;
const RAZER_STATUS_TIMEOUT: u8 = 0x04;
const RAZER_STATUS_NOT_SUPPORTED: u8 = 0x05;
const RAZER_MAX_SENDS: usize = 3;
const RAZER_READS_PER_SEND: usize = 8;
const RAZER_NEW_READS_BEFORE_RESEND: usize = 3;
const RAZER_POLL_WAIT: Duration = Duration::from_millis(40);

fn razer_transaction_id(product: u16) -> Option<u8> {
    match product {
        0x00c5 => Some(0x1f), // DeathAdder V3 HyperSpeed wireless receiver
        _ => None,
    }
}

fn razer_checksum(payload: &[u8]) -> u8 {
    payload[2..88].iter().fold(0u8, |acc, &byte| acc ^ byte)
}

pub fn razer_battery_request(transaction_id: u8) -> [u8; RAZER_REPORT_LEN] {
    let mut report = [0u8; RAZER_REPORT_LEN];
    report[2] = transaction_id;
    report[6] = 0x02; // data size
    report[7] = RAZER_CLASS_MISC;
    report[8] = RAZER_CMD_BATTERY;
    report[89] = razer_checksum(&report[1..]);
    report
}

/// Read-only Razer battery query over the 90-byte feature report.
/// Returns `Ok(None)` when the receiver reports the mouse is asleep or off
/// (status timeout or raw level 0), so `Sources` keeps its last reading during
/// `RECEIVER_GRACE`.
pub fn razer(wire: &mut impl FeatureWire, product: u16) -> Result<Option<Reading>> {
    let tid = razer_transaction_id(product)
        .ok_or_else(|| anyhow::anyhow!("unsupported Razer product {product:04x}"))?;
    let request = razer_battery_request(tid);
    let mut refused = false;
    let mut foreign = false;
    let mut answered = false;
    let mut timeouts = 0u8;
    for _ in 0..RAZER_MAX_SENDS {
        wire.set_feature(&request)?;
        let mut fresh = 0usize;
        for _ in 0..RAZER_READS_PER_SEND {
            wire.wait(RAZER_POLL_WAIT)?;
            let raw = wire.get_feature(0x00, RAZER_REPORT_LEN)?;
            ensure!(
                raw.len() >= RAZER_REPORT_LEN,
                "truncated Razer feature reply"
            );
            let payload = &raw[1..RAZER_REPORT_LEN];
            let status = payload[0];
            if status == RAZER_STATUS_BUSY {
                continue;
            }
            if status == RAZER_STATUS_NEW {
                fresh += 1;
                if fresh >= RAZER_NEW_READS_BEFORE_RESEND {
                    break;
                }
                continue;
            }
            if payload[6] != RAZER_CLASS_MISC || payload[7] != RAZER_CMD_BATTERY {
                // Concurrent traffic from Razer Synapse or Chroma; ask again.
                foreign = true;
                break;
            }
            answered = true;
            match status {
                RAZER_STATUS_OK => {
                    ensure!(
                        payload[88] == razer_checksum(payload),
                        "invalid Razer checksum"
                    );
                    let level = payload[9];
                    if level == 0 {
                        // A sleeping mouse reports level 0 through its dongle.
                        return Ok(None);
                    }
                    let percent = ((u16::from(level) * 100 + 127) / 255).min(100) as u8;
                    return Ok(Some(Reading {
                        slot: 1,
                        kind: Kind::Mouse,
                        percent: Some(percent),
                    }));
                }
                RAZER_STATUS_TIMEOUT => {
                    timeouts += 1;
                    if timeouts >= 2 {
                        return Ok(None);
                    }
                    break;
                }
                RAZER_STATUS_FAILURE => {
                    refused = true;
                    break;
                }
                RAZER_STATUS_NOT_SUPPORTED => bail!("Razer battery query not supported"),
                other => bail!("Razer battery query rejected (status {other:02x})"),
            }
        }
    }
    if refused {
        bail!("Razer device refused battery query");
    }
    if foreign && !answered {
        bail!("Razer channel busy with another application");
    }
    bail!("Razer battery query timed out")
}

// Yichip / RongYuan 2.4 GHz receiver feature report (65 bytes with leading
// report ID 0x00) on vendor collection FFFF:0002. Command 0xF7 with checksum
// 0x08 (0xFF - 0xF7) is a read-only battery/link query; reply layout:
//   [0]=0x00, [1]=ready, [2]=keyboard %, [3]=mouse %, [4]=kbd link,
//   [5]=mouse link, [7]=paired kind (1 keyboard, 2 mouse). Link 0 = connected.
pub const YICHIP_REPORT_LEN: usize = 65;
const YICHIP_CMD_BATTERY: u8 = 0xf7;
const YICHIP_CHECKSUM: u8 = 0x08;
const YICHIP_MAX_ATTEMPTS: usize = 5;
const YICHIP_READ_WAIT: Duration = Duration::from_millis(20);
const YICHIP_RETRY_WAIT: Duration = Duration::from_millis(40);

pub fn yichip_battery_request() -> [u8; YICHIP_REPORT_LEN] {
    let mut report = [0u8; YICHIP_REPORT_LEN];
    report[1] = YICHIP_CMD_BATTERY;
    report[8] = YICHIP_CHECKSUM;
    report
}

enum YichipReply {
    NotReady,
    Offline,
    Reading(Reading),
}

fn parse_yichip_reply(frame: &[u8], default_kind: Kind) -> YichipReply {
    if frame.len() < 8
        || frame[1] == YICHIP_CMD_BATTERY
        || frame[1..6].iter().all(|&byte| byte == 0)
    {
        return YichipReply::NotReady;
    }
    let kind = match frame[7] {
        1 => Kind::Keyboard,
        2 => Kind::Mouse,
        _ => default_kind,
    };
    let (level, link) = match kind {
        Kind::Keyboard => (frame[2], frame[4]),
        _ => (frame[3], frame[5]),
    };
    if link != 0 {
        return YichipReply::Offline;
    }
    if !(1..=100).contains(&level) {
        return YichipReply::NotReady;
    }
    YichipReply::Reading(Reading {
        slot: 1,
        kind,
        percent: Some(level),
    })
}

pub fn yichip(wire: &mut impl FeatureWire, default_kind: Kind) -> Result<Option<Reading>> {
    let request = yichip_battery_request();
    for attempt in 0..YICHIP_MAX_ATTEMPTS {
        wire.set_feature(&request)?;
        wire.wait(YICHIP_READ_WAIT)?;
        let reply = wire.get_feature(0x00, YICHIP_REPORT_LEN)?;
        match parse_yichip_reply(&reply, default_kind) {
            YichipReply::Reading(reading) => return Ok(Some(reading)),
            YichipReply::Offline => return Ok(None),
            YichipReply::NotReady => {
                if attempt + 1 < YICHIP_MAX_ATTEMPTS {
                    wire.wait(YICHIP_RETRY_WAIT)?;
                }
            }
        }
    }
    bail!("Yichip receiver battery query timed out")
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Script(std::collections::VecDeque<([u8; 20], Vec<u8>)>);
    impl Wire for Script {
        fn exchange(&mut self, request: &[u8], matches: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
            let (expected, payload) = self
                .0
                .pop_front()
                .ok_or_else(|| anyhow::anyhow!("unexpected device command"))?;
            assert_eq!(request, expected);
            let length = if payload.len() <= 3 { 7 } else { 20 };
            let mut reply = vec![0; length];
            reply[..4].copy_from_slice(&expected[..4]);
            reply[0] = if length == 7 { 0x10 } else { 0x11 };
            reply[4..4 + payload.len()].copy_from_slice(&payload);
            assert!(matches(&reply));
            Ok(reply)
        }
    }

    #[test]
    fn headset_profiles_reject_unsafe_or_unrelated_collections() -> Result<()> {
        for (path, page, usage, input, output, report) in [
            (
                r"\\?\hid#vid_046d&pid_0af7&mi_03#instance",
                0xffa0,
                1,
                64,
                64,
                0x51,
            ),
            (
                r"\\?\hid#vid_046d&pid_0aaa&mi_03#instance",
                0xff43,
                0x0202,
                20,
                20,
                0x11,
            ),
            (
                r"\\?\hid#vid_1038&pid_2232&mi_03#instance",
                0xffc0,
                1,
                64,
                65,
                0,
            ),
            (
                r"\\?\hid#vid_03f0&pid_098d&mi_03#instance",
                0xff13,
                1,
                31,
                31,
                0x21,
            ),
            (
                r"\\?\hid#vid_0951&pid_1718&mi_03#instance",
                0xff13,
                1,
                64,
                62,
                6,
            ),
        ] {
            let profile =
                profile_path(path).ok_or_else(|| anyhow::anyhow!("missing headset profile"))?;
            assert!(profile.accepts_collection(page, usage, input, output, 0));
            assert!(!profile.accepts_collection(1, usage, input, output, 0));
            assert!(!profile.accepts_collection(page, usage, 0, output, 0));
            assert!(!profile.accepts_collection(page, usage, input, 4096, 0));
            assert_eq!(profile.output_report(output), report);
        }
        // HP/DTS Cloud II connection reads have known side effects. Never probe.
        assert!(profile_path(r"\\?\hid#vid_03f0&pid_0696&mi_00#instance").is_none());
        assert!(profile_path(r"\\?\hid#vid_046d&pid_0af7&mi_00#instance").is_none());
        let mut identities = std::collections::BTreeSet::new();
        assert!(
            PROFILES
                .iter()
                .all(|p| identities.insert((p.vendor, p.product)))
        );
        Ok(())
    }

    #[test]
    fn direct_logitech_headset_preserves_soc_and_voltage_only_uncertainty() -> Result<()> {
        let mut soc = Script(std::collections::VecDeque::from([
            (hidpp_request(0xff, 0, 1, &[0, 0, 19]), vec![4, 0, 19]),
            (hidpp_request(0xff, 0, 0, &[0x10, 4]), vec![5, 0, 0]),
            (hidpp_request(0xff, 5, 0, &[]), vec![15, 2]),
            (hidpp_request(0xff, 5, 1, &[]), vec![0, 1, 0, 0]),
        ]));
        assert_eq!(
            logitech_headset(&mut soc, 19, 0x0aaa)?,
            Some(Reading {
                slot: 0,
                kind: Kind::Headset,
                percent: Some(0)
            })
        );
        assert!(soc.0.is_empty());
        let mut adc = Script(std::collections::VecDeque::from([
            (hidpp_request(0xff, 0, 1, &[0, 0, 19]), vec![4, 0, 19]),
            (hidpp_request(0xff, 0, 0, &[0x10, 4]), vec![0, 0, 0]),
            (hidpp_request(0xff, 0, 0, &[0x10, 0]), vec![0, 0, 0]),
            (hidpp_request(0xff, 0, 0, &[0x1f, 0x20]), vec![6, 0, 0]),
            (hidpp_request(0xff, 6, 0, &[]), vec![0x0f, 0xa0, 1]),
        ]));
        assert_eq!(
            logitech_headset(&mut adc, 19, 0x0aaa)?,
            Some(Reading {
                slot: 0,
                kind: Kind::Headset,
                percent: None
            })
        );
        assert!(adc.0.is_empty());
        Ok(())
    }

    #[test]
    fn logitech_g535_calibrates_adc_voltage_and_treats_low_voltage_as_offline() -> Result<()> {
        let profile = profile_path(r"\\?\hid#vid_046d&pid_0ac4&mi_03#instance")
            .ok_or_else(|| anyhow::anyhow!("missing G535 profile"))?;
        assert_eq!(profile.model, Model::LogitechHeadset);
        assert!(profile.accepts_collection(0xff43, 0x0202, 20, 20, 0));

        // 3817 mV (0x0EE9) is the 50% calibration knee on G535.
        let mut mid = Script(std::collections::VecDeque::from([
            (hidpp_request(0xff, 0, 1, &[0, 0, 7]), vec![4, 0, 7]),
            (hidpp_request(0xff, 0, 0, &[0x10, 4]), vec![0, 0, 0]),
            (hidpp_request(0xff, 0, 0, &[0x10, 0]), vec![0, 0, 0]),
            (hidpp_request(0xff, 0, 0, &[0x1f, 0x20]), vec![5, 0, 0]),
            (hidpp_request(0xff, 5, 0, &[]), vec![0x0e, 0xe9, 1]),
        ]));
        assert_eq!(
            logitech_headset(&mut mid, 7, 0x0ac4)?,
            Some(Reading {
                slot: 0,
                kind: Kind::Headset,
                percent: Some(50),
            })
        );
        assert!(mid.0.is_empty());

        // Below 3310 mV means the headset is offline, not 0%.
        let mut offline = Script(std::collections::VecDeque::from([
            (hidpp_request(0xff, 0, 1, &[0, 0, 7]), vec![4, 0, 7]),
            (hidpp_request(0xff, 0, 0, &[0x10, 4]), vec![0, 0, 0]),
            (hidpp_request(0xff, 0, 0, &[0x10, 0]), vec![0, 0, 0]),
            (hidpp_request(0xff, 0, 0, &[0x1f, 0x20]), vec![5, 0, 0]),
            (hidpp_request(0xff, 5, 0, &[]), vec![0x0c, 0x80, 1]),
        ]));
        assert_eq!(logitech_headset(&mut offline, 7, 0x0ac4)?, None);
        assert_eq!(voltage_percent(4200, G535_VOLTAGE_CURVE), Some(100));
        assert_eq!(voltage_percent(3310, G535_VOLTAGE_CURVE), Some(0));
        assert_eq!(voltage_percent(3309, G535_VOLTAGE_CURVE), None);
        Ok(())
    }

    #[test]
    fn g305_uses_its_reported_battery_status_without_unified_battery() -> Result<()> {
        let profile = profile_path(r"\\?\hid#vid_046d&pid_c53f&mi_02#instance")
            .ok_or_else(|| anyhow::anyhow!("missing G305 receiver"))?;
        assert_eq!(profile.slots, 1);
        let mut wire = Script(std::collections::VecDeque::from([
            (hidpp_request(1, 0, 1, &[0, 0, 23]), vec![4, 2, 23]),
            (hidpp_request(1, 0, 0, &[0, 5]), vec![3, 0, 0]),
            (hidpp_request(1, 3, 2, &[]), vec![3]),
            (hidpp_request(1, 0, 0, &[0x10, 4]), vec![0, 0, 0]),
            (hidpp_request(1, 0, 0, &[0x10, 0]), vec![5, 0, 0]),
            (hidpp_request(1, 5, 0, &[]), vec![90, 50, 0]),
        ]));
        assert_eq!(
            logitech(&mut wire, 1, 23)?,
            Some(Reading {
                slot: 1,
                kind: Kind::Mouse,
                percent: Some(90),
            })
        );
        assert!(wire.0.is_empty());
        Ok(())
    }

    #[test]
    fn discrete_unified_levels_are_not_promoted_to_percentages() -> Result<()> {
        let mut wire = Script(std::collections::VecDeque::from([
            (hidpp_request(1, 0, 1, &[0, 0, 19]), vec![3, 0, 19]),
            (hidpp_request(1, 0, 0, &[0, 5]), vec![3, 0, 0]),
            (hidpp_request(1, 3, 2, &[]), vec![3]),
            (hidpp_request(1, 0, 0, &[0x10, 4]), vec![5, 0, 0]),
            (hidpp_request(1, 5, 0, &[]), vec![15, 0]),
            (hidpp_request(1, 5, 1, &[]), vec![0, 8, 0, 0]),
            (hidpp_request(1, 0, 0, &[0x10, 0]), vec![0, 0, 0]),
        ]));
        assert_eq!(logitech(&mut wire, 1, 19)?.and_then(|r| r.percent), None);
        assert!(wire.0.is_empty());
        Ok(())
    }

    #[test]
    fn battery_status_unknown_and_failure_values_stay_unknown() {
        for raw in [
            vec![],
            vec![90],
            vec![90, 50],
            vec![0, 0, 0],
            vec![101, 0, 0],
            vec![255, 0, 0],
            vec![90, 50, 5],
            vec![90, 50, 255],
        ] {
            assert_eq!(battery_status_percent(&raw), None, "{raw:?}");
        }
        assert_eq!(battery_status_percent(&[100, 90, 3]), Some(100));
        assert_eq!(battery_status_percent(&[20, 5, 0]), Some(20));
    }

    #[test]
    fn receiver_collections_share_only_the_same_physical_usb_instance() {
        let short = r"\\?\hid#vid_046d&pid_c53f&mi_02&col01#7&12345678&0&0000#{hid-guid}";
        let long = r"\\?\hid#vid_046d&pid_c53f&mi_02&col02#7&12345678&0&0001#{hid-guid}";
        assert_eq!(receiver_key(short), receiver_key(long));
        assert_ne!(
            receiver_key(short),
            receiver_key(&long.replace("12345678", "87654321"))
        );
        assert_ne!(
            receiver_key(short),
            receiver_key(&long.replace("mi_02", "mi_01"))
        );
        assert_eq!(
            receiver_key(short),
            receiver_key(&short.to_ascii_uppercase())
        );
        assert!(receiver_key(&short.replace("col01", "colzz")).is_none());
    }

    #[test]
    fn malformed_wrong_nonce_and_legacy_protocol_replies_fail_without_panicking() {
        struct Reply(Vec<u8>);
        impl Wire for Reply {
            fn exchange(&mut self, _: &[u8], _: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
                Ok(self.0.clone())
            }
        }
        for reply in [
            vec![],
            vec![0x11],
            vec![0x10, 1, 0, 0x1c, 4, 2, 22],
            vec![0x10, 1, 0x8f, 0, 0x1c, 1, 0],
        ] {
            assert!(logitech(&mut Reply(reply), 1, 23).is_err());
        }
    }
    #[test]
    fn receiver_discovery_sends_only_queries_and_preserves_an_exact_zero() -> Result<()> {
        let mut wire = Script(std::collections::VecDeque::from([
            (hidpp_request(1, 0, 1, &[0, 0, 42]), vec![4, 0, 42]),
            (hidpp_request(1, 0, 0, &[0, 5]), vec![3, 0, 0]),
            (hidpp_request(1, 3, 2, &[]), vec![3]),
            (hidpp_request(1, 0, 0, &[0x10, 4]), vec![5, 0, 0]),
            (hidpp_request(1, 5, 0, &[]), vec![15, 2]),
            (hidpp_request(1, 5, 1, &[]), vec![0, 1, 0, 0]),
        ]));
        let result = logitech(&mut wire, 1, 42)?;
        assert_eq!(
            result,
            Some(Reading {
                slot: 1,
                kind: Kind::Mouse,
                percent: Some(0)
            })
        );
        assert!(wire.0.is_empty());
        Ok(())
    }
    #[test]
    fn unknown_models_and_wrong_interfaces_are_never_probed() {
        assert!(profile_path(r"\\?\hid#vid_1038&pid_2202&mi_03#instance").is_some());
        for path in [
            r"\\?\hid#vid_1038&pid_2202&mi_00#instance",
            r"\\?\hid#vid_046d&pid_ffff&mi_02#instance",
            r"\\server\hid#vid_046d&pid_c52b&mi_02",
            r"C:\data",
        ] {
            assert!(profile_path(path).is_none());
        }
    }
    #[test]
    fn replies_must_belong_to_the_slot_feature_and_software() {
        let request = hidpp_request(1, 3, 1, &[]);
        let mut response = request;
        assert!(hidpp_matches(&request, &response));
        for index in [0, 1, 2, 3] {
            response = request;
            response[index] ^= 1;
            assert!(!hidpp_matches(&request, &response));
        }
        assert!(!hidpp_matches(&request, &request[..6]));
        let mut short = request[..7].to_vec();
        short[0] = 0x10;
        assert!(hidpp_matches(&request, &short));
        short[3] = 0x10; // A device event, not a reply for our software ID.
        assert!(!hidpp_matches(&request, &short));
    }
    #[test]
    fn approximate_levels_errors_and_zero_remain_distinct() {
        assert_eq!(unified_percent(&[15, 2], &[0, 1, 0, 0]), Some(0));
        assert_eq!(unified_percent(&[15, 0], &[0, 8, 0, 0]), None);
        assert_eq!(unified_percent(&[15, 2], &[101, 0, 0, 0]), None);
        assert_eq!(unified_percent(&[15, 2], &[50, 0, 4, 0]), None);
        let raw = [0, 0xb0, 0, 0, 3, 0, 0, 0];
        assert_eq!(
            nova(Model::NovaPercent, &raw).and_then(|r| r.percent),
            Some(0)
        );
        assert_eq!(
            nova(Model::NovaDiscrete, &raw).and_then(|r| r.percent),
            None
        );
        let mut offline = raw;
        offline[4] = 0;
        assert!(nova(Model::NovaPercent, &offline).is_none());
        assert!(nova(Model::NovaPercent, &[0xb0, 3]).is_none());
    }

    /// Replies captured from a Redragon M916 PRO 1K receiver (3554:F5D5).
    struct Compx(std::collections::VecDeque<(u8, Vec<u8>)>);
    impl Wire for Compx {
        fn exchange(&mut self, request: &[u8], matches: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
            let (command, reply) = self
                .0
                .pop_front()
                .ok_or_else(|| anyhow::anyhow!("unexpected device command"))?;
            assert_eq!(request, compx_request(command));
            ensure!(matches(&reply), "fixture response mismatch");
            Ok(reply)
        }
    }
    fn frame(hex: &str) -> Vec<u8> {
        hex.split('-')
            .map(|byte| u8::from_str_radix(byte, 16).unwrap_or_default())
            .collect()
    }
    const ONLINE: &str = "08-03-00-00-00-01-01-72-E8-E3-00-00-00-00-00-00-0B";
    const ASLEEP: &str = "08-03-00-00-00-01-00-72-E8-E3-00-00-00-00-00-00-0C";

    #[test]
    fn compx_requests_carry_the_vendor_checksum() {
        assert_eq!(
            compx_request(4),
            [8, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x49]
        );
        assert!(compx_matches(3, &frame(ONLINE)));
        let mut corrupted = frame(ONLINE);
        corrupted[6] = 2;
        assert!(!compx_matches(3, &corrupted));
        // An unsolicited status frame is not a reply to the battery query.
        assert!(!compx_matches(4, &frame(ONLINE)));
        assert!(!compx_matches(3, &frame(ONLINE)[..16]));
    }

    #[test]
    fn compx_reads_the_mouse_percentage_only_while_it_is_linked() -> Result<()> {
        for (battery, percent) in [
            ("08-04-00-00-00-02-23-00-0E-93-00-00-00-00-00-00-83", 35),
            ("08-04-00-00-00-02-5F-01-0F-EF-00-00-00-00-00-00-E9", 95),
        ] {
            let mut wire = Compx(std::collections::VecDeque::from([
                (3, frame(ONLINE)),
                (4, frame(battery)),
            ]));
            assert_eq!(
                compx(&mut wire)?,
                Some(Reading {
                    slot: 1,
                    kind: Kind::Mouse,
                    percent: Some(percent),
                })
            );
            assert!(wire.0.is_empty());
        }
        // Asleep: no battery query is sent and nothing is invented.
        let mut asleep = Compx(std::collections::VecDeque::from([(3, frame(ASLEEP))]));
        assert_eq!(compx(&mut asleep)?, None);
        let mut invalid = frame("08-04-00-00-00-02-65-00-0E-93-00-00-00-00-00-00-00");
        invalid[16] = compx_checksum(&invalid[..16]);
        let mut wire = Compx(std::collections::VecDeque::from([
            (3, frame(ONLINE)),
            (4, invalid),
        ]));
        assert!(compx(&mut wire).is_err());
        Ok(())
    }

    #[test]
    fn compx_receiver_is_probed_only_on_its_vendor_collection() {
        let path = r"\\?\hid#vid_3554&pid_f5d5&mi_01&col05#8&32a93cd8&0&0004#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let profile = profile_path(path);
        assert_eq!(profile.map(|p| p.model), Some(Model::Compx));
        assert!(profile_path(&path.replace("mi_01", "mi_00")).is_none());
        let Some(profile) = profile else { return };
        assert!(profile.accepts_collection(0xff02, 2, 17, 17, 0));
        assert!(!profile.accepts_collection(0xff03, 0, 8, 0, 0));
        assert!(!profile.accepts_collection(0xff02, 2, 17, 0, 0));
        assert_eq!(profile.output_report(17), 8);
    }

    struct MockFeature {
        replies: std::collections::VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
    }
    impl FeatureWire for MockFeature {
        fn set_feature(&mut self, report: &[u8]) -> Result<()> {
            self.sent.push(report.to_vec());
            Ok(())
        }
        fn get_feature(&mut self, report_id: u8, len: usize) -> Result<Vec<u8>> {
            let reply = self
                .replies
                .pop_front()
                .ok_or_else(|| anyhow::anyhow!("unexpected feature read"))?;
            assert_eq!(report_id, 0);
            assert_eq!(reply.len(), len);
            Ok(reply)
        }
        fn wait(&mut self, _: Duration) -> Result<()> {
            Ok(())
        }
    }

    fn razer_reply(status: u8, class: u8, cmd: u8, level: u8) -> Vec<u8> {
        let mut reply = vec![0u8; RAZER_REPORT_LEN];
        reply[1] = status;
        reply[2] = 0x1f;
        reply[6] = 0x02;
        reply[7] = class;
        reply[8] = cmd;
        reply[10] = level;
        reply[89] = razer_checksum(&reply[1..]);
        reply
    }

    #[test]
    fn razer_deathadder_v3_hyperspeed_reads_battery_and_handles_sleep_and_synapse() -> Result<()> {
        let path =
            r"\\?\hid#vid_1532&pid_00c5&mi_00#7&1234&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let profile = profile_path(path).ok_or_else(|| anyhow::anyhow!("missing Razer profile"))?;
        assert_eq!(profile.model, Model::Razer);
        assert!(profile.uses_feature_report());
        assert!(profile.accepts_collection(0x01, 0x02, 16, 0, 91));
        assert!(!profile.accepts_collection(0x01, 0x02, 16, 0, 0));
        assert_eq!(
            receiver_key(path),
            receiver_key(&path.replace("mi_00", "mi_02"))
        );

        // Busy reply, then Synapse foreign reply (triggers resend), then OK (level 0xCC = 80%).
        let mut wire = MockFeature {
            replies: std::collections::VecDeque::from([
                razer_reply(RAZER_STATUS_BUSY, RAZER_CLASS_MISC, RAZER_CMD_BATTERY, 0),
                razer_reply(RAZER_STATUS_OK, 0x00, 0x82, 0),
                razer_reply(RAZER_STATUS_OK, RAZER_CLASS_MISC, RAZER_CMD_BATTERY, 0xcc),
            ]),
            sent: Vec::new(),
        };
        assert_eq!(
            razer(&mut wire, 0x00c5)?,
            Some(Reading {
                slot: 1,
                kind: Kind::Mouse,
                percent: Some(80),
            })
        );
        assert_eq!(wire.sent.len(), 2);
        assert_eq!(wire.sent[0], razer_battery_request(0x1f));

        // Sleeping mouse reports raw level 0 -> None (grace window preserves last reading).
        let mut asleep = MockFeature {
            replies: std::collections::VecDeque::from([razer_reply(
                RAZER_STATUS_OK,
                RAZER_CLASS_MISC,
                RAZER_CMD_BATTERY,
                0,
            )]),
            sent: Vec::new(),
        };
        assert_eq!(razer(&mut asleep, 0x00c5)?, None);

        // Corrupted checksum fails cleanly.
        let mut bad = razer_reply(RAZER_STATUS_OK, RAZER_CLASS_MISC, RAZER_CMD_BATTERY, 0xff);
        bad[89] ^= 1;
        let mut corrupted = MockFeature {
            replies: std::collections::VecDeque::from([bad]),
            sent: Vec::new(),
        };
        assert!(razer(&mut corrupted, 0x00c5).is_err());
        Ok(())
    }

    #[test]
    fn yichip_keyboard_dongle_reads_battery_and_handles_sleep() -> Result<()> {
        let path = r"\\?\hid#vid_3151&pid_5026&mi_01&col02#7&1234&0&0001#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let profile =
            profile_path(path).ok_or_else(|| anyhow::anyhow!("missing Yichip profile"))?;
        assert_eq!(profile.model, Model::Yichip);
        assert!(profile.uses_feature_report());
        assert!(profile.accepts_collection(0xffff, 2, 65, 65, 65));
        assert!(!profile.accepts_collection(0xffff, 1, 65, 65, 65));
        assert!(!profile.accepts_collection(0xffff, 2, 65, 65, 0));

        // First read echoes 0xF7 (not ready), second returns keyboard 73%, link 0 (online).
        let echo = yichip_battery_request().to_vec();
        let mut ok_reply = vec![0u8; YICHIP_REPORT_LEN];
        ok_reply[1] = 0x01;
        ok_reply[2] = 73; // keyboard percent
        ok_reply[4] = 0; // keyboard link connected
        ok_reply[7] = 1; // paired keyboard
        let mut wire = MockFeature {
            replies: std::collections::VecDeque::from([echo, ok_reply]),
            sent: Vec::new(),
        };
        assert_eq!(
            yichip(&mut wire, Kind::Keyboard)?,
            Some(Reading {
                slot: 1,
                kind: Kind::Keyboard,
                percent: Some(73),
            })
        );
        assert_eq!(wire.sent.len(), 2);

        // Link byte != 0 means keyboard is asleep/off -> None.
        let mut offline_reply = vec![0u8; YICHIP_REPORT_LEN];
        offline_reply[1] = 0x01;
        offline_reply[2] = 73;
        offline_reply[4] = 1;
        offline_reply[7] = 1;
        let mut offline = MockFeature {
            replies: std::collections::VecDeque::from([offline_reply]),
            sent: Vec::new(),
        };
        assert_eq!(yichip(&mut offline, Kind::Keyboard)?, None);
        Ok(())
    }
}
