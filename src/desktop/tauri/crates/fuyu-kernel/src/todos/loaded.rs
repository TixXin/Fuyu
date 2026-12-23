use serde::Serialize;
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub use super::merge::{changed_fields, patched, without_conflicts, OutsideChanges, TodosChange};
use super::{
    calls::{self, todos_reason, CallError},
    focus,
    markdown::{self, MarkdownOptions},
    migration::FILE_NAME,
    model::{TodosData, TodosFile},
    recurrence::{self, RecurrenceConfig},
    rollover::{self, RolloverTodosRequest, RolloverTodosResult},
    stamps, store,
};
use crate::sync::clock;

pub struct Loaded {
    pub file: TodosFile,
    pub outside: OutsideChanges,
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

pub fn load_existing_file(dir: &Path) -> Option<Loaded> {
    let mut file = store::load(&dir.join(FILE_NAME)).ok()??;
    let device = clock::with(|clock, _| clock.device().to_string());
    stamps::upgrade(&mut file, &device);
    clock::observe(stamps::all(&file.data));
    Some(Loaded {
        file,
        outside: OutsideChanges::default(),
    })
}

pub(super) fn stamped(old: &TodosData, next: TodosData) -> TodosData {
    clock::with(|clock, wall| stamps::restamp(old, next, clock, wall))
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub fn change_payload(old: &TodosData, file: &TodosFile, completed: Vec<String>) -> (Vec<&'static str>, Value) {
    let fields = changed_fields(old, &file.data);
    let reason = todos_reason(old, &file.data);
    let payload = json!({
        "revision": file.revision,
        "data": file.data,
        "fields": fields,
        "reason": reason,
        "completed": completed
    });
    (fields, payload)
}

pub(super) fn commit_outside_change(loaded: &mut Loaded, next: TodosFile, completed: Vec<String>) -> Value {
    let old = std::mem::replace(&mut loaded.file, next);
    let (fields, payload) = change_payload(&old.data, &loaded.file, completed);
    loaded.outside.record(&fields, loaded.file.revision);
    payload
}

pub fn apply_loaded(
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
        let reopened = calls::reopened(&loaded.file.data, &next_data);
        if recurrence::withdraw_next_for_reopened(&mut next_data, &reopened, recurrence_cfg)
            && !conflicts.contains(&"scheduled")
            && !updated_fields.contains(&"scheduled")
        {
            updated_fields.push("scheduled");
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
        let next = TodosFile {
            revision: loaded.file.revision + 1,
            data,
            ..loaded.file.clone()
        };
        store::save(&dir.join(FILE_NAME), &next)?;
        let old = std::mem::replace(&mut loaded.file, next);
        let (fields, payload) = change_payload(&old.data, &loaded.file, Vec::new());
        let lists: Vec<&str> = fields.into_iter().filter(|field| matches!(*field, "todos" | "scheduled")).collect();
        loaded.outside.record(&lists, loaded.file.revision);
        saved = Some(payload);
    }
    let data = (!conflicts.is_empty() || !updated_fields.is_empty()).then(|| loaded.file.data.clone());
    Ok((
        AppliedTodosChange {
            revision: loaded.file.revision,
            conflicts,
            updated_fields,
            data,
        },
        saved,
    ))
}

pub(super) fn rollover_with_export_inner(
    loaded: &mut Loaded,
    dir: &Path,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    md_opts: &MarkdownOptions,
    save_dir: Option<&str>,
    now_ms: u64,
) -> Result<(RolloverTodosResult, Option<Value>), String> {
    let Some(mut plan) = rollover::plan_rollover(&loaded.file.data, req, recurrence_cfg, now_ms)? else {
        return Ok((
            RolloverTodosResult {
                rolled_over: false,
                revision: loaded.file.revision,
                data: loaded.file.data.clone(),
                archived_date: None,
                archived_todos: Vec::new(),
                archived_daily_note: String::new(),
                promoted_due: Vec::new(),
            },
            None,
        ));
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
    let next = TodosFile {
        revision: loaded.file.revision + 1,
        data,
        ..loaded.file.clone()
    };
    store::save(&dir.join(FILE_NAME), &next)?;
    let payload = commit_outside_change(loaded, next, Vec::new());
    Ok((
        RolloverTodosResult {
            rolled_over: true,
            revision: loaded.file.revision,
            data: loaded.file.data.clone(),
            archived_date: plan.archived_date,
            archived_todos: plan.archived_todos,
            archived_daily_note: plan.archived_daily_note,
            promoted_due: plan.promoted_due,
        },
        Some(payload),
    ))
}

#[expect(
    clippy::too_many_arguments,
    reason = "Rollover helper preserves the direct loaded-file entry point used by existing tests."
)]
pub fn rollover_with_export_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    md_opts: &MarkdownOptions,
    save_dir: Option<&str>,
    now_ms: u64,
    _announce_change: bool,
    _caller: Option<&str>,
) -> Result<RolloverTodosResult, String> {
    rollover_with_export_inner(loaded, dir, req, recurrence_cfg, md_opts, save_dir, now_ms)
        .map(|(result, _)| result)
}

