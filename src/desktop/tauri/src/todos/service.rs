use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, EventTarget, Manager};

pub(crate) use super::merge::{changed_fields, patched, without_conflicts, OutsideChanges};
pub use super::merge::TodosChange;
use super::{
    calls::{self, todos_reason, CallError},
    focus::{self, FocusEvent},
    markdown::{self, MarkdownOptions},
    migration::{self, LocalTodoKeys, TodosSnapshot, FILE_NAME},
    model::{is_date, ScheduledTodo, TodoItem, TodosData, TodosFile},
    prefs::TodoPrefs,
    recurrence::{self, HolidayMark, RecurrenceConfig},
    rollover::{self, RolloverTodosRequest, RolloverTodosResult},
    stamps,
    store::{self, LoadError},
    worker::{self, TODO_PREFS_KEY},
};
use crate::{
    desktop_widgets::geometry::is_desktop_widgets_label,
    island,
    kernel::{self, events::Target},
    side_dock::geometry::SideDockEdge,
    sync::clock,
};

const CHANGED_EVENT: &str = "todos-changed";
const FOCUS_HOST_EVENT: &str = "todos.focus";

type Announce = Box<dyn Fn(Value, Option<&str>) + Send + Sync>;

static ANNOUNCE: OnceLock<Announce> = OnceLock::new();

pub(crate) struct Loaded {
    pub(crate) file: TodosFile,
    pub(crate) outside: OutsideChanges,
}

enum Source {
    Pending,
    File { loaded: Box<Loaded>, page_checked: bool, mutated: bool },
    Local,
}

struct TodosHost {
    dir: PathBuf,
    legacy_save_dir: Option<String>,
    default_save_dir: Option<String>,
    app_version: String,
    source: Mutex<Source>,
    recurrence: Mutex<RecurrenceConfig>,
    decided: Condvar,
}

static HOST: OnceLock<TodosHost> = OnceLock::new();

pub(crate) fn load_existing_file(dir: &Path) -> Option<Loaded> {
    let mut file = store::load(&dir.join(FILE_NAME)).ok()??;
    let device = clock::with(|clock, _| clock.device().to_string());
    stamps::upgrade(&mut file, &device);
    clock::observe(stamps::all(&file.data));
    Some(Loaded {
        file,
        outside: OutsideChanges::default(),
    })
}

pub(crate) fn init(app: &AppHandle) -> Result<(), String> {
    let dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let app_data = app.path().app_data_dir().ok();
    let legacy_save_dir = crate::system::todo_export::legacy_default_directory()
        .ok()
        .map(|path| path.to_string_lossy().to_string());
    let default_save_dir = app_data
        .as_deref()
        .and_then(|data| crate::system::todo_export::default_directory_for(&dir, data).ok())
        .map(|path| path.to_string_lossy().to_string());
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
    HOST.get_or_init(|| {
        let initial = match load_existing_file(&dir) {
            Some(loaded) => Source::File {
                loaded: Box::new(loaded),
                page_checked: false,
                mutated: false,
            },
            None => Source::Pending,
        };
        TodosHost {
            dir,
            legacy_save_dir,
            default_save_dir,
            app_version: app.package_info().version.to_string(),
            source: Mutex::new(initial),
            recurrence: Mutex::new(RecurrenceConfig::default()),
            decided: Condvar::new(),
        }
    });
    Ok(())
}

pub(crate) fn paths() -> Option<(PathBuf, Option<String>, Option<String>)> {
    let host = HOST.get()?;
    Some((host.dir.clone(), host.legacy_save_dir.clone(), host.default_save_dir.clone()))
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
    drop(cfg);
    worker::wake();
    Ok(())
}

pub(crate) fn set_holiday_marks_from_host(marks: HashMap<String, HolidayMark>) -> Result<(), String> {
    let host = host()?;
    let cleaned: HashMap<String, HolidayMark> = marks.into_iter().filter(|(date, _)| is_date(date)).collect();
    let mut cfg = lock(&host.recurrence);
    cfg.marks = cleaned;
    drop(cfg);
    worker::wake();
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
    matches!(*source, Source::File { .. })
}

