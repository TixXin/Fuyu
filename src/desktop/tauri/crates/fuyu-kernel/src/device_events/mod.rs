pub mod batteries;
pub mod peripherals;
#[cfg_attr(target_os = "macos", path = "readers_macos.rs")]
mod readers;
pub mod tracker;

#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock, PoisonError,
    },
    time::{Duration, Instant},
};

use crate::{
    builtins::{self, Background},
    commands::CommandTable,
    plugin_kernel::worker::{Stop, Waker, Worker},
    system::power_mode::{self, PowerMode, PowerRuntimeState},
};

use batteries::{collect, latest, publish, PeripheralBattery, Published};
use peripherals::{Peripheral, PeripheralKind, PeripheralTracker};
use readers::{power_source, read_batteries, read_outputs, read_peripherals, start_thread};
use tracker::{DeviceAlert, OutputTracker, PowerTracker};

pub const DEVICE_ALERT_EVENT: &str = "device-alert";
pub const PERIPHERAL_BATTERIES_EVENT: &str = "peripheral-batteries";
pub const PLUGIN_ID: &str = "device-events";
pub const PERIPHERAL_BATTERY_PLUGIN_ID: &str = "peripheral-battery";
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

fn watch(
    host: &dyn DeviceEventsHost,
    stop: &Stop,
    alerts_on: &AtomicBool,
    batteries_on: &AtomicBool,
    waker_slot: &Mutex<Option<Waker>>,
) {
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
    *waker_slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker.clone());
    let _power_wake = power_mode::on_change(move || waker.wake());
    let mut was_alerts = alerts_on.load(Ordering::Acquire);
    let mut was_batteries = batteries_on.load(Ordering::Acquire);
    loop {
        let intervals = poll_intervals(power_mode::runtime_state());
        let want_alerts = alerts_on.load(Ordering::Acquire);
        let want_batteries = batteries_on.load(Ordering::Acquire);
        if !want_alerts && was_alerts {
            outputs = OutputTracker::default();
            power_tracker = PowerTracker::default();
            peripheral_tracker = PeripheralTracker::default();
            power_read = None;
        }
        if !want_batteries && was_batteries {
            batteries::clear();
        }
        was_alerts = want_alerts;
        was_batteries = want_batteries;
        if !want_alerts && !want_batteries {
            if stop.wait(intervals.output) {
                break;
            }
            continue;
        }
        let current = read_outputs(&mut thread);
        let has_bluetooth = current.iter().any(|output| output.bluetooth);
        let battery_due = batteries_read.is_none_or(|at| at.elapsed() >= intervals.battery);
        let need_bt_batteries = (want_alerts && outputs.wants_batteries())
            || ((want_alerts || want_batteries) && wants_batteries(has_bluetooth) && battery_due);
        if need_bt_batteries {
            batteries = read_batteries();
            batteries_read = Some(Instant::now());
        }
        if want_alerts {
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
        }
        if peripherals_read.is_none_or(|at| at.elapsed() >= intervals.peripheral) {
            peripherals_read = Some(Instant::now());
            match reader.as_mut() {
                Some(reader) => reader.request(),
                None => {
                    peripherals = read_peripherals();
                    if want_alerts {
                        for alert in peripheral_tracker.update(peripherals.clone()) {
                            host.emit_alert(alert);
                        }
                    }
                }
            }
        }
        if let Some(list) = reader.as_mut().and_then(PeripheralReader::answer) {
            peripherals = list;
            if want_alerts {
                for alert in peripheral_tracker.update(peripherals.clone()) {
                    host.emit_alert(alert);
                }
            }
        }
        if want_batteries && batteries_on.load(Ordering::Acquire) {
            let list = collect(&current, &batteries, &peripherals);
            if publish(&list) {
                host.emit_batteries(list);
            }
        }
        if stop.wait(intervals.output) {
            break;
        }
    }
    *waker_slot.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub(super) struct WatcherController {
    alerts_on: Arc<AtomicBool>,
    batteries_on: Arc<AtomicBool>,
    waker: Arc<Mutex<Option<Waker>>>,
    gate: Mutex<()>,
    worker: Worker,
}

impl WatcherController {
    pub(super) fn with_runner(
        name: &'static str,
        run: impl Fn(&Stop, &AtomicBool, &AtomicBool, &Mutex<Option<Waker>>) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let alerts_on = Arc::new(AtomicBool::new(false));
        let batteries_on = Arc::new(AtomicBool::new(false));
        let waker: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
        let a = Arc::clone(&alerts_on);
        let b = Arc::clone(&batteries_on);
        let w = Arc::clone(&waker);
        let worker = Worker::new(name, move |stop| {
            run(&stop, &a, &b, &w);
        });
        Arc::new(Self { alerts_on, batteries_on, waker, gate: Mutex::new(()), worker })
    }

    fn sync_worker_locked(&self) -> Result<(), String> {
        let wanted = self.alerts_on.load(Ordering::Acquire) || self.batteries_on.load(Ordering::Acquire);
        if wanted {
            self.worker.start()?;
            if let Some(waker) = self.waker.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
                waker.wake();
            }
        } else {
            self.worker.stop();
        }
        Ok(())
    }

    pub(super) fn set_alerts(&self, on: bool) -> Result<(), String> {
        let _guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.alerts_on.store(on, Ordering::Release);
        self.sync_worker_locked()
    }

    pub(super) fn set_batteries(&self, on: bool) -> Result<(), String> {
        let _guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.batteries_on.store(on, Ordering::Release);
        if !on {
            batteries::clear();
        }
        self.sync_worker_locked()
    }

    pub(super) fn alerts_running(&self) -> bool {
        self.alerts_on.load(Ordering::Acquire) && self.worker.running()
    }

    pub(super) fn batteries_running(&self) -> bool {
        self.batteries_on.load(Ordering::Acquire) && self.worker.running()
    }

    #[cfg(test)]
    pub(super) fn thread_running(&self) -> bool {
        self.worker.running()
    }
}

struct AlertsBackground(Arc<WatcherController>);

impl Background for AlertsBackground {
    fn start(&self) -> Result<(), String> {
        self.0.set_alerts(true)
    }

    fn stop(&self) {
        let _ = self.0.set_alerts(false);
    }

    fn running(&self) -> bool {
        self.0.alerts_running()
    }
}

struct BatteriesBackground(Arc<WatcherController>);

impl Background for BatteriesBackground {
    fn start(&self) -> Result<(), String> {
        self.0.set_batteries(true)
    }

    fn stop(&self) {
        let _ = self.0.set_batteries(false);
    }

    fn running(&self) -> bool {
        self.0.batteries_running()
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
    if !builtins::is_enabled(PERIPHERAL_BATTERY_PLUGIN_ID) {
        return Vec::new();
    }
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
    let controller = WatcherController::with_runner("device-events", move |stop, alerts_on, batteries_on, waker| {
        watch(host.as_ref(), stop, alerts_on, batteries_on, waker);
    });
    if let Err(error) = builtins::register(PLUGIN_ID, WATCHER, Arc::new(AlertsBackground(Arc::clone(&controller)))) {
        eprintln!("[plugins-v3] {error}");
    }
    if let Err(error) = builtins::register(PERIPHERAL_BATTERY_PLUGIN_ID, WATCHER, Arc::new(BatteriesBackground(controller))) {
        eprintln!("[plugins-v3] {error}");
    }
}

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("get_peripheral_batteries", |_: serde_json::Value, _| {
        Ok(get_peripheral_batteries_blocking())
    })?;
    Ok(())
}
