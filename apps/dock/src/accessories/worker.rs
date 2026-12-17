use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, ensure};
use muelle_shell::accessories::{Endpoint, Kind, Snapshot, State, assemble};
use windows::{
    Devices::Enumeration::{
        DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
    },
    Foundation::{IPropertyValue, TypedEventHandler},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{Array, HSTRING, Interface},
};
use windows_collections::IIterable;

use super::{Frame, usb, visibility};

// Optional Windows compatibility property, not a device protocol or a public
// promise of battery support. Missing/invalid values remain unknown.
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const BT_ADDRESS: &str = "{2BD67D8B-8BEB-48D5-87E0-6CDA3428040A} 1";
const PRESENT: &str = "System.Devices.Present";
const CONTAINER: &str = "System.Devices.ContainerId";
const AEP_CONTAINER: &str = "System.Devices.Aep.ContainerId";
const AEP_ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const CATEGORY: &str = "System.Devices.Aep.Category";
const AEP: &str = "(System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\") AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True";
// Include Bluetooth, HID and MEDIA classes plus Bluetooth Classic/HFP/LE
// enumerator nodes (`BTHENUM`, `BTHLE`/`BTHLEDEVICE`, `BTHHFENUM`) where
// Windows keeps headphone and earbud batteries even under the System class
// or without a class GUID, leaving unrelated System devices out (#234).
const NODES: &str = "System.Devices.ClassGuid:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.ClassGuid:=\"{745a17a0-74d3-11d0-b6fe-00a0c90f57da}\" OR System.Devices.ClassGuid:=\"{4d36e96c-e325-11ce-bfc1-08002be10318}\" OR System.Devices.DeviceInstanceId:~<\"BTHENUM\" OR System.Devices.DeviceInstanceId:~<\"BTHLE\" OR System.Devices.DeviceInstanceId:~<\"BTHHFENUM\"";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Endpoint,
    Node,
    Usb,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Origin {
    source: Source,
    generation: u64,
}
pub(super) enum Event {
    Add(Origin, DeviceInformation),
    Update(Origin, DeviceInformationUpdate),
    Remove(Origin, DeviceInformationUpdate),
    Complete(Origin),
    Usb(usb::Completed),
    Visibility,
    AudioChanged,
    Stopped(Origin),
}
enum Subscription {
    Add(i64),
    Update(i64),
    Remove(i64),
    Complete(i64),
    Stop(i64),
}
struct Watch {
    origin: Origin,
    watcher: DeviceWatcher,
    tokens: Vec<Subscription>,
}

const SOURCES: [Source; 3] = [Source::Endpoint, Source::Node, Source::Usb];
const RECOVERY_DELAY: Duration = Duration::from_secs(60);

