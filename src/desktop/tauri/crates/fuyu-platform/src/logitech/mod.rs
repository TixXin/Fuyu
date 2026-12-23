mod hidpp;

use std::{
    collections::HashMap,
    ffi::CString,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::platform::clocks;
use hidpp::{Params, Reply};

const LOGITECH: u16 = 0x046D;
const VENDOR_PAGE: u16 = 0xFF00;
const LONG_USAGE: u16 = 0x0002;
const RECEIVER_PRODUCTS: &[u16] = &[0xC52B, 0xC532, 0xC534, 0xC539, 0xC53A, 0xC53F, 0xC541, 0xC545, 0xC547, 0xC548, 0xC54D];
const SLOTS: std::ops::RangeInclusive<u8> = 1..=6;
const REPLY_WAIT: Duration = Duration::from_millis(250);
const RETRY_MISSING: Duration = Duration::from_secs(120);
const ASLEEP_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_NAME: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidDeviceKind {
    Mouse,
    Keyboard,
    Trackpad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidPeripheral {
    pub device: String,
    pub name: String,
    pub kind: HidDeviceKind,
    pub battery: u8,
    pub silent_for: Option<Duration>,
    pub bluetooth: Vec<u16>,
}

#[derive(Clone)]
struct Known {
    battery: u8,
    unified: bool,
    name: String,
    kind: HidDeviceKind,
    bluetooth: Vec<u16>,
}

struct Answer {
    known: Known,
    battery: u8,
    at: Duration,
}

struct Slot {
    last: Option<Answer>,
    retry_at: Option<Duration>,
}

impl Slot {
    fn peripheral(&self, receiver: &str, slot: u8, now: Duration) -> Option<HidPeripheral> {
        self.last.as_ref().map(|last| HidPeripheral {
            device: format!("{receiver}-{slot}"),
            name: last.known.name.clone(),
            kind: last.known.kind,
            battery: last.battery,
            silent_for: self.retry_at.map(|_| now.saturating_sub(last.at)),
            bluetooth: last.known.bluetooth.clone(),
        })
    }
}

struct Receiver {
    path: CString,
    key: String,
}

fn slots() -> &'static Mutex<HashMap<(String, u8), Slot>> {
    static SLOT_CACHE: OnceLock<Mutex<HashMap<(String, u8), Slot>>> = OnceLock::new();
    SLOT_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_receiver(info: &DeviceInfo) -> bool {
    info.vendor_id() == LOGITECH
        && info.usage_page() == VENDOR_PAGE
        && (RECEIVER_PRODUCTS.contains(&info.product_id())
            || info.product_string().is_some_and(|name| name.to_ascii_lowercase().contains("receiver")))
}

fn receivers<'a>(list: impl Iterator<Item = &'a DeviceInfo>) -> Vec<Receiver> {
    let mut chosen: HashMap<String, (bool, CString)> = HashMap::new();
    for info in list.filter(|info| is_receiver(info)) {
        let key = format!(
            "logitech-{:04x}-{}-{}",
            info.product_id(),
            info.serial_number().unwrap_or_default(),
            info.interface_number()
        );
        let long = info.usage() == LONG_USAGE;
        let keep = chosen.get(&key).is_none_or(|(had_long, _)| long && !had_long);
        if keep {
            chosen.insert(key, (long, info.path().to_owned()));
        }
    }
    let mut found: Vec<Receiver> = chosen.into_iter().map(|(key, (_, path))| Receiver { path, key }).collect();
    found.sort_by(|a, b| a.key.cmp(&b.key));
    found
}

fn call(device: &HidDevice, slot: u8, feature: u8, function: u8, params: &[u8]) -> Option<Params> {
    let sent = hidpp::request(slot, feature, function, params);
    device.write(&sent).ok()?;
    let deadline = Instant::now() + REPLY_WAIT;
    let mut buffer = [0u8; 64];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let millis = i32::try_from(left.as_millis()).unwrap_or(i32::MAX).max(1);
        let read = device.read_timeout(&mut buffer, millis).ok()?;
        if read == 0 {
            return None;
        }
        match hidpp::match_reply(&sent, &buffer[..read]) {
            Reply::Data(params) => return Some(params),
            Reply::Error => return None,
            Reply::Other => {}
        }
    }
}

