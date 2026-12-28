use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr::NonNull,
};

use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use fuyu_system_machine::sysinfo::{BatteryInfo, SharedGpu};

use super::super::health;

type Facts = CFDictionary<CFString, CFType>;

const ACCELERATOR: &CStr = c"IOAccelerator";
const SMART_BATTERY: &CStr = c"AppleSmartBattery";
const LOOK_ABOVE: u32 = 1 | 2;
const SERVICES: &CStr = c"IOService";

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(class: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingServices(port: u32, wanted: *mut c_void, found: *mut u32) -> c_int;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IOObjectRelease(object: u32) -> c_int;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: *const CFString,
        allocator: *const CFType,
        options: u32,
    ) -> *mut CFType;
    fn IORegistryEntrySearchCFProperty(
        entry: u32,
        plane: *const c_char,
        key: *const CFString,
        allocator: *const CFType,
        options: u32,
    ) -> *mut CFType;
    fn IOPSCopyPowerSourcesInfo() -> *const c_void;
    fn IOPSCopyPowerSourcesList(told: *const CFType) -> *mut CFArray<CFType>;
    fn IOPSGetPowerSourceDescription(told: *const CFType, source: *const CFType) -> *const Facts;
}

struct Object(u32);

impl Drop for Object {
    fn drop(&mut self) {
        unsafe { IOObjectRelease(self.0) };
    }
}

impl Object {
    fn property(&self, key: &str) -> Option<CFRetained<CFType>> {
        let key = CFString::from_str(key);
        let found =
            unsafe { IORegistryEntryCreateCFProperty(self.0, &*key, std::ptr::null(), 0) };
        NonNull::new(found).map(|found| unsafe { CFRetained::from_raw(found) })
    }

    fn facts(&self, key: &str) -> Option<CFRetained<Facts>> {
        let found = self.property(key)?.downcast::<CFDictionary>().ok()?;
        Some(unsafe { CFRetained::cast_unchecked(found) })
    }

    fn model(&self) -> Option<String> {
        let key = CFString::from_str("model");
        let found = unsafe {
            IORegistryEntrySearchCFProperty(
                self.0,
                SERVICES.as_ptr(),
                &*key,
                std::ptr::null(),
                LOOK_ABOVE,
            )
        };
        let found = unsafe { CFRetained::from_raw(NonNull::new(found)?) };
        let name = found.downcast_ref::<CFString>()?.to_string();
        let name = name.trim();
        (!name.is_empty()).then(|| name.to_owned())
    }
}

fn number(facts: &Facts, key: &str) -> Option<f64> {
    facts
        .get(&CFString::from_str(key))?
        .downcast_ref::<CFNumber>()?
        .as_f64()
}

fn text(facts: &Facts, key: &str) -> Option<String> {
    let found = facts.get(&CFString::from_str(key))?;
    Some(found.downcast_ref::<CFString>()?.to_string())
}

fn flag(facts: &Facts, key: &str) -> Option<bool> {
    let found = facts.get(&CFString::from_str(key))?;
    Some(found.downcast_ref::<CFBoolean>()?.as_bool())
}

fn accelerators() -> Vec<Object> {
    let mut iterator = 0;
    let status = unsafe {
        IOServiceGetMatchingServices(0, IOServiceMatching(ACCELERATOR.as_ptr()), &mut iterator)
    };
    if status != 0 || iterator == 0 {
        return Vec::new();
    }
    let iterator = Object(iterator);
    std::iter::from_fn(|| {
        let next = unsafe { IOIteratorNext(iterator.0) };
        (next != 0).then_some(Object(next))
    })
    .collect()
}

pub(super) fn card(name: bool, memory: bool) -> Option<SharedGpu> {
    let busiest = accelerators()
        .into_iter()
        .filter_map(|one| {
            let facts = one.facts("PerformanceStatistics")?;
            let percent = number(&facts, "Device Utilization %")?;
            Some((one, facts, percent))
        })
        .max_by(|one, other| one.2.total_cmp(&other.2));
    let (one, facts, percent) = busiest?;
    let used = || number(&facts, "In use system memory").map(|bytes| bytes.max(0.0) as u64);
    Some(SharedGpu::new()
        .with_name(name.then(|| one.model()).flatten())
        .with_percent(percent.clamp(0.0, 100.0))
        .with_memory_used_bytes(memory.then(used).flatten()))
}

fn battery_in(facts: &Facts) -> Option<BatteryInfo> {
    if text(facts, "Type")? != "InternalBattery" || flag(facts, "Is Present") == Some(false) {
        return None;
    }
    let (now, most) = (number(facts, "Current Capacity")?, number(facts, "Max Capacity")?);
    if most <= 0.0 {
        return None;
    }
    let charging = flag(facts, "Is Charging") == Some(true);
    let plugged_in = text(facts, "Power Source State").as_deref() == Some("AC Power");
    let minutes = |key: &str| {
        number(facts, key)
            .filter(|minutes| *minutes > 0.0)
            .map(|minutes| minutes as u32)
    };
    Some(BatteryInfo::new()
        .with_percent((now / most * 100.0).clamp(0.0, 100.0))
        .with_charging(charging)
        .with_plugged_in(plugged_in)
        .with_remaining_minutes(minutes("Time to Empty").filter(|_| !plugged_in))
        .with_time_to_full_minutes(minutes("Time to Full Charge").filter(|_| charging)))
}

fn with_cells(info: BatteryInfo) -> BatteryInfo {
    let mut iterator = 0;
    let status = unsafe {
        IOServiceGetMatchingServices(0, IOServiceMatching(SMART_BATTERY.as_ptr()), &mut iterator)
    };
    if status != 0 || iterator == 0 {
        return info;
    }
    let iterator = Object(iterator);
    let next = unsafe { IOIteratorNext(iterator.0) };
    if next == 0 {
        return info;
    }
    let cell = Object(next);
    let read = |key: &str| cell.property(key)?.downcast_ref::<CFNumber>()?.as_f64();
    let rate = read("Voltage")
        .zip(read("Amperage"))
        .map(|(millivolts, milliamps)| (millivolts * milliamps / 1000.0).round() as i32);
    let health = read("AppleRawMaxCapacity")
        .zip(read("DesignCapacity"))
        .and_then(|(full, design)| health(full, design));
    info.with_rate_mw(rate).with_health_percent(health)
}

pub(super) fn battery() -> Option<BatteryInfo> {
    let told = NonNull::new(unsafe { IOPSCopyPowerSourcesInfo() }.cast::<CFType>().cast_mut())?;
    let told = unsafe { CFRetained::from_raw(told) };
    let sources = NonNull::new(unsafe { IOPSCopyPowerSourcesList(&*told) })?;
    let sources = unsafe { CFRetained::from_raw(sources) };
    let found = sources.iter().find_map(|source| {
        let facts = unsafe { IOPSGetPowerSourceDescription(&*told, &*source).as_ref() };
        battery_in(facts?)
    });
    found.map(with_cells)
}
