mod programs;
mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    reply::Calls,
    subscription::Subscription,
};
use fuyu_system_machine::sysinfo::{
    BaseReading, BaseRequest, BatteryInfo, CpuTemperature, DiskInfo, DisplaysAwake, GpuRequest,
    GpuSource, MAX_PROGRAMS, NetworkRate, ProgramUse,
};

pub use programs::Task;
use programs::{Merged, Own};
pub use service::SysinfoService;

const FRESH: Duration = Duration::from_millis(400);
const STALE: Duration = Duration::from_secs(60);
const SHORT_SAMPLE: Duration = Duration::from_millis(200);
const MAX_CALLS: usize = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Core {
    pub busy: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub received: u64,
    pub sent: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    pub cpu_model: String,
    pub hostname: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Memory {
    pub used: Option<u64>,
    pub total: u64,
}

pub type Report = Box<dyn Fn(bool) + Send + Sync>;

pub trait Meter: Send + Sync + 'static {
    fn about(&self) -> About;
    fn uptime_sec(&self) -> u64;
    fn cores(&self) -> Result<Vec<Core>>;
    fn memory(&self, used: bool) -> Result<Memory>;
    fn cards(&self) -> Result<Vec<Card>>;
    fn cpu_temperature(&self) -> CpuTemperature;
    fn gpu(&self, request: GpuRequest) -> Result<GpuSource>;
    fn tasks(&self) -> Result<Vec<Task>>;
    fn path_of(&self, pid: u32) -> Option<String>;
    fn disk(&self) -> Result<Option<DiskInfo>>;
    fn battery(&self) -> Result<Option<BatteryInfo>>;
    fn watch_displays(&self, report: Report) -> Result<Subscription>;
}

struct Seen<T, R> {
    at: Instant,
    counts: T,
    reading: Option<R>,
}

struct Gauge<T, R>(Mutex<Option<Seen<T, R>>>);

impl<T, R> Default for Gauge<T, R> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<T, R: Clone> Gauge<T, R> {
    fn read(
        &self,
        wait_for_first: bool,
        count: impl Fn() -> Result<T>,
        compare: impl Fn(&T, &T, Duration) -> R,
    ) -> Result<Option<R>> {
        let mut seen = lock(&self.0);
        let known = seen.take().filter(|last| last.at.elapsed() < STALE);
        let last = match known {
            Some(last) if last.reading.is_some() && last.at.elapsed() < FRESH => {
                let reading = last.reading.clone();
                *seen = Some(last);
                return Ok(reading);
            }
            Some(last) => last,
            None => {
                let first = Seen {
                    at: Instant::now(),
                    counts: count()?,
                    reading: None,
                };
                if !wait_for_first {
                    *seen = Some(first);
                    return Ok(None);
                }
                first
            }
        };
        if last.at.elapsed() < SHORT_SAMPLE {
            thread::sleep(SHORT_SAMPLE.saturating_sub(last.at.elapsed()));
        }
        let at = Instant::now();
        let counts = count()?;
        let reading = Some(compare(&last.counts, &counts, at.duration_since(last.at)));
        *seen = Some(Seen {
            at,
            counts,
            reading: reading.clone(),
        });
        Ok(reading)
    }
}

pub struct Sysinfo {
    meter: Arc<dyn Meter>,
    calls: Calls,
    about: OnceLock<About>,
    cores: Gauge<Vec<Core>, Vec<f64>>,
    cards: Gauge<Vec<Card>, NetworkRate>,
    tasks: Gauge<Vec<Task>, Vec<Merged>>,
    count: OnceLock<usize>,
}

impl Sysinfo {
    pub fn new(meter: Arc<dyn Meter>) -> Self {
        Self {
            meter,
            calls: Calls::new(MAX_CALLS),
            about: OnceLock::new(),
            cores: Gauge::default(),
            cards: Gauge::default(),
            tasks: Gauge::default(),
            count: OnceLock::new(),
        }
    }

    pub(super) fn calls(&self) -> &Calls {
        &self.calls
    }

    pub fn base(&self, request: BaseRequest) -> Result<BaseReading> {
        let meter = &self.meter;
        let cores = self
            .cores
            .read(true, || meter.cores(), |old, new, _| busy(old, new))?;
        let cores = cores.unwrap_or_default();
        let memory = meter.memory(request.memory)?;
        let network = if request.network {
            self.cards.read(
                false,
                || meter.cards(),
                |old, new, passed| rate(old, new, passed),
            )?
        } else {
            None
        };
        let about = self.about.get_or_init(|| meter.about()).clone();
        Ok(BaseReading::new()
            .with_cpu_percent(cores.iter().sum::<f64>() / cores.len().max(1) as f64)
            .with_cores(cores)
            .with_cpu_model(about.cpu_model)
            .with_memory_used_bytes(memory.used)
            .with_memory_total_bytes(memory.total)
            .with_uptime_sec(meter.uptime_sec())
            .with_hostname(about.hostname)
            .with_arch(std::env::consts::ARCH.to_owned())
            .with_network(network)
            .with_cpu_temperature(request.cpu_temperature.then(|| meter.cpu_temperature())))
    }

