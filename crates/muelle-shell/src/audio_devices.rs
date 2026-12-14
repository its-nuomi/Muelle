//! The sound devices the menu bar's speaker lists, and choosing the one
//! Windows plays through or records from, as the taskbar's sound flyout
//! does (hidden with the taskbar).
//!
//! Listing uses Core Audio. Windows has no public call to choose the default
//! device: like EarTrumpet and the Sound control panel, this uses the
//! `PolicyConfig` object Windows itself uses, unchanged since Windows 7. If it
//! ever fails, the menu still lists the devices and its last item opens
//! Windows' sound settings.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
            MMDeviceEnumerator, eCapture, eCommunications, eConsole, eMultimedia, eRender,
        },
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ},
    },
    core::{GUID, HSTRING, PCWSTR},
};

/// `PKEY_Device_FriendlyName`: "Speakers (Realtek Audio)".
const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
/// `CPolicyConfigClient`.
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
/// Every use Windows has a default device for: apps, media and calls.
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];

/// Windows' own interface for its sound settings, with Windows' names.
#[allow(non_snake_case)]
mod policy {
    use std::ffi::c_void;

    use windows::{
        Win32::{Foundation::PROPERTYKEY, Media::Audio::ERole},
        core::{HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR},
    };
    use windows_core::interface;

    /// Only `SetDefaultEndpoint` is called; the others keep the table's
    /// order.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: IUnknown {
        unsafe fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        unsafe fn GetDeviceFormat(
            &self,
            device: PCWSTR,
            default: i32,
            format: *mut *mut c_void,
        ) -> HRESULT;
        unsafe fn ResetDeviceFormat(&self, device: PCWSTR) -> HRESULT;
        unsafe fn SetDeviceFormat(
            &self,
            device: PCWSTR,
            endpoint: *mut c_void,
            mix: *mut c_void,
        ) -> HRESULT;
        unsafe fn GetProcessingPeriod(
            &self,
            device: PCWSTR,
            default: i32,
            period: *mut i64,
            minimum: *mut i64,
        ) -> HRESULT;
        unsafe fn SetProcessingPeriod(&self, device: PCWSTR, period: *mut i64) -> HRESULT;
        unsafe fn GetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
        unsafe fn SetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
        unsafe fn GetPropertyValue(
            &self,
            device: PCWSTR,
            key: *const PROPERTYKEY,
            value: *mut c_void,
        ) -> HRESULT;
        unsafe fn SetPropertyValue(
            &self,
            device: PCWSTR,
            key: *const PROPERTYKEY,
            value: *mut c_void,
        ) -> HRESULT;
        unsafe fn SetDefaultEndpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
        unsafe fn SetEndpointVisibility(&self, device: PCWSTR, visible: i32) -> HRESULT;
    }

    /// The interface's methods are private to this module.
    ///
    /// # Safety
    /// `device` must point to a NUL-terminated id that outlives the call.
    pub(super) unsafe fn set_default(
        policy: &IPolicyConfig,
        device: PCWSTR,
        role: ERole,
    ) -> HRESULT {
        // SAFETY: Upheld by the caller.
        unsafe { policy.SetDefaultEndpoint(device, role) }
    }
}

use policy::IPolicyConfig;

/// Which way the sound goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Speakers and headphones.
    Output,
    /// Microphones.
    Input,
}

impl Flow {
    fn data(self) -> EDataFlow {
        match self {
            Self::Output => eRender,
            Self::Input => eCapture,
        }
    }
}

/// A sound device that is plugged in and enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Core Audio's endpoint id, for `set_default`.
    pub id: String,
    pub name: String,
    /// The one apps use now.
    pub default: bool,
}

/// The enabled devices of `flow`, in Windows' order; empty when Core Audio
/// cannot be read. Called on a thread with COM initialized, when the menu
/// opens: nothing is watched in the background.
#[must_use]
pub fn devices(flow: Flow) -> Vec<Device> {
    // SAFETY: Read-only Core Audio calls on objects that live through them.
    unsafe { read(flow) }.unwrap_or_default()
}

unsafe fn read(flow: Flow) -> windows::core::Result<Vec<Device>> {
    // SAFETY: COM is initialized on the caller's thread.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let current = enumerator
            .GetDefaultAudioEndpoint(flow.data(), eConsole)
            .ok()
            .and_then(|device| id_of(&device));
        let all = enumerator.EnumAudioEndpoints(flow.data(), DEVICE_STATE_ACTIVE)?;
        let mut devices = Vec::new();
        for at in 0..all.GetCount()? {
            let Ok(device) = all.Item(at) else {
                continue;
            };
            let Some(id) = id_of(&device) else {
                continue;
            };
            devices.push(Device {
                name: name_of(&device).unwrap_or_else(|| id.clone()),
                default: current.as_deref() == Some(id.as_str()),
                id,
            });
        }
        Ok(devices)
    }
}

fn id_of(device: &IMMDevice) -> Option<String> {
    // SAFETY: Core Audio allocates the id; it is copied, then freed.
    unsafe {
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const c_void));
        text
    }
}

fn name_of(device: &IMMDevice) -> Option<String> {
    // SAFETY: A read-only property store; the variant is cleared on drop.
    let value = unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .ok()?
            .GetValue(&FRIENDLY_NAME)
            .ok()?
    };
    Some(value.to_string()).filter(|name| !name.is_empty())
}

/// Makes the device `id` the one Windows uses for its flow, for apps, media
/// and calls alike, as choosing it in the taskbar's sound flyout does.
pub fn set_default(id: &str) -> windows::core::Result<()> {
    set_roles(id, &ROLES)
}

fn set_roles(id: &str, roles: &[ERole]) -> windows::core::Result<()> {
    let id = HSTRING::from(id);
    // SAFETY: `id` outlives the calls; the object is released on drop.
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        for &role in roles {
            policy::set_default(&policy, PCWSTR(id.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    /// Lists this PC's devices, then sets each use's default device to the
    /// one it already has: the call is checked and nothing changes.
    #[test]
    #[ignore = "Reads this PC's sound devices"]
    fn native_lists_devices_and_keeps_each_default() -> windows::core::Result<()> {
        // SAFETY: COM for this test thread; never uninitialized.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for flow in [Flow::Output, Flow::Input] {
            let devices = devices(flow);
            eprintln!("{flow:?}: {devices:#?}");
            assert!(devices.iter().filter(|device| device.default).count() <= 1);
            assert!(devices.iter().all(|device| !device.name.is_empty()));
            for role in ROLES {
                // SAFETY: COM is initialized on this thread.
                let current = unsafe {
                    let enumerator: IMMDeviceEnumerator =
                        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                    enumerator
                        .GetDefaultAudioEndpoint(flow.data(), role)
                        .ok()
                        .and_then(|device| id_of(&device))
                };
                if let Some(current) = current {
                    set_roles(&current, &[role])?;
                }
            }
        }
        Ok(())
    }
}
