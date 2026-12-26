use chrono::DateTime;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

use super::{zero, settings::Local};
use crate::sync::{
    layout::{Doc, Entry},
    record,
    settings_meta::{record_name, RecordStamps, SettingsMeta},
    Clock, Hlc, Tombstone,
};

pub const KEY: &str = "fuyu-daily-widgets";
pub const FIELD_PREFIX: &str = "field:fuyu-daily-widgets/";
const ITEM_PREFIX_ROOT: &str = "item:fuyu-daily-widgets/";
const DAY_FIELDS: [&str; 4] = ["water", "habits", "focus", "checkins"];
const PRUNED_DAY_FIELDS: [&str; 3] = ["water", "habits", "focus"];
const SCALAR_FIELDS: [&str; 6] = ["note", "habitNames", "countdowns", "cities", "sunCity", "waterGoal"];
const KEEP_WINDOW_MS: u64 = 68 * 24 * 60 * 60 * 1000;
const MAX_HABITS: u64 = 4;
const MAX_COUNTDOWNS: usize = 8;
const WORLD_CITY_SLOTS: usize = 3;
const NOTE_MAX: usize = 2000;
const DEFAULT_WATER_GOAL: u64 = 8;
const WATER_GOALS: [u64; 4] = [6, 8, 10, 12];

fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().chain(&bytes[5..7]).chain(&bytes[8..10]).all(u8::is_ascii_digit)
}

fn cutoff_day(wall_ms: u64) -> Option<String> {
    let cutoff_ms = i64::try_from(wall_ms.saturating_sub(KEEP_WINDOW_MS)).ok()?;
    DateTime::from_timestamp_millis(cutoff_ms).map(|dt| dt.format("%Y-%m-%d").to_string())
}

pub fn is_expired(id: &str, now_ms: u64) -> bool {
    let Some(rest) = id.strip_prefix(ITEM_PREFIX_ROOT) else {
        return false;
    };
    let Some((field, day)) = rest.split_once(':') else {
        return false;
    };
    if !PRUNED_DAY_FIELDS.contains(&field) || !is_day(day) {
        return false;
    }
    cutoff_day(now_ms).is_some_and(|cut| day < cut.as_str())
}

pub fn prune(doc: &mut Doc, now_ms: u64) {
    doc.entries.retain(|id, _| !is_expired(id, now_ms));
    doc.tombstones.retain(|id, _| !is_expired(id, now_ms));
}

pub fn holds(id: &str) -> bool {
    id.starts_with(ITEM_PREFIX_ROOT) || id.starts_with(FIELD_PREFIX)
}

pub fn join_untimed(id: &str, local: Option<&Entry>, remote: Option<&Entry>) -> Option<Entry> {
    let (local, remote) = (local?, remote?);
    if !holds(id) || local.updated_at.ms != 0 || remote.updated_at.ms != 0 {
        return None;
    }
    let remote_wins = (&remote.updated_at, remote.value.to_string()) > (&local.updated_at, local.value.to_string());
    let (kept, other) = if remote_wins { (remote, local) } else { (local, remote) };
    let field = id.strip_prefix(ITEM_PREFIX_ROOT).and_then(|rest| rest.split_once(':')).map(|(field, _)| field);
    let value = match field {
        Some("water" | "focus") if other.value.as_f64() > kept.value.as_f64() => other.value.clone(),
        Some("habits") => {
            let both = [&kept.value, &other.value].into_iter().filter_map(Value::as_array).flatten().cloned().collect();
            sanitize_habit_indices(&Value::Array(both)).unwrap_or_else(|| kept.value.clone())
        }
        _ => kept.value.clone(),
    };
    Some(Entry { value, updated_at: kept.updated_at.clone() })
}

