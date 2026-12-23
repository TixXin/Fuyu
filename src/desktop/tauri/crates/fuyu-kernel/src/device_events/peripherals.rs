use std::{collections::HashMap, time::Duration};

use serde::Serialize;

use super::tracker::{note_low, warn_low, DeviceAlert};

const BATTERY_WAIT_POLLS: u32 = 2;
pub const QUIET_RECONNECT: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PeripheralKind {
    Mouse,
    Keyboard,
    Trackpad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peripheral {
    pub device: String,
    pub name: String,
    pub kind: PeripheralKind,
    pub battery: Option<u8>,
    pub silent_for: Option<Duration>,
}

#[cfg(any(target_os = "macos", test))]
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

#[cfg(any(windows, test))]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arrival {
    AtStart,
    New,
    Back,
}

#[derive(Debug)]
struct Present {
    waited: u32,
    settled: bool,
    arrival: Arrival,
}

#[derive(Debug, Default)]
pub struct PeripheralTracker {
    started: bool,
    present: HashMap<String, Present>,
    left: HashMap<String, Duration>,
    warned: HashMap<String, u8>,
}

impl PeripheralTracker {
    pub fn update(&mut self, peripherals: Vec<Peripheral>, now: Duration) -> Vec<DeviceAlert> {
        let first = !std::mem::replace(&mut self.started, true);
        let Self { left, warned, .. } = self;
        left.retain(|device, &mut since| {
            let recent = now.saturating_sub(since) < QUIET_RECONNECT;
            if !recent {
                warned.remove(device);
            }
            recent
        });

        let gone: Vec<String> =
            self.present.keys().filter(|device| !peripherals.iter().any(|p| &p.device == *device)).cloned().collect();
        for device in gone {
            let unannounced = self.present.remove(&device).is_some_and(|state| state.arrival == Arrival::New && !state.settled);
            if !unannounced {
                self.left.insert(device, now);
            }
        }

        let mut alerts = Vec::new();
        let mut checked: Vec<&str> = Vec::new();
        for peripheral in &peripherals {
            if checked.contains(&peripheral.device.as_str()) {
                continue;
            }
            checked.push(&peripheral.device);
            let arrival = match self.left.remove(&peripheral.device) {
                Some(_) => Arrival::Back,
                None if first => Arrival::AtStart,
                None => Arrival::New,
            };
            let state = self.present.entry(peripheral.device.clone()).or_insert(Present { waited: 0, settled: false, arrival });
            if !state.settled {
                match peripheral.battery {
                    Some(_) if state.arrival == Arrival::Back => state.settled = true,
                    Some(battery) => {
                        state.settled = true;
                        note_low(&mut self.warned, &peripheral.device, battery);
                        if state.arrival == Arrival::New {
                            alerts.push(DeviceAlert::PeripheralConnected {
                                name: peripheral.name.clone(),
                                device: peripheral.kind,
                                battery,
                            });
                        }
                    }
                    None if state.waited < BATTERY_WAIT_POLLS => state.waited += 1,
                    None => state.settled = true,
                }
                if state.arrival != Arrival::Back || !state.settled {
                    continue;
                }
            }
            let Some(battery) = peripheral.battery else { continue };
            if warn_low(&mut self.warned, &peripheral.device, battery) {
                alerts.push(DeviceAlert::BatteryLow { name: peripheral.name.clone(), battery });
            }
        }
        alerts
    }
}
