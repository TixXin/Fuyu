use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_planner::{
    notes,
    todos::{self, Priority},
};
use fuyu_plugin::{Failure, api::Caller};
use serde_json::{Map, Value, json};

use crate::{
    categories::{bare, doc_tombstones, ordered_ids, stamped, tombstone_list, zero_stamp},
    clock::{Clock, Hlc, Tombstone, bury, unbury},
    config::LOCAL_MIRROR_DIR,
    layout::{Doc, Note},
    services::{Fs, Notes, Pace, Todos},
    store::{LoadProblem, read_bytes_chunked, set_aside_file, write_bytes_atomic},
};

const ARCHIVE_PREFIX: &str = "archive:";
const TODAY: &str = "today";
const SCHEDULED: &str = "scheduled";
const ARCHIVE: &str = "archive";
const NOTE: &str = "note";
const SYNC_SOURCE: &str = "sync";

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

pub enum TodosLoad {
    Ready {
        mirror: Value,
        live: Option<todos::Listing>,
    },
    NotReady,
    Error(String),
}

fn sync_id_of_live(todo: &todos::Todo) -> &str {
    if todo.source.as_deref() == Some(SYNC_SOURCE)
        && let Some(ext) = todo.external_id.as_deref().filter(|s| !s.is_empty())
    {
        return ext;
    }
    &todo.id
}

fn priority_to_str(priority: Option<Priority>) -> Option<&'static str> {
    match priority {
        Some(Priority::High) => Some("high"),
        Some(Priority::Medium) => Some("medium"),
        Some(Priority::Low) => Some("low"),
        None => None,
    }
}

fn priority_from_val(val: Option<&Value>) -> Option<Priority> {
    match val.and_then(Value::as_str) {
        Some("high") => Some(Priority::High),
        Some("medium") => Some(Priority::Medium),
        Some("low") => Some(Priority::Low),
        _ => None,
    }
}

fn live_todo_to_value(
    todo: &todos::Todo,
    sync_id: &str,
    existing: Option<&Value>,
    now_ms: u64,
    clock: &mut Clock,
) -> Value {
    let mut obj = existing
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let prev_bare = existing.map(bare);
    obj.insert("id".into(), json!(sync_id));
    obj.insert("title".into(), json!(todo.title.trim()));
    obj.insert("completed".into(), json!(todo.completed));
    obj.insert("date".into(), json!(todo.date));
    match &todo.project {
        Some(p) if !p.is_empty() => {
            obj.insert("project".into(), json!(p));
        }
        _ => {
            obj.remove("project");
        }
    }
    match priority_to_str(todo.priority) {
        Some(p) => {
            obj.insert("priority".into(), json!(p));
        }
        None => {
            obj.remove("priority");
        }
    }
    match &todo.time {
        Some(t) if !t.is_empty() => {
            obj.insert("time".into(), json!(t));
        }
        _ => {
            obj.remove("time");
        }
    }
    match &todo.deadline {
        Some(d) if !d.is_empty() => {
            obj.insert("deadline".into(), json!(d));
        }
        _ => {
            obj.remove("deadline");
        }
    }
    match &todo.note {
        Some(n) if !n.is_empty() => {
            obj.insert("note".into(), json!(n));
        }
        _ => {
            obj.remove("note");
        }
    }
    obj.insert("focusMinutes".into(), json!(todo.focus_minutes));
    if !obj.contains_key("createdAt") {
        obj.insert("createdAt".into(), json!(now_ms));
    }
    let next_val = Value::Object(obj.clone());
    let next_bare = bare(&next_val);
    if prev_bare.as_ref() != Some(&next_bare) || !obj.contains_key("updatedAt") {
        let stamp = clock.tick(now_ms);
        obj.insert("updatedAt".into(), json!(stamp.to_string()));
        obj.insert("deviceId".into(), json!(stamp.device));
    }
    Value::Object(obj)
}