fn daily_object(keys: Option<&Map<String, Value>>) -> Option<Map<String, Value>> {
    let raw = keys?.get(KEY)?.as_str()?;
    let Value::Object(object) = serde_json::from_str::<Value>(raw).ok()? else {
        return None;
    };
    (object.get("version").and_then(Value::as_u64) == Some(1)).then_some(object)
}

fn sanitize_habit_indices(value: &Value) -> Option<Value> {
    let items = value.as_array()?;
    let indices: BTreeSet<u64> = items
        .iter()
        .filter_map(Value::as_u64)
        .filter(|index| *index < MAX_HABITS)
        .collect();
    (!indices.is_empty()).then(|| Value::Array(indices.into_iter().map(Value::from).collect()))
}

fn positive_number(value: &Value) -> Option<Value> {
    value
        .as_f64()
        .filter(|number| number.is_finite() && *number > 0.0)
        .map(|_| value.clone())
}

fn day_entries(object: &Map<String, Value>, field: &str) -> BTreeMap<String, Value> {
    let mut entries = BTreeMap::new();
    match field {
        "water" | "focus" => {
            if let Some(map) = object.get(field).and_then(Value::as_object) {
                for (day, value) in map {
                    if is_day(day) {
                        if let Some(clean) = positive_number(value) {
                            entries.insert(day.clone(), clean);
                        }
                    }
                }
            }
        }
        "habits" => {
            if let Some(map) = object.get("habits").and_then(Value::as_object) {
                for (day, value) in map {
                    if is_day(day) {
                        if let Some(clean) = sanitize_habit_indices(value) {
                            entries.insert(day.clone(), clean);
                        }
                    }
                }
            }
        }
        "checkins" => {
            if let Some(list) = object.get("checkins").and_then(Value::as_array) {
                for item in list {
                    if let Some(day) = item.as_str().filter(|day| is_day(day)) {
                        entries.insert(day.to_owned(), Value::Bool(true));
                    }
                }
            }
        }
        _ => {}
    }
    entries
}

fn sanitize_countdowns(value: Option<&Value>) -> Value {
    let Some(items) = value.and_then(Value::as_array) else {
        return Value::Array(Vec::new());
    };
    let clean: Vec<Value> = items
        .iter()
        .filter_map(|item| {
            let map = item.as_object()?;
            let date = map.get("date").and_then(Value::as_str).filter(|date| !date.is_empty())?;
            let name = map.get("name").and_then(Value::as_str).unwrap_or("");
            let mut out = Map::new();
            out.insert("name".into(), Value::String(name.chars().take(24).collect()));
            out.insert("date".into(), Value::String(date.to_owned()));
            if map.get("calendar").and_then(Value::as_str) == Some("lunar") {
                out.insert("calendar".into(), Value::String("lunar".into()));
                if map.get("leap").and_then(Value::as_bool) == Some(true) {
                    out.insert("leap".into(), Value::Bool(true));
                }
            }
            Some(Value::Object(out))
        })
        .take(MAX_COUNTDOWNS)
        .collect();
    Value::Array(clean)
}

fn sanitize_scalar(field: &str, value: Option<&Value>) -> Value {
    match field {
        "note" => Value::String(
            value
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(NOTE_MAX)
                .collect(),
        ),
        "habitNames" => match value.and_then(Value::as_array) {
            Some(items) => {
                let names: Vec<Value> = items
                    .iter()
                    .filter_map(Value::as_str)
                    .take(MAX_HABITS as usize)
                    .map(|name| Value::String(name.chars().take(16).collect()))
                    .collect();
                if names.is_empty() { Value::Null } else { Value::Array(names) }
            }
            None => Value::Null,
        },
        "countdowns" => sanitize_countdowns(value),
        "cities" => match value.and_then(Value::as_array) {
            Some(items) => {
                let ids: Vec<Value> = items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .take(WORLD_CITY_SLOTS)
                    .map(|id| Value::String(id.to_owned()))
                    .collect();
                if ids.len() == WORLD_CITY_SLOTS { Value::Array(ids) } else { Value::Null }
            }
            None => Value::Null,
        },
        "sunCity" => match value.and_then(Value::as_str).filter(|city| !city.is_empty()) {
            Some(city) => Value::String(city.to_owned()),
            None => Value::Null,
        },
        "waterGoal" => {
            let goal = value
                .and_then(Value::as_u64)
                .filter(|goal| WATER_GOALS.contains(goal))
                .unwrap_or(DEFAULT_WATER_GOAL);
            json!(goal)
        }
        _ => Value::Null,
    }
}