pub(crate) fn migrate(keys: LocalTodoKeys, normalized: TodosData) -> Result<TodosSnapshot, String> {
    let host = host()?;
    let mut source = lock(&host.source);
    if let Source::File { loaded, page_checked, mutated } = &mut *source {
        if *page_checked || *mutated {
            *page_checked = true;
            return Ok(snapshot(&loaded.file, None));
        }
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
            *source = Source::File {
                loaded: Box::new(Loaded { file, outside: OutsideChanges::default() }),
                page_checked: true,
                mutated: false,
            };
            answer
        }
        Err(error) => {
            *source = Source::Local;
            Err(error)
        }
    };
    host.decided.notify_all();
    drop(source);
    worker::wake();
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
        Source::File { loaded, .. } => Ok(snapshot(&loaded.file, None)),
        Source::Pending => Err("The todos are not loaded yet.".into()),
        Source::Local => Err("The todos are kept by the island window (todos.json could not be used).".into()),
    }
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
    let (result, saved, old_data, new_data) = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Err("The todos are not kept in todos.json right now.".into());
        };
        let old = loaded.file.data.clone();
        let (result, saved) = apply_loaded(loaded, &host.dir, change, &recurrence_cfg, now_ms())?;
        let new = if saved.is_some() {
            *mutated = true;
            Some(loaded.file.data.clone())
        } else {
            None
        };
        (result, saved, old, new)
    };
    if let Some(payload) = saved {
        announce(payload, Some(caller));
        if let Some(new_data) = &new_data {
            emit_focus_events(&old_data, new_data);
        }
        crate::sync::notify_local_change();
        worker::wake();
    }
    Ok(result)
}

#[expect(clippy::too_many_arguments, reason = "Rollover helper takes file state, request, recurrence config, markdown export options, and caller.")]
pub(crate) fn rollover_with_export_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    md_opts: &MarkdownOptions,
    save_dir: Option<&str>,
    now_ms: u64,
    announce_change: bool,
    caller: Option<&str>,
) -> Result<RolloverTodosResult, String> {
    let Some(mut plan) = rollover::plan_rollover(&loaded.file.data, req, recurrence_cfg, now_ms)? else {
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
    if let (Some(archived_date), Some(directory)) = (plan.archived_date.as_deref(), save_dir) {
        let content = markdown::format_todo_document_as_markdown(
            &plan.archived_todos,
            &plan.archived_daily_note,
            md_opts,
            now_ms as i64,
        );
        match markdown::export_markdown_file(directory, archived_date, &content) {
            Ok(file_path) => {
                if let Some(entry) = plan.next.archives.iter_mut().find(|archive| archive.date == archived_date) {
                    entry.saved_to_disk = true;
                    entry.file_path = Some(file_path);
                }
            }
            Err(error) => eprintln!("failed to auto-export todo markdown for {archived_date}: {error}"),
        }
    }
    let data = stamped(&loaded.file.data, plan.next);
    let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
    store::save(&dir.join(FILE_NAME), &next)?;
    if announce_change {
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

#[cfg(test)]
pub(crate) fn rollover_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
    announce: bool,
    caller: Option<&str>,
) -> Result<RolloverTodosResult, String> {
    rollover_with_export_loaded(loaded, dir, req, recurrence_cfg, &MarkdownOptions::default(), None, now_ms, announce, caller)
}

pub(crate) fn rollover(req: &RolloverTodosRequest, caller: &str) -> Result<RolloverTodosResult, String> {
    let host = host()?;
    let recurrence_cfg = recurrence_config(host);
    let (result, old_data) = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Err("The todos are not kept in todos.json right now.".into());
        };
        let old = loaded.file.data.clone();
        let result = rollover_with_export_loaded(
            loaded,
            &host.dir,
            req,
            &recurrence_cfg,
            &MarkdownOptions::default(),
            None,
            now_ms(),
            true,
            Some(caller),
        )?;
        if result.rolled_over {
            *mutated = true;
        }
        (result, old)
    };
    if result.rolled_over {
        emit_focus_events(&old_data, &result.data);
        crate::sync::notify_local_change();
        worker::wake();
    }
    Ok(result)
}

