//! The raw value Windows sends for `GUID_ENERGY_SAVER_STATUS` and the legacy
//! `GUID_POWER_SAVING_STATUS` at registration, plus the effective power mode.

use std::{ffi::c_void, thread::sleep, time::Duration};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, HANDLE},
        System::Power::{
            DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING,
            PowerSettingRegisterNotification,
        },
        UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE},
    },
    core::GUID,
};

const ENERGY: GUID = GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);
const LEGACY: GUID = GUID::from_u128(0xe00958c0_c213_4ace_ac77_fecced2eeea5);

unsafe extern "system" fn changed(context: *const c_void, kind: u32, data: *const c_void) -> u32 {
    if kind == PBT_POWERSETTINGCHANGE && !data.is_null() {
        // SAFETY: Windows supplies the setting for this callback.
        unsafe {
            let s = data as *const POWERBROADCAST_SETTING;
            let len = std::ptr::addr_of!((*s).DataLength).read_unaligned();
            let value = std::ptr::addr_of!((*s).Data).cast::<u32>().read_unaligned();
            let name = if context.is_null() {
                "GUID_ENERGY_SAVER_STATUS"
            } else {
                "GUID_POWER_SAVING_STATUS"
            };
            println!("{name}: length {len}, value {value}");
        }
    }
    0
}

#[link(name = "powrprof")]
unsafe extern "system" {
    fn PowerRegisterForEffectivePowerModeNotifications(
        version: u32,
        callback: unsafe extern "system" fn(i32, *const c_void),
        context: *const c_void,
        handle: *mut *mut c_void,
    ) -> i32;
}

unsafe extern "system" fn mode(mode: i32, _: *const c_void) {
    let name = match mode {
        0 => "BatterySaver",
        1 => "BetterBattery",
        2 => "Balanced",
        3 => "HighPerformance",
        4 => "MaxPerformance",
        5 => "GameMode",
        6 => "MixedReality",
        7 => "BalancedLowPower",
        8 => "EnergySaverStandard",
        9 => "EnergySaverHighSavings",
        _ => "?",
    };
    println!("effective power mode: {mode} ({name})");
}

fn main() {
    for (setting, context) in [
        (ENERGY, std::ptr::null_mut()),
        (LEGACY, std::ptr::dangling_mut::<c_void>()),
    ] {
        let subscription = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: context,
        };
        let mut handle = std::ptr::null_mut();
        // SAFETY: Windows copies the subscription.
        let result = unsafe {
            PowerSettingRegisterNotification(
                &setting,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw const subscription).cast_mut().cast()),
                &mut handle,
            )
        };
        if result != ERROR_SUCCESS {
            println!("register failed: {result:?}");
        }
    }
    let mut handle = std::ptr::null_mut();
    // SAFETY: Version 2 includes the energy saver modes; callback is static.
    let hr = unsafe {
        PowerRegisterForEffectivePowerModeNotifications(2, mode, std::ptr::null(), &mut handle)
    };
    if hr != 0 {
        println!("effective power mode registration failed {hr:#x}");
    }
    sleep(Duration::from_millis(700));
}