fn is_default_scalar(field: &str, value: &Value) -> bool {
    match field {
        "note" => value.as_str() == Some(""),
        "habitNames" | "cities" | "sunCity" => value.is_null(),
        "countdowns" => value.as_array().is_some_and(Vec::is_empty),
        "waterGoal" => value.as_u64() == Some(DEFAULT_WATER_GOAL),
        _ => true,
    }
}

pub fn restamp(
    old: Option<&Map<String, Value>>,
    new: &Map<String, Value>,
    previous: &SettingsMeta,
    next: &mut SettingsMeta,
    clock: &mut Clock,
    wall: u64,
) {
    let known = old.is_some();
    let before = daily_object(old);
    let after = daily_object(Some(new));
    if before.is_none() && after.is_none() {
        return;
    }
    let cutoff = cutoff_day(wall);
    for field in DAY_FIELDS {
        let name = record_name(KEY, Some(field));
        let prev_stamps = previous.records.get(&name);
        let old_map = before.as_ref().map(|obj| day_entries(obj, field)).unwrap_or_default();
        let new_map = after.as_ref().map(|obj| day_entries(obj, field)).unwrap_or_default();
        let mut stamps = RecordStamps {
            tombstones: prev_stamps.map(|s| s.tombstones.clone()).unwrap_or_default(),
            ..RecordStamps::default()
        };
        for (day, val) in &new_map {
            let changed = known && old_map.get(day) != Some(val);
            let stamp = if changed {
                clock.tick(wall)
            } else {
                prev_stamps
                    .and_then(|s| s.items.get(day))
                    .cloned()
                    .unwrap_or_else(|| Hlc::from_millis(0, clock.device()))
            };
            stamps.items.insert(day.clone(), stamp);
            record::unbury(&mut stamps.tombstones, day);
        }
        if known {
            for day in old_map.keys() {
                if !new_map.contains_key(day) {
                    let keep_tombstone = !PRUNED_DAY_FIELDS.contains(&field)
                        || cutoff.as_deref().is_none_or(|cut| day.as_str() >= cut);
                    if keep_tombstone {
                        record::bury(&mut stamps.tombstones, day, clock.tick(wall));
                    }
                }
            }
        }
        if !stamps.items.is_empty() || !stamps.tombstones.is_empty() {
            next.records.insert(name, stamps);
        }
    }
    let old_fields = previous.fields.get(KEY);
    let mut field_stamps = BTreeMap::new();
    for field in SCALAR_FIELDS {
        let prev_stamp = old_fields.and_then(|fields| fields.get(field));
        let Some(after_obj) = after.as_ref() else {
            if let Some(prev) = prev_stamp {
                field_stamps.insert(field.to_owned(), prev.clone());
            }
            continue;
        };
        let after_val = sanitize_scalar(field, after_obj.get(field));
        let stamp = match before.as_ref() {
            None => {
                if !is_default_scalar(field, &after_val) {
                    Some(if known {
                        clock.tick(wall)
                    } else {
                        prev_stamp
                            .cloned()
                            .unwrap_or_else(|| Hlc::from_millis(0, clock.device()))
                    })
                } else {
                    prev_stamp.cloned()
                }
            }
            Some(before_obj) => {
                let before_val = sanitize_scalar(field, before_obj.get(field));
                if known && before_val != after_val {
                    Some(clock.tick(wall))
                } else if let Some(prev) = prev_stamp {
                    Some(prev.clone())
                } else if !is_default_scalar(field, &after_val) {
                    Some(Hlc::from_millis(0, clock.device()))
                } else {
                    None
                }
            }
        };
        if let Some(stamp) = stamp {
            field_stamps.insert(field.to_owned(), stamp);
        }
    }
    if !field_stamps.is_empty() {
        next.fields.insert(KEY.into(), field_stamps);
    }
}

