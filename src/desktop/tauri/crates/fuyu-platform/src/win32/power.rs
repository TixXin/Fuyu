use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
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
            PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMESUSPEND, PBT_POWERSETTINGCHANGE,
            REGISTER_NOTIFICATION_FLAGS, WM_DISPLAYCHANGE, WM_POWERBROADCAST,
        },
    },
};

use super::{
    message_window::{self, WindowMessages},
    session,
};

const CHARGING_FLAG: u8 = 8;
const NO_SYSTEM_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;
const DEVICE_NOTIFY_WINDOW_HANDLE: REGISTER_NOTIFICATION_FLAGS = REGISTER_NOTIFICATION_FLAGS(0);
const GUID_POWER_SAVING_STATUS: GUID = GUID::from_u128(0xe00958c0_c213_4ace_ac77_fecced2eeea5);
const GUID_SESSION_DISPLAY_STATUS: GUID = GUID::from_u128(0x2b84c20e_ad23_4ddf_93db_05ffbd7efca5);

static ON_LOW_POWER_CHANGE: OnceLock<fn(bool)> = OnceLock::new();
static LAST_LOW_POWER: AtomicBool = AtomicBool::new(false);
static ON_DISPLAYS_CHANGE: OnceLock<fn(bool)> = OnceLock::new();
static LAST_DISPLAYS_AWAKE: AtomicBool = AtomicBool::new(true);
static DISPLAYS_OFF_AT: AtomicU32 = AtomicU32::new(0);
static WATCH_THREAD: OnceLock<Result<(), String>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerSource {
    pub plugged_in: bool,
    pub charging: bool,
    pub battery: Option<u8>,
    pub remaining_minutes: Option<u32>,
    pub time_to_full_minutes: Option<u32>,
    pub current_mwh: Option<u32>,
    pub full_charge_mwh: Option<u32>,
    pub design_mwh: Option<u32>,
    pub rate_mw: Option<i32>,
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

pub fn power_source() -> Option<PowerSource> {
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

pub fn is_low_power_mode() -> bool {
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

fn displays_awake_from_setting_data(guid: &GUID, data: &[u8]) -> Option<bool> {
    if guid != &GUID_SESSION_DISPLAY_STATUS || data.len() < 4 {
        return None;
    }
    Some(u32::from_le_bytes([data[0], data[1], data[2], data[3]]) != 0)
}

fn input_after(off_at: u32, last_input: u32) -> bool {
    let since = last_input.wrapping_sub(off_at);
    since != 0 && since < u32::MAX / 2
}

pub fn displays_awake() -> bool {
    if !LAST_DISPLAYS_AWAKE.load(Ordering::SeqCst)
        && session::last_input_tick().is_some_and(|tick| input_after(DISPLAYS_OFF_AT.load(Ordering::SeqCst), tick))
    {
        displays_changed(true);
    }
    LAST_DISPLAYS_AWAKE.load(Ordering::SeqCst)
}

fn displays_changed(awake: bool) {
    if !awake {
        DISPLAYS_OFF_AT.store(session::tick(), Ordering::SeqCst);
    }
    if LAST_DISPLAYS_AWAKE.swap(awake, Ordering::SeqCst) != awake {
        if let Some(callback) = ON_DISPLAYS_CHANGE.get() {
            callback(awake);
        }
    }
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
        if message == WM_DISPLAYCHANGE {
            displays_awake();
        }
        if message != WM_POWERBROADCAST {
            return None;
        }
        let event = wparam.0 as u32;
        if event == PBT_APMRESUMESUSPEND {
            displays_awake();
        }
        if event == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
            let ptr = lparam.0 as *const POWERBROADCAST_SETTING;
            let guid = unsafe { std::ptr::addr_of!((*ptr).PowerSetting).read_unaligned() };
            let len = unsafe { std::ptr::addr_of!((*ptr).DataLength).read_unaligned() };
            if len >= 4 {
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
                if let Some(awake) = displays_awake_from_setting_data(&guid, &bytes) {
                    displays_changed(awake);
                }
            }
        } else if event == PBT_APMPOWERSTATUSCHANGE {
            notify_low_power(is_low_power_mode());
        }
        None
    }
}

pub fn watch_low_power_mode(on_change: fn(bool)) -> Result<(), String> {
    ON_LOW_POWER_CHANGE.set(on_change).map_err(|_| "Low power mode is already watched.".to_string())?;
    LAST_LOW_POWER.store(is_low_power_mode(), Ordering::SeqCst);
    WATCH_THREAD.get_or_init(start_watch_thread).clone()
}

pub fn watch_displays(on_change: fn(bool)) -> Result<(), String> {
    ON_DISPLAYS_CHANGE.set(on_change).map_err(|_| "The displays are already watched.".to_string())?;
    WATCH_THREAD.get_or_init(start_watch_thread).clone()
}

fn register_setting(window: HWND, setting: &GUID) -> Option<Owned<HPOWERNOTIFY>> {
    match unsafe { RegisterPowerSettingNotification(HANDLE(window.0), setting, DEVICE_NOTIFY_WINDOW_HANDLE) } {
        Ok(handle) => Some(unsafe { Owned::new(handle) }),
        Err(error) => {
            eprintln!("[power-mode] RegisterPowerSettingNotification failed: {error}");
            None
        }
    }
}

fn start_watch_thread() -> Result<(), String> {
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
            let registrations = [&GUID_POWER_SAVING_STATUS, &GUID_SESSION_DISPLAY_STATUS].map(|setting| register_setting(window, setting));
            message_window::run_message_loop();
            drop(registrations);
            let _ = message_window::destroy_window(window);
            let _ = message_window::unregister_class(instance, CLASS_NAME);
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use windows::core::GUID;

    use super::{displays_awake_from_setting_data, input_after, low_power_from_setting_data, GUID_SESSION_DISPLAY_STATUS, GUID_POWER_SAVING_STATUS};

    #[test]
    fn only_the_display_of_this_session_counts() {
        let this_session = GUID::from_u128(0x2b84c20e_ad23_4ddf_93db_05ffbd7efca5);
        let console = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
        assert_eq!(displays_awake_from_setting_data(&this_session, &[0, 0, 0, 0]), Some(false));
        assert_eq!(displays_awake_from_setting_data(&console, &[0, 0, 0, 0]), None);
    }

    #[test]
    fn only_input_after_the_display_went_off_shows_that_it_is_on_again() {
        assert!(!input_after(5_000, 4_000));
        assert!(!input_after(5_000, 5_000));
        assert!(input_after(5_000, 5_016));
        assert!(input_after(u32::MAX - 10, 40), "the tick count starts over after 49 days");
        assert!(!input_after(40, u32::MAX - 10));
    }

    #[test]
    fn a_dimmed_display_is_still_on() {
        assert_eq!(displays_awake_from_setting_data(&GUID_SESSION_DISPLAY_STATUS, &[0, 0, 0, 0]), Some(false));
        assert_eq!(displays_awake_from_setting_data(&GUID_SESSION_DISPLAY_STATUS, &[1, 0, 0, 0]), Some(true));
        assert_eq!(displays_awake_from_setting_data(&GUID_SESSION_DISPLAY_STATUS, &[2, 0, 0, 0]), Some(true));
        assert_eq!(displays_awake_from_setting_data(&GUID_SESSION_DISPLAY_STATUS, &[0]), None);
        assert_eq!(displays_awake_from_setting_data(&GUID_POWER_SAVING_STATUS, &[0, 0, 0, 0]), None);
    }

    #[test]
    fn parses_power_saving_status_guid_payload() {
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[1, 0, 0, 0]), Some(true));
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[0, 0, 0, 0]), Some(false));
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[]), None);
        assert_eq!(low_power_from_setting_data(&GUID_POWER_SAVING_STATUS, &[1]), None);
        assert_eq!(low_power_from_setting_data(&GUID::zeroed(), &[1, 0, 0, 0]), None);
    }
}
