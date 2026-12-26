use serde_json::{json, Map, Number, Value};

use super::history;
use super::model::{
    is_date, is_external_id, is_source, latest_started, ScheduledTodo, TodoItem, TodoNote, TodosData,
};
use super::rollover;

const MAX_TITLE_LENGTH: usize = 500;
const MAX_PROJECT_LENGTH: usize = 20;
const MAX_NOTE_LENGTH: usize = 1000;
const MAX_FOCUS_CREDIT_MINUTES: u64 = 600;
const MAX_FOCUS_MINUTES_TOTAL: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct CallOutcome {
    pub result: Value,
    pub next: Option<TodosData>,
}

pub type CallError = (u16, String);

fn with_line(note: &str, line: &str) -> String {
    if line.is_empty() {
        note.to_owned()
    } else if note.trim().is_empty() {
        line.to_owned()
    } else if note.ends_with('\n') {
        format!("{note}{line}")
    } else {
        format!("{note}\n{line}")
    }
}

pub fn is_todo_call(method: &str) -> bool {
    matches!(
        method,
        "todos.list" | "todos.get" | "todos.days" | "todos.add" | "todos.update" | "todos.remove" | "note.get" | "note.set"
    )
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

pub fn focus_minutes_to_add(todo: &TodoItem, asked: u64, now: u64) -> u64 {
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

fn read_source(value: Option<&Value>) -> Result<Option<String>, CallError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(source)) if is_source(source) => Ok(Some(source.clone())),
        Some(_) => Err(bad("\"source\" must be 1 to 32 lowercase letters, digits, or '-'.")),
    }
}

fn read_external_id(value: Option<&Value>) -> Result<Option<String>, CallError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(external_id)) if is_external_id(external_id) => Ok(Some(external_id.clone())),
        Some(_) => Err(bad("\"externalId\" must be 1 to 128 non-whitespace characters.")),
    }
}

fn read_external_ref(input: &Map<String, Value>) -> Result<Option<(String, String)>, CallError> {
    let source = read_source(input.get("source"))?;
    let external_id = read_external_id(input.get("externalId"))?;
    match (source, external_id) {
        (None, None) => Ok(None),
        (Some(source), Some(external_id)) => Ok(Some((source, external_id))),
        _ => Err(bad("\"source\" and \"externalId\" must be provided together.")),
    }
}

fn read_list_filter(input: &Map<String, Value>) -> Result<(Option<String>, Option<String>), CallError> {
    let source = read_source(input.get("source"))?;
    let external_id = read_external_id(input.get("externalId"))?;
    if external_id.is_some() && source.is_none() {
        return Err(bad("\"externalId\" requires \"source\"."));
    }
    Ok((source, external_id))
}

fn filter_list_result(mut result: Value, source: Option<&str>, external_id: Option<&str>) -> Value {
    let Some(source) = source else {
        return result;
    };
    let matches = |item: &Value| {
        item.get("source").and_then(Value::as_str) == Some(source)
            && external_id.is_none_or(|target| item.get("externalId").and_then(Value::as_str) == Some(target))
    };
    if let Some(map) = result.as_object_mut() {
        for field in ["todos", "scheduled"] {
            if let Some(items) = map.get_mut(field).and_then(Value::as_array_mut) {
                items.retain(matches);
            }
        }
    }
    result
}

fn read_target_date(value: Option<&Value>, min_date: &str) -> Result<Option<String>, CallError> {
    match value {
        None => Ok(None),
        Some(Value::String(date)) if is_date(date) => {
            if date.as_str() < min_date {
                return Err(bad(format!("\"date\" cannot be before the list's day ({min_date}).")));
            }
            Ok(Some(date.clone()))
        }
        Some(_) => Err(bad("\"date\" must look like YYYY-MM-DD.")),
    }
}