pub fn to_doc(local: &Local, device: &str, doc: &mut Doc) {
    let object = daily_object(Some(&local.keys));
    for field in DAY_FIELDS {
        let name = record_name(KEY, Some(field));
        let prefix = format!("item:{name}:");
        let stamps = local.meta.records.get(&name);
        if let Some(stamps) = stamps {
            for tombstone in &stamps.tombstones {
                doc.tombstones
                    .insert(format!("{prefix}{}", tombstone.id), tombstone.deleted_at.clone());
            }
        }
        if let Some(object) = &object {
            for (day, value) in day_entries(object, field) {
                let id = format!("{prefix}{day}");
                let updated_at = stamps
                    .and_then(|s| s.items.get(&day))
                    .cloned()
                    .unwrap_or_else(|| zero(device));
                doc.tombstones.remove(&id);
                doc.put(id, value, updated_at);
            }
        }
    }
    let Some(object) = &object else { return };
    let stamps = local.meta.fields.get(KEY);
    for field in SCALAR_FIELDS {
        let value = sanitize_scalar(field, object.get(field));
        let stamp = stamps.and_then(|fields| fields.get(field));
        if !is_default_scalar(field, &value) || stamp.is_some_and(|stamp| stamp.ms > 0) {
            let updated_at = stamp.cloned().unwrap_or_else(|| zero(device));
            doc.put(format!("{FIELD_PREFIX}{field}"), value, updated_at);
        }
    }
}

fn has_daily_entries(doc: &Doc) -> bool {
    doc.entries.keys().any(|id| holds(id))
}

fn has_daily_data(doc: &Doc) -> bool {
    has_daily_entries(doc)
        || doc.tombstones.keys().any(|id| holds(id))
}

fn default_pomodoro() -> Value {
    json!({ "endsAt": null, "leftMs": 1_500_000, "minutes": 25 })
}

