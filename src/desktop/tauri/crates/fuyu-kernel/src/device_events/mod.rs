pub mod batteries;
pub mod peripherals;
#[cfg_attr(target_os = "macos", path = "readers_macos.rs")]
mod readers;
pub mod tracker;

#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    sync::{mpsc, Arc, OnceLock},
    time::{Duration, Instant},
};

use crate::{
    builtins,
    commands::CommandTable,
    plugin_kernel::worker::{Stop, Worker},
    system::power_mode::{self, PowerMode, PowerRuntimeState},
};

use batteries::{collect, latest, publish, PeripheralBattery, Published};
use peripherals::{Peripheral, PeripheralKind, PeripheralTracker};
use readers::{power_source, read_batteries, read_outputs, read_peripherals, start_thread};
use tracker::{DeviceAlert, OutputTracker, PowerTracker};

pub const DEVICE_ALERT_EVENT: &str = "device-alert";
pub const PERIPHERAL_BATTERIES_EVENT: &str = "peripheral-batteries";
pub const PLUGIN_ID: &str = "device-events";
pub const WATCHER: &str = "watcher";

const OUTPUT_POLL: Duration = Duration::from_secs(1);
const BATTERY_POLL: Duration = Duration::from_secs(60);
const POWER_POLL: Duration = Duration::from_secs(2);
const PERIPHERAL_POLL: Duration = Duration::from_secs(15);
const BATTERIES_WITHOUT_BLUETOOTH_OUTPUT: bool = cfg!(windows);

static HOST: OnceLock<Arc<dyn DeviceEventsHost>> = OnceLock::new();

pub trait DeviceEventsHost: Send + Sync + 'static {
    fn prepare(&self) {}
    fn emit_alert(&self, alert: DeviceAlert);
    fn emit_batteries(&self, list: Vec<PeripheralBattery>);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PollIntervals {
    pub output: Duration,
    pub power: Duration,
    pub peripheral: Duration,
    pub battery: Duration,
}

pub fn poll_intervals(state: PowerRuntimeState) -> PollIntervals {
    match (state.mode, state.active) {
        (PowerMode::Normal, _) | (PowerMode::Smart, true) => PollIntervals {
            output: OUTPUT_POLL,
            power: POWER_POLL,
            peripheral: PERIPHERAL_POLL,
            battery: BATTERY_POLL,
        },
        (PowerMode::Smart, false) => PollIntervals {
            output: Duration::from_secs(2),
            power: Duration::from_secs(4),
            peripheral: Duration::from_secs(45),
            battery: Duration::from_secs(180),
        },
        (PowerMode::Saver, true) => PollIntervals {
            output: Duration::from_secs(2),
            power: Duration::from_secs(4),
            peripheral: Duration::from_secs(30),
            battery: Duration::from_secs(120),
        },
        (PowerMode::Saver, false) => PollIntervals {
            output: Duration::from_secs(3),
            power: Duration::from_secs(6),
            peripheral: Duration::from_secs(90),
            battery: Duration::from_secs(300),
        },
    }
}

fn logitech_peripherals() -> Vec<Peripheral> {
    fuyu_platform::logitech::read_peripherals()
        .into_iter()
        .map(|item| Peripheral {
            device: item.device,
            name: item.name,
            kind: match item.kind {
                fuyu_platform::logitech::HidDeviceKind::Mouse => PeripheralKind::Mouse,
                fuyu_platform::logitech::HidDeviceKind::Keyboard => PeripheralKind::Keyboard,
                fuyu_platform::logitech::HidDeviceKind::Trackpad => PeripheralKind::Trackpad,
            },
            battery: Some(item.battery),
        })
        .collect()
}

struct PeripheralReader {
    ask: mpsc::Sender<()>,
    answers: mpsc::Receiver<Vec<Peripheral>>,
    busy: bool,
}