fn feature_index(device: &HidDevice, slot: u8, feature: u16) -> Option<u8> {
    let reply = call(device, slot, hidpp::ROOT_FEATURE, hidpp::ROOT_GET_FEATURE, &hidpp::feature_id(feature))?;
    (reply[0] != 0).then_some(reply[0])
}

fn read_name(device: &HidDevice, slot: u8, index: u8) -> Option<String> {
    let length = usize::from(call(device, slot, index, hidpp::NAME_COUNT, &[])?[0]).min(MAX_NAME);
    let mut name = Vec::with_capacity(length);
    while name.len() < length {
        let offset = u8::try_from(name.len()).ok()?;
        let chunk = call(device, slot, index, hidpp::NAME_CHUNK, &[offset])?;
        let part = hidpp::name_chunk(&chunk, length - name.len());
        if part.is_empty() {
            break;
        }
        name.extend_from_slice(part);
    }
    let name = String::from_utf8_lossy(&name).trim().to_string();
    (!name.is_empty()).then_some(name)
}

fn probe(device: &HidDevice, slot: u8) -> Option<Known> {
    let (battery, unified) = match feature_index(device, slot, hidpp::UNIFIED_BATTERY) {
        Some(index) => (index, true),
        None => (feature_index(device, slot, hidpp::BATTERY_STATUS)?, false),
    };
    let naming = feature_index(device, slot, hidpp::DEVICE_NAME);
    let kind = naming
        .and_then(|index| call(device, slot, index, hidpp::NAME_TYPE, &[]))
        .and_then(|reply| hidpp::kind_from_type(reply[0]));
    let name = naming.and_then(|index| read_name(device, slot, index));
    let kind = kind.unwrap_or(HidDeviceKind::Mouse);
    let name = name.unwrap_or_else(|| "Logitech".to_string());
    let bluetooth = feature_index(device, slot, hidpp::DEVICE_INFO)
        .and_then(|index| call(device, slot, index, hidpp::INFO_IDS, &[]))
        .map(|reply| hidpp::bluetooth_products(&reply))
        .unwrap_or_default();
    Some(Known { battery, unified, name, kind, bluetooth })
}

fn level(device: &HidDevice, slot: u8, known: &Known) -> Option<u8> {
    if known.unified {
        hidpp::unified_battery(&call(device, slot, known.battery, hidpp::UNIFIED_STATUS, &[])?)
    } else {
        hidpp::battery_status(&call(device, slot, known.battery, hidpp::BATTERY_LEVEL, &[])?)
    }
}

fn ask(device: &HidDevice, slot: u8, known: Option<Known>) -> Option<(Known, u8)> {
    let known = known.or_else(|| probe(device, slot))?;
    let battery = level(device, slot, &known)?;
    Some((known, battery))
}

fn read_slot(
    receiver: &str,
    slot: u8,
    cache: &mut HashMap<(String, u8), Slot>,
    now: Duration,
    ask: impl FnOnce(Option<Known>) -> Option<(Known, u8)>,
) -> Option<HidPeripheral> {
    let id = (receiver.to_string(), slot);
    let before = cache.remove(&id);
    let next = match before {
        Some(resting) if resting.retry_at.is_some_and(|retry_at| now < retry_at) => resting,
        before => {
            let awake = before.as_ref().filter(|slot| slot.retry_at.is_none());
            let known = awake.and_then(|slot| slot.last.as_ref()).map(|last| last.known.clone());
            match ask(known) {
                Some((known, battery)) => Slot { last: Some(Answer { known, battery, at: now }), retry_at: None },
                None => Slot {
                    last: before.and_then(|slot| slot.last).filter(|last| now.saturating_sub(last.at) < ASLEEP_FOR),
                    retry_at: Some(now + RETRY_MISSING),
                },
            }
        }
    };
    let peripheral = next.peripheral(receiver, slot, now);
    cache.insert(id, next);
    peripheral
}

#[cfg(target_os = "macos")]
static HID_ON_MAIN_THREAD: OnceLock<bool> = OnceLock::new();

#[cfg(target_os = "macos")]
pub const MAIN_THREAD_WAIT: Duration = Duration::from_secs(5);

#[cfg(target_os = "macos")]
pub fn needs_main_thread_warm() -> bool {
    HID_ON_MAIN_THREAD.get().is_none()
}

#[cfg(target_os = "macos")]
pub fn warm_on_main_thread() {
    let _ = HID_ON_MAIN_THREAD.set(HidApi::new().is_ok());
}