pub fn apply(local: &Local, merged: &Doc, next: &mut Local) {
    let existing = daily_object(Some(&local.keys));
    if existing.is_none() && !has_daily_data(merged) {
        return;
    }
    let mut water = Map::new();
    let mut habits = Map::new();
    let mut focus = Map::new();
    let mut checkins: Vec<Value> = Vec::new();

    for field in DAY_FIELDS {
        let name = record_name(KEY, Some(field));
        let prefix = format!("item:{name}:");
        let mut items_stamps = BTreeMap::new();
        for (id, entry) in &merged.entries {
            let Some(day) = id.strip_prefix(&prefix).filter(|day| is_day(day)) else {
                continue;
            };
            match field {
                "water" => {
                    if let Some(clean) = positive_number(&entry.value) {
                        water.insert(day.to_owned(), clean);
                        items_stamps.insert(day.to_owned(), entry.updated_at.clone());
                    }
                }
                "focus" => {
                    if let Some(clean) = positive_number(&entry.value) {
                        focus.insert(day.to_owned(), clean);
                        items_stamps.insert(day.to_owned(), entry.updated_at.clone());
                    }
                }
                "habits" => {
                    if let Some(clean) = sanitize_habit_indices(&entry.value) {
                        habits.insert(day.to_owned(), clean);
                        items_stamps.insert(day.to_owned(), entry.updated_at.clone());
                    }
                }
                "checkins" if entry.value.as_bool() != Some(false) => {
                    checkins.push(Value::String(day.to_owned()));
                    items_stamps.insert(day.to_owned(), entry.updated_at.clone());
                }
                _ => {}
            }
        }
        let tombstones: Vec<Tombstone> = merged
            .tombstones
            .iter()
            .filter_map(|(id, deleted_at)| {
                let day = id.strip_prefix(&prefix).filter(|day| is_day(day))?;
                Some(Tombstone::new(day, deleted_at.clone()))
            })
            .collect();
        if !items_stamps.is_empty() || !tombstones.is_empty() {
            next.meta.records.insert(
                name,
                RecordStamps {
                    items: items_stamps,
                    order: None,
                    tombstones,
                    put_back: BTreeMap::new(),
                },
            );
        } else {
            next.meta.records.remove(&name);
        }
    }

    let mut scalar_values: BTreeMap<&str, Value> = BTreeMap::new();
    let mut field_stamps = BTreeMap::new();
    for field in SCALAR_FIELDS {
        let id = format!("{FIELD_PREFIX}{field}");
        if let Some(entry) = merged.entries.get(&id) {
            scalar_values.insert(field, sanitize_scalar(field, Some(&entry.value)));
            field_stamps.insert(field.to_owned(), entry.updated_at.clone());
        } else {
            scalar_values.insert(field, sanitize_scalar(field, None));
        }
    }
    if !field_stamps.is_empty() {
        next.meta.fields.insert(KEY.into(), field_stamps);
    } else {
        next.meta.fields.remove(KEY);
    }

    let mut rebuilt = Map::new();
    rebuilt.insert("version".into(), json!(1));
    rebuilt.insert("water".into(), Value::Object(water));
    rebuilt.insert("habits".into(), Value::Object(habits));
    rebuilt.insert("checkins".into(), Value::Array(checkins));
    rebuilt.insert("focus".into(), Value::Object(focus));
    rebuilt.insert(
        "note".into(),
        scalar_values.remove("note").unwrap_or_else(|| Value::String(String::new())),
    );
    let pomodoro = existing
        .as_ref()
        .and_then(|obj| obj.get("pomodoro"))
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(default_pomodoro);
    rebuilt.insert("pomodoro".into(), pomodoro);

    if let Some(habit_names) = scalar_values.remove("habitNames").filter(|v| !v.is_null()) {
        rebuilt.insert("habitNames".into(), habit_names);
    }
    if let Some(countdowns) = scalar_values
        .remove("countdowns")
        .filter(|v| v.as_array().is_some_and(|list| !list.is_empty()))
    {
        let count = countdowns.as_array().map_or(0, Vec::len);
        let kept_at = existing
            .as_ref()
            .and_then(|obj| obj.get("countdownAt"))
            .and_then(Value::as_u64)
            .and_then(|at| usize::try_from(at).ok())
            .filter(|at| *at < count)
            .unwrap_or(0);
        rebuilt.insert("countdowns".into(), countdowns);
        rebuilt.insert("countdownAt".into(), json!(kept_at));
    }
    if let Some(cities) = scalar_values.remove("cities").filter(|v| !v.is_null()) {
        rebuilt.insert("cities".into(), cities);
    }
    if let Some(sun_city) = scalar_values.remove("sunCity").filter(|v| !v.is_null()) {
        rebuilt.insert("sunCity".into(), sun_city);
    }
    if let Some(water_goal) = scalar_values
        .remove("waterGoal")
        .filter(|v| v.as_u64() != Some(DEFAULT_WATER_GOAL))
    {
        rebuilt.insert("waterGoal".into(), water_goal);
    }

    if existing.is_some() || has_daily_entries(merged) {
        let rebuilt_value = Value::Object(rebuilt);
        let existing_value = existing.map(Value::Object);
        if existing_value.as_ref() != Some(&rebuilt_value) {
            next.keys.insert(KEY.into(), Value::String(rebuilt_value.to_string()));
        }
    }
}

#[cfg(test)]
#[path = "daily_widgets_tests.rs"]
mod tests;
