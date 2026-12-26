use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::{Legacy, Wanted};
use serde_json::{Value, json};

use crate::model::{
    BreakIcon, BreakItem, MAX_BREAKS, MAX_CUPS, MIN_MS, Tracker, clean_break_name, parse_date_to_day,
};
use crate::settings::{Config, DEFAULT_IDLE_RESET};

pub const BREAKS_KEY: &str = "fuyu-break-reminders";
const OLD_CONFIG: &str = "plugins-v3/data/@fuyu/health-reminders/config.json";
const OLD_STATE: &str = "plugins-v3/data/@fuyu/health-reminders/state.json";
const CHUNK: u64 = 128 * 1024;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct OldState {
    pub day: Option<u64>,
    pub sedentary_elapsed_ms: u64,
    pub water_elapsed_ms: u64,
    pub cups_today: u32,
    pub eye_elapsed_ms: u64,
    pub stands_today: u32,
    pub eye_rests_today: u32,
    pub manual_paused: bool,
    pub last_tick_at: Option<u64>,
    pub idle_reset_minutes: u32,
}

#[derive(Debug, Default)]
pub struct OldData {
    pub settings: BTreeMap<String, Value>,
    pub state: Option<OldState>,
    pub custom_breaks: Vec<BreakItem>,
}

async fn read_chunked(fs: &dyn Fs, pace: &mut Pace, path: &str) -> Result<Option<String>, Failure> {
    let mut bytes = Vec::new();
    let mut offset = 0_u64;
    loop {
        let request = Read {
            path: path.to_owned(),
            offset,
            length: Some(CHUNK),
            blob: false,
        };
        let chunk = match fs.read(Caller::default(), request).await {
            Ok(read) => read,
            Err(failure) if failure.code == Failure::NOT_FOUND && offset == 0 => return Ok(None),
            Err(failure) => return Err(failure),
        };
        if chunk.size > MAX_FILE_BYTES {
            return Ok(None);
        }
        let part = match chunk.content {
            Content::Bytes(b) => b.0,
            Content::Text(s) => s.into_bytes(),
            Content::Blob(_) => return Err(Failure::new(Failure::BAD_PARAMS, "unexpected blob")),
        };
        if part.is_empty() {
            break;
        }
        pace.spend(part.len()).await;
        offset = offset.saturating_add(part.len() as u64);
        bytes.extend_from_slice(&part);
        if offset >= chunk.size {
            break;
        }
    }
    Ok(String::from_utf8(bytes).ok())
}

fn parse_object(raw: &str) -> Option<Value> {
    let parsed: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    parsed.is_object().then_some(parsed)
}

