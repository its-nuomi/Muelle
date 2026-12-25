//! Windows' power mode: the slider in the taskbar's battery flyout on
//! Windows 10 (hidden with the taskbar), Settings → Power on Windows 11.
//!
//! Each mode is an overlay on the Balanced plan; Windows offers none with any
//! other plan, and neither does the menu. The overlay calls are exported by
//! `powrprof.dll` since Windows 10 1709 without a header, so they are looked
//! up by name: where they are missing, the battery opens Windows' settings as
//! before.

use std::{fs, path::PathBuf, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Power::{
                PowerGetActiveScheme, PowerReadDCValueIndex, PowerSetActiveScheme,
                PowerWriteDCValueIndex,
            },
        },
    },
    core::{GUID, s, w},
};

/// The Balanced plan, the only one with power modes.
const BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
/// The Energy Saver subgroup and battery threshold setting.
const SUB_ENERGYSAVER: GUID = GUID::from_u128(0xde830923_a562_41af_a086_e3a2c6bad2da);
const ESBATTTHRESHOLD: GUID = GUID::from_u128(0xe69653ca_cf7f_4f05_aa73_cb833fa90ad4);
const DEFAULT_THRESHOLD: u32 = 20;

/// A power mode, in the slider's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerMode {
    /// Longer battery: "Best power efficiency" / "Better battery".
    Efficiency,
    /// Windows' recommended mode: "Balanced" / "Better performance".
    Balanced,
    /// "Best performance".
    Performance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaverState {
    pub enabled: bool,
    pub can_toggle: bool,
}

impl PowerMode {
    pub const ALL: [Self; 3] = [Self::Efficiency, Self::Balanced, Self::Performance];

    const fn overlay(self) -> GUID {
        match self {
            Self::Efficiency => GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
            Self::Balanced => GUID::zeroed(),
            Self::Performance => GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
        }
    }

    fn from_overlay(overlay: GUID) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.overlay() == overlay)
    }
}

type GetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
type SetOverlay = unsafe extern "system" fn(GUID) -> u32;

struct Overlay {
    get: GetOverlay,
    set: SetOverlay,
}

fn overlay() -> Option<&'static Overlay> {
    static CALLS: OnceLock<Option<Overlay>> = OnceLock::new();
    CALLS
        .get_or_init(|| {
            // SAFETY: `powrprof.dll` from System32 stays loaded for the process;
            // both exports have the signatures above (one GUID, by pointer or
            // by value, and a Win32 error code).
            unsafe {
                let module =
                    LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
                let get = GetProcAddress(module, s!("PowerGetEffectiveOverlayScheme"))?;
                let set = GetProcAddress(module, s!("PowerSetActiveOverlayScheme"))?;
                Some(Overlay {
                    get: std::mem::transmute::<unsafe extern "system" fn() -> isize, GetOverlay>(
                        get,
                    ),
                    set: std::mem::transmute::<unsafe extern "system" fn() -> isize, SetOverlay>(
                        set,
                    ),
                })
            }
        })
        .as_ref()
}

fn active_scheme() -> Option<GUID> {
    let mut plan: *mut GUID = std::ptr::null_mut();
    // SAFETY: Windows allocates the plan's GUID; it is read, then freed.
    unsafe {
        if PowerGetActiveScheme(None, &raw mut plan).is_err() || plan.is_null() {
            return None;
        }
        let scheme = *plan;
        LocalFree(Some(HLOCAL(plan.cast())));
        Some(scheme)
    }
}

fn on_balanced_plan() -> bool {
    active_scheme().is_some_and(|scheme| scheme == BALANCED)
}

/// The power modes Windows offers now, and the one in effect: `None` when it
/// offers none (another plan than Balanced, or a Windows without them). The
/// mode in effect is `None` while battery saver overrides it.
#[must_use]
pub fn current() -> Option<Option<PowerMode>> {
    let calls = overlay()?;
    if !on_balanced_plan() {
        return None;
    }
    let mut effective = GUID::zeroed();
    // SAFETY: A read into a GUID that lives through the call.
    let read = unsafe { (calls.get)(&raw mut effective) };
    Some(
        (read == 0)
            .then(|| PowerMode::from_overlay(effective))
            .flatten(),
    )
}

/// Puts Windows in `mode`, for the power source in use, as its slider does.
pub fn set(mode: PowerMode) -> bool {
    // SAFETY: The GUID is passed by value.
    overlay().is_some_and(|calls| unsafe { (calls.set)(mode.overlay()) } == 0)
}

