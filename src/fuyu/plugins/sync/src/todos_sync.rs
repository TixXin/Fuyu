use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::{
    categories::{bare, doc_tombstones, ordered_ids, stamped, tombstone_list, zero_stamp},
    clock::{Hlc, Tombstone},
    config::LOCAL_MIRROR_DIR,
    layout::{Doc, Note},
};

const ARCHIVE_PREFIX: &str = "archive:";
const TODAY: &str = "today";
const SCHEDULED: &str = "scheduled";
const ARCHIVE: &str = "archive";
const NOTE: &str = "note";

pub fn todos_mirror_path() -> String {
    format!("{LOCAL_MIRROR_DIR}/todos.json")
}

fn stamp_of(value: &Value, field: &str) -> Option<Hlc> {
    value
        .get(field)
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok())
}

fn array_of<'a>(value: &'a Value, field: &str) -> &'a [Value] {
    value
        .get(field)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn text_of<'a>(value: &'a Value, field: &str) -> &'a str {
    value
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn put_todo_items(doc: &mut Doc, items: &[Value], place: Value, device: &str) {
    for item in items {
        let id = text_of(item, "id");
        if id.is_empty() || id.starts_with(ARCHIVE_PREFIX) {
            continue;
        }
        let updated_at = stamp_of(item, "updatedAt").unwrap_or_else(|| zero_stamp(device));
        doc.put(id, json!({ "place": place, "item": bare(item) }), updated_at);
    }
}

fn put_daily_note(
    doc: &mut Doc,
    date: &str,
    text: &str,
    updated_at: Option<Hlc>,
    device: &str,
) {
    if date.is_empty() || (text.is_empty() && updated_at.is_none()) || doc.notes.contains_key(date)
    {
        return;
    }
    doc.notes.insert(
        date.into(),
        Note {
            text: text.into(),
            updated_at: updated_at.unwrap_or_else(|| zero_stamp(device)),
        },
    );
}

pub fn todos_to_doc(data: &Value, device: &str) -> Doc {
    let raw_tombstones = data.get("tombstones").cloned().unwrap_or(Value::Null);
    let tombstones = serde_json::from_value::<Vec<Tombstone>>(raw_tombstones).unwrap_or_default();
    let mut doc = Doc {
        tombstones: doc_tombstones(&tombstones),
        ..Doc::default()
    };
    put_todo_items(&mut doc, array_of(data, "todos"), json!(TODAY), device);
    put_todo_items(
        &mut doc,
        array_of(data, "scheduled"),
        json!(SCHEDULED),
        device,
    );
    put_todo_items(&mut doc, array_of(data, "notes"), json!(NOTE), device);
    put_daily_note(
        &mut doc,
        text_of(data, "date"),
        text_of(data, "dailyNote"),
        stamp_of(data, "dailyNoteUpdatedAt"),
        device,
    );
    for archive in array_of(data, "archives") {
        let date = text_of(archive, "date");
        if date.is_empty() {
            continue;
        }
        put_todo_items(
            &mut doc,
            array_of(archive, "todos"),
            json!({ ARCHIVE: date }),
            device,
        );
        let updated_at = stamp_of(archive, "updatedAt");
        put_daily_note(
            &mut doc,
            date,
            text_of(archive, "dailyNote"),
            updated_at.clone(),
            device,
        );
        let meta = json!({
            "date": date,
            "savedAt": archive.get("savedAt").cloned().unwrap_or(json!(0))
        });
        doc.put(
            format!("{ARCHIVE_PREFIX}{date}"),
            meta,
            updated_at.unwrap_or_else(|| zero_stamp(device)),
        );
    }
    doc.tombstones
        .retain(|id, deleted_at| doc.entries.get(id).is_none_or(|entry| *deleted_at > entry.updated_at));
    doc.entries
        .retain(|id, entry| doc.tombstones.get(id).is_none_or(|deleted_at| *deleted_at <= entry.updated_at));
    doc
}

