use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, EventTarget, Manager};

use super::{
    calls::{self, todos_reason, CallError},
    migration::{self, LocalTodoKeys, TodosSnapshot, FILE_NAME},
    model::{is_date, keep_unknown, ScheduledTodo, TodoArchive, TodoItem, TodoNote, TodosData, TodosFile},
    recurrence::{self, HolidayMark, RecurrenceConfig},
    rollover::{self, RolloverTodosRequest, RolloverTodosResult},
    stamps,
    store::{self, LoadError},
};
use crate::{desktop_widgets::geometry::is_desktop_widgets_label, island, side_dock::geometry::SideDockEdge, sync::clock};

const CHANGED_EVENT: &str = "todos-changed";

type Announce = Box<dyn Fn(Value, Option<&str>) + Send + Sync>;

static ANNOUNCE: OnceLock<Announce> = OnceLock::new();

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct OutsideChanges {
    pub date: u64,
    pub todos: u64,
    pub scheduled: u64,
    pub archives: u64,
    pub daily_note: u64,
    pub notes: u64,
    pub active_todo_id: u64,
}

impl OutsideChanges {
    pub(crate) fn record(&mut self, fields: &[&str], revision: u64) {
        for field in fields {
            match *field {
                "date" => self.date = revision,
                "todos" => self.todos = revision,
                "scheduled" => self.scheduled = revision,
                "archives" => self.archives = revision,
                "dailyNote" => self.daily_note = revision,
                "notes" => self.notes = revision,
                "activeTodoId" => self.active_todo_id = revision,
                _ => {}
            }
        }
    }
}

pub(crate) fn changed_fields(old: &TodosData, new: &TodosData) -> Vec<&'static str> {
    [
        ("date", old.date != new.date),
        ("todos", old.todos != new.todos),
        ("scheduled", old.scheduled != new.scheduled),
        ("archives", old.archives != new.archives),
        ("dailyNote", old.daily_note != new.daily_note),
        ("notes", old.notes != new.notes),
        ("activeTodoId", old.active_todo_id != new.active_todo_id),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect()
}

pub(crate) struct Loaded {
    pub(crate) file: TodosFile,
    pub(crate) outside: OutsideChanges,
}

enum Source {
    Pending,
    File(Box<Loaded>),
    Local,
}

struct TodosHost {
    dir: PathBuf,
    app_version: String,
    source: Mutex<Source>,
    recurrence: Mutex<RecurrenceConfig>,
    decided: Condvar,
}

static HOST: OnceLock<TodosHost> = OnceLock::new();

pub(crate) fn init(app: &AppHandle) -> Result<(), String> {
    let dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let handle = app.clone();
    let _ = ANNOUNCE.set(Box::new(move |payload, caller| {
        let _ = handle.emit_filter(CHANGED_EVENT, payload, |target| match target {
            EventTarget::Window { label }
            | EventTarget::Webview { label }
            | EventTarget::WebviewWindow { label }
            | EventTarget::AnyLabel { label } => hears_todo_changes(label, caller),
            _ => false,
        });
    }));
    HOST.get_or_init(|| TodosHost {
        dir,
        app_version: app.package_info().version.to_string(),
        source: Mutex::new(Source::Pending),
        recurrence: Mutex::new(RecurrenceConfig::default()),
        decided: Condvar::new(),
    });
    Ok(())
}

pub(crate) fn hears_todo_changes(label: &str, caller: Option<&str>) -> bool {
    let todo_window = label == island::WINDOW_LABEL
        || label == SideDockEdge::Left.label()
        || label == SideDockEdge::Right.label()
        || is_desktop_widgets_label(label);
    todo_window && caller != Some(label)
}

pub(crate) fn set_holiday_marks(marks: HashMap<String, HolidayMark>, holiday_aware: bool) -> Result<(), String> {
    let host = host()?;
    let cleaned: HashMap<String, HolidayMark> = marks.into_iter().filter(|(date, _)| is_date(date)).collect();
    let mut cfg = lock(&host.recurrence);
    cfg.holiday_aware = holiday_aware;
    cfg.marks = cleaned;
    Ok(())
}

