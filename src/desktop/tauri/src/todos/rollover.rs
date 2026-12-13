use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::HashSet;

use super::{
    calls,
    merge::merge_archives,
    model::{is_date, validate, ScheduledTodo, TodoArchive, TodoItem, TodosData},
    recurrence::{self, RecurrenceConfig},
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RolloverTodosRequest {
    pub expected_date: String,
    pub target_date: String,
    pub carry_over_incomplete: bool,
    #[serde(default)]
    pub note_template: String,
    #[serde(default)]
    pub archive_retention_days: u32,
    #[serde(default)]
    pub holiday_aware: Option<bool>,
    #[serde(default)]
    pub left_behind_scheduled: Vec<ScheduledTodo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RolloverTodosResult {
    pub rolled_over: bool,
    pub revision: u64,
    pub data: TodosData,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_date: Option<String>,
    pub archived_todos: Vec<TodoItem>,
    pub archived_daily_note: String,
    pub promoted_due: Vec<ScheduledTodo>,
}

pub(crate) struct RolloverPlan {
    pub next: TodosData,
    pub archived_date: Option<String>,
    pub archived_todos: Vec<TodoItem>,
    pub archived_daily_note: String,
    pub promoted_due: Vec<ScheduledTodo>,
}

pub(crate) fn origin_entity_id(todo: &TodoItem) -> &str {
    todo.entity_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or(&todo.id)
}

pub(crate) fn archive_snapshot_id(origin_id: &str, date: &str) -> String {
    let suffix = format!("@{date}");
    if origin_id.ends_with(&suffix) {
        origin_id.to_string()
    } else {
        format!("{origin_id}{suffix}")
    }
}

pub(crate) fn to_archive_snapshot_item(todo: &TodoItem, date: &str) -> TodoItem {
    let origin = origin_entity_id(todo).to_string();
    let mut item = todo.clone();
    item.id = archive_snapshot_id(&origin, date);
    item.entity_id = Some(origin);
    item.updated_at = None;
    item.device_id = None;
    item
}

pub(crate) fn to_archive_snapshot_items(todos: &[TodoItem], date: &str) -> Vec<TodoItem> {
    todos.iter().map(|todo| to_archive_snapshot_item(todo, date)).collect()
}

pub(crate) fn has_note_content(note: &str, template: &str) -> bool {
    let text = note.trim();
    !text.is_empty() && text != template.trim()
}

pub(crate) fn parse_ymd(date: &str) -> Option<(i32, u32, u32)> {
    if !is_date(date) {
        return None;
    }
    let year = date.get(0..4)?.parse::<i32>().ok()?;
    let month = date.get(5..7)?.parse::<u32>().ok()?;
    let day = date.get(8..10)?.parse::<u32>().ok()?;
    Some((year, month, day))
}

pub(crate) fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

pub(crate) fn add_days(date: &str, delta: i64) -> Option<String> {
    let (y, m, d) = parse_ymd(date)?;
    let shifted = days_from_civil(y, m, d) + delta;
    let (ny, nm, nd) = civil_from_days(shifted);
    Some(format!("{ny:04}-{nm:02}-{nd:02}"))
}

pub(crate) fn iso_weekday(date: &str) -> Option<u8> {
    let (y, m, d) = parse_ymd(date)?;
    let days = days_from_civil(y, m, d);
    Some(((days + 3).rem_euclid(7) + 1) as u8)
}

pub(crate) fn subtract_days(date: &str, days: u32) -> Option<String> {
    add_days(date, -i64::from(days))
}

pub(crate) fn filter_archives_by_retention(archives: Vec<TodoArchive>, today: &str, retention_days: u32) -> Vec<TodoArchive> {
    if retention_days == 0 {
        return archives;
    }
    let Some(cutoff) = subtract_days(today, retention_days) else {
        return archives;
    };
    archives.into_iter().filter(|archive| archive.date >= cutoff).collect()
}

pub(crate) fn next_carried_from(todo: &TodoItem, from_date: &str) -> Option<String> {
    if let Some(existing) = todo.carried_from.as_deref() {
        if is_date(existing) {
            return Some(existing.to_string());
        }
    }
    is_date(from_date).then(|| from_date.to_string())
}

pub(crate) fn carry_over_todo(todo: &TodoItem, from_date: &str) -> TodoItem {
    TodoItem {
        id: origin_entity_id(todo).to_string(),
        title: todo.title.clone(),
        completed: false,
        created_at: todo.created_at.clone(),
        project: todo.project.clone(),
        started_at: None,
        priority: todo.priority.clone(),
        color: todo.color.clone(),
        recurrence: todo.recurrence.clone(),
        deadline: todo.deadline.clone(),
        carried_from: next_carried_from(todo, from_date),
        subtasks: todo.subtasks.clone(),
        note: todo.note.clone(),
        focus_minutes: None,
        focused_at: None,
        entity_id: None,
        series_id: todo.series_id.clone(),
        time_of_day: todo.time_of_day.clone(),
        source: todo.source.clone(),
        external_id: todo.external_id.clone(),
        updated_at: None,
        device_id: None,
        extra: todo.extra.clone(),
    }
}

pub(crate) fn scheduled_to_todo_item(todo: &ScheduledTodo) -> TodoItem {
    TodoItem {
        id: todo.id.clone(),
        title: todo.title.clone(),
        completed: false,
        created_at: todo.created_at.clone(),
        project: todo.project.clone(),
        started_at: None,
        priority: todo.priority.clone(),
        color: todo.color.clone(),
        recurrence: todo.recurrence.clone(),
        deadline: todo.deadline.clone(),
        carried_from: todo.carried_from.clone(),
        subtasks: todo.subtasks.clone(),
        note: todo.note.clone(),
        focus_minutes: None,
        focused_at: None,
        entity_id: None,
        series_id: todo.series_id.clone(),
        time_of_day: todo.time_of_day.clone(),
        source: todo.source.clone(),
        external_id: todo.external_id.clone(),
        updated_at: None,
        device_id: None,
        extra: todo.extra.clone(),
    }
}

pub(crate) fn todo_item_to_scheduled(todo: &TodoItem, date: String) -> ScheduledTodo {
    ScheduledTodo {
        id: todo.id.clone(),
        title: todo.title.clone(),
        date,
        created_at: todo.created_at.clone(),
        project: todo.project.clone(),
        priority: todo.priority.clone(),
        color: todo.color.clone(),
        recurrence: todo.recurrence.clone(),
        deadline: todo.deadline.clone(),
        carried_from: todo.carried_from.clone(),
        subtasks: todo.subtasks.clone(),
        note: todo.note.clone(),
        series_id: todo.series_id.clone(),
        time_of_day: todo.time_of_day.clone(),
        source: todo.source.clone(),
        external_id: todo.external_id.clone(),
        updated_at: None,
        device_id: None,
        extra: todo.extra.clone(),
    }
}

pub(crate) fn plan_rollover(
    data: &TodosData,
    req: &RolloverTodosRequest,
    recurrence_cfg: &RecurrenceConfig,
    now_ms: u64,
) -> Result<Option<RolloverPlan>, String> {
    if !is_date(&req.target_date) {
        return Err(format!("Rollover targetDate \"{}\" is not YYYY-MM-DD.", req.target_date));
    }
    if data.date != req.expected_date || (is_date(&data.date) && data.date >= req.target_date) {
        return Ok(None);
    }

    let archived_todos = data.todos.clone();
    let archived_daily_note = calls::daily_note_index(&data.notes, &data.date)
        .map(|index| data.notes[index].content.as_str())
        .filter(|text| !text.trim().is_empty())
        .unwrap_or(&data.daily_note)
        .to_string();
    let should_archive = is_date(&data.date) && (!data.todos.is_empty() || has_note_content(&archived_daily_note, &req.note_template));
    let (archived_date, merged_archives) = if should_archive {
        let entry = TodoArchive {
            date: data.date.clone(),
            todos: to_archive_snapshot_items(&data.todos, &data.date),
            daily_note: archived_daily_note.clone(),
            saved_at: Number::from(now_ms),
            saved_to_disk: false,
            file_path: None,
            updated_at: None,
            extra: Default::default(),
        };
        (Some(data.date.clone()), merge_archives(&[entry], &data.archives))
    } else {
        (None, data.archives.clone())
    };
    let archives = filter_archives_by_retention(merged_archives, &req.target_date, req.archive_retention_days);

    let carried: Vec<TodoItem> = if req.carry_over_incomplete {
        data.todos.iter().filter(|todo| !todo.completed).map(|todo| carry_over_todo(todo, &data.date)).collect()
    } else {
        Vec::new()
    };

    let mut all_scheduled = data.scheduled.clone();
    if !req.carry_over_incomplete {
        if !req.left_behind_scheduled.is_empty() {
            let mut seen: HashSet<String> = all_scheduled.iter().map(|todo| todo.id.clone()).collect();
            for item in &req.left_behind_scheduled {
                if seen.insert(item.id.clone()) {
                    all_scheduled.push(item.clone());
                }
            }
        }
        let effective_cfg = match req.holiday_aware {
            Some(flag) if flag != recurrence_cfg.holiday_aware => RecurrenceConfig {
                holiday_aware: flag,
                marks: recurrence_cfg.marks.clone(),
            },
            _ => recurrence_cfg.clone(),
        };
        let spawned = recurrence::spawn_left_behind(&data.todos, &all_scheduled, &data.date, &effective_cfg, now_ms);
        all_scheduled.extend(spawned);
    }
    calls::sort_scheduled(&mut all_scheduled);

    let mut promoted_due = Vec::new();
    let mut later = Vec::new();
    for item in all_scheduled {
        if item.date <= req.target_date {
            promoted_due.push(item);
        } else {
            later.push(item);
        }
    }

    let carried_ids: HashSet<&str> = carried.iter().map(|todo| todo.id.as_str()).collect();
    let mut next_todos: Vec<TodoItem> = promoted_due
        .iter()
        .filter(|todo| !carried_ids.contains(todo.id.as_str()))
        .map(scheduled_to_todo_item)
        .collect();
    next_todos.extend(carried);

    let next = TodosData {
        date: req.target_date.clone(),
        todos: next_todos,
        scheduled: later,
        archives,
        daily_note: req.note_template.clone(),
        active_todo_id: None,
        notes: data.notes.clone(),
        daily_note_updated_at: data.daily_note_updated_at.clone(),
        tombstones: data.tombstones.clone(),
        extra: data.extra.clone(),
    };
    validate(&next)?;

    Ok(Some(RolloverPlan {
        next,
        archived_date,
        archived_todos,
        archived_daily_note,
        promoted_due,
    }))
}

pub(crate) fn plan_due_promotion(data: &TodosData, live_date: &str) -> Option<(TodosData, Vec<ScheduledTodo>)> {
    if !is_date(live_date) || data.date != live_date {
        return None;
    }
    let mut due = Vec::new();
    let mut later = Vec::new();
    for item in &data.scheduled {
        if item.date.as_str() <= live_date {
            due.push(item.clone());
        } else {
            later.push(item.clone());
        }
    }
    if due.is_empty() {
        return None;
    }
    let existing_ids: HashSet<&str> = data.todos.iter().map(|todo| todo.id.as_str()).collect();
    let mut next_todos: Vec<TodoItem> = due
        .iter()
        .filter(|todo| !existing_ids.contains(todo.id.as_str()))
        .map(scheduled_to_todo_item)
        .collect();
    next_todos.extend(data.todos.iter().cloned());
    let mut next = data.clone();
    next.todos = next_todos;
    next.scheduled = later;
    Some((next, due))
}
