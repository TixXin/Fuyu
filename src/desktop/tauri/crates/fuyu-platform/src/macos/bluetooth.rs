use std::{
    collections::HashMap,
    process::Command,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde_json::Value;

const ADDRESS_DIGITS: usize = 12;
const LEVEL_KEYS: [&str; 3] = ["device_batteryLevelMain", "device_batteryLevelLeft", "device_batteryLevelRight"];
const LOGITECH: u16 = 0x046D;
const CACHE_TTL: Duration = Duration::from_secs(10);

struct CachedDevices {
    fetched_at: Instant,
    devices: Vec<ConnectedDevice>,
}

static DEVICE_CACHE: Mutex<Option<CachedDevices>> = Mutex::new(None);

fn cache_fresh(fetched_at: Instant, now: Instant, ttl: Duration) -> bool {
    now.saturating_duration_since(fetched_at) < ttl
}

pub fn address_key(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(char::is_ascii_hexdigit).take(ADDRESS_DIGITS).map(|c| c.to_ascii_uppercase()).collect();
    (digits.len() == ADDRESS_DIGITS).then_some(digits)
}

fn level(text: &str) -> Option<u8> {
    text.trim().trim_end_matches('%').trim().parse::<u8>().ok().filter(|&level| level <= 100)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedDevice {
    pub key: String,
    pub name: String,
    pub minor_type: String,
    pub battery: Option<u8>,
    pub logitech_product: Option<u16>,
}

fn hex_id(text: &str) -> Option<u16> {
    let text = text.trim();
    u16::from_str_radix(text.strip_prefix("0x").unwrap_or(text), 16).ok()
}

pub fn parse_devices(report: &Value) -> Vec<ConnectedDevice> {
    let controllers = report.get("SPBluetoothDataType").and_then(Value::as_array).into_iter().flatten();
    let devices = controllers.filter_map(|controller| controller.get("device_connected")?.as_array()).flatten();
    let mut found = Vec::new();
    for (name, fields) in devices.filter_map(Value::as_object).flatten() {
        let Some(key) = fields.get("device_address").and_then(Value::as_str).and_then(address_key) else { continue };
        let main = fields.get(LEVEL_KEYS[0]).and_then(Value::as_str).and_then(level);
        let buds = LEVEL_KEYS[1..].iter().filter_map(|name| fields.get(*name)?.as_str().and_then(level)).min();
        let minor_type = fields.get("device_minorType").and_then(Value::as_str).unwrap_or_default().to_string();
        let id = |field: &str| fields.get(field).and_then(Value::as_str).and_then(hex_id);
        let logitech_product = id("device_productID").filter(|_| id("device_vendorID") == Some(LOGITECH));
        found.push(ConnectedDevice { key, name: name.clone(), minor_type, battery: main.or(buds), logitech_product });
    }
    found
}

fn batteries_from_devices(devices: Vec<ConnectedDevice>) -> HashMap<String, u8> {
    devices.into_iter().filter_map(|device| Some((device.key, device.battery?))).collect()
}

#[cfg(test)]
pub fn parse_batteries(report: &Value) -> HashMap<String, u8> {
    batteries_from_devices(parse_devices(report))
}

fn report() -> Option<Value> {
    let output = Command::new("/usr/sbin/system_profiler").args(["SPBluetoothDataType", "-json"]).output().ok()?;
    serde_json::from_slice::<Value>(&output.stdout).ok()
}

pub fn connected_devices() -> Vec<ConnectedDevice> {
    let now = Instant::now();
    {
        let cache = DEVICE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = cache.as_ref().filter(|entry| cache_fresh(entry.fetched_at, now, CACHE_TTL)) {
            return entry.devices.clone();
        }
    }
    let devices = report().map(|report| parse_devices(&report)).unwrap_or_default();
    *DEVICE_CACHE.lock().unwrap_or_else(PoisonError::into_inner) = Some(CachedDevices {
        fetched_at: Instant::now(),
        devices: devices.clone(),
    });
    devices
}

pub fn connected_batteries() -> HashMap<String, u8> {
    batteries_from_devices(connected_devices())
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{address_key, cache_fresh, parse_batteries, parse_devices};
    use serde_json::json;

    #[test]
    fn device_cache_expires_at_ttl_boundary() {
        let fetched = Instant::now();
        let ttl = Duration::from_secs(10);
        assert!(cache_fresh(fetched, fetched + Duration::from_secs(9), ttl));
        assert!(!cache_fresh(fetched, fetched + Duration::from_secs(10), ttl));
    }

    #[test]
    fn audio_uids_and_bluetooth_addresses_share_a_key() {
        assert_eq!(address_key("b4-e7-b3-ca-e4-eb:output").as_deref(), Some("B4E7B3CAE4EB"));
        assert_eq!(address_key("B4:E7:B3:CA:E4:EB").as_deref(), Some("B4E7B3CAE4EB"));
        assert_eq!(address_key("BuiltInSpeakerDevice"), None);
    }

    #[test]
    fn batteries_come_from_connected_devices_only() {
        let report = json!({ "SPBluetoothDataType": [{
            "device_connected": [
                { "Buds": { "device_address": "B4:E7:B3:CA:E4:EB", "device_batteryLevelLeft": "80%", "device_batteryLevelRight": "65%", "device_batteryLevelCase": "10%" } },
                { "Speaker": { "device_address": "F9:69:0C:A8:3C:E5", "device_batteryLevelMain": "40 %" } },
                { "Mouse": { "device_address": "9A:02:CB:73:34:05" } }
            ],
            "device_not_connected": [
                { "Old": { "device_address": "68:3B:09:5C:0E:8B", "device_batteryLevelMain": "5%" } }
            ]
        }]});
        let batteries = parse_batteries(&report);
        assert_eq!(batteries.len(), 2);
        assert_eq!(batteries.get("B4E7B3CAE4EB"), Some(&65));
        assert_eq!(batteries.get("F9690CA83CE5"), Some(&40));
    }

    #[test]
    fn connected_devices_keep_their_name_type_and_battery() {
        let report = json!({ "SPBluetoothDataType": [{
            "device_connected": [
                { "Magic Mouse": { "device_address": "9A:02:CB:73:34:05", "device_minorType": "Mouse", "device_batteryLevelMain": "77%", "device_vendorID": "0x004C", "device_productID": "0x0269" } },
                { "MX Keys": { "device_address": "D1:22:33:44:55:66", "device_minorType": "Keyboard", "device_vendorID": "0x046D", "device_productID": "0xB35B" } }
            ]
        }]});
        let devices = parse_devices(&report);
        assert_eq!(devices.len(), 2);
        let mouse = &devices[0];
        assert_eq!((mouse.key.as_str(), mouse.name.as_str(), mouse.minor_type.as_str(), mouse.battery), ("9A02CB733405", "Magic Mouse", "Mouse", Some(77)));
        assert_eq!(devices[1].battery, None);
        assert_eq!((mouse.logitech_product, devices[1].logitech_product), (None, Some(0xB35B)));
    }
}