impl PeripheralReader {
    fn start() -> Option<Self> {
        let (ask, asked) = mpsc::channel::<()>();
        let (answer, answers) = mpsc::channel();
        std::thread::Builder::new()
            .name("device-peripherals".into())
            .spawn(move || {
                while asked.recv().is_ok() {
                    if answer.send(read_peripherals()).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Self { ask, answers, busy: false })
    }

    fn request(&mut self) {
        if !self.busy {
            self.busy = self.ask.send(()).is_ok();
        }
    }

    fn answer(&mut self) -> Option<Vec<Peripheral>> {
        let list = self.answers.try_recv().ok()?;
        self.busy = false;
        Some(list)
    }
}

fn wants_batteries(has_bluetooth: bool) -> bool {
    BATTERIES_WITHOUT_BLUETOOTH_OUTPUT || has_bluetooth
}

fn watch(host: &dyn DeviceEventsHost, stop: &Stop) {
    host.prepare();
    let Some(mut thread) = start_thread() else {
        return;
    };
    let mut outputs = OutputTracker::default();
    let mut power_tracker = PowerTracker::default();
    let mut peripheral_tracker = PeripheralTracker::default();
    let mut batteries = HashMap::new();
    let mut batteries_read: Option<Instant> = None;
    let mut power_read: Option<Instant> = None;
    let mut peripherals_read: Option<Instant> = None;
    let mut peripherals = Vec::new();
    let mut reader = PeripheralReader::start();
    let _published = Published;
    let waker = stop.waker();
    let _power_wake = power_mode::on_change(move || waker.wake());
    loop {
        let intervals = poll_intervals(power_mode::runtime_state());
        let current = read_outputs(&mut thread);
        let has_bluetooth = current.iter().any(|output| output.bluetooth);
        let battery_due = batteries_read.is_none_or(|at| at.elapsed() >= intervals.battery);
        if outputs.wants_batteries() || (wants_batteries(has_bluetooth) && battery_due) {
            batteries = read_batteries();
            batteries_read = Some(Instant::now());
        }
        for alert in outputs.update(current.clone(), &batteries) {
            host.emit_alert(alert);
        }
        if power_read.is_none_or(|at| at.elapsed() >= intervals.power) {
            power_read = Some(Instant::now());
            let (plugged_in, battery) = power_source();
            if let Some(alert) = power_tracker.update(plugged_in, battery) {
                host.emit_alert(alert);
            }
        }
        if peripherals_read.is_none_or(|at| at.elapsed() >= intervals.peripheral) {
            peripherals_read = Some(Instant::now());
            match reader.as_mut() {
                Some(reader) => reader.request(),
                None => {
                    peripherals = read_peripherals();
                    for alert in peripheral_tracker.update(peripherals.clone()) {
                        host.emit_alert(alert);
                    }
                }
            }
        }
        if let Some(list) = reader.as_mut().and_then(PeripheralReader::answer) {
            peripherals = list;
            for alert in peripheral_tracker.update(peripherals.clone()) {
                host.emit_alert(alert);
            }
        }
        let list = collect(&current, &batteries, &peripherals);
        if publish(&list) {
            host.emit_batteries(list);
        }
        if stop.wait(intervals.output) {
            return;
        }
    }
}

fn read_now() -> Vec<PeripheralBattery> {
    let Some(mut thread) = start_thread() else {
        return Vec::new();
    };
    let outputs = read_outputs(&mut thread);
    let has_bluetooth = outputs.iter().any(|output| output.bluetooth);
    let batteries = if wants_batteries(has_bluetooth) { read_batteries() } else { HashMap::new() };
    collect(&outputs, &batteries, &read_peripherals())
}

pub fn read_peripheral_batteries_now() -> Vec<PeripheralBattery> {
    std::thread::spawn(read_now).join().unwrap_or_default()
}

pub fn get_peripheral_batteries_blocking() -> Vec<PeripheralBattery> {
    if let Some(list) = latest() {
        return list;
    }
    if let Some(host) = HOST.get() {
        host.prepare();
    }
    read_peripheral_batteries_now()
}

pub fn init(host: Arc<dyn DeviceEventsHost>) {
    let _ = HOST.set(Arc::clone(&host));
    let watcher = Worker::new("device-events", move |stop| watch(host.as_ref(), &stop));
    if let Err(error) = builtins::register(PLUGIN_ID, WATCHER, Arc::new(watcher)) {
        eprintln!("[plugins-v3] {error}");
    }
}

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("get_peripheral_batteries", |_: serde_json::Value, _| {
        Ok(get_peripheral_batteries_blocking())
    })?;
    Ok(())
}
