use serde_json::{json, Number, Value};

use super::history;
use super::model::{is_date, latest_started, ScheduledTodo, TodoItem, TodoNote, TodosData};

const MAX_TITLE_LENGTH: usize = 500;
const MAX_PROJECT_LENGTH: usize = 20;
const MAX_NOTE_LENGTH: usize = 1000;
const MAX_FOCUS_CREDIT_MINUTES: u64 = 600;
const MAX_FOCUS_MINUTES_TOTAL: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CallOutcome {
    pub result: Value,
    pub next: Option<TodosData>,
}

pub(crate) type CallError = (u16, String);

pub(crate) fn is_todo_call(method: &str) -> bool {
    matches!(method, "todos.list" | "todos.days" | "todos.add" | "todos.update" | "todos.remove" | "note.get" | "note.set")
}

fn bad(message: impl Into<String>) -> CallError {
    (400, message.into())
}

fn title_error() -> CallError {
    bad(format!("\"title\" must be a non-empty string of at most {MAX_TITLE_LENGTH} characters."))
}

fn read_note(value: Option<&Value>) -> Result<Option<String>, CallError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(note)) if note.chars().count() <= MAX_NOTE_LENGTH => Ok((!note.trim().is_empty()).then(|| note.clone())),
        Some(_) => Err(bad(format!("\"note\" must be a string of at most {MAX_NOTE_LENGTH} characters."))),
    }
}

fn read_project(value: Option<&Value>) -> Result<Option<String>, CallError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(name)) => {
            let name: String = name.trim().chars().take(MAX_PROJECT_LENGTH).collect();
            Ok((!name.is_empty()).then_some(name))
        }
        Some(_) => Err(bad("\"project\" must be a string.")),
    }
}

pub(crate) fn focus_minutes_to_add(todo: &TodoItem, asked: u64, now: u64) -> u64 {
    let asked = asked.min(MAX_FOCUS_CREDIT_MINUTES);
    match todo.focused_at.as_ref().and_then(Number::as_u64) {
        Some(last) if last <= now => asked.min((now - last + 30_000) / 60_000),
        _ => asked,
    }
}

fn add_focus_minutes(todo: &mut TodoItem, asked: u64, now: u64) {
    let added = focus_minutes_to_add(todo, asked, now);
    if added == 0 {
        return;
    }
    let total = (u64::from(todo.focus_minutes.unwrap_or(0)) + added).min(MAX_FOCUS_MINUTES_TOTAL);
    todo.focus_minutes = u32::try_from(total).ok();
    todo.focused_at = Some(Number::from(now));
}

fn read_deadline(value: Option<&Value>) -> Result<Option<String>, CallError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(date)) if date.trim().is_empty() => Ok(None),
        Some(Value::String(date)) if is_date(date) => Ok(Some(date.clone())),
        Some(_) => Err(bad("\"deadline\" must look like YYYY-MM-DD.")),
    }
}

fn read_title(value: Option<&Value>) -> Option<String> {
    let title = value?.as_str()?.trim();
    (!title.is_empty() && title.encode_utf16().count() <= MAX_TITLE_LENGTH).then(|| title.to_string())
}

fn read_update_date(value: Option<&Value>, today: &str) -> Result<String, CallError> {
    match value {
        Some(Value::String(date)) if is_date(date) => {
            if date.as_str() < today {
                Err(bad(format!("\"date\" cannot be before the list's day ({today}).")))
            } else {
                Ok(date.clone())
            }
        }
        _ => Err(bad("\"date\" must look like YYYY-MM-DD.")),
    }
}

fn read_focus_minutes(value: Option<&Value>) -> Result<Option<u64>, CallError> {
    match value {
        None => Ok(None),
        Some(value) => value
            .as_u64()
            .filter(|minutes| (1..=MAX_FOCUS_CREDIT_MINUTES).contains(minutes))
            .map(Some)
            .ok_or_else(|| bad(format!("\"addFocusMinutes\" must be a whole number from 1 to {MAX_FOCUS_CREDIT_MINUTES}."))),
    }
}

fn scheduled_to_today(item: ScheduledTodo, completed: bool) -> TodoItem {
    TodoItem {
        id: item.id,
        title: item.title,
        completed,
        created_at: item.created_at,
        project: item.project,
        started_at: None,
        priority: item.priority,
        color: item.color,
        recurrence: item.recurrence,
        deadline: item.deadline,
        carried_from: item.carried_from,
        subtasks: item.subtasks,
        note: item.note,
        focus_minutes: None,
        focused_at: None,
        entity_id: None,
        series_id: item.series_id,
        time_of_day: item.time_of_day,
        updated_at: item.updated_at,
        device_id: item.device_id,
        extra: item.extra,
    }
}