async fn read_json_with_bak(
    fs: &dyn Fs,
    pace: &mut Pace,
    home: &str,
    rel: &str,
) -> Result<Option<Value>, Failure> {
    for path in [format!("{home}/{rel}"), format!("{home}/{rel}.bak")] {
        let Some(text) = read_chunked(fs, pace, &path).await? else {
            continue;
        };
        if let Some(value) = parse_object(&text) {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

fn keep_changed(settings: &mut BTreeMap<String, Value>) {
    let kept = Config::default();
    let defaults = json!({
        "sedentaryEnabled": kept.sedentary_enabled,
        "sedentaryIntervalMinutes": kept.sedentary_interval_minutes,
        "idleResetMinutes": kept.idle_reset_minutes,
        "sedentarySnoozeMinutes": kept.sedentary_snooze_minutes,
        "awayBehavior": "reset",
        "waterEnabled": kept.water_enabled,
        "waterIntervalMinutes": kept.water_interval_minutes,
        "waterGoalCups": kept.water_goal_cups,
        "waterCupMl": kept.water_cup_ml,
        "waterSnoozeMinutes": kept.water_snooze_minutes,
        "waterQuietAfterGoal": kept.water_quiet_after_goal,
        "eyeEnabled": kept.eye_enabled,
        "eyeIntervalMinutes": kept.eye_interval_minutes,
        "eyeRestSeconds": kept.eye_rest_seconds,
        "eyeSnoozeMinutes": kept.eye_snooze_minutes,
        "pauseOnQuiet": kept.pause_on_quiet,
        "sound": kept.sound,
        "showInBar": kept.show_in_bar,
        "barMetric": "next",
    });
    settings.retain(|key, value| defaults.get(key) != Some(value));
}

fn clamp_i64(value: &Value, min: i64, max: i64) -> Option<i64> {
    let n = value.as_f64()?;
    if !n.is_finite() {
        return None;
    }
    Some((n.round() as i64).clamp(min, max))
}

fn map_old_config(raw: &Value, out: &mut BTreeMap<String, Value>) -> u32 {
    let mut idle_reset = DEFAULT_IDLE_RESET;
    if let Some(sed) = raw.get("sedentary").and_then(Value::as_object) {
        if let Some(v) = sed.get("enabled").and_then(Value::as_bool) {
            out.insert("sedentaryEnabled".into(), Value::Bool(v));
        }
        if let Some(v) = sed.get("intervalMinutes").and_then(|v| clamp_i64(v, 10, 180)) {
            out.insert("sedentaryIntervalMinutes".into(), Value::from(v));
        }
        if let Some(v) = sed.get("idleResetMinutes").and_then(|v| clamp_i64(v, 1, 60)) {
            idle_reset = v as u32;
            out.insert("idleResetMinutes".into(), Value::from(v));
        }
        if let Some(v) = sed.get("snoozeMinutes").and_then(|v| clamp_i64(v, 1, 60)) {
            out.insert("sedentarySnoozeMinutes".into(), Value::from(v));
        }
    }
    if let Some(wat) = raw.get("water").and_then(Value::as_object) {
        if let Some(v) = wat.get("enabled").and_then(Value::as_bool) {
            out.insert("waterEnabled".into(), Value::Bool(v));
        }
        if let Some(v) = wat.get("intervalMinutes").and_then(|v| clamp_i64(v, 15, 240)) {
            out.insert("waterIntervalMinutes".into(), Value::from(v));
        }
        if let Some(v) = wat.get("dailyGoalCups").and_then(|v| clamp_i64(v, 1, 20)) {
            out.insert("waterGoalCups".into(), Value::from(v));
        }
        if let Some(v) = wat.get("cupMl").and_then(|v| clamp_i64(v, 100, 600)) {
            out.insert("waterCupMl".into(), Value::from(v));
        }
        if let Some(v) = wat.get("snoozeMinutes").and_then(|v| clamp_i64(v, 1, 60)) {
            out.insert("waterSnoozeMinutes".into(), Value::from(v));
        }
        if let Some(v) = wat.get("quietAfterGoal").and_then(Value::as_bool) {
            out.insert("waterQuietAfterGoal".into(), Value::Bool(v));
        }
    }
    if let Some(eye) = raw.get("eyeCare").and_then(Value::as_object) {
        if let Some(v) = eye.get("enabled").and_then(Value::as_bool) {
            out.insert("eyeEnabled".into(), Value::Bool(v));
        }
        if let Some(v) = eye.get("intervalMinutes").and_then(|v| clamp_i64(v, 5, 120)) {
            out.insert("eyeIntervalMinutes".into(), Value::from(v));
        }
        if let Some(v) = eye.get("restSeconds").and_then(|v| clamp_i64(v, 10, 300)) {
            out.insert("eyeRestSeconds".into(), Value::from(v));
        }
        if let Some(v) = eye.get("snoozeMinutes").and_then(|v| clamp_i64(v, 1, 30)) {
            out.insert("eyeSnoozeMinutes".into(), Value::from(v));
        }
    }
    if let Some(v) = raw.get("pauseOnQuiet").and_then(Value::as_bool) {
        out.insert("pauseOnQuiet".into(), Value::Bool(v));
    }
    if let Some(v) = raw.get("sound").and_then(Value::as_bool) {
        out.insert("sound".into(), Value::Bool(v));
    }
    if let Some(v) = raw.get("showInBar").and_then(Value::as_bool) {
        out.insert("showInBar".into(), Value::Bool(v));
    }
    if let Some(metric) = raw.get("barMetric").and_then(Value::as_str)
        && matches!(metric, "next" | "water" | "sedentary")
    {
        out.insert("barMetric".into(), Value::String(metric.to_owned()));
    }
    idle_reset
}

fn non_neg_u64(value: Option<&Value>) -> u64 {
    value
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map_or(0, |n| n.floor() as u64)
}

fn map_old_state(raw: &Value, idle_reset_minutes: u32) -> OldState {
    let day = raw.get("date").and_then(Value::as_str).and_then(parse_date_to_day);
    let sed = raw.get("sedentary");
    let wat = raw.get("water");
    let eye = raw.get("eyeCare");
    let last_tick_at = raw
        .get("lastTickAt")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map(|n| n.floor() as u64);
    OldState {
        day,
        sedentary_elapsed_ms: non_neg_u64(sed.and_then(|v| v.get("elapsedMs"))),
        water_elapsed_ms: non_neg_u64(wat.and_then(|v| v.get("elapsedMs"))),
        cups_today: non_neg_u64(wat.and_then(|v| v.get("cupsToday"))).min(u64::from(MAX_CUPS)) as u32,
        eye_elapsed_ms: non_neg_u64(eye.and_then(|v| v.get("elapsedMs"))),
        stands_today: non_neg_u64(raw.get("standsToday")) as u32,
        eye_rests_today: non_neg_u64(raw.get("eyeRestsToday")) as u32,
        manual_paused: raw.get("manualPaused").and_then(Value::as_bool).unwrap_or(false),
        last_tick_at,
        idle_reset_minutes,
    }
}

pub fn parse_old_breaks(
    raw: &str,
    has_official_config: bool,
    settings_out: &mut BTreeMap<String, Value>,
) -> Vec<BreakItem> {
    let Some(root) = parse_object(raw) else {
        return Vec::new();
    };
    let breaks_enabled = root.get("enabled") == Some(&Value::Bool(true));
    let Some(items) = root.get("items").and_then(Value::as_array) else {
        if breaks_enabled && !has_official_config {
            settings_out.insert("awayBehavior".into(), Value::String("pause".into()));
        }
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut custom = Vec::new();
    for entry in items {
        let Some(obj) = entry.as_object() else { continue };
        let Some(id) = obj.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let icon = obj
            .get("icon")
            .and_then(Value::as_str)
            .and_then(BreakIcon::parse)
            .unwrap_or(BreakIcon::Bell);
        let minutes = obj
            .get("minutes")
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .map_or(60, |n| (n + 0.5).floor().clamp(1.0, 480.0) as u32);
        let enabled = obj.get("enabled") != Some(&Value::Bool(false));
        let name = clean_break_name(obj.get("name").and_then(Value::as_str).unwrap_or_default());
        if matches!(id, "sit" | "eyes") {
            if breaks_enabled && !has_official_config {
                settings_out.insert("awayBehavior".into(), Value::String("pause".into()));
                if id == "sit" {
                    settings_out.insert("sedentaryEnabled".into(), Value::Bool(enabled));
                    settings_out.insert("sedentaryIntervalMinutes".into(), Value::from(minutes.clamp(10, 180)));
                } else {
                    settings_out.insert("eyeEnabled".into(), Value::Bool(enabled));
                    settings_out.insert("eyeIntervalMinutes".into(), Value::from(minutes.clamp(5, 120)));
                }
            }
            continue;
        }
        if custom.len() < MAX_BREAKS {
            custom.push(BreakItem {
                id: id.to_owned(),
                name,
                icon,
                minutes,
                enabled: breaks_enabled && enabled,
                slot: Tracker::default(),
            });
        }
    }
    custom
}

pub fn rested_while_off(last_tick_at: Option<u64>, now_ms: u64, idle_reset_minutes: u32) -> bool {
    let Some(stopped_at) = last_tick_at else {
        return false;
    };
    now_ms.saturating_sub(stopped_at) >= u64::from(idle_reset_minutes.max(1)) * MIN_MS
}

pub async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<Option<OldData>, Failure> {
    let wanted = Wanted { keys: vec![BREAKS_KEY.to_owned()] };
    let legacy_settings = legacy.settings(Caller::default(), wanted).await?;
    if !legacy_settings.complete {
        return Ok(None);
    }
    let mut data = OldData::default();
    let mut has_official_config = false;
    let mut pace = Pace::new(timer);
    if let Some(home) = legacy.home(Caller::default(), ()).await?.path {
        let home = home.replace('\\', "/");
        let home = home.trim_end_matches('/');
        if !home.is_empty() {
            let mut idle_reset = DEFAULT_IDLE_RESET;
            if let Some(cfg) = read_json_with_bak(&*fs, &mut pace, home, OLD_CONFIG).await? {
                has_official_config = true;
                idle_reset = map_old_config(&cfg, &mut data.settings);
            }
            if let Some(st) = read_json_with_bak(&*fs, &mut pace, home, OLD_STATE).await? {
                data.state = Some(map_old_state(&st, idle_reset));
            }
        }
    }
    if let Some(raw_breaks) = legacy_settings.values.get(BREAKS_KEY) {
        data.custom_breaks = parse_old_breaks(raw_breaks, has_official_config, &mut data.settings);
    }
    keep_changed(&mut data.settings);
    if !data.settings.is_empty() {
        legacy.adopt_settings(Caller::default(), data.settings.clone()).await?;
    }
    Ok(Some(data))
}