/// Only failed sources have a retry deadline. Healthy discovery remains purely
/// event-driven, and replacing a watcher invalidates its queued callbacks.
struct Discovery {
    watches: [Option<Watch>; 3],
    retry_at: [Option<Instant>; 3],
    failed: [bool; 3],
    generation: u64,
}
impl Discovery {
    fn new() -> Self {
        Self {
            watches: std::array::from_fn(|_| None),
            retry_at: [Some(Instant::now()); 3],
            failed: [false; 3],
            generation: 0,
        }
    }
    fn deadline(&self) -> Option<Instant> {
        self.retry_at.iter().flatten().copied().min()
    }
    fn retry(&mut self, tx: &SyncSender<Event>, full: &Arc<AtomicBool>) -> Result<()> {
        for source in SOURCES {
            let index = source as usize;
            if self.retry_at[index].is_none_or(|at| at > Instant::now()) {
                continue;
            }
            self.generation = self.generation.wrapping_add(1);
            match watch(source, self.generation, tx.clone(), full.clone()) {
                Ok(watch) => {
                    self.watches[index] = Some(watch);
                    self.retry_at[index] = None;
                    if self.failed[index] {
                        emit(&Frame::Diagnostic(format!(
                            "{source:?} discovery recovered"
                        )))?;
                    }
                    self.failed[index] = false;
                }
                Err(error) => {
                    self.retry_at[index] = Some(Instant::now() + RECOVERY_DELAY);
                    if !self.failed[index] {
                        emit(&Frame::Diagnostic(super::diagnostic(&format!(
                            "{source:?} discovery unavailable: {error:#}"
                        ))))?;
                    }
                    self.failed[index] = true;
                }
            }
        }
        ensure!(
            self.watches.iter().any(Option::is_some),
            "all accessory discovery sources unavailable"
        );
        Ok(())
    }
    fn accepts(&self, event: &Event) -> bool {
        match event {
            Event::Add(origin, _)
            | Event::Update(origin, _)
            | Event::Remove(origin, _)
            | Event::Complete(origin)
            | Event::Stopped(origin) => self.watches[origin.source as usize]
                .as_ref()
                .is_some_and(|watch| watch.origin == *origin),
            _ => true,
        }
    }
    fn stopped(&mut self, origin: Origin) -> Result<()> {
        let index = origin.source as usize;
        self.watches[index] = None;
        self.retry_at[index] = Some(Instant::now() + RECOVERY_DELAY);
        self.failed[index] = true;
        emit(&Frame::Diagnostic(format!(
            "{:?} discovery stopped; retry in 60 s",
            origin.source
        )))?;
        ensure!(
            self.watches.iter().any(Option::is_some),
            "all accessory discovery sources stopped"
        );
        Ok(())
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.watcher.Stop();
        for token in self.tokens.drain(..) {
            let _ = match token {
                Subscription::Add(token) => self.watcher.RemoveAdded(token),
                Subscription::Update(token) => self.watcher.RemoveUpdated(token),
                Subscription::Remove(token) => self.watcher.RemoveRemoved(token),
                Subscription::Complete(token) => self.watcher.RemoveEnumerationCompleted(token),
                Subscription::Stop(token) => self.watcher.RemoveStopped(token),
            };
        }
    }
}

fn send(tx: &SyncSender<Event>, full: &AtomicBool, event: Event) {
    if matches!(tx.try_send(event), Err(mpsc::TrySendError::Full(_))) {
        full.store(true, Ordering::Release);
    }
}

fn watch(
    source: Source,
    generation: u64,
    tx: SyncSender<Event>,
    full: Arc<AtomicBool>,
) -> Result<Watch> {
    let origin = Origin { source, generation };
    let props: IIterable<HSTRING> = match source {
        Source::Endpoint => vec![AEP_CONTAINER, AEP_ADDRESS, CONNECTED, CATEGORY, BATTERY],
        Source::Node => vec![CONTAINER, BATTERY, PRESENT, BT_ADDRESS],
        Source::Usb => vec![CONTAINER],
    }
    .into_iter()
    .map(HSTRING::from)
    .collect::<Vec<_>>()
    .into();
    let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(match source {
            Source::Endpoint => AEP.into(),
            Source::Node => NODES.into(),
            Source::Usb => usb::selector()?,
        }),
        &props,
        match source {
            Source::Endpoint => DeviceInformationKind::AssociationEndpoint,
            Source::Node => DeviceInformationKind::Device,
            Source::Usb => DeviceInformationKind::DeviceInterface,
        },
    )?;
    let mut watch = Watch {
        origin,
        watcher,
        tokens: Vec::with_capacity(5),
    };
    let (sender, overflow) = (tx.clone(), full.clone());
    watch.tokens.push(Subscription::Add(watch.watcher.Added(
        &TypedEventHandler::new(move |_, arg: windows::core::Ref<DeviceInformation>| {
            if let Some(info) = arg.as_ref() {
                send(&sender, &overflow, Event::Add(origin, info.clone()));
            }
            Ok(())
        }),
    )?));
    let (sender, overflow) = (tx.clone(), full.clone());
    watch
        .tokens
        .push(Subscription::Update(watch.watcher.Updated(
            &TypedEventHandler::new(move |_, arg: windows::core::Ref<DeviceInformationUpdate>| {
                if let Some(info) = arg.as_ref() {
                    send(&sender, &overflow, Event::Update(origin, info.clone()));
                }
                Ok(())
            }),
        )?));
    let (sender, overflow) = (tx.clone(), full.clone());
    watch
        .tokens
        .push(Subscription::Remove(watch.watcher.Removed(
            &TypedEventHandler::new(move |_, arg: windows::core::Ref<DeviceInformationUpdate>| {
                if let Some(info) = arg.as_ref() {
                    send(&sender, &overflow, Event::Remove(origin, info.clone()));
                }
                Ok(())
            }),
        )?));
    let (sender, overflow) = (tx.clone(), full.clone());
    watch
        .tokens
        .push(Subscription::Complete(watch.watcher.EnumerationCompleted(
            &TypedEventHandler::new(move |_, _| {
                send(&sender, &overflow, Event::Complete(origin));
                Ok(())
            }),
        )?));
    watch.tokens.push(Subscription::Stop(watch.watcher.Stopped(
        &TypedEventHandler::new(move |_, _| {
            send(&tx, &full, Event::Stopped(origin));
            Ok(())
        }),
    )?));
    watch.watcher.Start()?;
    Ok(watch)
}

