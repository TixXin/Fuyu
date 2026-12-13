use std::collections::BTreeMap;

use plugin_base::ServeError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const MAX_REGIONS_PER_PLUGIN: usize = 8;
pub const MIN_THROTTLE_MS: u64 = 33;
pub const MAX_THROTTLE_MS: u64 = 2_000;
const MAX_DELAY_MS: u64 = 5_000;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostPointerRegionSpec {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable, type = "number | null"))]
    pub enter_delay_ms: Option<u64>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable, type = "number | null"))]
    pub leave_delay_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostPointerGrantStatus {
    pub region: bool,
    pub global: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostPointerSetRegionsResult {
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostPointerSubscribeResult {
    pub active: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub throttle_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostPointerClearResult {
    pub cleared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivePointerWatcher {
    pub plugin_id: String,
    pub region_count: usize,
    pub global: bool,
}

#[derive(Debug, Clone)]
pub struct TrackedRegion {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub enter_delay_ms: u64,
    pub leave_delay_ms: u64,
    pub inside: bool,
    pub pending_since_ms: Option<i64>,
    pub pending_inside: bool,
}

impl TrackedRegion {
    pub fn from_spec(spec: HostPointerRegionSpec) -> Result<Self, ServeError> {
        let id = spec.id.trim().to_owned();
        if id.is_empty() || id.len() > 64 {
            return Err(ServeError::bad_params("pointerMonitor.setRegions", "region id must be 1..=64 chars"));
        }
        if !spec.x.is_finite() || !spec.y.is_finite() || !spec.width.is_finite() || !spec.height.is_finite() {
            return Err(ServeError::bad_params("pointerMonitor.setRegions", "region coordinates must be finite"));
        }
        if spec.width <= 0.0 || spec.height <= 0.0 {
            return Err(ServeError::bad_params("pointerMonitor.setRegions", "region width and height must be positive"));
        }
        Ok(Self {
            id,
            x: spec.x,
            y: spec.y,
            width: spec.width,
            height: spec.height,
            enter_delay_ms: spec.enter_delay_ms.unwrap_or(0).min(MAX_DELAY_MS),
            leave_delay_ms: spec.leave_delay_ms.unwrap_or(0).min(MAX_DELAY_MS),
            inside: false,
            pending_since_ms: None,
            pending_inside: false,
        })
    }

    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px < self.x + self.width && py >= self.y && py < self.y + self.height
    }

    pub fn step(&mut self, px: f64, py: f64, now_ms: i64) -> Option<bool> {
        let hit = self.contains(px, py);
        if hit == self.inside {
            self.pending_since_ms = None;
            return None;
        }
        let delay = if hit { self.enter_delay_ms } else { self.leave_delay_ms } as i64;
        if delay <= 0 {
            self.inside = hit;
            self.pending_since_ms = None;
            return Some(hit);
        }
        match self.pending_since_ms {
            Some(since) if self.pending_inside == hit => {
                if now_ms.saturating_sub(since) >= delay {
                    self.inside = hit;
                    self.pending_since_ms = None;
                    Some(hit)
                } else {
                    None
                }
            }
            _ => {
                self.pending_since_ms = Some(now_ms);
                self.pending_inside = hit;
                None
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct GlobalSub {
    pub throttle_ms: u64,
    pub last_sent_ms: i64,
    pub last_point: Option<(f64, f64)>,
}

#[derive(Debug, Default)]
pub struct MonitorState {
    pub regions: BTreeMap<String, Vec<TrackedRegion>>,
    pub globals: BTreeMap<String, GlobalSub>,
    pub paused_reason: Option<String>,
}

impl MonitorState {
    pub fn is_empty(&self) -> bool {
        self.regions.is_empty() && self.globals.is_empty()
    }

    pub fn active_watchers(&self) -> Vec<ActivePointerWatcher> {
        let mut map: BTreeMap<String, (usize, bool)> = BTreeMap::new();
        for (plugin_id, list) in &self.regions {
            if !list.is_empty() {
                map.entry(plugin_id.clone()).or_default().0 = list.len();
            }
        }
        for plugin_id in self.globals.keys() {
            map.entry(plugin_id.clone()).or_default().1 = true;
        }
        map.into_iter()
            .map(|(plugin_id, (region_count, global))| ActivePointerWatcher {
                plugin_id,
                region_count,
                global,
            })
            .collect()
    }

    pub fn step(
        &mut self,
        cursor: Option<(f64, f64)>,
        now_ms: i64,
        pause_reason: Option<&str>,
    ) -> Vec<Value> {
        let mut events = Vec::new();
        let next_pause = pause_reason.map(str::to_owned);
        if next_pause != self.paused_reason {
            let paused = next_pause.is_some();
            let reason = next_pause.clone();
            self.paused_reason = next_pause;
            let targets: Vec<String> = self.active_watchers().into_iter().map(|w| w.plugin_id).collect();
            for plugin_id in targets {
                events.push(json!({
                    "pluginId": plugin_id,
                    "kind": "paused",
                    "data": { "paused": paused, "reason": reason },
                }));
            }
        }
        if self.paused_reason.is_some() {
            return events;
        }
        let Some((px, py)) = cursor else {
            return events;
        };
        for (plugin_id, list) in &mut self.regions {
            for region in list.iter_mut() {
                if let Some(entered) = region.step(px, py, now_ms) {
                    events.push(json!({
                        "pluginId": plugin_id,
                        "kind": if entered { "regionEnter" } else { "regionLeave" },
                        "data": { "regionId": region.id, "x": px, "y": py, "at": now_ms },
                    }));
                }
            }
        }
        for (plugin_id, sub) in &mut self.globals {
            let moved = sub.last_point.is_none_or(|(lx, ly)| (lx - px).abs() >= 0.5 || (ly - py).abs() >= 0.5);
            let due = now_ms.saturating_sub(sub.last_sent_ms) >= sub.throttle_ms as i64;
            if moved && due {
                sub.last_sent_ms = now_ms;
                sub.last_point = Some((px, py));
                events.push(json!({
                    "pluginId": plugin_id,
                    "kind": "move",
                    "data": { "x": px, "y": py, "at": now_ms },
                }));
            }
        }
        events
    }
}

#[cfg(test)]
#[path = "pointer_monitor_tests.rs"]
mod tests;
