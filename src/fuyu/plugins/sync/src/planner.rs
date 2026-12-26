use crate::map::{SortedMap, SortedSet};

use fuyu_contracts_sync::data::{Entry, NOTES, TODOS, UNKNOWN_AT};
use serde_json::{Map, Value, json};

use crate::{
    categories::doc_tombstones,
    clock::{Hlc, Tombstone},
    feed::Got,
    services::Fs,
    store::{read_bytes_chunked, write_bytes_atomic},
    todos_sync::todos_mirror_path,
};

const FIELDS: [&str; 9] = [
    "title",
    "completed",
    "date",
    "project",
    "priority",
    "time",
    "deadline",
    "note",
    "focusMinutes",
];
const LISTS: [(&str, bool); 2] = [("todos", false), ("scheduled", true)];
const NOTE: &str = "dailyNote";
const NOTE_AT: &str = "dailyNoteUpdatedAt";

async fn read(fs: &dyn Fs) -> Result<Map<String, Value>, String> {
    match read_bytes_chunked(fs, &todos_mirror_path(), None).await {
        Ok(Some(bytes)) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Ok(None) => Ok(Map::new()),
        Err(problem) => Err(format!("{problem:?}")),
    }
}

fn text<'a>(value: Option<&'a Value>, field: &str) -> &'a str {
    value.and_then(|value| value.get(field)).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(mirror: &'a Map<String, Value>, field: &str) -> &'a [Value] {
    mirror.get(field).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn stones(mirror: &Map<String, Value>) -> Vec<Tombstone> {
    mirror
        .get("tombstones")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default()
}

fn stamp(value: Option<&Value>, field: &str) -> Option<Hlc> {
    value?.get(field)?.as_str()?.parse().ok()
}

fn later(at_ms: u64, now_ms: u64, previous: Option<&Hlc>, device: &str) -> Option<Hlc> {
    let at = if at_ms == UNKNOWN_AT { now_ms } else { at_ms };
    match previous {
        Some(previous) if previous.ms >= at => {
            (at_ms == UNKNOWN_AT).then(|| previous.just_after(device))
        }
        _ => Some(Hlc::from_millis(at, device)),
    }
}

fn picked(value: &Value, scheduled: bool) -> Map<String, Value> {
    let mut out = Map::new();
    for field in FIELDS {
        let Some(found) = value.get(field) else { continue };
        let empty = found.is_null()
            || found.as_str() == Some("")
            || found.as_bool() == Some(false)
            || found.as_u64() == Some(0);
        if !empty && (scheduled || field != "date") {
            out.insert(field.to_owned(), found.clone());
        }
    }
    out.insert("scheduled".into(), Value::Bool(scheduled));
    out
}

fn is_scheduled(value: &Value) -> bool {
    value.get("scheduled").and_then(Value::as_bool) == Some(true)
}

fn keep_todos(
    mirror: &mut Map<String, Value>,
    entries: &[Entry],
    device: &str,
    now_ms: u64,
) {
    let mut held: SortedMap<String, (bool, Value)> = SortedMap::new();
    let mut order = Vec::new();
    for (field, scheduled) in LISTS {
        for item in list(mirror, field) {
            let id = text(Some(item), "id").to_owned();
            order.push(id.clone());
            held.insert(id, (scheduled, item.clone()));
        }
    }
    let mut gone = doc_tombstones(&stones(mirror));
    let mut lists: [Vec<Value>; 2] = [Vec::new(), Vec::new()];
    for entry in entries {
        let before = held.remove(&entry.id);
        let previous = before.as_ref().and_then(|(_, item)| stamp(Some(item), "updatedAt"));
        if entry.deleted {
            if before.is_some()
                && let Some(at) = later(entry.at_ms, now_ms, previous.as_ref(), device)
            {
                gone.insert(entry.id.clone(), at);
            }
            continue;
        }
        let scheduled = is_scheduled(&entry.value);
        let unchanged = before.as_ref().is_some_and(|(was, item)| {
            picked(item, *was) == picked(&entry.value, scheduled)
        });
        let changed_at = if unchanged { None } else { later(entry.at_ms, now_ms, previous.as_ref(), device) };
        if let (Some((was, item)), None) = (&before, &changed_at) {
            lists[usize::from(*was)].push(item.clone());
            gone.remove(&entry.id);
            continue;
        }
        let Some(at) = changed_at else { continue };
        let mut item = before
            .and_then(|(_, item)| item.as_object().cloned())
            .unwrap_or_default();
        for field in FIELDS {
            item.remove(field);
        }
        for field in FIELDS {
            if let Some(found) = entry.value.get(field) {
                item.insert(field.to_owned(), found.clone());
            }
        }
        item.entry("completed").or_insert(Value::Bool(false));
        if !item.contains_key("createdAt") {
            let made = entry.value.get("createdAt").cloned().unwrap_or_else(|| json!(now_ms));
            item.insert("createdAt".into(), made);
        }
        item.insert("id".into(), json!(entry.id));
        item.insert("updatedAt".into(), json!(at.to_string()));
        item.insert("deviceId".into(), json!(at.device));
        gone.remove(&entry.id);
        lists[usize::from(scheduled)].push(Value::Object(item));
    }
    for id in order {
        if let Some((scheduled, item)) = held.remove(&id) {
            lists[usize::from(scheduled)].push(item);
        }
    }
    let [today, scheduled] = lists;
    mirror.insert("todos".into(), Value::Array(today));
    mirror.insert("scheduled".into(), Value::Array(scheduled));
    let stones: Vec<Tombstone> = gone
        .into_iter()
        .map(|(id, deleted_at)| Tombstone {
            id,
            device_id: deleted_at.device.clone(),
            deleted_at,
        })
        .collect();
    mirror.insert("tombstones".into(), serde_json::to_value(stones).unwrap_or_default());
}

fn keep_note(mirror: &mut Map<String, Value>, entries: &[Entry], device: &str, now_ms: u64) {
    let Some(entry) = entries.iter().find(|entry| !entry.deleted) else {
        return;
    };
    if mirror.get("date").and_then(Value::as_str) != Some(entry.id.as_str()) {
        mirror.insert("date".into(), json!(entry.id));
        mirror.remove(NOTE);
        mirror.remove(NOTE_AT);
    }
    let Some(written) = entry.value.get("text").and_then(Value::as_str) else {
        return;
    };
    if written == mirror.get(NOTE).and_then(Value::as_str).unwrap_or_default() {
        return;
    }
    let previous = mirror.get(NOTE_AT).and_then(Value::as_str).and_then(|at| at.parse::<Hlc>().ok());
    if let Some(at) = later(entry.at_ms, now_ms, previous.as_ref(), device) {
        mirror.insert(NOTE.into(), json!(written));
        mirror.insert(NOTE_AT.into(), json!(at.to_string()));
    }
}

pub async fn keep(fs: &dyn Fs, got: &Got, device: &str, now_ms: u64) -> Result<(), String> {
    if !got.contains_key(TODOS) && !got.contains_key(NOTES) {
        return Ok(());
    }
    let mut mirror = read(fs).await?;
    if let Some(entries) = got.get(TODOS) {
        keep_todos(&mut mirror, entries, device, now_ms);
    }
    if let Some(entries) = got.get(NOTES) {
        keep_note(&mut mirror, entries, device, now_ms);
    }
    let bytes = serde_json::to_vec(&mirror).map_err(|e| e.to_string())?;
    write_bytes_atomic(fs, &todos_mirror_path(), &bytes, None)
        .await
        .map_err(|e| e.message)
}

fn todo_writes(mirror: &Map<String, Value>, gathered: &[Entry]) -> Vec<Entry> {
    let had: SortedMap<&str, &Entry> = gathered
        .iter()
        .filter(|entry| !entry.deleted)
        .map(|entry| (entry.id.as_str(), entry))
        .collect();
    let mut out = Vec::new();
    for (field, scheduled) in LISTS {
        for item in list(mirror, field) {
            let id = text(Some(item), "id");
            let mut value = picked(item, scheduled);
            let same = had
                .get(id)
                .is_some_and(|entry| picked(&entry.value, is_scheduled(&entry.value)) == value);
            if same {
                continue;
            }
            if let Some(made) = item.get("createdAt") {
                value.insert("createdAt".into(), made.clone());
            }
            out.push(Entry {
                id: id.to_owned(),
                at_ms: stamp(Some(item), "updatedAt").map_or(UNKNOWN_AT, |at| at.ms),
                deleted: false,
                value: Value::Object(value),
            });
        }
    }
    let kept: SortedSet<&str> = LISTS
        .iter()
        .flat_map(|(field, _)| list(mirror, field))
        .map(|item| text(Some(item), "id"))
        .collect();
    for stone in stones(mirror) {
        if had.contains_key(stone.id.as_str()) && !kept.contains(stone.id.as_str()) {
            out.push(Entry {
                id: stone.id,
                at_ms: stone.deleted_at.ms,
                deleted: true,
                value: Value::Null,
            });
        }
    }
    out
}

fn note_writes(mirror: &Map<String, Value>, gathered: &[Entry]) -> Vec<Entry> {
    let Some(entry) = gathered.iter().find(|entry| !entry.deleted) else {
        return Vec::new();
    };
    let written = mirror.get(NOTE).and_then(Value::as_str);
    let same = entry.value.get("text").and_then(Value::as_str).unwrap_or_default()
        == written.unwrap_or_default();
    let at = mirror.get(NOTE_AT).and_then(Value::as_str).and_then(|at| at.parse::<Hlc>().ok());
    let day = mirror.get("date").and_then(Value::as_str) == Some(entry.id.as_str());
    match (written, at) {
        (Some(written), Some(at)) if day && !same => vec![Entry {
            id: entry.id.clone(),
            at_ms: at.ms,
            deleted: false,
            value: json!({ "text": written }),
        }],
        _ => Vec::new(),
    }
}

pub async fn differences(fs: &dyn Fs, got: &Got) -> Vec<(String, Vec<Entry>)> {
    let mut out = Vec::new();
    if !got.contains_key(TODOS) && !got.contains_key(NOTES) {
        return out;
    }
    let Ok(mirror) = read(fs).await else { return out };
    if let Some(gathered) = got.get(TODOS) {
        out.push((TODOS.to_owned(), todo_writes(&mirror, gathered)));
    }
    if let Some(gathered) = got.get(NOTES) {
        out.push((NOTES.to_owned(), note_writes(&mirror, gathered)));
    }
    out
}