fn property(info: &DeviceInformation, name: &str) -> Option<IPropertyValue> {
    info.Properties()
        .ok()?
        .Lookup(&HSTRING::from(name))
        .ok()?
        .cast()
        .ok()
}
fn container(info: &DeviceInformation, name: &str) -> Option<String> {
    let id = property(info, name)?.GetGuid().ok()?;
    (id != windows::core::GUID::zeroed()).then(|| format!("{id:?}"))
}

fn battery_percent(info: &DeviceInformation) -> Option<u8> {
    let value = property(info, BATTERY)?;
    let raw = value
        .GetUInt8()
        .ok()
        .map(i64::from)
        .or_else(|| value.GetUInt16().ok().map(i64::from))
        .or_else(|| value.GetUInt32().ok().map(i64::from))
        .or_else(|| value.GetInt32().ok().map(i64::from))?;
    (0..=100).contains(&raw).then_some(raw as u8)
}

fn normalize_bt_address(raw: &str) -> Option<String> {
    let hex: String = raw
        .chars()
        .filter(|c| !matches!(c, ':' | '-' | ' '))
        .collect();
    if hex.len() != 12 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let normalized = hex.to_ascii_uppercase();
    (normalized != "000000000000").then_some(normalized)
}

fn address_from_instance_id(instance_id: &str) -> Option<String> {
    let upper = instance_id.to_ascii_uppercase();
    let rest = upper.split_once("DEV_")?.1;
    let candidate = rest.split(['\\', '_', '&']).next()?;
    normalize_bt_address(candidate)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transport {
    Ble,
    Classic,
    Endpoint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BatteryReading {
    container: Option<String>,
    address: Option<String>,
    transport: Transport,
    present: Option<bool>,
    percent: u8,
}

fn node_transport(instance_id: &str) -> Transport {
    if instance_id
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("BTHLE"))
    {
        Transport::Ble
    } else {
        Transport::Classic
    }
}

#[derive(Default)]
struct TieredLevels {
    ble: BTreeSet<u8>,
    classic: BTreeSet<u8>,
    endpoint: BTreeSet<u8>,
}

impl TieredLevels {
    fn insert(&mut self, transport: Transport, percent: u8) {
        match transport {
            Transport::Ble => {
                self.ble.insert(percent);
            }
            Transport::Classic => {
                self.classic.insert(percent);
            }
            Transport::Endpoint => {
                self.endpoint.insert(percent);
            }
        }
    }

    fn best(&self) -> Option<&BTreeSet<u8>> {
        if !self.ble.is_empty() {
            Some(&self.ble)
        } else if !self.classic.is_empty() {
            Some(&self.classic)
        } else if !self.endpoint.is_empty() {
            Some(&self.endpoint)
        } else {
            None
        }
    }
}

/// Resolves live battery levels per endpoint `id`:
/// - Drops non-present (`Present == Some(false)`) PnP nodes so stale cached
///   registry values from disconnected devices never conflict with live ones.
/// - Prefers BLE GATT (1% precision) over Classic HFP (often 10%-stepped) over
///   AEP fallback so dual-mode earbuds do not falsely conflict across profiles.
/// - Falls back to normalized 48-bit Bluetooth MAC address when a device's
///   battery PnP node lives in a different container from its AEP endpoint.
fn resolve_battery_levels(
    readings: &[BatteryReading],
    endpoint_addresses: &BTreeMap<String, Vec<String>>,
) -> BTreeMap<String, BTreeSet<u8>> {
    let mut by_container: BTreeMap<&str, TieredLevels> = BTreeMap::new();
    let mut by_address: BTreeMap<&str, TieredLevels> = BTreeMap::new();
    for reading in readings {
        if reading.present == Some(false) || reading.percent > 100 {
            continue;
        }
        if let Some(id) = reading.container.as_deref() {
            by_container
                .entry(id)
                .or_default()
                .insert(reading.transport, reading.percent);
        }
        if let Some(addr) = reading.address.as_deref() {
            by_address
                .entry(addr)
                .or_default()
                .insert(reading.transport, reading.percent);
        }
    }
    let mut levels: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    for (id, tiered) in &by_container {
        if let Some(values) = tiered.best() {
            levels.insert((*id).to_owned(), values.clone());
        }
    }
    for (id, addresses) in endpoint_addresses {
        if levels.contains_key(id) {
            continue;
        }
        let mut combined = TieredLevels::default();
        for addr in addresses {
            if let Some(tiered) = by_address.get(addr.as_str()) {
                for &v in &tiered.ble {
                    combined.insert(Transport::Ble, v);
                }
                for &v in &tiered.classic {
                    combined.insert(Transport::Classic, v);
                }
                for &v in &tiered.endpoint {
                    combined.insert(Transport::Endpoint, v);
                }
            }
        }
        if let Some(values) = combined.best() {
            levels.insert(id.clone(), values.clone());
        }
    }
    levels
}

fn snapshot(
    endpoints: &BTreeMap<String, DeviceInformation>,
    nodes: &BTreeMap<String, DeviceInformation>,
    usb: &usb::Sources,
) -> Result<Snapshot> {
    let mut readings = Vec::new();
    for (instance_id, node) in nodes {
        let Some(percent) = battery_percent(node) else {
            continue;
        };
        let address = property(node, BT_ADDRESS)
            .and_then(|value| value.GetString().ok())
            .and_then(|raw| normalize_bt_address(&raw.to_string()))
            .or_else(|| address_from_instance_id(instance_id));
        readings.push(BatteryReading {
            container: container(node, CONTAINER),
            address,
            transport: node_transport(instance_id),
            present: property(node, PRESENT).and_then(|value| value.GetBoolean().ok()),
            percent,
        });
    }
    let mut found = Vec::new();
    let mut endpoint_addresses: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for info in endpoints.values() {
        let mut categories = Array::<HSTRING>::new();
        if let Some(value) = property(info, CATEGORY) {
            let _ = value.GetStringArray(&mut categories);
        }
        let Some(kind) = Kind::from_categories(
            &categories
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
        ) else {
            continue;
        };
        let id = container(info, AEP_CONTAINER)
            .unwrap_or_else(|| info.Id().map(|id| id.to_string()).unwrap_or_default());
        let Ok(name) = info.Name() else {
            continue;
        };
        let name: String = name
            .to_string()
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect();
        if id.is_empty() || id.len() > 512 || name.is_empty() {
            continue;
        }
        let connected = property(info, CONNECTED).and_then(|value| value.GetBoolean().ok());
        let address = property(info, AEP_ADDRESS)
            .and_then(|value| value.GetString().ok())
            .and_then(|raw| normalize_bt_address(&raw.to_string()));
        if connected == Some(true) {
            if let Some(addr) = &address {
                let entry = endpoint_addresses.entry(id.clone()).or_default();
                if !entry.contains(addr) {
                    entry.push(addr.clone());
                }
            }
            if let Some(percent) = battery_percent(info) {
                readings.push(BatteryReading {
                    container: Some(id.clone()),
                    address,
                    transport: Transport::Endpoint,
                    present: Some(true),
                    percent,
                });
            }
        }
        found.push(Endpoint {
            id,
            name,
            kind,
            connected,
        });
    }
    let levels = resolve_battery_levels(&readings, &endpoint_addresses);
    let mut devices = assemble(found, levels);
    for reading in usb.devices() {
        if let Some(existing) = devices.iter_mut().find(|device| device.id == reading.id) {
            if existing.percent.is_none() && !existing.conflicting {
                existing.percent = reading.percent;
            } else if reading.percent.is_some() && existing.percent != reading.percent {
                existing.percent = None;
                existing.conflicting = true;
            }
        } else {
            devices.push(reading.clone());
        }
    }
    devices.sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
    devices.truncate(muelle_shell::accessories::MAX_DEVICES);
    if devices.iter().any(|device| device.kind == Kind::Headset)
        && let Some(active) = muelle_shell::status::default_audio_container()
    {
        for device in &mut devices {
            device.active_audio = device.kind == Kind::Headset && device.id == active;
        }
    }
    Ok(Snapshot {
        state: State::Ready,
        devices,
        received_at: Some(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs()),
    })
}

pub(super) fn emit(frame: &Frame) -> Result<()> {
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, frame)?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(())
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Balanced initialization on this worker's MTA thread.
        unsafe {
            RoUninitialize();
        }
    }
}