fn read_completed(value: Option<&Value>) -> Result<Option<bool>, CallError> {
    match value {
        None => Ok(None),
        Some(Value::Bool(completed)) => Ok(Some(*completed)),
        Some(_) => Err(bad("\"completed\" must be true or false.")),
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

fn find_by_external(data: &TodosData, source: &str, external_id: &str) -> Option<String> {
    data.todos
        .iter()
        .find(|todo| todo.source.as_deref() == Some(source) && todo.external_id.as_deref() == Some(external_id))
        .map(|todo| todo.id.clone())
        .or_else(|| {
            data.scheduled
                .iter()
                .find(|todo| todo.source.as_deref() == Some(source) && todo.external_id.as_deref() == Some(external_id))
                .map(|todo| todo.id.clone())
        })
}

fn update_todo(input: &Map<String, Value>, data: &TodosData, now: u64) -> Result<CallOutcome, CallError> {
    let target_id = input.get("id").and_then(Value::as_str);
    let target_date = if input.contains_key("date") {
        read_target_date(input.get("date"), &data.date)?
    } else {
        None
    };

    if let Some(index) = target_id.and_then(|target| data.todos.iter().position(|todo| todo.id == target)) {
        let mut todo = data.todos[index].clone();
        if input.contains_key("title") {
            todo.title = read_title(input.get("title")).ok_or_else(title_error)?;
        }
        if input.contains_key("project") {
            todo.project = read_project(input.get("project"))?;
        }
        if input.contains_key("note") {
            todo.note = read_note(input.get("note"))?;
        }
        if input.contains_key("deadline") {
            todo.deadline = read_deadline(input.get("deadline"))?;
        }
        let completed_arg = read_completed(input.get("completed"))?;
        let focus_minutes = read_focus_minutes(input.get("addFocusMinutes"))?;

        if let Some(date) = target_date.filter(|date| date.as_str() > data.date.as_str()) {
            if completed_arg == Some(true) || (completed_arg.is_none() && todo.completed) {
                return Err(bad("A completed todo cannot be moved to a later date."));
            }
            if focus_minutes.is_some() {
                return Err(bad("Focus minutes can only be added to a todo on today's list."));
            }
            let scheduled = rollover::todo_item_to_scheduled(&todo, date);
            let mut next = data.clone();
            next.todos.remove(index);
            if next.active_todo_id.as_deref() == Some(scheduled.id.as_str()) {
                next.active_todo_id = latest_started(&next.todos);
            }
            next.scheduled.push(scheduled.clone());
            sort_scheduled(&mut next.scheduled);
            return Ok(CallOutcome { result: json!(scheduled), next: Some(next) });
        }

        if let Some(completed) = completed_arg {
            todo.completed = completed;
            if todo.completed {
                todo.started_at = None;
            }
        }
        if let Some(minutes) = focus_minutes {
            add_focus_minutes(&mut todo, minutes, now);
        }
        let mut next = data.clone();
        next.todos[index] = todo.clone();
        if todo.completed && next.active_todo_id.as_deref() == Some(todo.id.as_str()) {
            next.active_todo_id = latest_started(&next.todos);
        }
        return Ok(CallOutcome { result: json!(todo), next: Some(next) });
    }

    if let Some(index) = target_id.and_then(|target| data.scheduled.iter().position(|todo| todo.id == target)) {
        let mut scheduled = data.scheduled[index].clone();
        if input.contains_key("title") {
            scheduled.title = read_title(input.get("title")).ok_or_else(title_error)?;
        }
        if input.contains_key("project") {
            scheduled.project = read_project(input.get("project"))?;
        }
        if input.contains_key("note") {
            scheduled.note = read_note(input.get("note"))?;
        }
        if input.contains_key("deadline") {
            scheduled.deadline = read_deadline(input.get("deadline"))?;
        }

        if target_date.as_deref() == Some(data.date.as_str()) {
            let mut todo = rollover::scheduled_to_todo_item(&scheduled);
            if let Some(completed) = read_completed(input.get("completed"))? {
                todo.completed = completed;
            }
            if let Some(minutes) = read_focus_minutes(input.get("addFocusMinutes"))? {
                add_focus_minutes(&mut todo, minutes, now);
            }
            let mut next = data.clone();
            next.scheduled.remove(index);
            next.todos.insert(0, todo.clone());
            return Ok(CallOutcome { result: json!(todo), next: Some(next) });
        }

        if input.contains_key("completed") {
            return Err(bad("Scheduled todos cannot be marked completed directly; set \"date\" to today first or delete it."));
        }
        if input.contains_key("addFocusMinutes") {
            return Err(bad("Focus minutes can only be added to a todo on today's list."));
        }
        if let Some(date) = target_date {
            scheduled.date = date;
        }
        let mut next = data.clone();
        next.scheduled[index] = scheduled.clone();
        sort_scheduled(&mut next.scheduled);
        return Ok(CallOutcome { result: json!(scheduled), next: Some(next) });
    }

    Err((404, "Todo not found.".to_string()))
}

pub fn run(method: &str, params: &Value, data: &TodosData, id: &str, now: u64) -> Result<CallOutcome, CallError> {
    let input = params.as_object().cloned().unwrap_or_default();
    let unchanged = |result: Value| Ok(CallOutcome { result, next: None });
    let changed = |result: Value, next: TodosData| Ok(CallOutcome { result, next: Some(next) });
    let target_id = input.get("id").and_then(Value::as_str);

    match method {
        "todos.list" => {
            let (source, external_id) = read_list_filter(&input)?;
            let base = if input.contains_key("date") {
                match history::list(&input, data)? {
                    Some(day) => day,
                    None => json!({
                        "date": data.date,
                        "todos": data.todos,
                        "scheduled": data.scheduled,
                        "activeTodoId": data.active_todo_id,
                    }),
                }
            } else {
                json!({
                    "date": data.date,
                    "todos": data.todos,
                    "scheduled": data.scheduled,
                    "activeTodoId": data.active_todo_id,
                })
            };
            unchanged(filter_list_result(base, source.as_deref(), external_id.as_deref()))
        }
        "todos.get" => {
            let target = target_id.ok_or((404, "Todo not found.".to_string()))?;
            if let Some(todo) = data.todos.iter().find(|todo| todo.id == target) {
                return unchanged(json!(todo));
            }
            if let Some(todo) = data.scheduled.iter().find(|todo| todo.id == target) {
                return unchanged(json!(todo));
            }
            Err((404, "Todo not found.".to_string()))
        }
        "todos.days" => unchanged(history::days(&input, data)?),
        "todos.add" => {
            let title = read_title(input.get("title")).ok_or_else(title_error)?;
            let project = read_project(input.get("project"))?;
            let note = read_note(input.get("note"))?;
            let deadline = read_deadline(input.get("deadline"))?;
            let date = read_target_date(input.get("date"), &data.date)?;
            let external = read_external_ref(&input)?;
            if let Some((ref source, ref external_id)) = external {
                if let Some(existing_id) = find_by_external(data, source, external_id) {
                    let mut patch = Map::new();
                    patch.insert("id".into(), Value::String(existing_id));
                    patch.insert("title".into(), Value::String(title));
                    for field in ["project", "note", "deadline", "date"] {
                        if let Some(value) = input.get(field) {
                            patch.insert(field.into(), value.clone());
                        }
                    }
                    return update_todo(&patch, data, now);
                }
            }
            let (source, external_id) = match external {
                Some((source, external_id)) => (Some(source), Some(external_id)),
                None => (None, None),
            };
            let mut next = data.clone();
            match date {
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
                        source,
                        external_id,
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
                        source,
                        external_id,
                        updated_at: None,
                        device_id: None,
                        extra: Default::default(),
                    };
                    next.todos.insert(0, todo.clone());
                    changed(json!(todo), next)
                }
            }
        }
        "todos.update" => update_todo(&input, data, now),
        "todos.remove" => {
            let target = target_id.ok_or((404, "Todo not found.".to_string()))?;
            if data.todos.iter().any(|todo| todo.id == target) {
                let mut next = data.clone();
                next.todos.retain(|todo| todo.id != target);
                if next.active_todo_id.as_deref() == Some(target) {
                    next.active_todo_id = latest_started(&next.todos);
                }
                return changed(json!({ "id": target }), next);
            }
            if data.scheduled.iter().any(|todo| todo.id == target) {
                let mut next = data.clone();
                next.scheduled.retain(|todo| todo.id != target);
                return changed(json!({ "id": target }), next);
            }
            Err((404, "Todo not found.".to_string()))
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
                (None, Some(append)) => with_line(&data.daily_note, append),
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

pub fn daily_note_index(notes: &[TodoNote], date: &str) -> Option<usize> {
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

pub fn sync_daily_note_into_notes(notes: &mut Vec<TodoNote>, date: &str, daily_note: &str, now: u64) -> bool {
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

pub fn project_daily_note_from_notes(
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

pub fn sort_scheduled(todos: &mut [ScheduledTodo]) {
    let time = |todo: &ScheduledTodo| todo.created_at.as_f64().unwrap_or(0.0);
    todos.sort_by(|a, b| a.date.cmp(&b.date).then(time(a).total_cmp(&time(b))));
}

pub fn todos_reason(old: &TodosData, new: &TodosData) -> Option<&'static str> {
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

pub fn newly_completed(old: &TodosData, new: &TodosData) -> Vec<String> {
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

pub fn reopened(old: &TodosData, new: &TodosData) -> Vec<TodoItem> {
    old.todos
        .iter()
        .filter(|before| before.completed && new.todos.iter().any(|todo| todo.id == before.id && !todo.completed))
        .cloned()
        .collect()
}

pub fn new_todo_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not make a todo id: {error}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appended_line_starts_a_new_line_without_leaving_an_empty_one() {
        let appended = |note: &str, line: &str| {
            let data = TodosData { daily_note: note.to_owned(), ..TodosData::default() };
            run("note.set", &json!({ "append": line }), &data, "id", 1).unwrap().next.unwrap().daily_note
        };
        assert_eq!(appended("", "买牛奶"), "买牛奶");
        assert_eq!(appended("早上开会", "买牛奶"), "早上开会\n买牛奶");
        assert_eq!(appended("早上开会\n", "买牛奶"), "早上开会\n买牛奶");
        assert_eq!(appended("\n \n", "买牛奶"), "买牛奶");
        assert_eq!(appended("早上开会", ""), "早上开会");
    }
}