pub async fn load_todos_local(
    fs: &dyn Fs,
    todos_svc: &dyn Todos,
    notes_svc: &dyn Notes,
    clock: &mut Clock,
    now_ms: u64,
    pace: &mut Pace,
) -> TodosLoad {
    let mirror_path = todos_mirror_path();
    let stored_mirror: Option<Value> = match read_bytes_chunked(fs, &mirror_path, Some(pace)).await
    {
        Ok(Some(bytes)) => {
            let stripped = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            match serde_json::from_slice(stripped) {
                Ok(val) => Some(val),
                Err(_) => {
                    set_aside_file(fs, &mirror_path, &format!("bad-{now_ms}")).await;
                    None
                }
            }
        }
        Ok(None) => None,
        Err(LoadProblem::Unreadable(why)) => return TodosLoad::Error(why),
        Err(LoadProblem::TooLarge(size)) => {
            return TodosLoad::Error(format!("{mirror_path} exceeds size limit ({size} bytes)"));
        }
        Err(LoadProblem::Damaged(why)) => return TodosLoad::Error(why),
    };

    let listing = match todos_svc
        .list(Caller::default(), todos::List::default())
        .await
    {
        Ok(listing) => listing,
        Err(failure) if failure.code == Failure::NOT_READY => return TodosLoad::NotReady,
        Err(_) => {
            return match stored_mirror {
                Some(mirror) => TodosLoad::Ready { mirror, live: None },
                None => TodosLoad::NotReady,
            };
        }
    };

    let mut base_obj = stored_mirror
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut existing_by_id: BTreeMap<String, Value> = BTreeMap::new();
    for field in ["todos", "scheduled"] {
        if let Some(arr) = base_obj.get(field).and_then(Value::as_array) {
            for item in arr {
                let id = text_of(item, "id");
                if !id.is_empty() {
                    existing_by_id.insert(id.to_owned(), item.clone());
                }
            }
        }
    }

    let mut tombstones: Vec<Tombstone> = base_obj
        .get("tombstones")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();

    let mut live_ids = BTreeSet::new();
    let mut next_today = Vec::with_capacity(listing.todos.len());
    for todo in &listing.todos {
        let sync_id = sync_id_of_live(todo).to_owned();
        if sync_id.is_empty() || todo.title.trim().is_empty() {
            continue;
        }
        unbury(&mut tombstones, &sync_id);
        let val = live_todo_to_value(
            todo,
            &sync_id,
            existing_by_id.get(&sync_id),
            now_ms,
            clock,
        );
        live_ids.insert(sync_id);
        next_today.push(val);
    }

    let mut next_scheduled = Vec::with_capacity(listing.scheduled.len());
    for todo in &listing.scheduled {
        let sync_id = sync_id_of_live(todo).to_owned();
        if sync_id.is_empty() || todo.title.trim().is_empty() {
            continue;
        }
        unbury(&mut tombstones, &sync_id);
        let val = live_todo_to_value(
            todo,
            &sync_id,
            existing_by_id.get(&sync_id),
            now_ms,
            clock,
        );
        live_ids.insert(sync_id);
        next_scheduled.push(val);
    }

    for old_id in existing_by_id.keys() {
        if !live_ids.contains(old_id) {
            bury(&mut tombstones, old_id, clock.tick(now_ms));
        }
    }

    if !listing.date.is_empty() {
        base_obj.insert("date".into(), json!(listing.date));
    }
    if let Ok(daily) = notes_svc
        .get(Caller::default(), notes::Ask { date: None })
        .await
        && !daily.date.is_empty()
    {
        base_obj.insert("date".into(), json!(daily.date));
        let prev_note = base_obj
            .get("dailyNote")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if daily.note != prev_note {
            let stamp = clock.tick(now_ms);
            base_obj.insert("dailyNote".into(), json!(daily.note));
            base_obj.insert("dailyNoteUpdatedAt".into(), json!(stamp.to_string()));
        }
    }

    base_obj.insert("todos".into(), Value::Array(next_today));
    base_obj.insert("scheduled".into(), Value::Array(next_scheduled));
    base_obj.insert(
        "tombstones".into(),
        serde_json::to_value(&tombstones).unwrap_or(Value::Array(Vec::new())),
    );

    TodosLoad::Ready {
        mirror: Value::Object(base_obj),
        live: Some(listing),
    }
}