pub fn run(visibility: Option<&str>) -> Result<()> {
    emit(&Frame::Busy)?;
    // SAFETY: This worker owns its MTA and exits independently of the UI.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
    let _apartment = Apartment;
    let (tx, rx) = mpsc::sync_channel(256);
    let full = Arc::new(AtomicBool::new(false));
    let visibility = visibility
        .map(|name| visibility::Watch::new(name, tx.clone(), full.clone()))
        .transpose()?;
    let mut discovery = Discovery::new();
    let mut usb = usb::Sources::default();
    let (mut endpoints, mut nodes) = (BTreeMap::new(), BTreeMap::new());
    let mut deadline = Some(Instant::now() + Duration::from_millis(120));
    let mut busy = true;
    let mut last: Option<Snapshot> = None;
    loop {
        ensure!(
            !full.load(Ordering::Acquire),
            "accessory event queue overflow"
        );
        if discovery.deadline().is_some_and(|at| at <= Instant::now()) {
            if !busy {
                emit(&Frame::Busy)?;
                busy = true;
            }
            discovery.retry(&tx, &full)?;
            deadline.get_or_insert_with(|| Instant::now() + Duration::from_millis(120));
        }
        if usb.expire() {
            deadline.get_or_insert_with(|| Instant::now() + Duration::from_millis(120));
        }
        let active = visibility.as_ref().is_none_or(visibility::Watch::active);
        if active {
            usb.schedule(&tx, &full)?;
        }
        let wake = deadline
            .into_iter()
            .chain(active.then(|| usb.deadline()).flatten())
            .chain(usb.expiry_deadline())
            .chain(discovery.deadline())
            .min();
        let event = if let Some(at) = wake {
            match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(event) => Some(event),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(error) => return Err(error.into()),
            }
        } else {
            Some(rx.recv()?)
        };
        let Some(event) = event else {
            if deadline.is_none_or(|at| at > Instant::now()) {
                continue;
            }
            deadline = None;
            // Publish healthy sources independently; an unavailable Bluetooth
            // enumerator must never suppress a valid USB mouse reading.
            let mut current = snapshot(&endpoints, &nodes, &usb)?;
            if let Some(previous) = &last
                && current.devices == previous.devices
            {
                current.received_at = previous.received_at;
            }
            emit(&Frame::Ready(current.clone()))?;
            last = Some(current);
            busy = false;
            continue;
        };
        if !discovery.accepts(&event) {
            continue;
        }
        if matches!(event, Event::Visibility) {
            continue;
        }
        if !busy {
            emit(&Frame::Busy)?;
            busy = true;
        }
        deadline.get_or_insert_with(|| Instant::now() + Duration::from_millis(120));
        match event {
            Event::Visibility | Event::AudioChanged => {}
            Event::Add(
                Origin {
                    source: Source::Usb,
                    ..
                },
                info,
            ) => {
                let path = info.Id()?.to_string();
                let id = container(&info, CONTAINER).unwrap_or_else(|| path.clone());
                if id.len() <= 500 {
                    usb.add(path, id);
                }
            }
            Event::Update(
                Origin {
                    source: Source::Usb,
                    ..
                },
                _,
            ) => {}
            Event::Remove(
                Origin {
                    source: Source::Usb,
                    ..
                },
                info,
            ) => usb.remove(&info.Id()?.to_string()),
            Event::Usb(result) => {
                if let Some(message) = usb.complete(result) {
                    emit(&Frame::Diagnostic(super::diagnostic(&message)))?;
                }
            }
            Event::Add(aep, info) => {
                let target = if aep.source == Source::Endpoint {
                    &mut endpoints
                } else {
                    &mut nodes
                };
                target.insert(info.Id()?.to_string(), info);
                ensure!(target.len() <= 512, "accessory cache exceeded its limit");
            }
            Event::Update(aep, update) => {
                if let Some(info) = (if aep.source == Source::Endpoint {
                    &endpoints
                } else {
                    &nodes
                })
                .get(&update.Id()?.to_string())
                {
                    info.Update(&update)?;
                }
            }
            Event::Remove(aep, update) => {
                (if aep.source == Source::Endpoint {
                    &mut endpoints
                } else {
                    &mut nodes
                })
                .remove(&update.Id()?.to_string());
            }
            Event::Complete(_) => {}
            Event::Stopped(origin) => {
                discovery.stopped(origin)?;
                match origin.source {
                    Source::Endpoint => endpoints.clear(),
                    Source::Node => nodes.clear(),
                    Source::Usb => usb.clear(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_earbuds_battery_across_ble_hfp_stale_nodes_and_mac_fallback() {
        // 1. Stale disconnected node (Present == false) must not poison live HFP node.
        let levels = resolve_battery_levels(
            &[
                BatteryReading {
                    container: Some("c-stale".into()),
                    address: None,
                    transport: Transport::Classic,
                    present: Some(false),
                    percent: 30,
                },
                BatteryReading {
                    container: Some("c-stale".into()),
                    address: None,
                    transport: Transport::Classic,
                    present: Some(true),
                    percent: 80,
                },
                // 2. Dual-mode earbuds: BLE GATT (1% precision: 84%) beats coarse HFP (80%).
                BatteryReading {
                    container: Some("c-dual".into()),
                    address: Some("AABBCCDDEEFF".into()),
                    transport: Transport::Classic,
                    present: Some(true),
                    percent: 80,
                },
                BatteryReading {
                    container: Some("c-dual".into()),
                    address: Some("AABBCCDDEEFF".into()),
                    transport: Transport::Ble,
                    present: Some(true),
                    percent: 84,
                },
                // 3. BLE battery node in a separate PnP container matched by Bluetooth MAC.
                BatteryReading {
                    container: Some("c-ble-only".into()),
                    address: Some("947BAEB1B871".into()),
                    transport: Transport::Ble,
                    present: Some(true),
                    percent: 72,
                },
                // 4. Endpoint AEP battery fallback when no PnP node has battery.
                BatteryReading {
                    container: Some("c-aep".into()),
                    address: None,
                    transport: Transport::Endpoint,
                    present: Some(true),
                    percent: 65,
                },
            ],
            &BTreeMap::from([("c-classic-aep".into(), vec!["947BAEB1B871".into()])]),
        );

        assert_eq!(levels.get("c-stale"), Some(&BTreeSet::from([80])));
        assert_eq!(levels.get("c-dual"), Some(&BTreeSet::from([84])));
        assert_eq!(levels.get("c-classic-aep"), Some(&BTreeSet::from([72])));
        assert_eq!(levels.get("c-aep"), Some(&BTreeSet::from([65])));
    }

    #[test]
    fn normalizes_bluetooth_addresses_and_extracts_dev_instance_mac() {
        assert_eq!(
            normalize_bt_address("94:7b:ae:b1:b8:71").as_deref(),
            Some("947BAEB1B871")
        );
        assert_eq!(
            normalize_bt_address("2C-6D-C1-DC-D9-AC").as_deref(),
            Some("2C6DC1DCD9AC")
        );
        assert_eq!(normalize_bt_address("00:00:00:00:00:00"), None);
        assert_eq!(normalize_bt_address("not-a-mac"), None);
        assert_eq!(
            address_from_instance_id(r"BTHLE\Dev_947baeb1b871\8&1234&0&947baeb1b871").as_deref(),
            Some("947BAEB1B871")
        );
        assert_eq!(
            node_transport(r"BTHLEDEVICE\{0000180f-0000-1000-8000-00805f9b34fb}\7&1"),
            Transport::Ble
        );
        assert_eq!(
            node_transport(r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}\7&1"),
            Transport::Classic
        );
    }

    #[test]
    #[ignore = "Own metadata watchers only; never opens HID data handles"]
    fn accessory_discovery_recovers_only_the_stopped_source() -> Result<()> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let _apartment = Apartment;
        let (tx, rx) = mpsc::sync_channel(256);
        let full = Arc::new(AtomicBool::new(false));
        let mut discovery = Discovery::new();
        discovery.retry(&tx, &full)?;
        let origins: Vec<_> = discovery
            .watches
            .iter()
            .map(|watch| watch.as_ref().map(|w| w.origin))
            .collect();
        let usb = discovery.watches[Source::Usb as usize]
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("USB metadata watcher unavailable"))?;
        let old = usb.origin;
        usb.watcher.Stop()?;
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let event = rx.recv_timeout(end.saturating_duration_since(Instant::now()))?;
            if let Event::Stopped(origin) = event
                && origin == old
            {
                discovery.stopped(origin)?;
                break;
            }
        }
        assert!(!discovery.accepts(&Event::Complete(old)));
        assert!(
            discovery
                .deadline()
                .is_some_and(|at| at > Instant::now() + Duration::from_secs(59))
        );
        // Move only the test's recovery deadline; production waits one minute.
        discovery.retry_at[Source::Usb as usize] = Some(Instant::now());
        discovery.retry(&tx, &full)?;
        assert!(!discovery.accepts(&Event::Complete(old)));
        let current = discovery.watches[Source::Usb as usize]
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("USB watcher did not recover"))?
            .origin;
        assert!(discovery.accepts(&Event::Complete(current)));
        for source in [Source::Endpoint, Source::Node] {
            assert!(
                discovery.watches[source as usize]
                    .as_ref()
                    .map(|w| w.origin)
                    == origins[source as usize]
            );
        }
        assert!(discovery.deadline().is_none());
        ensure!(
            !full.load(Ordering::Acquire),
            "discovery fixture queue overflow"
        );
        Ok(())
    }

    #[test]
    #[ignore = "Enumerates allowlisted Windows USB metadata; never sends HID queries"]
    fn accessory_usb_discovery_enumerates_allowlist() -> Result<()> {
        // Own MTA, watcher and callbacks. No Sources pool or data handle exists.
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        let _apartment = Apartment;
        let (tx, rx) = mpsc::sync_channel(256);
        let full = Arc::new(AtomicBool::new(false));
        let _watch = watch(Source::Usb, 1, tx, full.clone())?;
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            match rx.recv_timeout(end.saturating_duration_since(Instant::now()))? {
                Event::Complete(Origin {
                    source: Source::Usb,
                    ..
                }) => break,
                Event::Stopped(_) => anyhow::bail!("USB discovery stopped before completing"),
                _ => {}
            }
        }
        ensure!(
            !full.load(Ordering::Acquire),
            "USB discovery queue overflow"
        );
        Ok(())
    }
}
