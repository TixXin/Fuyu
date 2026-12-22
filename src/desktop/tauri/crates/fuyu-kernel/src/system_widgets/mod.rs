pub mod apps;
pub mod battery;
pub mod commands;
pub mod launch;
pub mod memory_apps;
pub mod network_apps;
mod network_place;
#[cfg(any(windows, test))]
mod shortcut_file;
mod stats;

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde::Serialize;

use fuyu_platform::platform::{power, system_stats};
pub use battery::Battery;
use stats::{cpu_share, network_rate, Counters};

const MIN_SPAN: Duration = Duration::from_millis(500);

struct Sample {
    at: Instant,
    cpu: Option<(u64, u64)>,
    network: Counters,
    rates: (Option<f32>, Option<Network>),
}

static LAST: Mutex<Option<Sample>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub used: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub total: u64,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub down: f64,
    pub up: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub cpu: Option<f32>,
    pub memory: Option<Memory>,
    pub network: Option<Network>,
    pub battery: Option<Battery>,
}

pub fn read_stats() -> SystemStats {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let (cpu, network) = match last.as_ref() {
        Some(before) if before.at.elapsed() < MIN_SPAN => before.rates,
        _ => {
            let now = Sample {
                at: Instant::now(),
                cpu: system_stats::cpu_times(),
                network: system_stats::network_counters().into_iter().map(|(name, received, sent)| (name, (received, sent))).collect(),
                rates: (None, None),
            };
            let rates = match last.as_ref() {
                Some(before) => (
                    before.cpu.zip(now.cpu).and_then(|(before, after)| cpu_share(before, after)),
                    network_rate(&before.network, &now.network, now.at.duration_since(before.at).as_secs_f64()).map(|(down, up)| Network { down, up }),
                ),
                None => (None, None),
            };
            *last = Some(Sample { rates, ..now });
            rates
        }
    };
    SystemStats {
        cpu,
        memory: system_stats::memory().map(|(used, total)| Memory { used, total }),
        network,
        battery: power::power_source().map(battery::evaluate),
    }
}
