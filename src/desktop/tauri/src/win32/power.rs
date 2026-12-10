use std::sync::{
    atomic::{AtomicBool, Ordering},
    OnceLock,
};

use windows::{
    core::{Owned, GUID},
    Devices::Power::Battery as WinRtBattery,
    System::Power::BatteryStatus,
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        System::Power::{
            GetPwrCapabilities, GetSystemPowerStatus, RegisterPowerSettingNotification,
            HPOWERNOTIFY, POWERBROADCAST_SETTING, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
        },
        UI::WindowsAndMessaging::{
            PBT_APMPOWERSTATUSCHANGE, PBT_POWERSETTINGCHANGE, REGISTER_NOTIFICATION_FLAGS,
            WM_POWERBROADCAST,
        },
    },
};

use super::message_window::{self, WindowMessages};

const CHARGING_FLAG: u8 = 8;
const NO_SYSTEM_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;
const DEVICE_NOTIFY_WINDOW_HANDLE: REGISTER_NOTIFICATION_FLAGS = REGISTER_NOTIFICATION_FLAGS(0);
const GUID_POWER_SAVING_STATUS: GUID = GUID::from_u128(0xe00958c0_c213_4ace_ac77_fecced2eeea5);

static ON_LOW_POWER_CHANGE: OnceLock<fn(bool)> = OnceLock::new();
static LAST_LOW_POWER: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PowerSource {
    pub(crate) plugged_in: bool,
    pub(crate) charging: bool,
    pub(crate) battery: Option<u8>,
    pub(crate) remaining_minutes: Option<u32>,
    pub(crate) time_to_full_minutes: Option<u32>,
    pub(crate) current_mwh: Option<u32>,
    pub(crate) full_charge_mwh: Option<u32>,
    pub(crate) design_mwh: Option<u32>,
    pub(crate) rate_mw: Option<i32>,
}

#[derive(Debug, Clone, Copy, Default)]
struct ReportDetails {
    present: bool,
    charging: Option<bool>,
    current_mwh: Option<u32>,
    full_charge_mwh: Option<u32>,
    design_mwh: Option<u32>,
    rate_mw: Option<i32>,
}

fn has_real_laptop_battery() -> Option<bool> {
    let mut caps = SYSTEM_POWER_CAPABILITIES::default();
    if !unsafe { GetPwrCapabilities(&mut caps) } {
        return None;
    }
    Some(caps.SystemBatteriesPresent && !caps.BatteriesAreShortTerm)
}

fn aggregate_report() -> Option<ReportDetails> {
    let _apartment = super::com::WinRtApartment::multithreaded().ok()?;
    let battery = WinRtBattery::AggregateBattery().ok()?;
    let report = battery.GetReport().ok()?;
    let status = report.Status().ok()?;
    if status == BatteryStatus::NotPresent {
        return Some(ReportDetails { present: false, ..Default::default() });
    }
    let positive = |res: windows::core::Result<windows::Foundation::IReference<i32>>| {
        res.ok().and_then(|r| r.Value().ok()).filter(|&v| v > 0).map(|v| v as u32)
    };
    let rate_mw = report.ChargeRateInMilliwatts().ok().and_then(|r| r.Value().ok());
    let charging = match status {
        BatteryStatus::Charging => Some(true),
        BatteryStatus::Discharging | BatteryStatus::Idle => Some(false),
        _ => None,
    };
    Some(ReportDetails {
        present: true,
        charging,
        current_mwh: positive(report.RemainingCapacityInMilliwattHours()),
        full_charge_mwh: positive(report.FullChargeCapacityInMilliwattHours()),
        design_mwh: positive(report.DesignCapacityInMilliwattHours()),
        rate_mw,
    })
}

pub(crate) fn power_source() -> Option<PowerSource> {
    if has_real_laptop_battery() == Some(false) {
        return None;
    }
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    if status.BatteryFlag != UNKNOWN && status.BatteryFlag & NO_SYSTEM_BATTERY != 0 {
        return None;
    }
    let details = aggregate_report();
    if details.is_some_and(|d| !d.present) {
        return None;
    }
    if status.BatteryFlag == UNKNOWN && status.BatteryLifePercent > 100 && details.is_none() {
        return None;
    }
    let plugged_in = match status.ACLineStatus {
        0 => false,
        1 => true,
        _ => return None,
    };
    let battery = (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent);
    let charging = details
        .and_then(|d| d.charging)
        .unwrap_or(plugged_in && status.BatteryFlag != UNKNOWN && (status.BatteryFlag & CHARGING_FLAG) != 0);
    let remaining_minutes = (!plugged_in && status.BatteryLifeTime != u32::MAX && status.BatteryLifeTime > 0)
        .then_some((status.BatteryLifeTime + 30) / 60);
    let d = details.unwrap_or_default();
    Some(PowerSource {
        plugged_in,
        charging,
        battery,
        remaining_minutes,
        time_to_full_minutes: None,
        current_mwh: d.current_mwh,
        full_charge_mwh: d.full_charge_mwh,
        design_mwh: d.design_mwh,
        rate_mw: d.rate_mw,
    })
}

