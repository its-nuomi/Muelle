//! Windows' power mode: the slider in the taskbar's battery flyout on
//! Windows 10 (hidden with the taskbar), Settings → Power on Windows 11.
//!
//! Each mode is an overlay on the Balanced plan; Windows offers none with any
//! other plan, and neither does the menu. The overlay calls are exported by
//! `powrprof.dll` since Windows 10 1709 without a header, so they are looked
//! up by name: where they are missing, the battery opens Windows' settings as
//! before.

use std::sync::OnceLock;

use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            Power::PowerGetActiveScheme,
        },
    },
    core::{GUID, s, w},
};

/// The Balanced plan, the only one with power modes.
const BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);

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

fn on_balanced_plan() -> bool {
    let mut plan: *mut GUID = std::ptr::null_mut();
    // SAFETY: Windows allocates the plan's GUID; it is read, then freed.
    unsafe {
        if PowerGetActiveScheme(None, &raw mut plan).is_err() || plan.is_null() {
            return false;
        }
        let balanced = *plan == BALANCED;
        LocalFree(Some(HLOCAL(plan.cast())));
        balanced
    }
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
