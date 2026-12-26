use serde::{Deserialize, Serialize};

use fuyu_system_machine::sysinfo::{CpuTemperature, NetworkRate};
use crate::model::{MonitorSample, NetworkReading, Reading, round1};

pub const HISTORY_WINDOW_MS: u64 = 5 * 60_000;
pub const HISTORY_LIMIT: usize = 300;
pub const WIDGET_DOWNS_LIMIT: usize = 24;
pub const FIXED_ZONE_MS: u64 = 5 * 60_000;
pub const FIXED_ZONE_LOAD_SPREAD: f64 = 25.0;
pub const RATE_SETTLE_MS: u64 = 500;
pub const NETWORK_SETTLE_MS: u64 = 600;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HistoryPoint {
    pub at: u64,
    pub cpu: f64,
    pub gpu: Option<f64>,
    pub down: Option<u64>,
    pub up: Option<u64>,
}

impl HistoryPoint {
    pub fn from_sample(sample: &MonitorSample, live_network: &Reading<NetworkReading>) -> Self {
        Self {
            at: sample.taken_at,
            cpu: sample.cpu_percent,
            gpu: sample.gpu.value().and_then(|g| g.percent),
            down: live_network.value().map(|n| n.down_bytes_per_sec),
            up: live_network.value().map(|n| n.up_bytes_per_sec),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonitorHistory {
    pub window_ms: u64,
    pub points: Vec<HistoryPoint>,
}

#[derive(Debug, Clone)]
pub struct History {
    points: Vec<HistoryPoint>,
    window_ms: u64,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new(HISTORY_WINDOW_MS, HISTORY_LIMIT)
    }
}

impl History {
    pub fn new(window_ms: u64, limit: usize) -> Self {
        Self {
            points: Vec::new(),
            window_ms,
            limit,
        }
    }

    pub fn add(&mut self, point: HistoryPoint) {
        if let Some(last) = self.points.last_mut() {
            if point.at < last.at {
                return;
            }
            if point.at == last.at {
                *last = point;
                let at = point.at;
                self.trim(at);
                return;
            }
        }
        self.points.push(point);
        self.trim(point.at);
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn points(&self) -> &[HistoryPoint] {
        &self.points
    }

    pub fn snapshot(&mut self, now: u64) -> MonitorHistory {
        self.trim(now);
        MonitorHistory {
            window_ms: self.window_ms,
            points: self.points.clone(),
        }
    }

    fn trim(&mut self, now: u64) {
        let from = now.saturating_sub(self.window_ms);
        let mut drop_count = self.points.iter().take_while(|p| p.at < from).count();
        let remaining = self.points.len().saturating_sub(drop_count);
        if remaining > self.limit {
            drop_count += remaining - self.limit;
        }
        if drop_count > 0 {
            self.points.drain(..drop_count);
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ThermalZoneGuard {
    value: Option<f64>,
    since: u64,
    low: f64,
    high: f64,
    fixed: bool,
    remembered: Option<f64>,
}

impl ThermalZoneGuard {
    pub fn with_remembered(remembered: Option<f64>) -> Self {
        Self {
            remembered: remembered.filter(|v| v.is_finite() && *v > 0.0 && *v < 150.0).map(round1),
            ..Self::default()
        }
    }

    pub fn remembered(&self) -> Option<f64> {
        self.remembered
    }

    pub fn set_remembered(&mut self, value: Option<f64>) {
        self.remembered = value.filter(|v| v.is_finite() && *v > 0.0 && *v < 150.0).map(round1);
    }

    pub fn live(&mut self, raw_value: f64, load: f64, at: u64) -> bool {
        let value = round1(raw_value);
        if self.value != Some(value) {
            self.value = Some(value);
            self.since = at;
            self.low = load;
            self.high = load;
            self.fixed = self.remembered == Some(value);
            if !self.fixed && self.remembered.is_some() {
                self.remembered = None;
            }
            return !self.fixed;
        }
        self.low = self.low.min(load);
        self.high = self.high.max(load);
        if !self.fixed
            && at.saturating_sub(self.since) >= FIXED_ZONE_MS
            && self.high - self.low >= FIXED_ZONE_LOAD_SPREAD
        {
            self.fixed = true;
            self.remembered = Some(value);
        }
        !self.fixed
    }

    pub fn evaluate(&mut self, source: Option<CpuTemperature>, load: f64, at: u64) -> Reading<f64> {
        let Some(source) = source else {
            return Reading::Absent;
        };
        if let Some(sensor) = source.sensor_c.filter(|v| v.is_finite() && *v > 0.0 && *v < 150.0) {
            return Reading::Ok(round1(sensor));
        }
        if let Some(zone) = source.zone_c.filter(|v| v.is_finite() && *v > 0.0 && *v < 150.0)
            && self.live(zone, load, at)
        {
            return Reading::Ok(round1(zone));
        }
        Reading::Absent
    }
}

#[derive(Debug, Clone, Default)]
pub struct NetworkTracker {
    baseline_at: Option<u64>,
    held: Option<NetworkReading>,
}

impl NetworkTracker {
    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    pub fn observe(&mut self, at: u64, raw: Option<NetworkRate>) -> Reading<NetworkReading> {
        let Some(raw) = raw else {
            self.baseline_at = None;
            return Reading::Absent;
        };
        let Some(baseline) = self.baseline_at else {
            self.baseline_at = Some(at);
            return Reading::Pending;
        };
        if at.saturating_sub(baseline) < RATE_SETTLE_MS {
            return Reading::Pending;
        }
        let reading = NetworkReading {
            down_bytes_per_sec: raw.down_bytes_per_sec,
            up_bytes_per_sec: raw.up_bytes_per_sec,
        };
        self.held = None;
        Reading::Ok(reading)
    }

    pub fn shown(&mut self, live: &Reading<NetworkReading>) -> Reading<NetworkReading> {
        if !matches!(live, Reading::Pending) {
            self.held = None;
        }
        match self.held {
            Some(held) => Reading::Ok(held),
            None => live.clone(),
        }
    }

    pub fn forget(&mut self, hold: Option<NetworkReading>) {
        self.baseline_at = None;
        self.held = hold;
    }
}