/// Current battery saver state and whether the user can toggle it now.
#[must_use]
pub fn saver() -> Option<SaverState> {
    let battery = crate::system::battery()?;
    Some(SaverState {
        enabled: battery.saver,
        can_toggle: !battery.charging,
    })
}

fn original_path() -> Option<PathBuf> {
    Some(
        muelle_config::default_path()
            .parent()?
            .join("battery-saver-threshold.txt"),
    )
}

fn saved_original() -> Option<u32> {
    fs::read_to_string(original_path()?)
        .ok()?
        .trim()
        .parse()
        .ok()
        .filter(|value| *value <= 100)
}

fn save_original(value: u32) -> bool {
    let Some(path) = original_path() else {
        return false;
    };
    if let Some(parent) = path.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    fs::write(path, value.to_string()).is_ok()
}

fn forget_original() {
    if let Some(path) = original_path() {
        let _ = fs::remove_file(path);
    }
}

fn read_threshold() -> Option<u32> {
    let scheme = active_scheme()?;
    let mut value = 0u32;
    // SAFETY: the scheme and setting GUIDs live through the call.
    unsafe {
        (PowerReadDCValueIndex(
            None,
            Some(&scheme),
            Some(&SUB_ENERGYSAVER),
            Some(&ESBATTTHRESHOLD),
            &mut value,
        ) == 0)
            .then_some(value)
    }
}

fn write_threshold(value: u32) -> bool {
    let Some(scheme) = active_scheme() else {
        return false;
    };
    // SAFETY: the scheme and setting GUIDs live through both calls.
    let written = unsafe {
        PowerWriteDCValueIndex(
            None,
            &scheme,
            Some(&SUB_ENERGYSAVER),
            Some(&ESBATTTHRESHOLD),
            value,
        )
    };
    if written != 0 {
        return false;
    }
    // SAFETY: the scheme lives through the call.
    (unsafe { PowerSetActiveScheme(None, Some(&scheme)) }).0 == 0
}

fn threshold_when_off(original: u32, battery_percent: Option<u32>) -> u32 {
    match battery_percent {
        Some(0) => 1,
        Some(percent) if percent <= original => percent - 1,
        _ => original,
    }
}

/// Turns battery saver on or off. The user's threshold is saved before
/// enabling and restored when it is turned off.
pub fn set_saver(on: bool) -> bool {
    let Some(battery) = crate::system::battery() else {
        return false;
    };
    if battery.charging {
        return false;
    }
    let original = match saved_original() {
        Some(original) => original,
        None => {
            let Some(current) = read_threshold() else {
                return false;
            };
            if current < 100 {
                current
            } else {
                DEFAULT_THRESHOLD
            }
        }
    };
    let target = if on {
        100
    } else {
        threshold_when_off(original, Some(u32::from(battery.percent)))
    };
    if target != original && !save_original(original) {
        return false;
    }
    if !write_threshold(target) {
        return false;
    }
    if target == original {
        forget_original();
    }
    true
}

/// Restores the user's threshold after Muelle changed it, for example when
/// the charger is connected or the dock quits.
pub fn restore_saver() {
    let Some(original) = saved_original() else {
        return;
    };
    if write_threshold(original) {
        forget_original();
    } else {
        crate::log::line("ahorro de batería: no se pudo restaurar el umbral original");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_is_its_own_overlay() {
        for mode in PowerMode::ALL {
            assert_eq!(PowerMode::from_overlay(mode.overlay()), Some(mode));
        }

        assert_eq!(
            PowerMode::from_overlay(GUID::from_u128(0x3af9b8d9_7c97_431d_ad78_34a8bfea439f)),
            None
        );
    }

    #[test]
    fn turning_saver_off_keeps_the_threshold_below_the_charge() {
        assert_eq!(threshold_when_off(30, Some(80)), 30);
        assert_eq!(threshold_when_off(30, Some(25)), 24);
        assert_eq!(threshold_when_off(30, Some(0)), 1);
        assert_eq!(threshold_when_off(30, None), 30);
    }

    /// Reads the mode, then sets the same mode again: the call is checked and
    /// nothing changes.
    #[test]
    #[ignore = "Reads this PC's power mode"]
    fn native_reads_and_keeps_the_power_mode() {
        let state = current();
        eprintln!("power mode: {state:?}");
        if let Some(Some(mode)) = state {
            assert!(set(mode));
            assert_eq!(current(), Some(Some(mode)));
        }
    }
}
