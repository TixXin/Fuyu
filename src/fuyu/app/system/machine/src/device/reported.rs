use app_system_base::{Error, Result};
use fuyu_system_machine::device::PeripheralKind;
use serde_json::Value;

use super::Found;

pub fn profiled(json: &str) -> Result<Vec<Found>> {
    let unread = || Error::failed("macOS did not list the Bluetooth devices");
    let root: Value = serde_json::from_str(json).map_err(|_| unread())?;
    let controllers = root["SPBluetoothDataType"].as_array().ok_or_else(unread)?;
    let found = controllers
        .iter()
        .filter_map(|controller| controller["device_connected"].as_array())
        .flatten()
        .filter_map(Value::as_object)
        .flatten()
        .map(|(name, facts)| {
            let text = |key: &str| facts[key].as_str();
            let percent = |key: &str| text(key).and_then(percent_of);
            Found {
                key: text("device_address")
                    .and_then(hardware_address)
                    .unwrap_or_else(|| name.to_lowercase()),
                name: name.clone(),
                kind: kind_of(text("device_minorType").unwrap_or_default()),
                percent: percent("device_batteryLevelMain"),
                left: percent("device_batteryLevelLeft"),
                right: percent("device_batteryLevelRight"),
                case: percent("device_batteryLevelCase"),
            }
        });
    Ok(found.collect())
}

pub fn registered(listing: &str) -> Vec<Found> {
    listing
        .split("+-o ")
        .filter_map(|block| {
            let value = |key: &str| {
                block.lines().find_map(|line| {
                    line.trim_start_matches([' ', '|'])
                        .strip_prefix('"')?
                        .strip_prefix(key)?
                        .strip_prefix("\" = ")
                        .map(|value| value.trim().trim_matches('"'))
                })
            };
            let percent = value("BatteryPercent")?.parse().ok()?;
            let name = value("Product")?;
            Some(Found {
                key: value("DeviceAddress")
                    .and_then(hardware_address)
                    .unwrap_or_else(|| name.to_lowercase()),
                name: name.to_owned(),
                kind: kind_of(name),
                percent: Some(percent),
                ..Found::default()
            })
        })
        .collect()
}

pub fn joined(mut listed: Vec<Found>, registry: Vec<Found>) -> Vec<Found> {
    let unaddressed = |one: &Found| hardware_address(&one.key).is_none();
    for extra in registry {
        let at = listed.iter().position(|one| one.key == extra.key).or_else(|| {
            listed.iter().position(|one| {
                one.name.eq_ignore_ascii_case(&extra.name)
                    && (unaddressed(one) || unaddressed(&extra))
            })
        });
        match at {
            Some(at) => listed[at].merge(extra),
            None => listed.push(extra),
        }
    }
    listed
}

fn percent_of(text: &str) -> Option<u8> {
    text.trim().trim_end_matches('%').trim().parse().ok()
}

fn hardware_address(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(|c| !matches!(c, ':' | '-')).collect();
    (digits.len() == 12 && digits.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| digits.to_ascii_lowercase())
}

fn kind_of(words: &str) -> PeripheralKind {
    let words = words.to_lowercase();
    let says = |any: &[&str]| any.iter().any(|word| words.contains(word));
    if says(&["headphone", "headset", "airpods"]) {
        PeripheralKind::Headphones
    } else if says(&["speaker"]) {
        PeripheralKind::Speaker
    } else if says(&["keyboard"]) {
        PeripheralKind::Keyboard
    } else if says(&["trackpad"]) {
        PeripheralKind::Trackpad
    } else if says(&["mouse"]) {
        PeripheralKind::Mouse
    } else if says(&["gamepad", "controller"]) {
        PeripheralKind::Gamepad
    } else {
        PeripheralKind::Other
    }
}
