//! Silent, one-shot Windows location detection for the Dock's weather card.
//!
//! Runs on a short-lived background EcoQoS worker only when weather is enabled
//! in automatic mode with no saved coordinates yet. Never steals focus, never
//! polls, and never infers location from IP addresses.
use muelle_config::{Language, WeatherCity, WeatherLocation};
use serde::Deserialize;
use std::{
    io::Read,
    path::Path,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Devices::Geolocation::{Geolocator, PositionAccuracy},
    Foundation::TimeSpan,
    Win32::{
        Foundation::E_ACCESSDENIED,
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
};
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};

const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const MAX_FIX_AGE_SECS: u64 = 5 * 60;
const MAX_FUTURE_SKEW_SECS: u64 = 15 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LocatedFix {
    pub(super) location: WeatherLocation,
    pub(super) city: Option<WeatherCity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocateError {
    Denied,
    Timeout,
    Unavailable,
}

impl LocateError {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Denied => "denied",
            Self::Timeout => "timeout",
            Self::Unavailable => "unavailable",
        }
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Balanced with `RoInitialize` on this short-lived worker thread.
        unsafe {
            RoUninitialize();
        }
    }
}

#[derive(Default)]
struct Wake {
    gate: Mutex<()>,
    changed: Condvar,
}

impl Wake {
    fn notify(&self) {
        let _guard = self
            .gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.changed.notify_all();
    }
}

fn wait<T: windows_core::RuntimeType + 'static>(
    operation: IAsyncOperation<T>,
    timeout: Duration,
) -> Result<T, LocateError> {
    let wake = Arc::new(Wake::default());
    let completed = wake.clone();
    operation
        .SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
            completed.notify();
            Ok(())
        }))
        .map_err(|_| LocateError::Unavailable)?;
    let until = Instant::now() + timeout;
    let mut guard = wake
        .gate
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        if Instant::now() >= until {
            drop(guard);
            let _ = operation.Cancel();
            return Err(LocateError::Timeout);
        }
        match operation.Status().map_err(|_| LocateError::Unavailable)? {
            AsyncStatus::Started => {
                let (next, _) = wake
                    .changed
                    .wait_timeout(guard, until.saturating_duration_since(Instant::now()))
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard = next;
            }
            _ => {
                drop(guard);
                return operation.GetResults().map_err(|error| {
                    if error.code() == E_ACCESSDENIED {
                        LocateError::Denied
                    } else {
                        LocateError::Unavailable
                    }
                });
            }
        }
    }
}

fn unix_from_filetime_ticks(ticks: i64, now_unix: u64) -> Option<u64> {
    let seconds = ticks
        .checked_sub(FILETIME_UNIX_EPOCH_TICKS)
        .filter(|value| *value > 0)?
        / 10_000_000;
    let seconds = u64::try_from(seconds).ok()?;
    (now_unix.saturating_sub(seconds) <= MAX_FIX_AGE_SECS
        && seconds <= now_unix.saturating_add(MAX_FUTURE_SKEW_SECS))
    .then_some(seconds)
}

