use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::BatteryCollapsedMode;

pub const MAX_SAMPLE_GAP_MS: u64 = 10 * 60 * 1_000;
pub const MIN_RATE_SPAN_MS: u64 = 30 * 1_000;
pub const MAX_ESTIMATE_MINUTES: u32 = 48 * 60;
pub const MIN_RATE_MW: f64 = 100.0;
pub const MAX_HISTORY_POINTS: usize = 72;
pub const MAX_HISTORY_AGE_MS: u64 = 24 * 60 * 60 * 1_000;
pub const MIN_HISTORY_GAP_MS: u64 = 2 * 60 * 1_000;
pub const LOW_LAPTOP_BATTERY: u8 = 20;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatterySource {
    pub plugged_in: bool,
    pub charging: bool,
    pub level: Option<u8>,
    pub remaining_minutes: Option<u32>,
    pub time_to_full_minutes: Option<u32>,
    pub current_mwh: Option<u32>,
    pub full_charge_mwh: Option<u32>,
    pub design_mwh: Option<u32>,
    pub rate_mw: Option<i32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatterySnapshot {
    pub level: Option<u8>,
    pub plugged_in: bool,
    pub charging: bool,
    pub remaining_minutes: Option<u32>,
    pub time_to_full_minutes: Option<u32>,
    pub current_mwh: Option<u32>,
    pub full_charge_mwh: Option<u32>,
    pub design_mwh: Option<u32>,
    pub health_percent: Option<u8>,
    pub rate_mw: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryState {
    Charged,
    Charging,
    PluggedIn,
    OnBattery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryPoint {
    pub at: u64,
    pub level: u8,
    pub plugged_in: bool,
}

#[derive(Debug, Clone, Copy)]
struct Anchor {
    at_ms: u64,
    plugged_in: bool,
    charging: bool,
    current_mwh: Option<u32>,
    level: Option<u8>,
}

#[derive(Debug, Default)]
pub struct Estimator {
    anchor: Option<Anchor>,
    measured_discharge_mw: Option<f64>,
    measured_charge_mw: Option<f64>,
}

impl Estimator {
    pub fn update(&mut self, source: BatterySource, now_ms: u64) -> BatterySnapshot {
        if let Some(prev) = self.anchor {
            let span_ms = now_ms.saturating_sub(prev.at_ms);
            if span_ms > MAX_SAMPLE_GAP_MS || prev.plugged_in != source.plugged_in || prev.charging != source.charging {
                self.anchor = Some(Anchor {
                    at_ms: now_ms,
                    plugged_in: source.plugged_in,
                    charging: source.charging,
                    current_mwh: source.current_mwh,
                    level: source.level,
                });
                self.measured_discharge_mw = None;
                self.measured_charge_mw = None;
            } else if span_ms >= MIN_RATE_SPAN_MS {
                let hours = (span_ms as f64) / 3_600_000.0;
                if let (Some(before), Some(after)) = (prev.current_mwh, source.current_mwh) {
                    if !source.plugged_in && before > after {
                        let rate = f64::from(before - after) / hours;
                        if rate >= MIN_RATE_MW {
                            self.measured_discharge_mw = Some(blend(self.measured_discharge_mw, rate));
                            self.anchor = Some(Anchor {
                                at_ms: now_ms,
                                plugged_in: source.plugged_in,
                                charging: source.charging,
                                current_mwh: source.current_mwh,
                                level: source.level,
                            });
                        }
                    } else if source.plugged_in && source.charging && after > before {
                        let rate = f64::from(after - before) / hours;
                        if rate >= MIN_RATE_MW {
                            self.measured_charge_mw = Some(blend(self.measured_charge_mw, rate));
                            self.anchor = Some(Anchor {
                                at_ms: now_ms,
                                plugged_in: source.plugged_in,
                                charging: source.charging,
                                current_mwh: source.current_mwh,
                                level: source.level,
                            });
                        }
                    } else if source.plugged_in && after < before {
                        self.measured_charge_mw = None;
                    }
                } else if let (Some(before_pct), Some(after_pct), Some(full)) = (prev.level, source.level, source.full_charge_mwh) {
                    if !source.plugged_in && before_pct > after_pct {
                        let dmwh = f64::from(full) * f64::from(before_pct - after_pct) / 100.0;
                        let rate = dmwh / hours;
                        if rate >= MIN_RATE_MW {
                            self.measured_discharge_mw = Some(blend(self.measured_discharge_mw, rate));
                        }
                    } else if source.plugged_in && source.charging && after_pct > before_pct {
                        let dmwh = f64::from(full) * f64::from(after_pct - before_pct) / 100.0;
                        let rate = dmwh / hours;
                        if rate >= MIN_RATE_MW {
                            self.measured_charge_mw = Some(blend(self.measured_charge_mw, rate));
                        }
                    }
                }
            }
        } else {
            self.anchor = Some(Anchor {
                at_ms: now_ms,
                plugged_in: source.plugged_in,
                charging: source.charging,
                current_mwh: source.current_mwh,
                level: source.level,
            });
        }

        let health_percent = health_of(source.full_charge_mwh, source.design_mwh);
        let remaining_minutes = estimate_remaining(&source, self.measured_discharge_mw);
        let time_to_full_minutes = estimate_time_to_full(&source, self.measured_charge_mw);

        BatterySnapshot {
            level: source.level.map(|level| level.min(100)),
            plugged_in: source.plugged_in,
            charging: source.charging,
            remaining_minutes,
            time_to_full_minutes,
            current_mwh: source.current_mwh,
            full_charge_mwh: source.full_charge_mwh,
            design_mwh: source.design_mwh,
            health_percent,
            rate_mw: source.rate_mw,
        }
    }
}

fn blend(prev: Option<f64>, next: f64) -> f64 {
    match prev {
        Some(old) => old * 0.6 + next * 0.4,
        None => next,
    }
}

fn clamp_minutes(minutes: f64) -> Option<u32> {
    if !minutes.is_finite() || minutes < 1.0 {
        return None;
    }
    let rounded = minutes.round() as u32;
    (1..=MAX_ESTIMATE_MINUTES).contains(&rounded).then_some(rounded)
}

pub fn health_of(full_mwh: Option<u32>, design_mwh: Option<u32>) -> Option<u8> {
    let (full, design) = (full_mwh?, design_mwh?);
    if full == 0 || design == 0 {
        return None;
    }
    let pct = ((u64::from(full) * 100 + u64::from(design) / 2) / u64::from(design)).clamp(1, 100);
    u8::try_from(pct).ok()
}

fn estimate_remaining(source: &BatterySource, measured_discharge_mw: Option<f64>) -> Option<u32> {
    if source.plugged_in {
        return None;
    }
    if let Some(os_min) = source.remaining_minutes.filter(|&m| (1..=MAX_ESTIMATE_MINUTES).contains(&m)) {
        return Some(os_min);
    }
    let current = source.current_mwh.filter(|&v| v > 0)?;
    let rate = source
        .rate_mw
        .filter(|&r| r < 0)
        .map(|r| f64::from(r.unsigned_abs()))
        .filter(|&r| r >= MIN_RATE_MW)
        .or(measured_discharge_mw)?;
    clamp_minutes(f64::from(current) * 60.0 / rate)
}

fn estimate_time_to_full(source: &BatterySource, measured_charge_mw: Option<f64>) -> Option<u32> {
    if !source.plugged_in || !source.charging || source.level == Some(100) {
        return None;
    }
    if let Some(os_min) = source.time_to_full_minutes.filter(|&m| (1..=MAX_ESTIMATE_MINUTES).contains(&m)) {
        return Some(os_min);
    }
    let (current, full) = (source.current_mwh?, source.full_charge_mwh?);
    let missing = full.checked_sub(current).filter(|&m| m > 0)?;
    if source.rate_mw.is_some_and(|r| r <= 0) {
        return None;
    }
    let rate = source
        .rate_mw
        .filter(|&r| r > 0)
        .map(f64::from)
        .filter(|&r| r >= MIN_RATE_MW)
        .or(measured_charge_mw)?;
    clamp_minutes(f64::from(missing) * 60.0 / rate)
}

pub fn battery_state_of(battery: &BatterySnapshot) -> BatteryState {
    if !battery.plugged_in {
        return BatteryState::OnBattery;
    }
    if battery.charging {
        return BatteryState::Charging;
    }
    if battery.level.is_some_and(|level| level >= 100) { BatteryState::Charged } else { BatteryState::PluggedIn }
}

pub fn battery_icon_name(battery: Option<&BatterySnapshot>) -> &'static str {
    let Some(battery) = battery else {
        return "battery";
    };
    match battery_state_of(battery) {
        BatteryState::Charging => "battery-charging",
        BatteryState::Charged | BatteryState::PluggedIn => "plug",
        BatteryState::OnBattery if battery.level.is_some_and(|level| level <= LOW_LAPTOP_BATTERY) => "battery-low",
        BatteryState::OnBattery => "battery",
    }
}

pub fn is_laptop_battery_low(battery: &BatterySnapshot) -> bool {
    !battery.plugged_in && battery.level.is_some_and(|level| level <= LOW_LAPTOP_BATTERY)
}

pub fn parse_battery_point(value: &Value, now_ms: u64) -> Option<BatteryPoint> {
    let map = value.as_object()?;
    let at_raw = map.get("at")?.as_f64()?;
    let level_raw = map.get("level")?.as_f64()?;
    if !at_raw.is_finite() || !level_raw.is_finite() || at_raw < 0.0 || !(0.0..=100.0).contains(&level_raw) {
        return None;
    }
    let at = at_raw.round() as u64;
    let level = level_raw.round() as u8;
    let cutoff = now_ms.saturating_sub(MAX_HISTORY_AGE_MS);
    if at < cutoff || at > now_ms.saturating_add(60_000) || level > 100 {
        return None;
    }
    let plugged_in = map.get("pluggedIn").and_then(Value::as_bool).unwrap_or(false);
    Some(BatteryPoint { at, level, plugged_in })
}

pub fn trim_battery_history(mut points: Vec<BatteryPoint>) -> Vec<BatteryPoint> {
    points.sort_by_key(|point| point.at);
    if points.len() > MAX_HISTORY_POINTS {
        points.drain(..points.len() - MAX_HISTORY_POINTS);
    }
    points
}

pub fn normalize_battery_history(value: &Value, now_ms: u64) -> Vec<BatteryPoint> {
    let Some(array) = value.as_array() else {
        return Vec::new();
    };
    let points = array.iter().filter_map(|item| parse_battery_point(item, now_ms)).collect();
    trim_battery_history(points)
}

pub fn append_battery_sample(history: &[BatteryPoint], sample: BatteryPoint) -> Vec<BatteryPoint> {
    let cutoff = sample.at.saturating_sub(MAX_HISTORY_AGE_MS);
    let mut fresh: Vec<BatteryPoint> = history
        .iter()
        .copied()
        .filter(|point| point.at >= cutoff && point.at <= sample.at)
        .collect();
    if let Some(last) = fresh.last()
        && last.level == sample.level
        && last.plugged_in == sample.plugged_in
        && sample.at.saturating_sub(last.at) < MIN_HISTORY_GAP_MS
    {
        return fresh;
    }
    fresh.push(sample);
    if fresh.len() > MAX_HISTORY_POINTS {
        fresh.drain(..fresh.len() - MAX_HISTORY_POINTS);
    }
    fresh
}

pub fn format_compact_duration(minutes: u32) -> String {
    let total = minutes.max(1);
    let hours = total / 60;
    let mins = total % 60;
    if hours == 0 {
        format!("{mins}m")
    } else if mins == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h{mins:02}")
    }
}

pub fn format_watt_hours(mwh: u32) -> String {
    format!("{:.1} Wh", f64::from(mwh) / 1000.0)
}

pub fn format_watts(rate_mw: i32) -> String {
    let watts = f64::from(rate_mw.unsigned_abs()) / 1000.0;
    let sign = if rate_mw > 0 {
        "+"
    } else if rate_mw < 0 {
        "\u{2212}"
    } else {
        ""
    };
    format!("{sign}{watts:.1} W")
}

pub fn battery_chip_text(battery: &BatterySnapshot, mode: BatteryCollapsedMode) -> Option<String> {
    if mode == BatteryCollapsedMode::Time {
        let minutes = if battery.plugged_in { battery.time_to_full_minutes } else { battery.remaining_minutes };
        if let Some(minutes) = minutes.filter(|&m| m > 0) {
            return Some(format_compact_duration(minutes));
        }
    }
    battery.level.map(|level| format!("{level}%"))
}

pub fn format_clock_hm(local_ms: u64) -> String {
    let total_minutes = (local_ms / 60_000) % 1_440;
    let hours = total_minutes / 60;
    let mins = total_minutes % 60;
    format!("{hours:02}:{mins:02}")
}
