pub mod batteries;
pub mod hidpp;
pub mod laptop;
pub mod low_battery;
pub mod tracker;

use serde::{Deserialize, Serialize};

pub const IDLE_BATTERY_WAIT_SECS: u64 = 3_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioKind {
    Headphones,
    Headset,
    Speaker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PeripheralKind {
    Mouse,
    Keyboard,
    Trackpad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatteryDeviceKind {
    Headphones,
    Headset,
    Speaker,
    Mouse,
    Keyboard,
    Trackpad,
}

impl From<AudioKind> for BatteryDeviceKind {
    fn from(kind: AudioKind) -> Self {
        match kind {
            AudioKind::Headphones => Self::Headphones,
            AudioKind::Headset => Self::Headset,
            AudioKind::Speaker => Self::Speaker,
        }
    }
}

impl From<PeripheralKind> for BatteryDeviceKind {
    fn from(kind: PeripheralKind) -> Self {
        match kind {
            PeripheralKind::Mouse => Self::Mouse,
            PeripheralKind::Keyboard => Self::Keyboard,
            PeripheralKind::Trackpad => Self::Trackpad,
        }
    }
}

impl BatteryDeviceKind {
    pub fn icon_name(self) -> &'static str {
        match self {
            Self::Headphones | Self::Headset => "headphones",
            Self::Speaker => "speaker",
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
            Self::Trackpad => "touchpad",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub id: String,
    pub name: String,
    pub kind: AudioKind,
    pub device: String,
    pub bluetooth: bool,
}

impl Output {
    pub fn classify(id: String, name: String, form_factor: u32, enumerator: &str, device: Option<String>) -> Option<Self> {
        let bluetooth = enumerator.starts_with("BTH");
        let kind = match form_factor {
            3 => AudioKind::Headphones,
            5 => AudioKind::Headset,
            _ if bluetooth => AudioKind::Speaker,
            _ => return None,
        };
        let device = device.unwrap_or_else(|| id.clone());
        Some(Self { id, name, kind, device, bluetooth })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Peripheral {
    pub device: String,
    pub name: String,
    pub kind: PeripheralKind,
    pub battery: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent_for_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralBattery {
    pub id: String,
    pub name: String,
    pub kind: BatteryDeviceKind,
    pub battery: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub charging: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum DeviceAlert {
    #[serde(rename_all = "camelCase")]
    AudioConnected { name: String, device: AudioKind, battery: Option<u8> },
    #[serde(rename_all = "camelCase")]
    AudioDisconnected { name: String, device: AudioKind },
    #[serde(rename_all = "camelCase")]
    PeripheralConnected { name: String, device: PeripheralKind, battery: u8 },
    #[serde(rename_all = "camelCase")]
    PowerConnected { battery: Option<u8> },
    #[serde(rename_all = "camelCase")]
    PowerDisconnected { battery: Option<u8> },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerMode {
    #[default]
    Normal,
    Smart,
    Saver,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerRuntimeState {
    pub mode: PowerMode,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollIntervals {
    pub output_secs: u64,
    pub power_secs: u64,
    pub peripheral_secs: u64,
    pub battery_secs: u64,
}

pub fn poll_intervals(state: PowerRuntimeState) -> PollIntervals {
    match (state.mode, state.active) {
        (PowerMode::Normal, _) | (PowerMode::Smart, true) => {
            PollIntervals { output_secs: 1, power_secs: 2, peripheral_secs: 15, battery_secs: 60 }
        }
        (PowerMode::Smart, false) => PollIntervals { output_secs: 2, power_secs: 4, peripheral_secs: 45, battery_secs: 180 },
        (PowerMode::Saver, true) => PollIntervals { output_secs: 2, power_secs: 4, peripheral_secs: 30, battery_secs: 120 },
        (PowerMode::Saver, false) => PollIntervals { output_secs: 3, power_secs: 6, peripheral_secs: 90, battery_secs: 300 },
    }
}

pub fn battery_consumer_ttl_secs(intervals: PollIntervals) -> u64 {
    intervals.battery_secs.saturating_mul(2).saturating_add(30)
}

pub fn loop_wait_secs(want_alerts: bool, want_batteries: bool, consumer_active: bool, intervals: PollIntervals) -> u64 {
    if want_alerts {
        intervals.output_secs
    } else if want_batteries && consumer_active {
        intervals.battery_secs
    } else {
        IDLE_BATTERY_WAIT_SECS
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BluetoothAccess {
    #[default]
    Unknown,
    Allowed,
    NotDetermined,
    Denied,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatteryCollapsedMode {
    #[default]
    Percent,
    Time,
}

impl BatteryCollapsedMode {
    pub fn parse(raw: &str) -> Self {
        if raw == "time" { Self::Time } else { Self::Percent }
    }
}