fn recurrence_config(host: &TodosHost) -> RecurrenceConfig {
    lock(&host.recurrence).clone()
}

fn host() -> Result<&'static TodosHost, String> {
    HOST.get().ok_or_else(|| "The todo store is not initialized.".to_string())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn wait_until_decided(timeout: Duration) -> bool {
    let Ok(host) = host() else { return false };
    let deadline = Instant::now() + timeout;
    let mut source = lock(&host.source);
    while matches!(*source, Source::Pending) {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        source = host.decided.wait_timeout(source, left).unwrap_or_else(PoisonError::into_inner).0;
    }
    matches!(*source, Source::File(_))
}

pub(crate) fn migrate(keys: LocalTodoKeys, normalized: TodosData) -> Result<TodosSnapshot, String> {
    let host = host()?;
    let mut source = lock(&host.source);
    if let Source::File(loaded) = &*source {
        return Ok(snapshot(&loaded.file, None));
    }
    let device = clock::with(|clock, _| clock.device().to_string());
    let mut normalized = normalized;
    stamps::fill_missing(&mut normalized, &device);
    let result = migrate_with_retry(host, &keys, normalized);
    let answer = match result {
        Ok((mut file, notice)) => {
            stamps::upgrade(&mut file, &device);
            clock::observe(stamps::all(&file.data));
            let answer = Ok(snapshot(&file, notice));
            *source = Source::File(Box::new(Loaded { file, outside: OutsideChanges::default() }));
            answer
        }
        Err(error) => {
            *source = Source::Local;
            Err(error)
        }
    };
    host.decided.notify_all();
    answer
}

fn migrate_with_retry(host: &TodosHost, keys: &LocalTodoKeys, normalized: TodosData) -> Result<(TodosFile, Option<&'static str>), String> {
    for _ in 0..3 {
        if !matches!(store::load(&host.dir.join(FILE_NAME)), Err(LoadError::Unreadable(_))) {
            break;
        }
        thread::sleep(Duration::from_millis(300));
    }
    migration::migrate(&host.dir, keys, normalized, &host.app_version)
}

fn snapshot(file: &TodosFile, notice: Option<&'static str>) -> TodosSnapshot {
    TodosSnapshot { revision: file.revision, data: file.data.clone(), notice }
}