pub fn rollover_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
    announce: bool,
    caller: Option<&str>,
) -> Result<RolloverTodosResult, String> {
    rollover_with_export_loaded(
        loaded,
        dir,
        req,
        recurrence_cfg,
        &MarkdownOptions::default(),
        None,
        now_ms,
        announce,
        caller,
    )
}

pub(super) fn complete_todo_inner(
    loaded: &mut Loaded,
    dir: &Path,
    todo_id: &str,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
) -> Result<Option<(TodosData, TodosData, Value)>, String> {
    let Some(mut next_data) = focus::complete_todo(&loaded.file.data, todo_id) else {
        return Ok(None);
    };
    recurrence::spawn_next_for_completed(&mut next_data, &[todo_id.to_string()], recurrence_cfg, now_ms);
    let data = stamped(&loaded.file.data, next_data);
    let old_data = loaded.file.data.clone();
    let next = TodosFile {
        revision: loaded.file.revision + 1,
        data,
        ..loaded.file.clone()
    };
    store::save(&dir.join(FILE_NAME), &next)?;
    let new_data = next.data.clone();
    let payload = commit_outside_change(loaded, next, vec![todo_id.to_string()]);
    Ok(Some((old_data, new_data, payload)))
}

pub fn complete_todo_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    todo_id: &str,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
    _announce_change: bool,
) -> Result<Option<(TodosData, TodosData)>, String> {
    complete_todo_inner(loaded, dir, todo_id, recurrence_cfg, now_ms)
        .map(|done| done.map(|(old_data, new_data, _)| (old_data, new_data)))
}

pub(super) fn call_on_loaded_inner(
    loaded: &mut Loaded,
    dir: &Path,
    method: &str,
    params: &Value,
    recurrence_cfg: &RecurrenceConfig,
    now: u64,
) -> Result<(Value, Option<Value>), CallError> {
    let id = if method == "todos.add" {
        calls::new_todo_id().map_err(|error| (500, error))?
    } else {
        String::new()
    };
    let outcome = calls::run(method, params, &loaded.file.data, &id, now)?;
    let Some(mut next_data) = outcome.next else {
        return Ok((outcome.result, None));
    };
    let completed = calls::newly_completed(&loaded.file.data, &next_data);
    if !completed.is_empty() {
        recurrence::spawn_next_for_completed(&mut next_data, &completed, recurrence_cfg, now);
    }
    let reopened = calls::reopened(&loaded.file.data, &next_data);
    recurrence::withdraw_next_for_reopened(&mut next_data, &reopened, recurrence_cfg);
    let data = stamped(&loaded.file.data, next_data);
    if data == loaded.file.data {
        return Ok((outcome.result, None));
    }
    let next = TodosFile {
        revision: loaded.file.revision + 1,
        data,
        ..loaded.file.clone()
    };
    store::save(&dir.join(FILE_NAME), &next).map_err(|error| (500, error))?;
    let payload = commit_outside_change(loaded, next, Vec::new());
    Ok((outcome.result, Some(payload)))
}

pub fn call_on_loaded(
    loaded: &mut Loaded,
    dir: &Path,
    method: &str,
    params: &Value,
    recurrence_cfg: &RecurrenceConfig,
    now: u64,
    _announce: bool,
) -> Result<(Value, bool), CallError> {
    call_on_loaded_inner(loaded, dir, method, params, recurrence_cfg, now)
        .map(|(value, payload)| (value, payload.is_some()))
}
