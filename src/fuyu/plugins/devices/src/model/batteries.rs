use std::collections::HashMap;

use super::hidpp::HidPeripheral;
use super::{AudioKind, BatteryDeviceKind, Output, Peripheral, PeripheralBattery, PeripheralKind};

pub const STALE_BATTERY_MINUTES: u32 = 60;

pub fn rough_minutes(silent_for_secs: u64) -> u32 {
    let minutes = u32::try_from(silent_for_secs / 60).unwrap_or(u32::MAX);
    let step = if minutes < 60 { 5 } else { 60 };
    minutes / step * step
}

pub fn collect(outputs: &[Output], batteries: &HashMap<String, u8>, peripherals: &[Peripheral]) -> Vec<PeripheralBattery> {
    let mut found: Vec<PeripheralBattery> = Vec::new();
    let mut add = |id: &str, name: &str, kind: BatteryDeviceKind, battery: u8, silent_for_secs: Option<u64>| {
        if found.iter().any(|seen| seen.id == id) {
            return;
        }
        found.push(PeripheralBattery {
            id: id.to_owned(),
            name: name.to_owned(),
            kind,
            battery: battery.min(100),
            last_seen_minutes: silent_for_secs.map(rough_minutes),
            charging: false,
        });
    };
    for output in outputs {
        if let Some(&battery) = batteries.get(&output.device) {
            add(&output.device, &output.name, BatteryDeviceKind::from(output.kind), battery, None);
        }
    }
    for peripheral in peripherals {
        if let Some(battery) = peripheral.battery {
            add(
                &peripheral.device,
                &peripheral.name,
                BatteryDeviceKind::from(peripheral.kind),
                battery,
                peripheral.silent_for_secs,
            );
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    found
}

pub fn sort_for_display(list: &[PeripheralBattery]) -> Vec<PeripheralBattery> {
    let mut sorted = list.to_vec();
    sorted.sort_by(|a, b| {
        a.last_seen_minutes
            .is_some()
            .cmp(&b.last_seen_minutes.is_some())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    sorted
}

pub fn lowest_battery(list: &[PeripheralBattery]) -> Option<&PeripheralBattery> {
    let mut lowest: Option<&PeripheralBattery> = None;
    for item in list {
        if item.last_seen_minutes.unwrap_or(0) >= STALE_BATTERY_MINUTES {
            continue;
        }
        if lowest.is_none_or(|best| item.battery < best.battery) {
            lowest = Some(item);
        }
    }
    lowest
}

pub fn is_low_battery(level: u8, threshold: u8) -> bool {
    level <= threshold
}

fn hex_address(text: &str) -> Option<String> {
    let valid = text.len() == 12 && text.bytes().all(|byte| byte.is_ascii_hexdigit()) && text.bytes().any(|byte| byte != b'0');
    valid.then(|| text.to_ascii_uppercase())
}

pub fn bluetooth_address(text: &str) -> Option<String> {
    hex_address(&text.trim().replace([':', '-'], ""))
}

pub fn address_in_instance_id(instance_id: &str) -> Option<String> {
    instance_id.split(['\\', '&', '_']).find_map(hex_address)
}

pub fn logitech_product_in_instance_id(instance_id: &str) -> Option<u16> {
    let upper = instance_id.to_ascii_uppercase();
    let (_, rest) = upper.split_once("02046D_PID&")?;
    u16::from_str_radix(rest.get(..4)?, 16).ok()
}

pub fn is_device_root(instance_id: &str) -> bool {
    instance_id.split('\\').nth(1).is_some_and(|segment| segment.to_ascii_uppercase().starts_with("DEV_"))
}

pub fn kind_from_hid(name: &str, keyboard: bool, mouse: bool) -> Option<PeripheralKind> {
    match (keyboard, mouse) {
        (false, false) => None,
        (true, false) => Some(PeripheralKind::Keyboard),
        (false, true) => Some(PeripheralKind::Mouse),
        (true, true) => {
            let name = name.to_lowercase();
            let says_keyboard = ["keyboard", "keys", "键盘"].iter().any(|word| name.contains(word));
            let says_mouse = ["mouse", "trackball", "鼠标"].iter().any(|word| name.contains(word));
            Some(if says_keyboard && !says_mouse { PeripheralKind::Keyboard } else { PeripheralKind::Mouse })
        }
    }
}

pub fn kind_from_appearance(appearance: u16) -> Option<PeripheralKind> {
    const HUMAN_INTERFACE_DEVICE: u16 = 0x0F;
    if appearance >> 6 != HUMAN_INTERFACE_DEVICE {
        return None;
    }
    match appearance & 0x3F {
        1 => Some(PeripheralKind::Keyboard),
        2 => Some(PeripheralKind::Mouse),
        _ => None,
    }
}

pub fn kind_from_minor_type(minor_type: &str) -> Option<PeripheralKind> {
    let minor_type = minor_type.to_ascii_lowercase();
    if minor_type.contains("trackpad") || minor_type.contains("touchpad") {
        Some(PeripheralKind::Trackpad)
    } else if minor_type.contains("keyboard") {
        Some(PeripheralKind::Keyboard)
    } else if minor_type.contains("mouse") || minor_type.contains("pointing") {
        Some(PeripheralKind::Mouse)
    } else {
        None
    }
}

pub fn merge_peripherals(system: Vec<Peripheral>, gatt: Vec<Peripheral>) -> Vec<Peripheral> {
    let mut merged: Vec<Peripheral> = Vec::new();
    for peripheral in system.into_iter().chain(gatt) {
        match merged.iter_mut().find(|known| known.device == peripheral.device) {
            Some(known) if known.battery.is_none() => known.battery = peripheral.battery,
            Some(_) => {}
            None => merged.push(peripheral),
        }
    }
    merged
}

pub fn add_receiver_devices(found: &mut Vec<Peripheral>, behind: Vec<HidPeripheral>, on_bluetooth: &[(String, u16)]) {
    let listed: Vec<u16> = on_bluetooth
        .iter()
        .filter(|(device, _)| found.iter().any(|known| &known.device == device && known.battery.is_some()))
        .map(|&(_, product)| product)
        .collect();
    let moved = |item: &HidPeripheral| {
        item.silent_for_secs.is_some()
            && item.bluetooth.iter().any(|product| {
                let same_model = behind.iter().filter(|other| other.bluetooth.contains(product)).count();
                listed.iter().filter(|&known| known == product).count() >= same_model
            })
    };
    let kept = behind.iter().filter(|item| !moved(item)).cloned().map(|item| Peripheral {
        device: item.device,
        name: item.name,
        kind: item.kind,
        battery: Some(item.battery),
        silent_for_secs: item.silent_for_secs,
    });
    found.extend(kept);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacTransport {
    Bluetooth,
    Usb,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacAudioOutput {
    pub uid: String,
    pub name: String,
    pub transport: MacTransport,
    pub has_input: bool,
}

pub fn classify_macos_audio(output: MacAudioOutput) -> Option<Output> {
    match output.transport {
        MacTransport::Bluetooth => {
            let device = output.uid.split(':').next().and_then(bluetooth_address).unwrap_or_else(|| output.uid.clone());
            let kind = if output.has_input { AudioKind::Headset } else { AudioKind::Headphones };
            Some(Output { id: output.uid, name: output.name, kind, device, bluetooth: true })
        }
        MacTransport::Usb if output.has_input => {
            let device = output.uid.clone();
            Some(Output { id: output.uid, name: output.name, kind: AudioKind::Headset, device, bluetooth: false })
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfiledDevice {
    pub key: String,
    pub name: String,
    pub minor_type: String,
    pub battery: Option<u8>,
    pub logitech_product: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidBatteryReading {
    pub key: String,
    pub name: String,
    pub usage_page: Option<i64>,
    pub usage: Option<i64>,
    pub battery: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassicKind {
    Audio,
    Mouse,
    Keyboard,
    Trackpad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassicBattery {
    pub key: String,
    pub name: String,
    pub kind: ClassicKind,
    pub battery: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BleBattery {
    pub id: String,
    pub name: String,
    pub battery: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacReading {
    pub key: String,
    pub name: String,
    pub kind: Option<PeripheralKind>,
    pub battery: Option<u8>,
}

fn kind_from_name(name: &str) -> Option<PeripheralKind> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("trackpad") || lower.contains("touchpad") {
        Some(PeripheralKind::Trackpad)
    } else if lower.contains("keyboard") || lower.contains("keys") {
        Some(PeripheralKind::Keyboard)
    } else if lower.contains("mouse") || lower.contains("trackball") {
        Some(PeripheralKind::Mouse)
    } else {
        None
    }
}

pub fn hid_reading(item: HidBatteryReading) -> MacReading {
    let usage_kind = match (item.usage_page, item.usage) {
        (Some(1), Some(2)) => Some(PeripheralKind::Mouse),
        (Some(1), Some(6)) => Some(PeripheralKind::Keyboard),
        _ => None,
    };
    let kind = kind_from_name(&item.name).or(usage_kind);
    MacReading { key: item.key, name: item.name, kind, battery: Some(item.battery) }
}

pub fn merge_macos_peripherals(profiled: Vec<ProfiledDevice>, extra: Vec<MacReading>) -> Vec<Peripheral> {
    let mut entries: Vec<MacReading> = profiled
        .into_iter()
        .map(|item| MacReading {
            key: item.key,
            name: item.name,
            kind: kind_from_minor_type(&item.minor_type),
            battery: item.battery,
        })
        .collect();
    for reading in extra {
        let same = entries
            .iter_mut()
            .find(|known| known.key == reading.key || (!reading.name.is_empty() && known.name.eq_ignore_ascii_case(&reading.name)));
        match same {
            Some(known) => {
                if known.kind.is_none() {
                    known.kind = reading.kind;
                }
                if known.battery.is_none() {
                    known.battery = reading.battery;
                }
            }
            None => entries.push(reading),
        }
    }
    entries
        .into_iter()
        .filter_map(|entry| {
            let kind = entry.kind?;
            Some(Peripheral { device: entry.key, name: entry.name, kind, battery: entry.battery, silent_for_secs: None })
        })
        .collect()
}

pub fn add_access_batteries(
    batteries: &mut HashMap<String, u8>,
    outputs: &[MacAudioOutput],
    classic: Vec<ClassicBattery>,
    ble: Vec<BleBattery>,
) {
    for item in classic {
        if item.kind == ClassicKind::Audio {
            batteries.entry(item.key).or_insert(item.battery);
        }
    }
    for item in ble {
        let matched = outputs
            .iter()
            .filter(|output| output.transport == MacTransport::Bluetooth && output.name.eq_ignore_ascii_case(&item.name))
            .filter_map(|output| output.uid.split(':').next().and_then(bluetooth_address))
            .next();
        if let Some(key) = matched {
            batteries.entry(key).or_insert(item.battery);
        }
    }
}

pub fn access_readings(earlier: &[MacReading], classic: Vec<ClassicBattery>, ble: Vec<BleBattery>) -> Vec<MacReading> {
    let mut out = Vec::new();
    for item in classic {
        let kind = match item.kind {
            ClassicKind::Audio => continue,
            ClassicKind::Mouse => PeripheralKind::Mouse,
            ClassicKind::Keyboard => PeripheralKind::Keyboard,
            ClassicKind::Trackpad => PeripheralKind::Trackpad,
        };
        out.push(MacReading { key: item.key, name: item.name, kind: Some(kind), battery: Some(item.battery) });
    }
    for item in ble {
        let known = earlier.iter().find(|entry| entry.name.eq_ignore_ascii_case(&item.name));
        let (key, kind) = match known {
            Some(entry) => (entry.key.clone(), None),
            None => (item.name.clone(), kind_from_name(&item.name)),
        };
        out.push(MacReading { key, name: item.name, kind, battery: Some(item.battery) });
    }
    out
}
