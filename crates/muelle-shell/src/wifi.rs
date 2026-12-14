//! Wi-Fi for the menu bar's network menu: the networks in range, joining
//! one, leaving it and turning Wi-Fi on or off.
//!
//! The driver can take seconds to answer, so every call here returns at once
//! and does its work on a thread of its own. What it learns goes into
//! [`snapshot`], and the window last given to [`refresh`] is posted its
//! message each time that changes.

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Devices::Radios::{Radio, RadioKind, RadioState},
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, HANDLE, HWND, LPARAM, WPARAM},
        NetworkManagement::WiFi::{
            DOT11_SSID, WLAN_AVAILABLE_NETWORK, WLAN_AVAILABLE_NETWORK_CONNECTED,
            WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST,
            WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO, WLAN_INTERFACE_INFO_LIST,
            WlanCloseHandle, WlanConnect, WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory,
            WlanGetAvailableNetworkList, WlanOpenHandle, WlanScan, dot11_BSS_type_infrastructure,
            wlan_connection_mode_profile, wlan_connection_mode_temporary_profile,
        },
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::{GUID, HSTRING},
};

/// Whether Wi-Fi is there and on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Power {
    /// Not read yet.
    #[default]
    Unknown,
    /// No Wi-Fi adapter.
    Missing,
    Off,
    On,
}

/// A network in range, once per name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    /// Signal quality, 0 to 100.
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    /// Windows has a profile for it: joining needs no password.
    pub saved: bool,
    profile: String,
}

impl WifiNetwork {
    /// Bars of the Wi-Fi icon, 1 to 4, for `signal`.
    #[must_use]
    pub fn bars(&self) -> u8 {
        bars(self.signal)
    }

    /// Whether joining it asks for a password, which only Windows' own list
    /// can take.
    #[must_use]
    pub fn needs_password(&self) -> bool {
        self.secured && !self.saved && !self.connected
    }
}

/// What the menu shows of Wi-Fi.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub power: Power,
    /// Connected network first, then by signal.
    pub networks: Vec<WifiNetwork>,
    /// Windows refused the list: location access is off for desktop apps.
    pub denied: bool,
    /// A scan is under way.
    pub scanning: bool,
    /// The network being joined.
    pub connecting: Option<String>,
}

static STATE: Mutex<Snapshot> = Mutex::new(Snapshot {
    power: Power::Unknown,
    networks: Vec::new(),
    denied: false,
    scanning: false,
    connecting: None,
});
static LISTENER: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicU32 = AtomicU32::new(0);
static SCANNING: AtomicBool = AtomicBool::new(false);

/// How long a scan takes to fill the list: Windows answers a scan within
/// four seconds.
const SCAN_WAIT: Duration = Duration::from_secs(4);
/// How long joining may take before the menu stops saying so.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// What is known of Wi-Fi now.
#[must_use]
pub fn snapshot() -> Snapshot {
    STATE.lock().map(|state| state.clone()).unwrap_or_default()
}

/// Reads Wi-Fi again and scans for networks, posting `message` to `window`
/// as results come in. Later calls here post to the same window.
pub fn refresh(window: isize, message: u32) {
    LISTENER.store(window, Ordering::Relaxed);
    MESSAGE.store(message, Ordering::Relaxed);
    if SCANNING.swap(true, Ordering::Relaxed) {
        return;
    }
    update(|state| state.scanning = true);
    spawn(|| {
        read();
        if let Some(client) = Client::open() {
            client.scan();
            thread::sleep(SCAN_WAIT);
        }
        read();
        SCANNING.store(false, Ordering::Relaxed);
        update(|state| state.scanning = false);
    });
}

/// Joins `network`. Returns `false`, doing nothing, when it needs a password.
pub fn connect(network: &WifiNetwork) -> bool {
    if network.needs_password() {
        return false;
    }
    if network.connected {
        return true;
    }
    let network = network.clone();
    update(|state| state.connecting = Some(network.ssid.clone()));
    spawn(move || {
        if let Some(client) = Client::open() {
            for interface in client.interfaces() {
                if client.connect(interface, &network) {
                    break;
                }
            }
        }
        let start = Instant::now();
        while start.elapsed() < CONNECT_WAIT {
            thread::sleep(Duration::from_millis(500));
            read();
            let joined = STATE.lock().is_ok_and(|state| {
                state
                    .networks
                    .iter()
                    .any(|other| other.ssid == network.ssid && other.connected)
            });
            if joined {
                break;
            }
        }
        update(|state| state.connecting = None);
    });
    true
}

/// Leaves the network Wi-Fi is connected to.
pub fn disconnect() {
    spawn(|| {
        if let Some(client) = Client::open() {
            for interface in client.interfaces() {
                // SAFETY: A live client handle and an interface it listed.
                unsafe { WlanDisconnect(client.0, &raw const interface, None) };
            }
        }
        thread::sleep(Duration::from_millis(500));
        read();
    });
}

