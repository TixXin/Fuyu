use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub const DEFAULT_THRESHOLD: u8 = 20;
pub const MIN_THRESHOLD: u8 = 5;
pub const MAX_THRESHOLD: u8 = 50;
pub const THRESHOLD_STEP: u8 = 5;
pub const HYSTERESIS: u8 = 10;
pub const ALERT_MS: u64 = 3_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowBatterySample {
    pub id: String,
    pub name: String,
    pub battery: u8,
    #[serde(default)]
    pub charging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeripheralLowBatteryAlert {
    pub id: String,
    pub name: String,
    pub battery: u8,
}

pub fn normalize_threshold(raw: f64) -> u8 {
    if !raw.is_finite() {
        return DEFAULT_THRESHOLD;
    }
    let clamped = raw.clamp(f64::from(MIN_THRESHOLD), f64::from(MAX_THRESHOLD));
    let stepped = (clamped / f64::from(THRESHOLD_STEP)).round() as u8 * THRESHOLD_STEP;
    stepped.clamp(MIN_THRESHOLD, MAX_THRESHOLD)
}

pub fn rearm_threshold(threshold: u8) -> u8 {
    normalize_threshold(f64::from(threshold)).saturating_add(HYSTERESIS).min(100)
}

#[derive(Debug)]
pub struct PeripheralLowBatteryMonitor {
    warned: BTreeSet<String>,
    latest: Option<Vec<LowBatterySample>>,
    enabled: bool,
    shown: bool,
    threshold: u8,
    min_revision: i64,
}

impl Default for PeripheralLowBatteryMonitor {
    fn default() -> Self {
        Self::new(true, DEFAULT_THRESHOLD, -1)
    }
}

impl PeripheralLowBatteryMonitor {
    pub fn new(enabled: bool, threshold: u8, initial_revision: i64) -> Self {
        Self {
            warned: BTreeSet::new(),
            latest: None,
            enabled,
            shown: true,
            threshold: normalize_threshold(f64::from(threshold)),
            min_revision: initial_revision,
        }
    }

    pub fn warned_ids(&self) -> &BTreeSet<String> {
        &self.warned
    }

    pub fn unwarn(&mut self, id: &str) {
        self.warned.remove(id);
    }

    pub fn reset(&mut self, min_revision: i64) {
        self.warned.clear();
        self.latest = None;
        self.min_revision = min_revision;
    }

    pub fn set_policy(&mut self, enabled: bool, threshold: u8, current_revision: Option<i64>) -> Vec<PeripheralLowBatteryAlert> {
        let next_threshold = normalize_threshold(f64::from(threshold));
        if !enabled {
            self.enabled = false;
            self.threshold = next_threshold;
            self.reset(current_revision.unwrap_or(-1));
            return Vec::new();
        }
        let was_enabled = self.enabled;
        let threshold_changed = next_threshold != self.threshold;
        self.enabled = true;
        self.threshold = next_threshold;
        if !was_enabled {
            self.reset(current_revision.unwrap_or(-1));
            return Vec::new();
        }
        if threshold_changed && let Some(samples) = self.latest.clone() {
            return self.evaluate(&samples);
        }
        Vec::new()
    }

    pub fn set_shown(&mut self, shown: bool, unseen: &[String]) -> Vec<PeripheralLowBatteryAlert> {
        if shown == self.shown {
            return Vec::new();
        }
        for id in unseen {
            self.warned.remove(id);
        }
        self.shown = shown;
        if shown && self.enabled && let Some(samples) = self.latest.clone() {
            return self.evaluate(&samples);
        }
        Vec::new()
    }

    pub fn ingest(&mut self, samples: &[LowBatterySample], revision: Option<i64>) -> Vec<PeripheralLowBatteryAlert> {
        if !self.enabled {
            return Vec::new();
        }
        if let Some(revision) = revision {
            if revision <= self.min_revision {
                return Vec::new();
            }
            self.min_revision = revision;
        }
        self.latest = Some(samples.to_vec());
        self.evaluate(samples)
    }

    fn evaluate(&mut self, samples: &[LowBatterySample]) -> Vec<PeripheralLowBatteryAlert> {
        let mut alerts = Vec::new();
        let rearm_at = rearm_threshold(self.threshold);
        for sample in samples {
            let level = sample.battery.min(100);
            if sample.charging || level >= rearm_at {
                self.warned.remove(&sample.id);
                continue;
            }
            if self.shown && level <= self.threshold && self.warned.insert(sample.id.clone()) {
                alerts.push(PeripheralLowBatteryAlert {
                    id: sample.id.clone(),
                    name: sample.name.clone(),
                    battery: level,
                });
            }
        }
        alerts
    }
}