pub(crate) fn run_background_rollover(
    target_date: &str,
    carry_over: bool,
    prefs: &TodoPrefs,
    save_dir: Option<&str>,
    now_ms: u64,
) -> Result<Option<Vec<ScheduledTodo>>, String> {
    let host = host()?;
    let recurrence_cfg = recurrence_config(host);
    let md_opts = MarkdownOptions::from_prefs(prefs);
    let (result, old_data) = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Ok(None);
        };
        if is_date(&loaded.file.data.date) && loaded.file.data.date.as_str() >= target_date {
            return Ok(None);
        }
        let req = RolloverTodosRequest {
            expected_date: loaded.file.data.date.clone(),
            target_date: target_date.to_string(),
            carry_over_incomplete: carry_over,
            note_template: prefs.note_template.clone(),
            archive_retention_days: prefs.archive_retention_days,
            holiday_aware: Some(prefs.recurrence_holiday_aware),
            left_behind_scheduled: Vec::new(),
        };
        let old = loaded.file.data.clone();
        let result = rollover_with_export_loaded(loaded, &host.dir, &req, &recurrence_cfg, &md_opts, save_dir, now_ms, true, None)?;
        if result.rolled_over {
            *mutated = true;
        }
        (result, old)
    };
    if !result.rolled_over {
        return Ok(None);
    }
    emit_focus_events(&old_data, &result.data);
    crate::sync::notify_local_change();
    Ok(Some(result.promoted_due))
}

pub(crate) fn promote_due_scheduled(live_date: &str) -> Result<Vec<ScheduledTodo>, String> {
    let host = host()?;
    let due = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Ok(Vec::new());
        };
        let Some((next_data, due)) = rollover::plan_due_promotion(&loaded.file.data, live_date) else {
            return Ok(Vec::new());
        };
        let data = stamped(&loaded.file.data, next_data);
        let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
        store::save(&host.dir.join(FILE_NAME), &next)?;
        *mutated = true;
        announce_outside_change(loaded, next, Vec::new(), None);
        due
    };
    crate::sync::notify_local_change();
    Ok(due)
}

pub(crate) fn snapshot_for_reminders() -> Option<(String, Vec<TodoItem>)> {
    let host = HOST.get()?;
    let source = lock(&host.source);
    let Source::File { loaded, .. } = &*source else {
        return None;
    };
    Some((loaded.file.data.date.clone(), loaded.file.data.todos.clone()))
}

pub(crate) fn complete_todo_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    todo_id: &str,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
    announce_change: bool,
) -> Result<Option<(TodosData, TodosData)>, String> {
    let Some(mut next_data) = focus::complete_todo(&loaded.file.data, todo_id) else {
        return Ok(None);
    };
    recurrence::spawn_next_for_completed(&mut next_data, &[todo_id.to_string()], recurrence_cfg, now_ms);
    let data = stamped(&loaded.file.data, next_data);
    let old_data = loaded.file.data.clone();
    let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
    store::save(&dir.join(FILE_NAME), &next)?;
    let new_data = next.data.clone();
    if announce_change {
        announce_outside_change(loaded, next, vec![todo_id.to_string()], None);
    } else {
        let old = std::mem::replace(&mut loaded.file, next);
        let fields = changed_fields(&old.data, &loaded.file.data);
        loaded.outside.record(&fields, loaded.file.revision);
    }
    Ok(Some((old_data, new_data)))
}