pub(crate) fn current() -> Result<TodosSnapshot, String> {
    match &*lock(&host()?.source) {
        Source::File(loaded) => Ok(snapshot(&loaded.file, None)),
        Source::Pending => Err("The todos are not loaded yet.".into()),
        Source::Local => Err("The todos are kept by the island window (todos.json could not be used).".into()),
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodosChange {
    #[serde(default)]
    pub base_revision: Option<u64>,
    pub date: Option<String>,
    pub todos: Option<Vec<TodoItem>>,
    pub scheduled: Option<Vec<ScheduledTodo>>,
    pub archives: Option<Vec<TodoArchive>>,
    pub daily_note: Option<String>,
    pub notes: Option<Vec<TodoNote>>,
    #[serde(default, deserialize_with = "present")]
    pub active_todo_id: Option<Option<String>>,
}

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

fn merge_archive_entry(outside: &TodoArchive, incoming: &TodoArchive) -> TodoArchive {
    let mut seen = HashSet::new();
    let mut todos = Vec::with_capacity(outside.todos.len() + incoming.todos.len());
    for todo in outside.todos.iter().chain(incoming.todos.iter()) {
        if seen.insert(rollover::origin_entity_id(todo).to_string()) {
            todos.push(todo.clone());
        }
    }
    let daily_note = if outside.daily_note.trim().is_empty() && !incoming.daily_note.trim().is_empty() {
        incoming.daily_note.clone()
    } else {
        outside.daily_note.clone()
    };
    let saved_at = if incoming.saved_at.as_f64().unwrap_or(0.0) > outside.saved_at.as_f64().unwrap_or(0.0) {
        incoming.saved_at.clone()
    } else {
        outside.saved_at.clone()
    };
    let mut extra = incoming.extra.clone();
    for (key, value) in &outside.extra {
        extra.insert(key.clone(), value.clone());
    }
    TodoArchive {
        date: outside.date.clone(),
        todos,
        daily_note,
        saved_at,
        saved_to_disk: outside.saved_to_disk || incoming.saved_to_disk,
        file_path: outside.file_path.clone().or_else(|| incoming.file_path.clone()),
        updated_at: outside.updated_at.clone(),
        extra,
    }
}

pub(crate) fn merge_archives(outside: &[TodoArchive], incoming: &[TodoArchive]) -> Vec<TodoArchive> {
    let mut by_date: HashMap<String, TodoArchive> = HashMap::new();
    for archive in outside {
        by_date
            .entry(archive.date.clone())
            .and_modify(|kept| *kept = merge_archive_entry(kept, archive))
            .or_insert_with(|| archive.clone());
    }
    for archive in incoming {
        by_date
            .entry(archive.date.clone())
            .and_modify(|kept| *kept = merge_archive_entry(kept, archive))
            .or_insert_with(|| archive.clone());
    }
    let mut merged: Vec<TodoArchive> = by_date.into_values().collect();
    merged.sort_by(|a, b| b.date.cmp(&a.date));
    merged
}

pub(crate) fn without_conflicts(
    change: &TodosChange,
    outside: &OutsideChanges,
    current_archives: &[TodoArchive],
) -> (TodosChange, Vec<&'static str>) {
    let Some(base) = change.base_revision else {
        return (change.clone(), Vec::new());
    };
    let mut kept = change.clone();
    let mut conflicts = Vec::new();
    if kept.date.is_some() && outside.date > base {
        kept.date = None;
        conflicts.push("date");
    }
    if kept.todos.is_some() && outside.todos > base {
        kept.todos = None;
        conflicts.push("todos");
    }
    if kept.scheduled.is_some() && outside.scheduled > base {
        kept.scheduled = None;
        conflicts.push("scheduled");
    }
    if let Some(archives) = &change.archives {
        if outside.archives > base {
            kept.archives = Some(merge_archives(current_archives, archives));
            conflicts.push("archives");
        }
    }
    if kept.daily_note.is_some() && outside.daily_note > base {
        kept.daily_note = None;
        conflicts.push("dailyNote");
    }
    if kept.notes.is_some() && outside.notes > base {
        kept.notes = None;
        conflicts.push("notes");
    }
    if kept.active_todo_id.is_some() && outside.active_todo_id > base {
        kept.active_todo_id = None;
        conflicts.push("activeTodoId");
    }
    (kept, conflicts)
}

pub(crate) fn patched(data: &TodosData, change: &TodosChange) -> TodosData {
    let mut next = data.clone();
    if let Some(date) = &change.date {
        next.date = date.clone();
    }
    if let Some(todos) = &change.todos {
        next.todos = todos.clone();
        keep_unknown(&data.todos, &mut next.todos);
    }
    if let Some(scheduled) = &change.scheduled {
        next.scheduled = scheduled.clone();
        keep_unknown(&data.scheduled, &mut next.scheduled);
    }
    if let Some(archives) = &change.archives {
        next.archives = archives.clone();
        keep_unknown(&data.archives, &mut next.archives);
    }
    if let Some(note) = &change.daily_note {
        next.daily_note = note.clone();
    }
    if let Some(notes) = &change.notes {
        next.notes = notes.clone();
        keep_unknown(&data.notes, &mut next.notes);
    }
    if let Some(active) = &change.active_todo_id {
        next.active_todo_id = active.clone();
    }
    next
}

fn stamped(old: &TodosData, next: TodosData) -> TodosData {
    clock::with(|clock, wall| stamps::restamp(old, next, clock, wall))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedTodosChange {
    pub revision: u64,
    pub conflicts: Vec<&'static str>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updated_fields: Vec<&'static str>,
    pub data: Option<TodosData>,
}

pub(crate) fn apply_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    change: &TodosChange,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
) -> Result<(AppliedTodosChange, Option<Value>), String> {
    let (change, conflicts) = without_conflicts(change, &loaded.outside, &loaded.file.data.archives);
    let mut next_data = patched(&loaded.file.data, &change);
    let mut updated_fields = Vec::new();
    if change.todos.is_some() {
        let completed = calls::newly_completed(&loaded.file.data, &next_data);
        if !completed.is_empty() {
            let spawned = recurrence::spawn_next_for_completed(&mut next_data, &completed, recurrence_cfg, now_ms);
            if spawned.backfilled_todos && !conflicts.contains(&"todos") {
                updated_fields.push("todos");
            }
            if spawned.spawned_scheduled && !conflicts.contains(&"scheduled") {
                updated_fields.push("scheduled");
            }
        }
    }
    if change.notes.is_some() && change.daily_note.is_none() {
        if let Some(projected) = calls::project_daily_note_from_notes(
            &loaded.file.data.notes,
            &next_data.notes,
            &next_data.date,
            &next_data.daily_note,
        ) {
            next_data.daily_note = projected;
            if !conflicts.contains(&"dailyNote") && !updated_fields.contains(&"dailyNote") {
                updated_fields.push("dailyNote");
            }
        }
    } else if change.daily_note.is_some()
        && change.notes.is_none()
        && calls::sync_daily_note_into_notes(&mut next_data.notes, &next_data.date, &next_data.daily_note, now_ms)
        && !conflicts.contains(&"notes")
        && !updated_fields.contains(&"notes")
    {
        updated_fields.push("notes");
    }
    let data = stamped(&loaded.file.data, next_data);
    let mut saved = None;
    if data != loaded.file.data {
        let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
        store::save(&dir.join(FILE_NAME), &next)?;
        let old = std::mem::replace(&mut loaded.file, next);
        saved = Some(change_payload(&old.data, &loaded.file, Vec::new()).1);
    }
    let data = (!conflicts.is_empty() || !updated_fields.is_empty()).then(|| loaded.file.data.clone());
    Ok((AppliedTodosChange { revision: loaded.file.revision, conflicts, updated_fields, data }, saved))
}

pub(crate) fn apply(change: &TodosChange, caller: &str) -> Result<AppliedTodosChange, String> {
    let host = host()?;
    let recurrence_cfg = recurrence_config(host);
    let mut source = lock(&host.source);
    let Source::File(loaded) = &mut *source else {
        return Err("The todos are not kept in todos.json right now.".into());
    };
    let (result, saved) = apply_loaded(loaded, &host.dir, change, &recurrence_cfg, now_ms())?;
    if let Some(payload) = saved {
        announce(payload, Some(caller));
        crate::sync::notify_local_change();
    }
    Ok(result)
}

pub(crate) fn rollover_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
    announce: bool,
    caller: Option<&str>,
) -> Result<RolloverTodosResult, String> {
    let Some(plan) = rollover::plan_rollover(&loaded.file.data, req, recurrence_cfg, now_ms)? else {
        return Ok(RolloverTodosResult {
            rolled_over: false,
            revision: loaded.file.revision,
            data: loaded.file.data.clone(),
            archived_date: None,
            archived_todos: Vec::new(),
            archived_daily_note: String::new(),
            promoted_due: Vec::new(),
        });
    };
    let data = stamped(&loaded.file.data, plan.next);
    let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
    store::save(&dir.join(FILE_NAME), &next)?;
    if announce {
        announce_outside_change(loaded, next, Vec::new(), caller);
    } else {
        let old = std::mem::replace(&mut loaded.file, next);
        let fields = changed_fields(&old.data, &loaded.file.data);
        loaded.outside.record(&fields, loaded.file.revision);
    }
    Ok(RolloverTodosResult {
        rolled_over: true,
        revision: loaded.file.revision,
        data: loaded.file.data.clone(),
        archived_date: plan.archived_date,
        archived_todos: plan.archived_todos,
        archived_daily_note: plan.archived_daily_note,
        promoted_due: plan.promoted_due,
    })
}

pub(crate) fn rollover(req: &RolloverTodosRequest, caller: &str) -> Result<RolloverTodosResult, String> {
    let host = host()?;
    let recurrence_cfg = recurrence_config(host);
    let mut source = lock(&host.source);
    let Source::File(loaded) = &mut *source else {
        return Err("The todos are not kept in todos.json right now.".into());
    };
    let result = rollover_loaded(loaded, &host.dir, req, &recurrence_cfg, now_ms(), true, Some(caller))?;
    if result.rolled_over {
        crate::sync::notify_local_change();
    }
    Ok(result)
}

pub(crate) fn call(method: &str, params: &Value) -> Option<Result<Value, CallError>> {
    if !calls::is_todo_call(method) {
        return None;
    }
    let host = host().ok()?;
    let recurrence_cfg = recurrence_config(host);
    let mut source = lock(&host.source);
    let Source::File(loaded) = &mut *source else { return None };
    let result = call_on_loaded(loaded, &host.dir, method, params, &recurrence_cfg, now_ms(), true);
    if result.as_ref().is_ok_and(|(_, saved)| *saved) {
        crate::sync::notify_local_change();
    }
    Some(result.map(|(value, _)| value))
}

pub(crate) fn call_on_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    method: &str,
    params: &Value,
    recurrence_cfg: &RecurrenceConfig,
    now: u64,
    announce: bool,
) -> Result<(Value, bool), CallError> {
    let id = if method == "todos.add" { calls::new_todo_id().map_err(|error| (500, error))? } else { String::new() };
    let outcome = calls::run(method, params, &loaded.file.data, &id, now)?;
    let Some(mut next_data) = outcome.next else {
        return Ok((outcome.result, false));
    };
    let completed = calls::newly_completed(&loaded.file.data, &next_data);
    if !completed.is_empty() {
        recurrence::spawn_next_for_completed(&mut next_data, &completed, recurrence_cfg, now);
    }
    let data = stamped(&loaded.file.data, next_data);
    if data == loaded.file.data {
        return Ok((outcome.result, false));
    }
    let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
    store::save(&dir.join(FILE_NAME), &next).map_err(|error| (500, error))?;
    if announce {
        announce_outside_change(loaded, next, Vec::new(), None);
    } else {
        let old = std::mem::replace(&mut loaded.file, next);
        let fields = changed_fields(&old.data, &loaded.file.data);
        loaded.outside.record(&fields, loaded.file.revision);
    }
    Ok((outcome.result, true))
}