/// Turns the Wi-Fi radio on or off, as Quick Settings' Wi-Fi button does.
pub fn set_power(on: bool) {
    update(|state| state.power = if on { Power::On } else { Power::Off });
    spawn(move || {
        let _ = set_radio(on);
        // The adapter comes back a moment after the radio.
        thread::sleep(Duration::from_millis(if on { 1500 } else { 300 }));
        read();
        if on && let Some(client) = Client::open() {
            client.scan();
            thread::sleep(SCAN_WAIT);
            read();
        }
    });
}

/// Bars of the Wi-Fi icon for a signal quality of 0 to 100, as the taskbar
/// shows them.
#[must_use]
pub fn bars(signal: u8) -> u8 {
    match signal {
        0..=24 => 1,
        25..=49 => 2,
        50..=74 => 3,
        _ => 4,
    }
}

fn spawn(work: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().name("wifi".into()).spawn(move || {
        // SAFETY: Paired with CoUninitialize below on this thread.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        work();
        if com {
            // SAFETY: Initialized above on this thread.
            unsafe { CoUninitialize() };
        }
    });
}

fn update(change: impl FnOnce(&mut Snapshot)) {
    let changed = STATE.lock().is_ok_and(|mut state| {
        let before = state.clone();
        change(&mut state);
        *state != before
    });
    if changed {
        notify();
    }
}

fn notify() {
    let window = LISTENER.load(Ordering::Relaxed);
    let message = MESSAGE.load(Ordering::Relaxed);
    if window != 0 && message != 0 {
        // SAFETY: Posting to a window handle; a gone window fails the call.
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0));
        }
    }
}

/// Reads the radio and the networks Windows has in range into the state.
fn read() {
    let power = radio_power();
    let client = Client::open();
    let interfaces = client.as_ref().map(Client::interfaces).unwrap_or_default();
    let power = match power {
        Power::Unknown if interfaces.is_empty() => Power::Missing,
        Power::Unknown => Power::On,
        power => power,
    };
    let (networks, denied) = match (&client, power) {
        (Some(client), Power::On) => {
            let mut denied = false;
            let mut all = Vec::new();
            for interface in interfaces {
                match client.networks(interface) {
                    Ok(found) => all.extend(found),
                    Err(code) => denied |= code == ERROR_ACCESS_DENIED.0,
                }
            }
            (merge(all), denied)
        }
        _ => (Vec::new(), false),
    };
    update(|state| {
        state.power = power;
        state.networks = networks;
        state.denied = denied;
    });
}

/// One entry per name: Windows lists a network once per profile and once
/// without. Connected first, then strongest first.
fn merge(found: Vec<WifiNetwork>) -> Vec<WifiNetwork> {
    let mut by_name: HashMap<String, WifiNetwork> = HashMap::new();
    for network in found {
        if network.ssid.is_empty() {
            continue;
        }
        match by_name.get_mut(&network.ssid) {
            Some(known) => {
                known.signal = known.signal.max(network.signal);
                known.connected |= network.connected;
                if network.saved && !known.saved {
                    known.saved = true;
                    known.profile = network.profile;
                }
            }
            None => {
                by_name.insert(network.ssid.clone(), network);
            }
        }
    }
    let mut networks: Vec<WifiNetwork> = by_name.into_values().collect();
    networks.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
    });
    networks
}

fn radio_power() -> Power {
    let radio = || -> windows::core::Result<Option<Radio>> {
        let radios = Radio::GetRadiosAsync()?.join()?;
        Ok(radios
            .into_iter()
            .find(|radio| radio.Kind().is_ok_and(|kind| kind == RadioKind::WiFi)))
    };
    match radio() {
        Ok(Some(radio)) => match radio.State() {
            Ok(RadioState::On) => Power::On,
            Ok(RadioState::Off | RadioState::Disabled) => Power::Off,
            _ => Power::Unknown,
        },
        Ok(None) => Power::Missing,
        Err(_) => Power::Unknown,
    }
}

fn set_radio(on: bool) -> windows::core::Result<()> {
    let _ = Radio::RequestAccessAsync()?.join()?;
    let radios = Radio::GetRadiosAsync()?.join()?;
    for radio in radios {
        if radio.Kind()? == RadioKind::WiFi {
            let state = if on { RadioState::On } else { RadioState::Off };
            let _ = radio.SetStateAsync(state)?.join()?;
        }
    }
    Ok(())
}

/// A WLAN API session.
struct Client(HANDLE);