#[cfg(target_os = "macos")]
fn hid_ready() -> bool {
    HID_ON_MAIN_THREAD.get() == Some(&true)
}

#[cfg(not(target_os = "macos"))]
fn hid_ready() -> bool {
    true
}

pub fn read_peripherals() -> Vec<HidPeripheral> {
    if !hid_ready() {
        return Vec::new();
    }
    let Ok(api) = HidApi::new() else {
        return Vec::new();
    };
    let found_receivers = receivers(api.device_list());
    let mut cache = slots().lock().unwrap_or_else(PoisonError::into_inner);
    cache.retain(|(receiver, _), _| found_receivers.iter().any(|found| &found.key == receiver));
    let mut found = Vec::new();
    for receiver in &found_receivers {
        let Ok(device) = api.open_path(&receiver.path) else {
            continue;
        };
        for slot in SLOTS {
            if let Some(peripheral) = read_slot(&receiver.key, slot, &mut cache, clocks::including_sleep(), |known| ask(&device, slot, known)) {
                found.push(peripheral);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);
    const HOUR: Duration = Duration::from_secs(3600);

    fn mouse() -> Known {
        Known { battery: 6, unified: true, name: "MX Master 3S".into(), kind: HidDeviceKind::Mouse, bluetooth: vec![0xB034] }
    }

    fn battery(cache: &mut HashMap<(String, u8), Slot>, now: Duration, answer: Option<u8>) -> Option<u8> {
        read_slot("receiver", 1, cache, now, |known| answer.map(|battery| (known.unwrap_or_else(mouse), battery)))
            .map(|found| found.battery)
    }

    #[test]
    fn a_device_that_stops_answering_keeps_its_last_battery_until_it_wakes() {
        let mut cache = HashMap::new();
        assert_eq!(battery(&mut cache, MINUTE, Some(70)), Some(70));
        assert_eq!(battery(&mut cache, 2 * MINUTE, None), Some(70));
        assert_eq!(battery(&mut cache, 3 * HOUR, None), Some(70));
        assert_eq!(battery(&mut cache, 4 * HOUR, Some(64)), Some(64));
    }

    #[test]
    fn a_kept_battery_says_how_long_ago_it_was_read() {
        let mut cache = HashMap::new();
        let mut silence = |now, answer: Option<u8>| {
            read_slot("receiver", 1, &mut cache, now, |known| answer.map(|battery| (known.unwrap_or_else(mouse), battery)))
                .map(|found| (found.silent_for, found.bluetooth))
        };
        assert_eq!(silence(HOUR, Some(70)), Some((None, vec![0xB034])));
        assert_eq!(silence(HOUR + MINUTE, None), Some((Some(MINUTE), vec![0xB034])));
        assert_eq!(silence(HOUR + 2 * MINUTE, None), Some((Some(2 * MINUTE), vec![0xB034])));
        assert_eq!(silence(3 * HOUR, Some(64)), Some((None, vec![0xB034])));
    }

    #[test]
    fn a_device_silent_for_a_day_is_gone() {
        let mut cache = HashMap::new();
        battery(&mut cache, HOUR, Some(70));
        assert_eq!(battery(&mut cache, 24 * HOUR, None), Some(70));
        assert_eq!(battery(&mut cache, 25 * HOUR, None), None);
        assert_eq!(battery(&mut cache, 26 * HOUR, Some(64)), Some(64));
    }

    #[test]
    fn a_silent_slot_is_left_alone_for_two_minutes_and_then_identified_again() {
        let mut cache = HashMap::new();
        assert_eq!(battery(&mut cache, HOUR, None), None);
        battery(&mut cache, 2 * HOUR, Some(70));
        battery(&mut cache, 2 * HOUR + MINUTE, None);
        let resting = read_slot("receiver", 1, &mut cache, 2 * HOUR + 2 * MINUTE, |_| panic!("asked too soon"));
        assert_eq!(resting.map(|found| found.battery), Some(70));
        let keyboard = Known { battery: 4, unified: false, name: "MX Keys".into(), kind: HidDeviceKind::Keyboard, bluetooth: Vec::new() };
        let woken = read_slot("receiver", 1, &mut cache, 2 * HOUR + 3 * MINUTE, |known| {
            assert!(known.is_none());
            Some((keyboard, 50))
        });
        assert_eq!(woken.map(|found| (found.name, found.battery)), Some(("MX Keys".into(), 50)));
    }
}
