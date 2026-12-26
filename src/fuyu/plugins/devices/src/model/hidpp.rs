use std::collections::HashMap;

use super::PeripheralKind;

pub const LOGITECH_VENDOR_ID: u16 = 0x046D;
pub const VENDOR_PAGE: u16 = 0xFF00;
pub const LONG_USAGE: u16 = 0x0002;
pub const RECEIVER_PRODUCTS: &[u16] = &[0xC52B, 0xC532, 0xC534, 0xC539, 0xC53A, 0xC53F, 0xC541, 0xC545, 0xC547, 0xC548, 0xC54D];
pub const SLOTS: std::ops::RangeInclusive<u8> = 1..=6;
pub const REPLY_WAIT_MS: u64 = 250;
pub const RETRY_MISSING_MS: u64 = 120_000;
pub const ASLEEP_FOR_MS: u64 = 24 * 60 * 60 * 1_000;
pub const MAX_NAME: usize = 48;

pub const SHORT_REPORT: u8 = 0x10;
pub const LONG_REPORT: u8 = 0x11;
pub const LONG_LEN: usize = 20;
pub const PARAMS_LEN: usize = LONG_LEN - 4;
const SOFTWARE_ID: u8 = 0x0B;
const ERROR_V2: u8 = 0xFF;
const ERROR_V1: u8 = 0x8F;

pub const ROOT_FEATURE: u8 = 0x00;
pub const ROOT_GET_FEATURE: u8 = 0;
pub const DEVICE_INFO: u16 = 0x0003;
pub const INFO_IDS: u8 = 0;
pub const DEVICE_NAME: u16 = 0x0005;
pub const NAME_COUNT: u8 = 0;
pub const NAME_CHUNK: u8 = 1;
pub const NAME_TYPE: u8 = 2;
pub const UNIFIED_BATTERY: u16 = 0x1004;
pub const UNIFIED_STATUS: u8 = 1;
pub const BATTERY_STATUS: u16 = 0x1000;
pub const BATTERY_LEVEL: u8 = 0;