    pub fn gpu(&self, request: GpuRequest) -> Result<GpuSource> {
        self.meter.gpu(request)
    }

    pub fn top_programs(&self, limit: u32) -> Result<Vec<ProgramUse>> {
        let meter = &self.meter;
        let cores = match self.count.get() {
            Some(count) => *count,
            None => *self
                .count
                .get_or_init(|| meter.cores().map_or(1, |cores| cores.len().max(1))),
        };
        let own = Own::of(meter.path_of(std::process::id()));
        let merge = |old: &Vec<Task>, new: &Vec<Task>, passed: Duration| {
            programs::merge(old, new, passed * cores as u32, |task| {
                own.is(task, |pid| meter.path_of(pid))
            })
        };
        let all = self
            .tasks
            .read(true, || meter.tasks(), merge)?
            .unwrap_or_default();
        let top = programs::top(all, limit.min(MAX_PROGRAMS) as usize);
        let named = top.into_iter().map(|merged| merged.program.with_path(meter.path_of(merged.pid)));
        Ok(named.collect())
    }

    pub fn disk(&self) -> Result<Option<DiskInfo>> {
        self.meter.disk()
    }

    pub fn battery(&self) -> Result<Option<BatteryInfo>> {
        self.meter.battery()
    }

    pub fn watch_displays(&self, out: Out<DisplaysAwake>) -> Flow {
        let meter = Arc::clone(&self.meter);
        hold(move || {
            let latest = Latest::new(out);
            let heard = Arc::clone(&latest);
            let told = Arc::new(Mutex::new(false));
            let said = Arc::clone(&told);
            let watch = meter.watch_displays(Box::new(move |awake| {
                *lock(&said) = true;
                heard.publish(DisplaysAwake::new(awake));
            }))?;
            if !*lock(&told) {
                latest.publish(DisplaysAwake::default());
            }
            Ok(watch)
        })
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cells {
    pub rate_mw: Option<i32>,
    pub now_mwh: Option<i32>,
    pub full_mwh: Option<i32>,
    pub design_mwh: Option<i32>,
}

#[cfg(any(windows, test))]
pub fn detailed(info: BatteryInfo, cells: Cells) -> BatteryInfo {
    let to_full = match (cells.rate_mw, cells.full_mwh, cells.now_mwh) {
        (Some(rate), Some(full), Some(now)) if info.charging && rate > 0 && full > now => {
            let minutes = (f64::from(full) - f64::from(now)) * 60.0 / f64::from(rate);
            Some(minutes.ceil() as u32)
        }
        _ => None,
    };
    let health = match (cells.full_mwh, cells.design_mwh) {
        (Some(full), Some(design)) => health(f64::from(full), f64::from(design)),
        _ => None,
    };
    info.with_rate_mw(cells.rate_mw)
        .with_time_to_full_minutes(to_full)
        .with_health_percent(health)
}

pub fn health(full: f64, design: f64) -> Option<f64> {
    (full > 0.0 && design > 0.0).then(|| (full / design * 100.0).min(100.0))
}

fn busy(old: &[Core], new: &[Core]) -> Vec<f64> {
    let share = |(at, now): (usize, &Core)| {
        let before = old.get(at).copied().unwrap_or_default();
        let total = now.total.saturating_sub(before.total);
        let busy = now.busy.saturating_sub(before.busy).min(total);
        if total == 0 {
            0.0
        } else {
            busy as f64 * 100.0 / total as f64
        }
    };
    new.iter().enumerate().map(share).collect()
}

fn rate(old: &[Card], new: &[Card], passed: Duration) -> NetworkRate {
    let before: HashMap<&str, &Card> = old.iter().map(|card| (card.name.as_str(), card)).collect();
    let (mut down, mut up) = (0u64, 0u64);
    for card in new {
        let Some(before) = before.get(card.name.as_str()) else {
            continue;
        };
        if card.received >= before.received && card.sent >= before.sent {
            down += card.received - before.received;
            up += card.sent - before.sent;
        }
    }
    let seconds = passed.as_secs_f64().max(0.001);
    let each = |bytes: u64| (bytes as f64 / seconds).round() as u64;
    NetworkRate::new().with_down_bytes_per_sec(each(down)).with_up_bytes_per_sec(each(up))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
