use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{TURN_BYTES, Wait};
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::model::BatteryCollapsedMode;
use crate::model::laptop::{BatteryPoint, parse_battery_point, trim_battery_history};
use crate::model::low_battery::normalize_threshold;
use crate::services::{Legacy, Timer};

pub const SETTINGS_KEY: &str = "fuyu-settings";
pub const BATTERY_PREFS_KEY: &str = "fuyu-battery-prefs";
pub const BATTERY_HISTORY_KEY: &str = "fuyu-battery-history";

const HISTORY_ITEM_BYTES: usize = 64;
const MAX_RAW_HISTORY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Default, PartialEq)]
pub struct OldPrefs {
    pub low_battery_alert: Option<bool>,
    pub low_battery_threshold: Option<u8>,
    pub show_curve: Option<bool>,
    pub collapsed_mode: Option<BatteryCollapsedMode>,
}

#[derive(Debug, Default, PartialEq)]
pub struct OldData {
    pub settings: BTreeMap<String, Value>,
    pub prefs: OldPrefs,
    pub history: Vec<BatteryPoint>,
    pub complete: bool,
    pub history_truncated: bool,
}

fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn extract_settings(values: &BTreeMap<String, String>) -> (BTreeMap<String, Value>, OldPrefs) {
    let mut settings = BTreeMap::new();
    let mut prefs = OldPrefs::default();
    if let Some(raw) = values.get(SETTINGS_KEY).and_then(|text| parse_json(text))
        && let Some(map) = raw.as_object()
    {
        if let Some(value) = map.get("deviceAlerts").and_then(Value::as_bool) {
            settings.insert("deviceAlerts".to_owned(), Value::from(value));
        }
        if let Some(value) = map.get("peripheralLowBatteryAlert").and_then(Value::as_bool) {
            prefs.low_battery_alert = Some(value);
        }
        if let Some(value) = map.get("peripheralLowBatteryThreshold").and_then(Value::as_f64) {
            prefs.low_battery_threshold = Some(normalize_threshold(value));
        }
    }
    if let Some(raw) = values.get(BATTERY_PREFS_KEY).and_then(|text| parse_json(text))
        && let Some(map) = raw.as_object()
    {
        if let Some(value) = map.get("showCurve").and_then(Value::as_bool) {
            prefs.show_curve = Some(value);
        }
        if let Some(mode) = map.get("collapsedMode").and_then(Value::as_str)
            && matches!(mode, "percent" | "time")
        {
            prefs.collapsed_mode = Some(BatteryCollapsedMode::parse(mode));
        }
    }
    (settings, prefs)
}

pub async fn parse_history_paced(raw: &str, now_ms: u64, timer: Arc<dyn Timer>) -> (Vec<BatteryPoint>, bool) {
    if raw.len() > MAX_RAW_HISTORY_BYTES {
        return (Vec::new(), true);
    }
    let Some(Value::Array(items)) = parse_json(raw) else {
        return (Vec::new(), false);
    };
    let mut spent = 0usize;
    let mut points = Vec::new();
    for item in items {
        spent += HISTORY_ITEM_BYTES;
        if spent >= TURN_BYTES {
            spent = 0;
            let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
        }
        if let Some(point) = parse_battery_point(&item, now_ms) {
            points.push(point);
        }
    }
    (trim_battery_history(points), false)
}

pub async fn fetch(legacy: Arc<dyn Legacy>, timer: Arc<dyn Timer>, now_ms: u64) -> Result<OldData, Failure> {
    let wanted = Wanted {
        keys: vec![
            SETTINGS_KEY.to_owned(),
            BATTERY_PREFS_KEY.to_owned(),
            BATTERY_HISTORY_KEY.to_owned(),
        ],
    };
    let got = legacy.settings(Caller::default(), wanted).await?;
    let (settings, prefs) = extract_settings(&got.values);
    let (history, history_truncated) = match got.values.get(BATTERY_HISTORY_KEY) {
        Some(raw) => parse_history_paced(raw, now_ms, timer).await,
        None => (Vec::new(), false),
    };
    if !settings.is_empty() {
        let _ = legacy.adopt_settings(Caller::default(), settings.clone()).await?;
    }
    Ok(OldData { settings, prefs, history, complete: got.complete, history_truncated })
}