impl Client {
    fn open() -> Option<Self> {
        let mut version = 0;
        let mut handle = HANDLE::default();
        // SAFETY: Out parameters for a new client handle, closed on drop.
        let status = unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) };
        (status == 0).then_some(Self(handle))
    }

    fn interfaces(&self) -> Vec<GUID> {
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        // SAFETY: A live handle; Windows allocates the list, freed below.
        if unsafe { WlanEnumInterfaces(self.0, None, &mut list) } != 0 || list.is_null() {
            return Vec::new();
        }
        // SAFETY: Windows fills `dwNumberOfItems` entries after the header.
        let guids = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            let first = (&raw const (*list).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
            std::slice::from_raw_parts(first, count)
                .iter()
                .map(|info| info.InterfaceGuid)
                .collect()
        };
        // SAFETY: Allocated by WlanEnumInterfaces above.
        unsafe { WlanFreeMemory(list.cast()) };
        guids
    }

    fn scan(&self) {
        for interface in self.interfaces() {
            // SAFETY: A live handle and an interface it listed.
            unsafe { WlanScan(self.0, &raw const interface, None, None, None) };
        }
    }

    fn networks(&self, interface: GUID) -> Result<Vec<WifiNetwork>, u32> {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        // SAFETY: A live handle and an interface it listed; Windows allocates
        // the list, freed below.
        let status = unsafe {
            WlanGetAvailableNetworkList(self.0, &raw const interface, 0, None, &mut list)
        };
        if status != 0 || list.is_null() {
            return Err(status);
        }
        // SAFETY: Windows fills `dwNumberOfItems` entries after the header.
        let networks = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            let first = (&raw const (*list).Network).cast::<WLAN_AVAILABLE_NETWORK>();
            std::slice::from_raw_parts(first, count)
                .iter()
                .map(network)
                .collect()
        };
        // SAFETY: Allocated by WlanGetAvailableNetworkList above.
        unsafe { WlanFreeMemory(list.cast()) };
        Ok(networks)
    }

    /// Joins `network` through its saved profile, or through a temporary one
    /// when it is open.
    fn connect(&self, interface: GUID, network: &WifiNetwork) -> bool {
        let (mode, profile) = if network.saved {
            (wlan_connection_mode_profile, network.profile.clone())
        } else {
            (
                wlan_connection_mode_temporary_profile,
                open_profile(&network.ssid),
            )
        };
        let profile = HSTRING::from(profile);
        let parameters = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: mode,
            strProfile: windows::core::PCWSTR(profile.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        // SAFETY: A live handle, an interface it listed, and parameters
        // whose profile string outlives the call.
        unsafe { WlanConnect(self.0, &raw const interface, &raw const parameters, None) == 0 }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // SAFETY: Opened by WlanOpenHandle, closed once.
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

fn network(entry: &WLAN_AVAILABLE_NETWORK) -> WifiNetwork {
    let profile_len = entry
        .strProfileName
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(entry.strProfileName.len());
    WifiNetwork {
        ssid: ssid(&entry.dot11Ssid),
        signal: entry.wlanSignalQuality.min(100) as u8,
        secured: entry.bSecurityEnabled.as_bool(),
        connected: entry.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        saved: entry.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0,
        profile: String::from_utf16_lossy(&entry.strProfileName[..profile_len]),
    }
}

fn ssid(ssid: &DOT11_SSID) -> String {
    let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
    String::from_utf8_lossy(&ssid.ucSSID[..len]).into_owned()
}

/// A profile for joining an open network once, without saving it.
fn open_profile(ssid: &str) -> String {
    let name = escape(ssid);
    format!(
        "<?xml version=\"1.0\"?>\
<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
<name>{name}</name>\
<SSIDConfig><SSID><name>{name}</name></SSID></SSIDConfig>\
<connectionType>ESS</connectionType><connectionMode>manual</connectionMode>\
<MSM><security><authEncryption><authentication>open</authentication>\
<encryption>none</encryption><useOneX>false</useOneX></authEncryption>\
</security></MSM></WLANProfile>"
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(ssid: &str, signal: u8, connected: bool, saved: bool) -> WifiNetwork {
        WifiNetwork {
            ssid: ssid.into(),
            signal,
            secured: true,
            connected,
            saved,
            profile: if saved { ssid.into() } else { String::new() },
        }
    }

    #[test]
    fn networks_show_once_connected_first_then_strongest() {
        let merged = merge(vec![
            named("Cafe", 40, false, false),
            named("Home", 30, true, true),
            named("Home", 35, false, false),
            named("Neighbour", 80, false, false),
            named("", 99, false, false),
        ]);
        let names: Vec<_> = merged.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Home", "Neighbour", "Cafe"]);
        assert_eq!(merged[0].signal, 35);
        assert!(merged[0].saved && merged[0].connected);
        assert_eq!(merged[0].profile, "Home");
    }

    #[test]
    fn only_new_secured_networks_need_a_password() {
        assert!(named("New", 50, false, false).needs_password());
        assert!(!named("Saved", 50, false, true).needs_password());
        let mut open = named("Open", 50, false, false);
        open.secured = false;
        assert!(!open.needs_password());
    }

    #[test]
    fn signal_maps_to_four_bars() {
        assert_eq!(
            [0, 24, 25, 50, 74, 75, 100].map(bars),
            [1, 1, 2, 3, 3, 4, 4]
        );
    }

    #[test]
    fn open_profiles_escape_the_name() {
        let profile = open_profile("A&B <\"x\">");
        assert!(profile.contains("<name>A&amp;B &lt;&quot;x&quot;&gt;</name>"));
        assert!(profile.contains("<authentication>open</authentication>"));
    }
}