fn today_to_scheduled(item: TodoItem, date: String) -> ScheduledTodo {
    ScheduledTodo {
        id: item.id,
        title: item.title,
        date,
        created_at: item.created_at,
        project: item.project,
        priority: item.priority,
        color: item.color,
        recurrence: item.recurrence,
        deadline: item.deadline,
        carried_from: item.carried_from,
        subtasks: item.subtasks,
        note: item.note,
        series_id: item.series_id,
        time_of_day: item.time_of_day,
        updated_at: item.updated_at,
        device_id: item.device_id,
        extra: item.extra,
    }
}

pub(crate) fn run(method: &str, params: &Value, data: &TodosData, id: &str, now: u64) -> Result<CallOutcome, CallError> {
    let input = params.as_object().cloned().unwrap_or_default();
    let unchanged = |result: Value| Ok(CallOutcome { result, next: None });
    let changed = |result: Value, next: TodosData| Ok(CallOutcome { result, next: Some(next) });
    let target_id = input.get("id").and_then(Value::as_str);

    match method {
        "todos.list" if input.contains_key("date") => match history::list(&input, data)? {
            Some(day) => unchanged(day),
            None => run("todos.list", &Value::Null, data, id, now),
        },
        "todos.days" => unchanged(history::days(&input, data)?),
        "todos.list" => unchanged(json!({
            "date": data.date,
            "todos": data.todos,
            "scheduled": data.scheduled,
            "activeTodoId": data.active_todo_id,
        })),
        "todos.add" => {
            let title = read_title(input.get("title")).ok_or_else(title_error)?;
            let project = read_project(input.get("project"))?;
            let note = read_note(input.get("note"))?;
            let deadline = read_deadline(input.get("deadline"))?;
            let date = match input.get("date") {
                None => None,
                Some(Value::String(date)) if is_date(date) => Some(date.clone()),
                Some(_) => return Err(bad("\"date\" must look like YYYY-MM-DD.")),
            };
            let mut next = data.clone();
            match date {
                Some(date) if date < data.date => Err(bad(format!("\"date\" cannot be before the list's day ({}).", data.date))),
                Some(date) if date > data.date => {
                    let todo = ScheduledTodo {
                        id: id.to_string(),
                        title,
                        date,
                        created_at: Number::from(now),
                        project,
                        priority: None,
                        color: None,
                        recurrence: None,
                        deadline,
                        carried_from: None,
                        subtasks: Vec::new(),
                        note,
                        series_id: None,
                        time_of_day: None,
                        updated_at: None,
                        device_id: None,
                        extra: Default::default(),
                    };
                    next.scheduled.push(todo.clone());
                    sort_scheduled(&mut next.scheduled);
                    changed(json!(todo), next)
                }
                _ => {
                    let todo = TodoItem {
                        id: id.to_string(),
                        title,
                        completed: false,
                        created_at: Number::from(now),
                        project,
                        started_at: None,
                        priority: None,
                        color: None,
                        recurrence: None,
                        deadline,
                        carried_from: None,
                        subtasks: Vec::new(),
                        note,
                        focus_minutes: None,
                        focused_at: None,
                        entity_id: None,
                        series_id: None,
                        time_of_day: None,
                        updated_at: None,
                        device_id: None,
                        extra: Default::default(),
                    };
                    next.todos.insert(0, todo.clone());
                    changed(json!(todo), next)
                }
            }
        }
        "todos.update" => {
            let target = target_id.ok_or((404, "Todo not found.".to_string()))?;
            if let Some(index) = data.todos.iter().position(|todo| todo.id == target) {
                let mut todo = data.todos[index].clone();
                if input.contains_key("title") {
                    todo.title = read_title(input.get("title")).ok_or_else(title_error)?;
                }
                if input.contains_key("deadline") {
                    todo.deadline = read_deadline(input.get("deadline"))?;
                }
                match input.get("completed") {
                    None => {}
                    Some(Value::Bool(completed)) => {
                        todo.completed = *completed;
                        if todo.completed {
                            todo.started_at = None;
                        }
                    }
                    Some(_) => return Err(bad("\"completed\" must be true or false.")),
                }
                let focus_minutes = read_focus_minutes(input.get("addFocusMinutes"))?;
                let target_date = if input.contains_key("date") {
                    Some(read_update_date(input.get("date"), &data.date)?)
                } else {
                    None
                };
                if let Some(date) = target_date.filter(|date| date.as_str() > data.date.as_str()) {
                    if todo.completed {
                        return Err(bad("Completed todos cannot be moved to a later date."));
                    }
                    if focus_minutes.is_some() {
                        return Err(bad("\"addFocusMinutes\" is only supported for today's todos."));
                    }
                    let moved = today_to_scheduled(todo, date);
                    let mut next = data.clone();
                    next.todos.remove(index);
                    if next.active_todo_id.as_deref() == Some(moved.id.as_str()) {
                        next.active_todo_id = latest_started(&next.todos);
                    }
                    next.scheduled.push(moved.clone());
                    sort_scheduled(&mut next.scheduled);
                    return changed(json!(moved), next);
                }
                if let Some(minutes) = focus_minutes {
                    add_focus_minutes(&mut todo, minutes, now);
                }
                let mut next = data.clone();
                next.todos[index] = todo.clone();
                if todo.completed && next.active_todo_id.as_deref() == Some(todo.id.as_str()) {
                    next.active_todo_id = latest_started(&next.todos);
                }
                changed(json!(todo), next)
            } else if let Some(index) = data.scheduled.iter().position(|todo| todo.id == target) {
                let mut item = data.scheduled[index].clone();
                if input.contains_key("title") {
                    item.title = read_title(input.get("title")).ok_or_else(title_error)?;
                }
                if input.contains_key("deadline") {
                    item.deadline = read_deadline(input.get("deadline"))?;
                }
                let completed = match input.get("completed") {
                    None => None,
                    Some(Value::Bool(value)) => Some(*value),
                    Some(_) => return Err(bad("\"completed\" must be true or false.")),
                };
                let focus_minutes = read_focus_minutes(input.get("addFocusMinutes"))?;
                let target_date = if input.contains_key("date") {
                    Some(read_update_date(input.get("date"), &data.date)?)
                } else {
                    None
                };
                if let Some(date) = target_date.as_deref().filter(|date| *date > data.date.as_str()) {
                    if completed == Some(true) {
                        return Err(bad("Completed todos cannot be moved to a later date."));
                    }
                    if focus_minutes.is_some() {
                        return Err(bad("\"addFocusMinutes\" is only supported for today's todos."));
                    }
                    item.date = date.to_string();
                    let mut next = data.clone();
                    next.scheduled[index] = item.clone();
                    sort_scheduled(&mut next.scheduled);
                    return changed(json!(item), next);
                }
                if target_date.as_deref() == Some(data.date.as_str()) || completed == Some(true) || focus_minutes.is_some() {
                    let mut todo = scheduled_to_today(item, completed.unwrap_or(false));
                    if let Some(minutes) = focus_minutes {
                        add_focus_minutes(&mut todo, minutes, now);
                    }
                    let mut next = data.clone();
                    next.scheduled.remove(index);
                    next.todos.insert(0, todo.clone());
                    return changed(json!(todo), next);
                }
                let mut next = data.clone();
                next.scheduled[index] = item.clone();
                sort_scheduled(&mut next.scheduled);
                changed(json!(item), next)
            } else {
                Err((404, "Todo not found.".to_string()))
            }
        }
        "todos.remove" => {
            let target = target_id.ok_or((404, "Todo not found.".to_string()))?;
            if data.todos.iter().any(|todo| todo.id == target) {
                let mut next = data.clone();
                next.todos.retain(|todo| todo.id != target);
                if next.active_todo_id.as_deref() == Some(target) {
                    next.active_todo_id = latest_started(&next.todos);
                }
                changed(json!({ "id": target }), next)
            } else if data.scheduled.iter().any(|todo| todo.id == target) {
                let mut next = data.clone();
                next.scheduled.retain(|todo| todo.id != target);
                changed(json!({ "id": target }), next)
            } else {
                Err((404, "Todo not found.".to_string()))
            }
        }
        "note.get" => match history::note(&input, data)? {
            Some(day) => unchanged(day),
            None => unchanged(json!({ "date": data.date, "note": data.daily_note })),
        },
        "note.set" => {
            let note = input.get("note").and_then(Value::as_str);
            let append = input.get("append").and_then(Value::as_str);
            let daily_note = match (note, append) {
                (Some(note), None) => note.to_string(),
                (None, Some(append)) => [data.daily_note.as_str(), append]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => return Err(bad("Send either \"note\" (replace) or \"append\" (add a line), as a string.")),
            };
            let mut next = data.clone();
            next.daily_note = daily_note.clone();
            sync_daily_note_into_notes(&mut next.notes, &next.date, &daily_note, now);
            changed(json!({ "date": data.date, "note": daily_note }), next)
        }
        _ => Err((404, format!("Unknown method {method}."))),
    }
}

