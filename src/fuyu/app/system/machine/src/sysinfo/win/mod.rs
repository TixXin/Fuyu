mod counters;
mod graphics;
mod nvidia;
mod sensor;
mod tables;

use std::{
    ffi::c_void,
    mem::offset_of,
    ptr, slice,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use app_system_base::{
    Error, OsResultExt, Result, poll::Poller, subscription::Subscription, window::Messages,
};
use fuyu_system_machine::sysinfo::{BatteryInfo, CpuTemperature, DiskInfo, GpuRequest, GpuSource};
use windows::{
    Devices::Power::Battery,
    Foundation::IReference,
    Win32::{
        Foundation::{HANDLE, NO_ERROR},
        NetworkManagement::{
            IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2},
            Ndis::IfOperStatusUp,
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            Power::{
                GetSystemPowerStatus, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
                SYSTEM_POWER_STATUS, UnregisterPowerSettingNotification,
            },
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
            SystemInformation::{
                ComputerNameDnsHostname, GetComputerNameExW, GetTickCount64, GlobalMemoryStatusEx,
                MEMORYSTATUSEX,
            },
            SystemServices::GUID_SESSION_DISPLAY_STATUS,
        },
        UI::WindowsAndMessaging::{
            DEVICE_NOTIFY_WINDOW_HANDLE, PBT_POWERSETTINGCHANGE, WM_POWERBROADCAST,
        },
    },
    core::{HSTRING, PWSTR, w},
};

use super::{About, Card, Cells, Core, Memory, Meter, Report, Task, detailed, lock};

const SOFTWARE_LOOPBACK: u32 = 24;
const HARDWARE_INTERFACE: u8 = 1;
const PLUGGED_IN: u8 = 1;
const CHARGING: u8 = 8;
const NO_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;
const SWEEP: Duration = Duration::from_secs(10);
const UNUSED: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Kept {
    used: Option<Instant>,
    graphics: Option<graphics::Graphics>,
    sensor: sensor::Sensor,
    zones: sensor::Zones,
}

pub struct System {
    messages: Arc<Messages>,
    poller: Poller,
    kept: Arc<Mutex<Kept>>,
    sweeping: Mutex<Option<Subscription>>,
}

impl System {
    pub fn new(messages: Arc<Messages>, poller: Poller) -> Self {
        Self {
            messages,
            poller,
            kept: Arc::default(),
            sweeping: Mutex::new(None),
        }
    }

    fn with_kept<T>(&self, work: impl FnOnce(&mut Kept) -> T) -> T {
        let mut kept = lock(&self.kept);
        let first = kept.used.replace(Instant::now()).is_none();
        let answer = work(&mut kept);
        drop(kept);
        if first {
            let held = Arc::clone(&self.kept);
            let sweep = move || {
                let mut kept = lock(&held);
                if kept.used.is_some_and(|used| used.elapsed() < UNUSED) {
                    return Some(SWEEP);
                }
                *kept = Kept::default();
                None
            };
            *lock(&self.sweeping) = Some(self.poller.add(SWEEP, sweep));
        }
        answer
    }
}

impl Meter for System {
    fn about(&self) -> About {
        About {
            cpu_model: cpu_model().unwrap_or_default(),
            hostname: hostname(),
        }
    }

    fn uptime_sec(&self) -> u64 {
        unsafe { GetTickCount64() / 1000 }
    }

    fn cores(&self) -> Result<Vec<Core>> {
        tables::cores()
    }

    fn memory(&self, used: bool) -> Result<Memory> {
        let mut status = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe { GlobalMemoryStatusEx(&mut status) }.os()?;
        let total = status.ullTotalPhys;
        Ok(Memory {
            used: used.then(|| total.saturating_sub(status.ullAvailPhys)),
            total,
        })
    }

    fn cards(&self) -> Result<Vec<Card>> {
        let mut table: *mut MIB_IF_TABLE2 = ptr::null_mut();
        let answer = unsafe { GetIfTable2(&mut table) };
        if answer != NO_ERROR || table.is_null() {
            return Err(Error::failed("Windows did not list the network cards"));
        }
        let rows =
            unsafe { slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
        let real = rows.iter().filter(|row| {
            row.Type != SOFTWARE_LOOPBACK
                && row.OperStatus == IfOperStatusUp
                && row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0
        });
        let cards = real
            .map(|row| Card {
                name: unsafe { row.InterfaceLuid.Value }.to_string(),
                received: row.InOctets,
                sent: row.OutOctets,
            })
            .collect();
        unsafe { FreeMibTable(table.cast()) };
        Ok(cards)
    }

    fn cpu_temperature(&self) -> CpuTemperature {
        let (sensor_c, zone_c) = self.with_kept(|kept| {
            let sensor_c = kept.sensor.read();
            let zone_c = if sensor_c.is_none() {
                kept.zones.read()
            } else {
                None
            };
            (sensor_c, zone_c)
        });
        CpuTemperature::new()
            .with_sensor_c(sensor_c)
            .with_zone_c(zone_c)
    }

    fn gpu(&self, request: GpuRequest) -> Result<GpuSource> {
        self.with_kept(|kept| {
            kept.graphics
                .get_or_insert_with(Default::default)
                .read(request)
        })
    }

    fn tasks(&self) -> Result<Vec<Task>> {
        tables::tasks()
    }

    fn path_of(&self, pid: u32) -> Option<String> {
        crate::process::path_of_process(pid)
    }

    fn disk(&self) -> Result<Option<DiskInfo>> {
        let mount = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
        let (mut free, mut total) = (0u64, 0u64);
        let root = HSTRING::from(format!("{mount}\\"));
        unsafe { GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None) }.os()?;
        Ok(Some(DiskInfo::new().with_mount(mount).with_free_bytes(free).with_total_bytes(total)))
    }