pub async fn save_todos_local(
    fs: &dyn Fs,
    todos_svc: &dyn Todos,
    notes_svc: &dyn Notes,
    mirror: &Value,
    merged: &Doc,
    live: Option<&todos::Listing>,
    pace: &mut Pace,
) -> Result<(), String> {
    let next_mirror = todos_apply(mirror, merged);
    if let Some(listing) = live {
        apply_merged_to_live_services(todos_svc, notes_svc, listing, &next_mirror).await;
    }
    let bytes = serde_json::to_vec(&next_mirror).map_err(|e| e.to_string())?;
    write_bytes_atomic(fs, &todos_mirror_path(), &bytes, Some(pace))
        .await
        .map_err(|e| e.message)
}

async fn apply_merged_to_live_services(
    todos_svc: &dyn Todos,
    notes_svc: &dyn Notes,
    listing: &todos::Listing,
    next_mirror: &Value,
) {
    let today = listing.date.as_str();
    let mut live_by_sync_id: BTreeMap<String, &todos::Todo> = BTreeMap::new();
    for todo in listing.todos.iter().chain(&listing.scheduled) {
        live_by_sync_id.insert(sync_id_of_live(todo).to_owned(), todo);
    }

    let mut wanted: Vec<(&Value, bool)> = Vec::new();
    for item in array_of(next_mirror, "todos") {
        wanted.push((item, false));
    }
    for item in array_of(next_mirror, "scheduled") {
        wanted.push((item, true));
    }

    let mut kept_sync_ids = BTreeSet::new();
    for (item, is_scheduled) in wanted {
        let sync_id = text_of(item, "id");
        let title = text_of(item, "title").trim();
        if sync_id.is_empty() || title.is_empty() {
            continue;
        }
        kept_sync_ids.insert(sync_id.to_owned());
        let completed = item
            .get("completed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let item_date = text_of(item, "date");
        let target_date = if is_scheduled && !completed && !today.is_empty() && item_date > today {
            Some(item_date.to_owned())
        } else if !today.is_empty() {
            Some(today.to_owned())
        } else {
            None
        };
        let project = item
            .get("project")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let note = item.get("note").and_then(Value::as_str).map(str::to_owned);
        let deadline = item
            .get("deadline")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let time = item.get("time").and_then(Value::as_str).map(str::to_owned);
        let priority = priority_from_val(item.get("priority"));

        if let Some(existing) = live_by_sync_id.get(sync_id) {
            let needs_update = existing.title != title
                || existing.completed != completed
                || existing.project != project
                || existing.note != note
                || existing.deadline != deadline
                || existing.time != time
                || target_date.as_deref().is_some_and(|d| existing.date != d);
            if needs_update {
                let _ = todos_svc
                    .update(
                        Caller::default(),
                        todos::Update {
                            id: existing.id.clone(),
                            title: Some(title.to_owned()),
                            project: Some(project.unwrap_or_default()),
                            note: Some(note.unwrap_or_default()),
                            deadline: Some(deadline.unwrap_or_default()),
                            time: Some(time.unwrap_or_default()),
                            date: target_date,
                            completed: Some(completed),
                            add_focus_minutes: None,
                        },
                    )
                    .await;
            }
        } else if let Ok(added) = todos_svc
            .add(
                Caller::default(),
                todos::Add {
                    title: title.to_owned(),
                    project,
                    note,
                    deadline,
                    date: target_date,
                    time,
                    priority,
                    source: Some(SYNC_SOURCE.into()),
                    external_id: Some(sync_id.to_owned()),
                },
            )
            .await
            && completed
        {
            let _ = todos_svc
                .update(
                    Caller::default(),
                    todos::Update {
                        id: added.id,
                        completed: Some(true),
                        ..todos::Update::default()
                    },
                )
                .await;
        }
    }

    for (sync_id, live_todo) in live_by_sync_id {
        if !kept_sync_ids.contains(&sync_id) {
            let _ = todos_svc
                .remove(
                    Caller::default(),
                    todos::Id {
                        id: live_todo.id.clone(),
                    },
                )
                .await;
        }
    }

    let wanted_note = text_of(next_mirror, "dailyNote");
    if let Ok(current_daily) = notes_svc
        .get(Caller::default(), notes::Ask { date: None })
        .await
        && current_daily.note != wanted_note
    {
        let _ = notes_svc
            .set(
                Caller::default(),
                notes::Write {
                    note: Some(wanted_note.to_owned()),
                    append: None,
                },
            )
            .await;
    }
}