pub(crate) fn complete_todo(todo_id: &str) -> Result<bool, String> {
    let host = host()?;
    let recurrence_cfg = recurrence_config(host);
    let completed = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Ok(false);
        };
        let done = complete_todo_loaded(loaded, &host.dir, todo_id, &recurrence_cfg, now_ms(), true)?;
        if done.is_some() {
            *mutated = true;
        }
        done
    };
    let Some((old_data, new_data)) = completed else {
        return Ok(false);
    };
    emit_focus_events(&old_data, &new_data);
    crate::sync::notify_local_change();
    worker::wake();
    Ok(true)
}

pub(crate) fn credit_focus(todo_id: &str, minutes: u64, due_only: bool) -> Result<bool, String> {
    let host = host()?;
    let credited = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Ok(false);
        };
        let Some(next_data) = focus::credit_focus(&loaded.file.data, todo_id, minutes, due_only, now_ms()) else {
            return Ok(false);
        };
        let data = stamped(&loaded.file.data, next_data);
        if data == loaded.file.data {
            return Ok(false);
        }
        let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
        store::save(&host.dir.join(FILE_NAME), &next)?;
        *mutated = true;
        announce_outside_change(loaded, next, Vec::new(), None);
        true
    };
    if credited {
        crate::sync::notify_local_change();
    }
    Ok(credited)
}

pub(crate) fn call(method: &str, params: &Value) -> Option<Result<Value, CallError>> {
    if !calls::is_todo_call(method) {
        return None;
    }
    let host = host().ok()?;
    let recurrence_cfg = recurrence_config(host);
    let (result, old_data, new_data) = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else { return None };
        let old = loaded.file.data.clone();
        let result = call_on_loaded(loaded, &host.dir, method, params, &recurrence_cfg, now_ms(), true);
        let new = if result.as_ref().is_ok_and(|(_, saved)| *saved) {
            *mutated = true;
            Some(loaded.file.data.clone())
        } else {
            None
        };
        (result, old, new)
    };
    if let Some(new_data) = &new_data {
        emit_focus_events(&old_data, new_data);
        crate::sync::notify_local_change();
        worker::wake();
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
        Source::File { loaded, .. } => Some((loaded.file.revision, loaded.file.data.clone())),
        _ => None,
    }
}

pub(crate) fn replace_from_sync(revision: u64, data: TodosData) -> Result<(), String> {
    let host = host()?;
    let (old_data, new_data) = {
        let mut source = lock(&host.source);
        let Source::File { loaded, mutated, .. } = &mut *source else {
            return Err("The todos are not kept in todos.json right now.".into());
        };
        if loaded.file.revision != revision {
            return Err("The todos changed while syncing; trying again later.".into());
        }
        if data == loaded.file.data {
            return Ok(());
        }
        let old = loaded.file.data.clone();
        clock::observe(stamps::all(&data));
        let next = TodosFile { revision: loaded.file.revision + 1, data, ..loaded.file.clone() };
        store::save(&host.dir.join(FILE_NAME), &next)?;
        *mutated = true;
        let new = next.data.clone();
        announce_outside_change(loaded, next, Vec::new(), None);
        (old, new)
    };
    emit_focus_events(&old_data, &new_data);
    worker::wake();
    Ok(())
}

fn emit_focus_events(old: &TodosData, new: &TodosData) {
    let events = focus::detect_focus_events(old, new);
    if events.is_empty() {
        return;
    }
    let prefs = TodoPrefs::from_raw(kernel::settings().text(TODO_PREFS_KEY));
    for event in events {
        match event {
            FocusEvent::Start { todo_id } => {
                if prefs.focus_timer_enabled {
                    kernel::send(
                        Target::PluginHost,
                        FOCUS_HOST_EVENT,
                        json!({ "action": "start", "todoId": todo_id, "minutes": prefs.focus_timer_minutes }),
                    );
                }
            }
            FocusEvent::Stop { todo_id, reason } => {
                kernel::send(
                    Target::PluginHost,
                    FOCUS_HOST_EVENT,
                    json!({ "action": "stop", "todoId": todo_id, "reason": reason }),
                );
            }
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}