    fn battery(&self) -> Result<Option<BatteryInfo>> {
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut status) }.os()?;
        Ok(battery(&status).map(|info| detailed(info, cells())))
    }

    fn watch_displays(&self, report: Report) -> Result<Subscription> {
        let window = self.messages.open()?;
        let heard = window.listen(WM_POWERBROADCAST, move |message| {
            if message.wparam.0 as u32 == PBT_POWERSETTINGCHANGE
                && message.lparam.0 != 0
                && let Some(awake) = unsafe { display_status(message.lparam.0 as *const u8) }
            {
                report(awake);
            }
            None
        });
        let asked = window.run(|handle| {
            unsafe {
                RegisterPowerSettingNotification(
                    HANDLE(handle.0),
                    &GUID_SESSION_DISPLAY_STATUS,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                )
            }
            .os()
            .map(|asked| asked.0)
        })??;
        Ok(Subscription::new(move || {
            let _ = window.run(move |_| {
                let asked = windows::Win32::System::Power::HPOWERNOTIFY(asked);
                unsafe { UnregisterPowerSettingNotification(asked) }.os()
            });
            drop(heard);
        }))
    }
}

pub(super) unsafe fn display_status(raw: *const u8) -> Option<bool> {
    let setting = unsafe {
        raw.wrapping_add(offset_of!(POWERBROADCAST_SETTING, PowerSetting))
            .cast::<windows::core::GUID>()
            .read_unaligned()
    };
    let length = unsafe {
        raw.wrapping_add(offset_of!(POWERBROADCAST_SETTING, DataLength))
            .cast::<u32>()
            .read_unaligned()
    };
    if setting != GUID_SESSION_DISPLAY_STATUS || (length as usize) < size_of::<u32>() {
        return None;
    }
    let data = raw.wrapping_add(offset_of!(POWERBROADCAST_SETTING, Data));
    let state = unsafe { data.cast::<u32>().read_unaligned() };
    Some(state != 0)
}

pub(super) fn battery(status: &SYSTEM_POWER_STATUS) -> Option<BatteryInfo> {
    let flag = status.BatteryFlag;
    if flag == UNKNOWN || flag & NO_BATTERY != 0 || status.BatteryLifePercent == UNKNOWN {
        return None;
    }
    let plugged_in = status.ACLineStatus == PLUGGED_IN;
    let left = (!plugged_in && status.BatteryLifeTime != u32::MAX && status.BatteryLifeTime > 0)
        .then_some(status.BatteryLifeTime / 60);
    Some(BatteryInfo::new()
        .with_percent(f64::from(status.BatteryLifePercent.min(100)))
        .with_charging(flag & CHARGING != 0)
        .with_plugged_in(plugged_in)
        .with_remaining_minutes(left))
}

fn cells() -> Cells {
    let Ok(report) = Battery::AggregateBattery().and_then(|battery| battery.GetReport()) else {
        return Cells::default();
    };
    let value = |asked: windows::core::Result<IReference<i32>>| {
        asked.and_then(|boxed| boxed.Value()).ok()
    };
    Cells {
        rate_mw: value(report.ChargeRateInMilliwatts()),
        now_mwh: value(report.RemainingCapacityInMilliwattHours()),
        full_mwh: value(report.FullChargeCapacityInMilliwattHours()),
        design_mwh: value(report.DesignCapacityInMilliwattHours()),
    }
}

fn cpu_model() -> Option<String> {
    let mut text = [0u16; 128];
    let mut bytes = size_of_val(&text) as u32;
    let answer = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast::<c_void>()),
            Some(&mut bytes),
        )
    };
    answer.is_ok().then(|| text_of(&text).trim().to_owned())
}

fn hostname() -> String {
    let mut text = [0u16; 256];
    let mut length = text.len() as u32;
    let name = PWSTR(text.as_mut_ptr());
    let known = unsafe { GetComputerNameExW(ComputerNameDnsHostname, Some(name), &mut length) };
    if known.is_ok() {
        text_of(&text)
    } else {
        String::new()
    }
}

pub(super) fn text_of(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

#[cfg(test)]
mod tests;