fn is_valid_todo_item(item: &Value) -> bool {
    let title = text_of(item, "title");
    !text_of(item, "id").is_empty() && !title.trim().is_empty() && title.trim() == title
}

#[derive(Default)]
struct PlacedTodos {
    today: Vec<Value>,
    scheduled: Vec<Value>,
    notes: Vec<Value>,
    archived: BTreeMap<String, Vec<Value>>,
}

fn place_todos(merged: &Doc) -> PlacedTodos {
    let mut placed = PlacedTodos::default();
    for (id, entry) in &merged.entries {
        if id.starts_with(ARCHIVE_PREFIX) {
            continue;
        }
        let item = stamped(
            entry.value.get("item").unwrap_or(&Value::Null),
            &entry.updated_at,
        );
        if matches!(entry.value.get("place"), Some(Value::String(place)) if place == NOTE) {
            if !text_of(&item, "id").trim().is_empty() {
                placed.notes.push(item);
            }
            continue;
        }
        if !is_valid_todo_item(&item) {
            continue;
        }
        match entry.value.get("place") {
            Some(Value::String(place)) if place == SCHEDULED => placed.scheduled.push(item),
            Some(Value::Object(place)) => match place.get(ARCHIVE).and_then(Value::as_str) {
                Some(date) => placed.archived.entry(date.into()).or_default().push(item),
                None => placed.today.push(item),
            },
            _ => placed.today.push(item),
        }
    }
    placed
}

fn todos_in_order(local: &[Value], items: Vec<Value>) -> Vec<Value> {
    let local_id_set: BTreeSet<&str> = local.iter().map(|item| text_of(item, "id")).collect();
    let ids: Vec<String> = items
        .iter()
        .map(|item| text_of(item, "id").to_owned())
        .collect();
    let present: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut by_id: BTreeMap<&str, Value> = present.iter().copied().zip(items).collect();
    let local_ids = local.iter().map(|item| text_of(item, "id"));
    let mut rest: Vec<Value> = Vec::new();
    let mut ordered: Vec<Value> = Vec::new();
    for id in ordered_ids(local_ids, &present) {
        if let Some(item) = by_id.remove(id) {
            if local_id_set.contains(id) {
                ordered.push(item);
            } else {
                rest.push(item);
            }
        }
    }
    rest.sort_by(|left, right| {
        let created = |item: &Value| item.get("createdAt").and_then(Value::as_f64).unwrap_or(0.0);
        created(left)
            .total_cmp(&created(right))
            .then_with(|| text_of(left, "id").cmp(text_of(right, "id")))
    });
    ordered.extend(rest);
    ordered
}

fn archive_origin_key(item: &Value) -> &str {
    let entity = text_of(item, "entityId").trim();
    if !entity.is_empty() {
        entity
    } else {
        text_of(item, "id")
    }
}

fn prefer_archive_item(existing: &Value, candidate: &Value) -> bool {
    match (stamp_of(candidate, "updatedAt"), stamp_of(existing, "updatedAt")) {
        (Some(cand), Some(kept)) if cand != kept => cand > kept,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        _ => {
            !text_of(candidate, "entityId").trim().is_empty()
                && text_of(existing, "entityId").trim().is_empty()
        }
    }
}

fn dedupe_archive_items(items: Vec<Value>) -> Vec<Value> {
    let mut by_origin: BTreeMap<String, Value> = BTreeMap::new();
    for item in items {
        let key = archive_origin_key(&item).to_owned();
        match by_origin.get(&key) {
            Some(existing) if !prefer_archive_item(existing, &item) => {}
            _ => {
                by_origin.insert(key, item);
            }
        }
    }
    by_origin.into_values().collect()
}