pub(crate) fn is_low_power_mode() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return false;
    }
    status.SystemStatusFlag != 0
}

fn low_power_from_setting_data(guid: &GUID, data: &[u8]) -> Option<bool> {
    if guid != &GUID_POWER_SAVING_STATUS || data.len() < 4 {
        return None;
    }
    let value = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    Some(value != 0)
}

fn notify_low_power(next: bool) {
    if LAST_LOW_POWER.swap(next, Ordering::SeqCst) != next {
        if let Some(callback) = ON_LOW_POWER_CHANGE.get() {
            callback(next);
        }
    }
}

struct PowerSaverWindow;

impl WindowMessages for PowerSaverWindow {
    fn handle(_window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        if message != WM_POWERBROADCAST {
            return None;
        }
        let event = wparam.0 as u32;
        if event == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
            let ptr = lparam.0 as *const POWERBROADCAST_SETTING;
            let guid = unsafe { std::ptr::addr_of!((*ptr).PowerSetting).read_unaligned() };
            let len = unsafe { std::ptr::addr_of!((*ptr).DataLength).read_unaligned() };
            if guid == GUID_POWER_SAVING_STATUS && len >= 4 {
                let mut bytes = [0u8; 4];
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        std::ptr::addr_of!((*ptr).Data).cast::<u8>(),
                        bytes.as_mut_ptr(),
                        4,
                    );
                }
                if let Some(next) = low_power_from_setting_data(&guid, &bytes) {
                    notify_low_power(next);
                }
            }
        } else if event == PBT_APMPOWERSTATUSCHANGE {
            notify_low_power(is_low_power_mode());
        }
        None
    }
}

pub(crate) fn watch_low_power_mode(on_change: fn(bool)) -> Result<(), String> {
    ON_LOW_POWER_CHANGE.set(on_change).map_err(|_| "Low power mode is already watched.".to_string())?;
    LAST_LOW_POWER.store(is_low_power_mode(), Ordering::SeqCst);
    std::thread::Builder::new()
        .name("power-saver-watch".into())
        .spawn(|| {
            const CLASS_NAME: &str = "FuyuPowerSaverWatch";
            let Ok(instance) = message_window::module_instance() else {
                return;
            };
            if let Err(error) = message_window::register_class::<PowerSaverWindow>(instance, CLASS_NAME) {
                eprintln!("[power-mode] failed to register power watch window class: {error}");
                return;
            }
            let window = match message_window::create_tool_popup_window(instance, CLASS_NAME, "") {
                Ok(window) => window,
                Err(error) => {
                    eprintln!("[power-mode] failed to create power watch window: {error}");
                    let _ = message_window::unregister_class(instance, CLASS_NAME);
                    return;
                }
            };
            let registration: Option<Owned<HPOWERNOTIFY>> = match unsafe {
                RegisterPowerSettingNotification(
                    HANDLE(window.0),
                    &GUID_POWER_SAVING_STATUS,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                )
            } {
                Ok(handle) => Some(unsafe { Owned::new(handle) }),
                Err(error) => {
                    eprintln!("[power-mode] RegisterPowerSettingNotification failed: {error}");
                    None
                }
            };
            message_window::run_message_loop();
            drop(registration);
            let _ = message_window::destroy_window(window);
            let _ = message_window::unregister_class(instance, CLASS_NAME);
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use windows::core::GUID;

    use super::{low_power_from_setting_data, GUID_POWER_SAVING_STATUS};

    #[test]
    fn parses_power_saving_status_guid_payload() {
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[1, 0, 0, 0]), Some(true));
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[0, 0, 0, 0]), Some(false));
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[]), None);
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[1]), None);
        assert_eq!(low_power_from_setting_data(&GUID::zeroed(), &[1, 0, 0, 0]), None);
    }
}
