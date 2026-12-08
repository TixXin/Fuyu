use crate::api::Needs;
use crate::tools::{Request, ToolError};
use serde_json::{json, Map, Value};

const TODO_TITLE_MAX: usize = 500;
const TODO_ID_MAX: usize = 64;
const MAX_FOCUS_MINUTES: u64 = 600;

pub fn schemas() -> [Value; 4] {
    [
        json!({
            "name": "list_todos",
            "title": "List todos in Fuyu",
            "description": "Read Fuyu's todos (today's list and later/scheduled list), or pass date (YYYY-MM-DD) to filter a future day or read an archived day. Read only.",
            "annotations": { "readOnlyHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Optional YYYY-MM-DD; omit for today plus all scheduled todos, or pass a specific date." }
                }
            }
        }),
        json!({
            "name": "update_todo",
            "title": "Update a todo in Fuyu",
            "description": "Update a todo by id in today's list or the later/scheduled list: rename, toggle completed, move date, set deadline, or add focus minutes. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Todo id from list_todos or add_todo." },
                    "title": { "type": "string", "maxLength": TODO_TITLE_MAX, "description": "New todo title." },
                    "completed": { "type": "boolean", "description": "Mark completed or incomplete." },
                    "date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Optional YYYY-MM-DD to reschedule between today and the later list." },
                    "deadline": { "type": ["string", "null"], "description": "Optional YYYY-MM-DD deadline, or empty string / null to clear." },
                    "addFocusMinutes": { "type": "integer", "minimum": 1, "maximum": MAX_FOCUS_MINUTES, "description": "Whole minutes (1-600) to credit to today's todo." }
                }
            }
        }),
        json!({
            "name": "complete_todo",
            "title": "Complete a todo in Fuyu",
            "description": "Mark a todo as completed (or incomplete when completed is false) by id, in today's list or the later/scheduled list. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Todo id from list_todos or add_todo." },
                    "completed": { "type": "boolean", "description": "Defaults to true; pass false to mark incomplete." }
                }
            }
        }),
        json!({
            "name": "delete_todo",
            "title": "Delete a todo in Fuyu",
            "description": "Delete a todo by id from today's list or the later/scheduled list. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "description": "Todo id from list_todos or add_todo." }
                }
            }
        }),
    ]
}

fn is_date_string(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let number = |range: std::ops::Range<usize>| {
        value
            .get(range)
            .filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|part| part.parse::<u32>().ok())
    };
    let (Some(year), Some(month), Some(day)) = (number(0..4), number(5..7), number(8..10)) else {
        return false;
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}

fn read_id(args: &Map<String, Value>) -> Result<String, ToolError> {
    let id = args.get("id").and_then(Value::as_str).map(str::trim).unwrap_or("");
    let valid = !id.is_empty()
        && id.len() <= TODO_ID_MAX
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if valid {
        Ok(id.to_string())
    } else {
        Err(ToolError::Invalid("id must be a valid todo id".into()))
    }
}

fn read_optional_date(args: &Map<String, Value>, field: &str) -> Result<Option<String>, ToolError> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let value = value.trim();
            if is_date_string(value) {
                Ok(Some(value.to_string()))
            } else {
                Err(ToolError::Invalid(format!("{field} must look like YYYY-MM-DD")))
            }
        }
        Some(_) => Err(ToolError::Invalid(format!("{field} must look like YYYY-MM-DD"))),
    }
}

pub fn request_for(name: &str, args: &Map<String, Value>) -> Option<Result<Request, ToolError>> {
    match name {
        "list_todos" => Some((|| {
            let path = match read_optional_date(args, "date")? {
                Some(date) => format!("/v1/todos?date={date}"),
                None => "/v1/todos".to_string(),
            };
            Ok(Request { method: "GET", path, body: None, needs: Needs::Nothing })
        })()),
        "update_todo" => Some((|| {
            let id = read_id(args)?;
            let mut body = Map::new();
            if let Some(value) = args.get("title") {
                let title = value
                    .as_str()
                    .map(str::trim)
                    .filter(|title| !title.is_empty() && title.chars().count() <= TODO_TITLE_MAX)
                    .ok_or_else(|| ToolError::Invalid(format!("title must be a non-empty string of at most {TODO_TITLE_MAX} characters")))?;
                body.insert("title".into(), json!(title));
            }
            if let Some(value) = args.get("completed") {
                let completed = value.as_bool().ok_or_else(|| ToolError::Invalid("completed must be true or false".into()))?;
                body.insert("completed".into(), json!(completed));
            }
            if args.contains_key("date") {
                let date = read_optional_date(args, "date")?
                    .ok_or_else(|| ToolError::Invalid("date must look like YYYY-MM-DD".into()))?;
                body.insert("date".into(), json!(date));
            }
            if let Some(value) = args.get("deadline") {
                match value {
                    Value::Null => {
                        body.insert("deadline".into(), Value::Null);
                    }
                    Value::String(date) if date.trim().is_empty() => {
                        body.insert("deadline".into(), Value::Null);
                    }
                    Value::String(date) if is_date_string(date.trim()) => {
                        body.insert("deadline".into(), json!(date.trim()));
                    }
                    _ => return Err(ToolError::Invalid("deadline must look like YYYY-MM-DD or be empty".into())),
                }
            }
            if let Some(value) = args.get("addFocusMinutes") {
                let minutes = value
                    .as_u64()
                    .filter(|minutes| (1..=MAX_FOCUS_MINUTES).contains(minutes))
                    .ok_or_else(|| ToolError::Invalid(format!("addFocusMinutes must be a whole number from 1 to {MAX_FOCUS_MINUTES}")))?;
                body.insert("addFocusMinutes".into(), json!(minutes));
            }
            if body.is_empty() {
                return Err(ToolError::Invalid("provide at least one field to update: title, completed, date, deadline, or addFocusMinutes".into()));
            }
            Ok(Request { method: "PATCH", path: format!("/v1/todos/{id}"), body: Some(Value::Object(body)), needs: Needs::Write })
        })()),
        "complete_todo" => Some((|| {
            let id = read_id(args)?;
            let completed = match args.get("completed") {
                None | Some(Value::Null) => true,
                Some(Value::Bool(value)) => *value,
                Some(_) => return Err(ToolError::Invalid("completed must be true or false".into())),
            };
            Ok(Request { method: "PATCH", path: format!("/v1/todos/{id}"), body: Some(json!({ "completed": completed })), needs: Needs::Write })
        })()),
        "delete_todo" => Some((|| {
            let id = read_id(args)?;
            Ok(Request { method: "DELETE", path: format!("/v1/todos/{id}"), body: None, needs: Needs::Write })
        })()),
        _ => None,
    }
}

pub fn answer_for(name: &str, args: &Map<String, Value>, data: &Value) -> Option<String> {
    match name {
        "list_todos" => Some(serde_json::to_string_pretty(data).unwrap_or_else(|_| data.to_string())),
        "update_todo" => Some(format!("Updated todo in Fuyu: {data}")),
        "complete_todo" => {
            if args.get("completed").and_then(Value::as_bool) == Some(false) {
                Some(format!("Marked todo incomplete in Fuyu: {data}"))
            } else {
                Some(format!("Completed todo in Fuyu: {data}"))
            }
        }
        "delete_todo" => Some(format!("Deleted todo from Fuyu: {data}")),
        _ => None,
    }
}