pub(crate) fn daily_note_index(notes: &[TodoNote], date: &str) -> Option<usize> {
    if !is_date(date) {
        return None;
    }
    let daily_id = format!("daily-{date}");
    let legacy_id = format!("legacy-daily-{date}");
    notes
        .iter()
        .position(|note| note.daily_date.as_deref() == Some(date))
        .or_else(|| notes.iter().position(|note| note.id == daily_id || note.id == legacy_id))
}

pub(crate) fn sync_daily_note_into_notes(notes: &mut Vec<TodoNote>, date: &str, daily_note: &str, now: u64) -> bool {
    if !is_date(date) {
        return false;
    }
    if let Some(index) = daily_note_index(notes, date) {
        let note = &mut notes[index];
        if note.content == daily_note && note.daily_date.as_deref() == Some(date) {
            return false;
        }
        note.content = daily_note.to_string();
        note.modified_at = Number::from(now);
        note.daily_date = Some(date.to_string());
        return true;
    }
    if daily_note.trim().is_empty() {
        return false;
    }
    notes.insert(
        0,
        TodoNote {
            id: format!("daily-{date}"),
            title: None,
            content: daily_note.to_string(),
            pinned: false,
            created_at: Number::from(now),
            modified_at: Number::from(now),
            daily_date: Some(date.to_string()),
            updated_at: None,
            device_id: None,
            extra: Default::default(),
        },
    );
    true
}