pub type Params = [u8; PARAMS_LEN];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidPeripheral {
    pub device: String,
    pub name: String,
    pub kind: PeripheralKind,
    pub battery: u8,
    pub silent_for_secs: Option<u64>,
    pub bluetooth: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDevice {
    pub battery: u8,
    pub unified: bool,
    pub name: String,
    pub kind: PeripheralKind,
    pub bluetooth: Vec<u16>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Data(Params),
    Error,
    Other,
}

pub fn is_receiver(vendor_id: u16, product_id: u16, usage_page: u16, product_name: Option<&str>) -> bool {
    vendor_id == LOGITECH_VENDOR_ID
        && usage_page == VENDOR_PAGE
        && (RECEIVER_PRODUCTS.contains(&product_id)
            || product_name.is_some_and(|name| name.to_ascii_lowercase().contains("receiver")))
}

pub fn request(device: u8, feature: u8, function: u8, params: &[u8]) -> [u8; LONG_LEN] {
    let mut packet = [0u8; LONG_LEN];
    packet[0] = LONG_REPORT;
    packet[1] = device;
    packet[2] = feature;
    packet[3] = (function << 4) | SOFTWARE_ID;
    let len = params.len().min(PARAMS_LEN);
    packet[4..4 + len].copy_from_slice(&params[..len]);
    packet
}

pub fn feature_id(feature: u16) -> [u8; 2] {
    feature.to_be_bytes()
}

pub fn match_reply(sent: &[u8; LONG_LEN], got: &[u8]) -> Reply {
    if got.len() < 7 || !matches!(got[0], SHORT_REPORT | LONG_REPORT) || got[1] != sent[1] {
        return Reply::Other;
    }
    if got[2] == ERROR_V2 && got[3] == sent[2] && got[4] == sent[3] {
        return Reply::Error;
    }
    if got[2] == ERROR_V1 && got[3] == sent[2] {
        return Reply::Error;
    }
    if got[2] != sent[2] || got[3] != sent[3] {
        return Reply::Other;
    }
    let mut params = [0u8; PARAMS_LEN];
    let body = &got[4..];
    let len = body.len().min(PARAMS_LEN);
    params[..len].copy_from_slice(&body[..len]);
    Reply::Data(params)
}

fn level_from_flags(flags: u8) -> Option<u8> {
    if flags & 0x08 != 0 {
        Some(100)
    } else if flags & 0x04 != 0 {
        Some(60)
    } else if flags & 0x02 != 0 {
        Some(20)
    } else if flags & 0x01 != 0 {
        Some(5)
    } else {
        None
    }
}

pub fn unified_battery(params: &Params) -> Option<u8> {
    let percent = params[0];
    if (1..=100).contains(&percent) { Some(percent) } else { level_from_flags(params[1]) }
}

pub fn battery_status(params: &Params) -> Option<u8> {
    let percent = params[0];
    (1..=100).contains(&percent).then_some(percent)
}

pub fn kind_from_type(device_type: u8) -> Option<PeripheralKind> {
    match device_type {
        0 | 2 => Some(PeripheralKind::Keyboard),
        3 | 5 => Some(PeripheralKind::Mouse),
        4 => Some(PeripheralKind::Trackpad),
        _ => None,
    }
}

pub fn bluetooth_products(params: &Params) -> Vec<u16> {
    const TRANSPORTS: usize = 6;
    const BLUETOOTH: [u8; 2] = [0x01, 0x02];
    BLUETOOTH
        .iter()
        .filter(|&&transport| params[TRANSPORTS] & transport != 0)
        .zip(params[TRANSPORTS + 1..].as_chunks::<2>().0)
        .map(|(_, &id)| u16::from_be_bytes(id))
        .filter(|&id| id != 0)
        .collect()
}

pub fn name_chunk(params: &Params, wanted: usize) -> &[u8] {
    let end = params.iter().position(|byte| *byte == 0).unwrap_or(PARAMS_LEN).min(wanted);
    &params[..end]
}

fn call_with(
    slot: u8,
    feature: u8,
    function: u8,
    params: &[u8],
    exchange: &mut impl FnMut([u8; LONG_LEN]) -> Option<Vec<u8>>,
) -> Option<Params> {
    let sent = request(slot, feature, function, params);
    let got = exchange(sent)?;
    match match_reply(&sent, &got) {
        Reply::Data(params) => Some(params),
        Reply::Error | Reply::Other => None,
    }
}

fn feature_index(
    slot: u8,
    feature: u16,
    exchange: &mut impl FnMut([u8; LONG_LEN]) -> Option<Vec<u8>>,
) -> Option<u8> {
    let reply = call_with(slot, ROOT_FEATURE, ROOT_GET_FEATURE, &feature_id(feature), exchange)?;
    (reply[0] != 0).then_some(reply[0])
}

fn read_name(slot: u8, index: u8, exchange: &mut impl FnMut([u8; LONG_LEN]) -> Option<Vec<u8>>) -> Option<String> {
    let length = usize::from(call_with(slot, index, NAME_COUNT, &[], exchange)?[0]).min(MAX_NAME);
    let mut name = Vec::with_capacity(length);
    while name.len() < length {
        let offset = u8::try_from(name.len()).ok()?;
        let chunk = call_with(slot, index, NAME_CHUNK, &[offset], exchange)?;
        let part = name_chunk(&chunk, length - name.len());
        if part.is_empty() {
            break;
        }
        name.extend_from_slice(part);
    }
    let name = String::from_utf8_lossy(&name).trim().to_owned();
    (!name.is_empty()).then_some(name)
}

pub fn probe_slot(slot: u8, exchange: &mut impl FnMut([u8; LONG_LEN]) -> Option<Vec<u8>>) -> Option<KnownDevice> {
    let (battery, unified) = match feature_index(slot, UNIFIED_BATTERY, exchange) {
        Some(index) => (index, true),
        None => (feature_index(slot, BATTERY_STATUS, exchange)?, false),
    };
    let naming = feature_index(slot, DEVICE_NAME, exchange);
    let kind = naming
        .and_then(|index| call_with(slot, index, NAME_TYPE, &[], exchange))
        .and_then(|reply| kind_from_type(reply[0]))
        .unwrap_or(PeripheralKind::Mouse);
    let name = naming.and_then(|index| read_name(slot, index, exchange)).unwrap_or_else(|| "Logitech".to_owned());
    let bluetooth = feature_index(slot, DEVICE_INFO, exchange)
        .and_then(|index| call_with(slot, index, INFO_IDS, &[], exchange))
        .map(|reply| bluetooth_products(&reply))
        .unwrap_or_default();
    Some(KnownDevice { battery, unified, name, kind, bluetooth })
}

pub fn read_battery(
    slot: u8,
    known: &KnownDevice,
    exchange: &mut impl FnMut([u8; LONG_LEN]) -> Option<Vec<u8>>,
) -> Option<u8> {
    if known.unified {
        unified_battery(&call_with(slot, known.battery, UNIFIED_STATUS, &[], exchange)?)
    } else {
        battery_status(&call_with(slot, known.battery, BATTERY_LEVEL, &[], exchange)?)
    }
}

pub fn ask_slot(
    slot: u8,
    known: Option<KnownDevice>,
    exchange: &mut impl FnMut([u8; LONG_LEN]) -> Option<Vec<u8>>,
) -> Option<(KnownDevice, u8)> {
    let known = known.or_else(|| probe_slot(slot, exchange))?;
    let battery = read_battery(slot, &known, exchange)?;
    Some((known, battery))
}

struct Answer {
    known: KnownDevice,
    battery: u8,
    at_ms: u64,
}

struct SlotEntry {
    last: Option<Answer>,
    retry_at_ms: Option<u64>,
}

impl SlotEntry {
    fn peripheral(&self, receiver: &str, slot: u8, now_ms: u64) -> Option<HidPeripheral> {
        self.last.as_ref().map(|last| HidPeripheral {
            device: format!("{receiver}-{slot}"),
            name: last.known.name.clone(),
            kind: last.known.kind,
            battery: last.battery,
            silent_for_secs: self.retry_at_ms.map(|_| now_ms.saturating_sub(last.at_ms) / 1_000),
            bluetooth: last.known.bluetooth.clone(),
        })
    }
}

#[derive(Default)]
pub struct SlotCache {
    slots: HashMap<(String, u8), SlotEntry>,
}

impl SlotCache {
    pub fn retain_receivers(&mut self, active: &[String]) {
        self.slots.retain(|(receiver, _), _| active.iter().any(|found| found == receiver));
    }

    pub fn read_slot(
        &mut self,
        receiver: &str,
        slot: u8,
        now_ms: u64,
        ask: impl FnOnce(Option<KnownDevice>) -> Option<(KnownDevice, u8)>,
    ) -> Option<HidPeripheral> {
        let id = (receiver.to_owned(), slot);
        let before = self.slots.remove(&id);
        let next = match before {
            Some(resting) if resting.retry_at_ms.is_some_and(|retry_at| now_ms < retry_at) => resting,
            before => {
                let awake = before.as_ref().filter(|entry| entry.retry_at_ms.is_none());
                let known = awake.and_then(|entry| entry.last.as_ref()).map(|last| last.known.clone());
                match ask(known) {
                    Some((known, battery)) => SlotEntry { last: Some(Answer { known, battery, at_ms: now_ms }), retry_at_ms: None },
                    None => SlotEntry {
                        last: before
                            .and_then(|entry| entry.last)
                            .filter(|last| now_ms.saturating_sub(last.at_ms) < ASLEEP_FOR_MS),
                        retry_at_ms: Some(now_ms.saturating_add(RETRY_MISSING_MS)),
                    },
                }
            }
        };
        let peripheral = next.peripheral(receiver, slot, now_ms);
        self.slots.insert(id, next);
        peripheral
    }
}
