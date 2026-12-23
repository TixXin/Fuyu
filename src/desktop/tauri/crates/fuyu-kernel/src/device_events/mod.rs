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

use fuyu_platform::platform::clocks;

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
const IDLE_BATTERY_WAIT: Duration = Duration::from_secs(3600);
const BATTERIES_WITHOUT_BLUETOOTH_OUTPUT: bool = cfg!(windows);

static HOST: OnceLock<Arc<dyn DeviceEventsHost>> = OnceLock::new();
static CONTROLLER: OnceLock<Arc<WatcherController>> = OnceLock::new();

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

pub(super) struct BatteryDemand {
    last_seen: Mutex<Option<Instant>>,
    last_snapshot_at: Mutex<Option<Instant>>,
}

impl Default for BatteryDemand {
    fn default() -> Self {
        Self { last_seen: Mutex::new(None), last_snapshot_at: Mutex::new(None) }
    }
}

pub(super) fn battery_consumer_ttl(intervals: PollIntervals) -> Duration {
    intervals.battery.saturating_mul(2).saturating_add(Duration::from_secs(30))
}

impl BatteryDemand {
    pub(super) fn note_consumer(&self, intervals: PollIntervals, waker_slot: &Mutex<Option<Waker>>) {
        let now = Instant::now();
        let was_active = {
            let mut last = self.last_seen.lock().unwrap_or_else(PoisonError::into_inner);
            let active = last.is_some_and(|at| now.saturating_duration_since(at) < battery_consumer_ttl(intervals));
            *last = Some(now);
            active
        };
        if !was_active {
            if let Some(waker) = waker_slot.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
                waker.wake();
            }
        }
    }

    pub(super) fn record_snapshot(&self) {
        *self.last_snapshot_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }

    fn take_snapshot_at(&self) -> Option<Instant> {
        self.last_snapshot_at.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub(super) fn is_active(&self, intervals: PollIntervals) -> bool {
        let last = self.last_seen.lock().unwrap_or_else(PoisonError::into_inner);
        last.is_some_and(|at| at.elapsed() < battery_consumer_ttl(intervals))
    }

    pub(super) fn clear(&self) {
        *self.last_seen.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.last_snapshot_at.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(super) trait WatchSource {
    fn intervals(&self) -> PollIntervals;
    fn read_outputs(&mut self) -> Option<Vec<tracker::Output>>;
    fn read_batteries(&mut self) -> HashMap<String, u8>;
    fn read_peripherals(&mut self) -> Vec<Peripheral>;
    fn power_source(&mut self) -> (Option<bool>, Option<u8>);
    fn use_async_peripheral_reader(&self) -> bool {
        true
    }
}

struct SystemSource {
    thread: Option<readers::DeviceThread>,
}

impl SystemSource {
    fn new() -> Self {
        Self { thread: None }
    }

    fn ensure_thread(&mut self) -> Option<&mut readers::DeviceThread> {
        if self.thread.is_none() {
            self.thread = start_thread();
        }
        self.thread.as_mut()
    }
}

impl WatchSource for SystemSource {
    fn intervals(&self) -> PollIntervals {
        poll_intervals(power_mode::runtime_state())
    }

    fn read_outputs(&mut self) -> Option<Vec<tracker::Output>> {
        read_outputs(self.ensure_thread()?)
    }

    fn read_batteries(&mut self) -> HashMap<String, u8> {
        read_batteries()
    }

    fn read_peripherals(&mut self) -> Vec<Peripheral> {
        read_peripherals()
    }

    fn power_source(&mut self) -> (Option<bool>, Option<u8>) {
        power_source()
    }
}

pub(super) fn loop_wait(
    want_alerts: bool,
    want_batteries: bool,
    consumer_active: bool,
    intervals: PollIntervals,
) -> Duration {
    if want_alerts {
        intervals.output
    } else if want_batteries && consumer_active {
        intervals.battery
    } else {
        IDLE_BATTERY_WAIT
    }
}

pub(super) fn watch_with_source(
    host: &dyn DeviceEventsHost,
    stop: &Stop,
    alerts_on: &AtomicBool,
    batteries_on: &AtomicBool,
    waker_slot: &Mutex<Option<Waker>>,
    demand: &BatteryDemand,
    source: &mut dyn WatchSource,
) {
    let mut outputs = OutputTracker::default();
    let mut power_tracker = PowerTracker::default();
    let mut peripheral_tracker = PeripheralTracker::default();
    let mut batteries = HashMap::new();
    let mut batteries_read: Option<Instant> = None;
    let mut power_read: Option<Instant> = None;
    let mut peripherals_read: Option<Instant> = None;
    let mut peripherals = Vec::new();
    let mut reader: Option<PeripheralReader> = None;
    let _published = Published;
    let waker = stop.waker();
    *waker_slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker.clone());
    let _power_wake = power_mode::on_change(move || waker.wake());
    let mut was_alerts = alerts_on.load(Ordering::Acquire);
    let mut was_batteries = batteries_on.load(Ordering::Acquire);
    loop {
        let intervals = source.intervals();
        let want_alerts = alerts_on.load(Ordering::Acquire);
        let want_batteries = batteries_on.load(Ordering::Acquire);
        if !want_alerts && was_alerts {
            outputs = OutputTracker::default();
            power_tracker = PowerTracker::default();
            peripheral_tracker = PeripheralTracker::default();
            power_read = None;
            reader = None;
        }
        if !want_batteries && was_batteries {
            batteries::clear();
            batteries_read = None;
        }
        was_alerts = want_alerts;
        was_batteries = want_batteries;
        if !want_alerts && !want_batteries {
            reader = None;
            if stop.wait(IDLE_BATTERY_WAIT) {
                break;
            }
            continue;
        }
        if !want_alerts {
            reader = None;
            if !demand.is_active(intervals) {
                batteries::clear();
                batteries_read = None;
                if stop.wait(IDLE_BATTERY_WAIT) {
                    break;
                }
                continue;
            }
            if let Some(at) = demand.take_snapshot_at() {
                batteries_read = Some(at);
            }
            if batteries_read.is_none_or(|at| at.elapsed() >= intervals.battery) {
                let current = source.read_outputs().unwrap_or_default();
                let has_bluetooth = current.iter().any(|output| output.bluetooth);
                batteries = if wants_batteries(has_bluetooth) {
                    source.read_batteries()
                } else {
                    HashMap::new()
                };
                peripherals = source.read_peripherals();
                batteries_read = Some(Instant::now());
                if batteries_on.load(Ordering::Acquire) {
                    let list = collect(&current, &batteries, &peripherals);
                    if publish(&list) {
                        host.emit_batteries(list);
                    }
                }
            }
            let remaining = batteries_read
                .map_or(intervals.battery, |at| intervals.battery.saturating_sub(at.elapsed()));
            let wait = if remaining.is_zero() { intervals.battery } else { remaining };
            if stop.wait(wait) {
                break;
            }
            continue;
        }
        if reader.is_none() && source.use_async_peripheral_reader() {
            reader = PeripheralReader::start();
        }
        let read = source.read_outputs();
        let known = read.is_some();
        let current = read.unwrap_or_default();
        let has_bluetooth = current.iter().any(|output| output.bluetooth);
        let battery_due = batteries_read.is_none_or(|at| at.elapsed() >= intervals.battery);
        let need_bt_batteries = outputs.wants_batteries()
            || (wants_batteries(has_bluetooth) && battery_due);
        if need_bt_batteries {
            batteries = source.read_batteries();
            batteries_read = Some(Instant::now());
        }
        if known {
            for alert in outputs.update(current.clone(), &batteries) {
                host.emit_alert(alert);
            }
        }
        if power_read.is_none_or(|at| at.elapsed() >= intervals.power) {
            power_read = Some(Instant::now());
            let (plugged_in, battery) = source.power_source();
            if let Some(service) = crate::system::keep_awake_service::try_global() {
                let _ = service.set_on_battery(plugged_in == Some(false));
            }
            if let Some(alert) = power_tracker.update(plugged_in, battery) {
                host.emit_alert(alert);
            }
        }
        if peripherals_read.is_none_or(|at| at.elapsed() >= intervals.peripheral) {
            peripherals_read = Some(Instant::now());
            match reader.as_mut() {
                Some(reader) => reader.request(),
                None => {
                    peripherals = source.read_peripherals();
                    for alert in peripheral_tracker.update(peripherals.clone(), clocks::including_sleep()) {
                        host.emit_alert(alert);
                    }
                }
            }
        }
        if let Some(list) = reader.as_mut().and_then(PeripheralReader::answer) {
            peripherals = list;
            for alert in peripheral_tracker.update(peripherals.clone(), clocks::including_sleep()) {
                host.emit_alert(alert);
            }
        }
        if want_batteries && batteries_on.load(Ordering::Acquire) {
            let list = collect(&current, &batteries, &peripherals);
            if publish(&list) {
                host.emit_batteries(list);
            }
        }
        if stop.wait(loop_wait(true, want_batteries, false, intervals)) {
            break;
        }
    }
    *waker_slot.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn watch(
    host: &dyn DeviceEventsHost,
    stop: &Stop,
    alerts_on: &AtomicBool,
    batteries_on: &AtomicBool,
    waker_slot: &Mutex<Option<Waker>>,
    demand: &BatteryDemand,
) {
    host.prepare();
    let mut source = SystemSource::new();
    watch_with_source(host, stop, alerts_on, batteries_on, waker_slot, demand, &mut source);
}

pub(super) struct WatcherController {
    alerts_on: Arc<AtomicBool>,
    batteries_on: Arc<AtomicBool>,
    waker: Arc<Mutex<Option<Waker>>>,
    demand: Arc<BatteryDemand>,
    gate: Mutex<()>,
    worker: Worker,
}

impl WatcherController {
    pub(super) fn with_runner(
        name: &'static str,
        run: impl Fn(&Stop, &AtomicBool, &AtomicBool, &Mutex<Option<Waker>>, &BatteryDemand) + Send + Sync + 'static,
    ) -> Arc<Self> {
        let alerts_on = Arc::new(AtomicBool::new(false));
        let batteries_on = Arc::new(AtomicBool::new(false));
        let waker: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
        let demand = Arc::new(BatteryDemand::default());
        let a = Arc::clone(&alerts_on);
        let b = Arc::clone(&batteries_on);
        let w = Arc::clone(&waker);
        let d = Arc::clone(&demand);
        let worker = Worker::new(name, move |stop| {
            run(&stop, &a, &b, &w, &d);
        });
        Arc::new(Self { alerts_on, batteries_on, waker, demand, gate: Mutex::new(()), worker })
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
            self.demand.clear();
            batteries::clear();
        }
        self.sync_worker_locked()
    }

    pub(super) fn note_battery_consumer(&self) {
        if !self.batteries_on.load(Ordering::Acquire) {
            return;
        }
        let intervals = poll_intervals(power_mode::runtime_state());
        self.demand.note_consumer(intervals, &self.waker);
    }

    pub(super) fn record_battery_snapshot(&self, list: &[PeripheralBattery]) {
        if !self.batteries_on.load(Ordering::Acquire) {
            return;
        }
        let _ = publish(list);
        self.demand.record_snapshot();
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
    let outputs = read_outputs(&mut thread).unwrap_or_default();
    let has_bluetooth = outputs.iter().any(|output| output.bluetooth);
    let batteries = if wants_batteries(has_bluetooth) { read_batteries() } else { HashMap::new() };
    collect(&outputs, &batteries, &read_peripherals())
}

pub fn read_peripheral_batteries_now() -> Vec<PeripheralBattery> {
    std::thread::spawn(read_now).join().unwrap_or_default()
}

pub fn note_battery_consumer() {
    if let Some(controller) = CONTROLLER.get() {
        controller.note_battery_consumer();
    }
}

pub fn record_battery_snapshot(list: &[PeripheralBattery]) {
    if let Some(controller) = CONTROLLER.get() {
        controller.record_battery_snapshot(list);
    }
}

pub fn get_peripheral_batteries_blocking() -> Vec<PeripheralBattery> {
    if !builtins::is_enabled(PERIPHERAL_BATTERY_PLUGIN_ID) {
        return Vec::new();
    }
    if let Some(list) = latest() {
        note_battery_consumer();
        return list;
    }
    if let Some(host) = HOST.get() {
        host.prepare();
    }
    let list = read_peripheral_batteries_now();
    record_battery_snapshot(&list);
    note_battery_consumer();
    list
}

pub fn init(host: Arc<dyn DeviceEventsHost>) {
    let _ = HOST.set(Arc::clone(&host));
    let controller = WatcherController::with_runner("device-events", move |stop, alerts_on, batteries_on, waker, demand| {
        watch(host.as_ref(), stop, alerts_on, batteries_on, waker, demand);
    });
    let _ = CONTROLLER.set(Arc::clone(&controller));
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