pub(crate) fn change_payload(old: &TodosData, file: &TodosFile, completed: Vec<String>) -> (Vec<&'static str>, Value) {
    let fields = changed_fields(old, &file.data);
    let reason = todos_reason(old, &file.data);
    let payload = json!({ "revision": file.revision, "data": file.data, "fields": fields, "reason": reason, "completed": completed });
    (fields, payload)
}

fn announce(payload: Value, caller: Option<&str>) {
    if let Some(announce) = ANNOUNCE.get() {
        announce(payload, caller);
    }
}

fn announce_outside_change(loaded: &mut Loaded, next: TodosFile, completed: Vec<String>, caller: Option<&str>) {
    let old = std::mem::replace(&mut loaded.file, next);
    let (fields, payload) = change_payload(&old.data, &loaded.file, completed);
    loaded.outside.record(&fields, loaded.file.revision);
    announce(payload, caller);
}

pub(crate) fn for_sync() -> Option<(u64, TodosData)> {
    match &*lock(&host().ok()?.source) {
        Source::File(loaded) => Some((loaded.file.revision, loaded.file.data.clone())),
        _ => None,
    }
}

pub(crate) fn replace_from_sync(revision: u64, data: TodosData) -> Result<(), String> {
    let host = host()?;
    let mut source = lock(&host.source);
    let Source::File(loaded) = &mut *source else {
        return Err("The todos are not kept in todos.json right now.".into());
    };
    if loaded.file.revision != revision {
        return Err("The todos changed while syncing; trying again later.".into());
    }
    if data == loaded.file.data {
        return Ok(());
    }
    clock::observe(stamps::all(&data));
    let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
    store::save(&host.dir.join(FILE_NAME), &next)?;
    announce_outside_change(loaded, next, Vec::new(), None);
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}