pub(crate) fn project_daily_note_from_notes(
    previous_notes: &[TodoNote],
    next_notes: &[TodoNote],
    date: &str,
    current_daily_note: &str,
) -> Option<String> {
    if !is_date(date) {
        return None;
    }
    if let Some(index) = daily_note_index(next_notes, date) {
        let content = &next_notes[index].content;
        return (content != current_daily_note).then(|| content.clone());
    }
    (daily_note_index(previous_notes, date).is_some() && !current_daily_note.is_empty()).then(String::new)
}

pub(crate) fn sort_scheduled(todos: &mut [ScheduledTodo]) {
    let time = |todo: &ScheduledTodo| todo.created_at.as_f64().unwrap_or(0.0);
    todos.sort_by(|a, b| a.date.cmp(&b.date).then(time(a).total_cmp(&time(b))));
}

pub(crate) fn todos_reason(old: &TodosData, new: &TodosData) -> Option<&'static str> {
    if old.date != new.date {
        return Some("dayChanged");
    }
    let ids = |todos: &[TodoItem]| todos.iter().map(|todo| todo.id.clone()).collect::<Vec<_>>();
    let scheduled_ids = |todos: &[ScheduledTodo]| todos.iter().map(|todo| todo.id.clone()).collect::<Vec<_>>();
    let (old_ids, new_ids) = (ids(&old.todos), ids(&new.todos));
    let (old_later, new_later) = (scheduled_ids(&old.scheduled), scheduled_ids(&new.scheduled));
    if new_ids.iter().any(|id| !old_ids.contains(id)) || new_later.iter().any(|id| !old_later.contains(id)) {
        return Some("add");
    }
    if old_ids.iter().any(|id| !new_ids.contains(id)) || old_later.iter().any(|id| !new_later.contains(id)) {
        return Some("remove");
    }
    if old_ids != new_ids || old_later != new_later {
        return Some("reorder");
    }
    (old.todos != new.todos || old.scheduled != new.scheduled || old.active_todo_id != new.active_todo_id).then_some("update")
}

pub(crate) fn newly_completed(old: &TodosData, new: &TodosData) -> Vec<String> {
    new.todos
        .iter()
        .filter(|todo| {
            todo.completed
                && (old.todos.iter().any(|before| before.id == todo.id && !before.completed)
                    || old.scheduled.iter().any(|before| before.id == todo.id))
        })
        .map(|todo| todo.id.clone())
        .collect()
}

pub(crate) fn new_todo_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not make a todo id: {error}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]))
}