fn build_archives(
    local: &Value,
    merged: &Doc,
    mut archived: BTreeMap<String, Vec<Value>>,
) -> Vec<Value> {
    let mut archives: Vec<Value> = Vec::new();
    let local_archives = array_of(local, "archives");
    let mut dates: Vec<String> = local_archives
        .iter()
        .map(|archive| text_of(archive, "date").to_owned())
        .collect();
    let mut fresh: Vec<String> = merged
        .entries
        .keys()
        .filter_map(|id| id.strip_prefix(ARCHIVE_PREFIX))
        .filter(|date| !dates.iter().any(|kept| kept == date))
        .map(str::to_owned)
        .collect();
    fresh.sort_by(|left, right| right.cmp(left));
    dates.extend(fresh);
    for date in dates {
        let kept = local_archives
            .iter()
            .find(|archive| text_of(archive, "date") == date);
        let meta = merged.entries.get(&format!("{ARCHIVE_PREFIX}{date}"));
        let mut archive: Map<String, Value> = kept
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_else(|| {
                let mut fresh = Map::new();
                fresh.insert("date".into(), json!(date));
                fresh.insert("savedToDisk".into(), json!(false));
                fresh
            });
        let note = merged.notes.get(&date);
        archive.insert(
            "dailyNote".into(),
            json!(note
                .map(|note| note.text.as_str())
                .unwrap_or_else(|| kept.map_or("", |kept| text_of(kept, "dailyNote")))),
        );
        if let Some(meta) = meta {
            archive.insert(
                "savedAt".into(),
                meta.value.get("savedAt").cloned().unwrap_or(json!(0)),
            );
        } else if !archive.contains_key("savedAt") {
            archive.insert("savedAt".into(), json!(0));
        }
        let local_todos = kept.map_or(&[][..], |kept| array_of(kept, "todos"));
        let todos = todos_in_order(
            local_todos,
            dedupe_archive_items(archived.remove(&date).unwrap_or_default()),
        );
        let updated_at = match (meta.map(|m| m.updated_at.clone()), note.map(|n| &n.updated_at)) {
            (Some(a), Some(b)) => Some(a.max(b.clone())),
            (a, b) => a.or_else(|| b.cloned()),
        };
        if let Some(updated_at) =
            updated_at.or_else(|| kept.and_then(|kept| stamp_of(kept, "updatedAt")))
        {
            archive.insert("updatedAt".into(), json!(updated_at.to_string()));
        }
        archive.insert("todos".into(), Value::Array(todos));
        archives.push(Value::Object(archive));
    }
    archives
}

pub fn todos_apply(local: &Value, merged: &Doc) -> Value {
    let mut next = local.as_object().cloned().unwrap_or_default();
    let placed = place_todos(merged);
    let today = todos_in_order(array_of(local, "todos"), placed.today);
    let active = text_of(local, "activeTodoId");
    if !active.is_empty() && !today.iter().any(|item| text_of(item, "id") == active) {
        next.insert("activeTodoId".into(), Value::Null);
    }
    next.insert("todos".into(), Value::Array(today));
    next.insert(
        "scheduled".into(),
        Value::Array(todos_in_order(array_of(local, "scheduled"), placed.scheduled)),
    );
    let merged_notes = todos_in_order(array_of(local, "notes"), placed.notes);
    if !merged_notes.is_empty() || next.contains_key("notes") {
        next.insert("notes".into(), Value::Array(merged_notes));
    }
    next.insert(
        "archives".into(),
        Value::Array(build_archives(local, merged, placed.archived)),
    );
    if let Some(note) = merged.notes.get(text_of(local, "date")) {
        next.insert("dailyNote".into(), json!(note.text));
        next.insert("dailyNoteUpdatedAt".into(), json!(note.updated_at.to_string()));
    }
    let tombstones = tombstone_list(
        merged
            .tombstones
            .iter()
            .filter(|(id, _)| !id.starts_with(ARCHIVE_PREFIX)),
    );
    next.insert(
        "tombstones".into(),
        serde_json::to_value(tombstones).unwrap_or(Value::Array(Vec::new())),
    );
    Value::Object(next)
}