fn language_code(language: Language) -> &'static str {
    match language {
        Language::Es => "es",
        Language::Fr => "fr",
        Language::De => "de",
        Language::Pt => "pt",
        Language::Ru => "ru",
        Language::Zh => "zh",
        Language::ZhTw => "zh-TW",
        Language::Hi => "hi",
        Language::Ar => "ar",
        Language::Bn => "bn",
        Language::Ko => "ko",
        Language::Fa => "fa",
        Language::Tr => "tr",
        Language::Auto | Language::En => "en",
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Locality {
    latitude: f64,
    longitude: f64,
    lookup_source: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    locality: String,
}

fn parse_locality(bytes: &[u8], fix: WeatherLocation) -> Option<WeatherCity> {
    let result: Locality = serde_json::from_slice(bytes).ok()?;
    if !matches!(
        result.lookup_source.as_str(),
        "coordinates" | "reverseGeocoding"
    ) {
        return None;
    }
    let name = if result.city.trim().is_empty() {
        result.locality.trim()
    } else {
        result.city.trim()
    };
    let city = WeatherCity::from_degrees(name.into(), result.latitude, result.longitude)?;
    (city.latitude_e2 == fix.latitude_e2 && city.longitude_e2 == fix.longitude_e2).then_some(city)
}

fn resolve_city(fix: WeatherLocation, language: Language) -> Option<WeatherCity> {
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(5))
        .user_agent(concat!("Muelle/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let mut url =
        reqwest::Url::parse("https://api.bigdatacloud.net/data/reverse-geocode-client").ok()?;
    url.query_pairs_mut().extend_pairs([
        (
            "latitude",
            format!("{:.2}", f64::from(fix.latitude_e2) / 100.0),
        ),
        (
            "longitude",
            format!("{:.2}", f64::from(fix.longitude_e2) / 100.0),
        ),
        ("localityLanguage", language_code(language).to_owned()),
    ]);
    let response = client
        .get(url)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .ok()?;
    let mut body = Vec::new();
    response.take(32_769).read_to_end(&mut body).ok()?;
    if body.len() > 32_768 {
        return None;
    }
    parse_locality(&body, fix)
}

/// Queries Windows' native `Geolocator` without stealing foreground focus or
/// triggering consent UI. Succeeds immediately when Windows allows desktop
/// location access; returns `Denied` when the user has disabled it in Windows.
pub(super) fn detect_windows_location(language: Language) -> Result<LocatedFix, LocateError> {
    // SAFETY: Initializes an MTA on this dedicated worker thread; `Apartment`
    // uninitializes it on every exit path.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| LocateError::Unavailable)?;
    let _apartment = Apartment;
    let locator = Geolocator::new().map_err(|_| LocateError::Unavailable)?;
    locator
        .SetDesiredAccuracy(PositionAccuracy::Default)
        .map_err(|_| LocateError::Unavailable)?;
    let operation = locator
        .GetGeopositionAsyncWithAgeAndTimeout(
            TimeSpan {
                Duration: (MAX_FIX_AGE_SECS as i64) * 10_000_000,
            },
            TimeSpan {
                Duration: 12 * 10_000_000,
            },
        )
        .map_err(|error| {
            if error.code() == E_ACCESSDENIED {
                LocateError::Denied
            } else {
                LocateError::Unavailable
            }
        })?;
    let position = wait(operation, Duration::from_secs(14))?;
    let coordinate = position
        .Coordinate()
        .map_err(|_| LocateError::Unavailable)?;
    let point = coordinate
        .Point()
        .and_then(|point| point.Position())
        .map_err(|_| LocateError::Unavailable)?;
    let ticks = coordinate
        .Timestamp()
        .map_err(|_| LocateError::Unavailable)?
        .UniversalTime;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| LocateError::Unavailable)?
        .as_secs();
    let updated_at = unix_from_filetime_ticks(ticks, now).ok_or(LocateError::Unavailable)?;
    let location = WeatherLocation::from_degrees(point.Latitude, point.Longitude, updated_at)
        .ok_or(LocateError::Unavailable)?;
    let city = resolve_city(location, language);
    Ok(LocatedFix { location, city })
}

/// Persists only `weatherLocation` and `weatherAutoCity` so manual cities and
/// all other user preferences remain untouched.
pub(super) fn save_auto_location(path: &Path, fix: &LocatedFix) -> anyhow::Result<()> {
    let mut patch = serde_json::Map::new();
    patch.insert(
        "weatherLocation".into(),
        serde_json::to_value(fix.location)?,
    );
    patch.insert("weatherAutoCity".into(), serde_json::to_value(&fix.city)?);
    muelle_config::update_preferences(path, patch)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_conversion_accepts_recent_fix_and_rejects_stale_or_far_future() {
        let now = 1_750_000_000u64;
        let fresh_ticks = FILETIME_UNIX_EPOCH_TICKS + (now as i64 - 60) * 10_000_000;
        assert_eq!(unix_from_filetime_ticks(fresh_ticks, now), Some(now - 60));

        let stale_ticks = FILETIME_UNIX_EPOCH_TICKS + (now as i64 - 400) * 10_000_000;
        assert_eq!(unix_from_filetime_ticks(stale_ticks, now), None);

        let future_ticks = FILETIME_UNIX_EPOCH_TICKS + (now as i64 + 1200) * 10_000_000;
        assert_eq!(unix_from_filetime_ticks(future_ticks, now), None);
    }

    #[test]
    fn reverse_geocode_rejects_ip_inference_and_mismatched_coordinates() {
        let Some(fix) = WeatherLocation::from_degrees(-12.05, -77.04, 1) else {
            panic!("valid fix");
        };
        let valid = br#"{"latitude":-12.05,"longitude":-77.04,"lookupSource":"coordinates","city":"Lima","locality":"Miraflores"}"#;
        assert_eq!(
            parse_locality(valid, fix).map(|c| c.label),
            Some("Lima".to_owned())
        );
        let ip_only = br#"{"latitude":-12.05,"longitude":-77.04,"lookupSource":"ip geolocation","city":"Lima"}"#;
        assert_eq!(parse_locality(ip_only, fix), None);
        let wrong_coords = br#"{"latitude":0.0,"longitude":0.0,"lookupSource":"coordinates","city":"Null Island"}"#;
        assert_eq!(parse_locality(wrong_coords, fix), None);
    }

    #[test]
    fn saving_auto_location_preserves_other_preferences() -> anyhow::Result<()> {
        struct Folder(std::path::PathBuf);
        impl Drop for Folder {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "muelle-auto-location-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir(&dir)?;
        let _guard = Folder(dir.clone());
        let path = dir.join("config.json");
        let original = muelle_config::Config {
            weather: true,
            icon_size: 60,
            language: Language::Es,
            ..Default::default()
        };
        muelle_config::save(&path, &original)?;
        let location = WeatherLocation::from_degrees(-13.63, -72.88, 1_750_000_000)
            .ok_or_else(|| anyhow::anyhow!("invalid location"))?;
        let city = WeatherCity::from_degrees("Abancay".into(), -13.63, -72.88);
        save_auto_location(
            &path,
            &LocatedFix {
                location,
                city: city.clone(),
            },
        )?;
        let loaded =
            muelle_config::load(&path)?.ok_or_else(|| anyhow::anyhow!("missing saved config"))?;
        assert_eq!(loaded.icon_size, 60);
        assert_eq!(loaded.language, Language::Es);
        assert_eq!(loaded.weather_location, Some(location));
        assert_eq!(loaded.weather_auto_city, city);
        assert_eq!(loaded.weather_city, None);
        Ok(())
    }
}
