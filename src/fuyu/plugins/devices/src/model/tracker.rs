use std::collections::HashMap;

use super::{AudioKind, DeviceAlert, Output, Peripheral};

pub const BATTERY_WAIT_POLLS: u32 = 3;
pub const PERIPHERAL_BATTERY_WAIT_POLLS: u32 = 2;
pub const QUIET_RECONNECT_MS: u64 = 24 * 60 * 60 * 1_000;

#[derive(Debug, Default)]
pub struct OutputCache {
    outputs: Option<Vec<Output>>,
    seen: Option<u64>,
}

impl OutputCache {
    pub fn read(&mut self, epoch: Option<u64>, query: impl FnOnce() -> Option<Vec<Output>>) -> Option<Vec<Output>> {
        if (epoch.is_none() || epoch != self.seen)
            && let Some(outputs) = query()
        {
            self.outputs = Some(outputs);
            self.seen = epoch;
        }
        self.outputs.clone()
    }
}

#[derive(Debug, Default)]
pub struct OutputTracker {
    known: Option<Vec<Output>>,
    waiting: Vec<(Output, u32)>,
}

impl OutputTracker {
    pub fn wants_batteries(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub fn update(&mut self, outputs: Vec<Output>, batteries: &HashMap<String, u8>) -> Vec<DeviceAlert> {
        let mut alerts = Vec::new();
        let Some(known) = self.known.replace(outputs.clone()) else {
            return alerts;
        };
        let present = |list: &[Output], device: &str| list.iter().any(|output| output.device == device);

        let mut gone: Vec<&Output> = Vec::new();
        for output in known.iter().filter(|output| !present(&outputs, &output.device)) {
            if gone.iter().any(|seen| seen.device == output.device) {
                continue;
            }
            gone.push(output);
            if let Some(index) = self.waiting.iter().position(|(waiting, _)| waiting.device == output.device) {
                self.waiting.remove(index);
                continue;
            }
            alerts.push(DeviceAlert::AudioDisconnected { name: output.name.clone(), device: output.kind });
        }

        let mut new: Vec<&Output> = outputs.iter().filter(|output| !present(&known, &output.device)).collect();
        new.sort_by_key(|output| output.kind != AudioKind::Headphones);
        for output in new {
            if self.waiting.iter().any(|(waiting, _)| waiting.device == output.device) {
                continue;
            }
            self.waiting.push((output.clone(), 0));
        }

        let waiting = std::mem::take(&mut self.waiting);
        for (output, polls) in waiting {
            let battery = batteries.get(&output.device).copied();
            if battery.is_none() && output.bluetooth && polls < BATTERY_WAIT_POLLS {
                self.waiting.push((output, polls + 1));
                continue;
            }
            alerts.push(DeviceAlert::AudioConnected { name: output.name, device: output.kind, battery });
        }
        alerts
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
    left: HashMap<String, u64>,
}

impl PeripheralTracker {
    pub fn update(&mut self, peripherals: &[Peripheral], now_ms: u64) -> Vec<DeviceAlert> {
        let first = !std::mem::replace(&mut self.started, true);
        self.left.retain(|_, &mut since| now_ms.saturating_sub(since) < QUIET_RECONNECT_MS);

        let gone: Vec<String> = self
            .present
            .keys()
            .filter(|device| !peripherals.iter().any(|peripheral| &peripheral.device == *device))
            .cloned()
            .collect();
        for device in gone {
            let unannounced = self.present.remove(&device).is_some_and(|state| state.arrival == Arrival::New && !state.settled);
            if !unannounced {
                self.left.insert(device, now_ms);
            }
        }

        let mut alerts = Vec::new();
        let mut checked: Vec<&str> = Vec::new();
        for peripheral in peripherals {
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
                        if state.arrival == Arrival::New {
                            alerts.push(DeviceAlert::PeripheralConnected {
                                name: peripheral.name.clone(),
                                device: peripheral.kind,
                                battery,
                            });
                        }
                    }
                    None if state.waited < PERIPHERAL_BATTERY_WAIT_POLLS => state.waited += 1,
                    None => state.settled = true,
                }
            }
        }
        alerts
    }
}

#[derive(Debug, Default)]
pub struct PowerTracker {
    plugged_in: Option<bool>,
}

impl PowerTracker {
    pub fn update(&mut self, plugged_in: Option<bool>, battery: Option<u8>) -> Option<DeviceAlert> {
        let now = plugged_in?;
        let before = self.plugged_in.replace(now)?;
        match (before, now) {
            (false, true) => Some(DeviceAlert::PowerConnected { battery }),
            (true, false) => Some(DeviceAlert::PowerDisconnected { battery }),
            _ => None,
        }
    }

    pub fn reset(&mut self) {
        self.plugged_in = None;
    }
}
