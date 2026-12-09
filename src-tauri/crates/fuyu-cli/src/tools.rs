use crate::api::{Client, Needs};
use serde_json::{json, Map, Value};

const TITLE_MAX: usize = 120;
const BODY_MAX: usize = 500;
const TODO_TITLE_MAX: usize = 500;
const TODO_NOTE_MAX: usize = 1000;
const TODO_ID_MAX: usize = 64;
const EXTERNAL_ID_MAX: usize = 128;
const FOCUS_MINUTES_MAX: u64 = 600;
const CLIPBOARD_MAX: u64 = 50;
const SOURCE_MAX: usize = 32;
const NAME_MAX: usize = 40;

#[derive(Debug, PartialEq, Eq)]
pub enum ToolError {
    Invalid(String),
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub source: String,
    pub name: String,
}

impl Default for Caller {
    fn default() -> Self {
        Self { source: "mcp".into(), name: "MCP".into() }
    }
}

impl Caller {
    pub fn from_client_info(info: Option<&Value>) -> Self {
        let Some(info) = info else { return Self::default() };
        let id = info.get("name").and_then(Value::as_str).unwrap_or_default();
        let slug = slug(id);
        let source: String = if slug.is_empty() { "mcp".into() } else { format!("mcp-{slug}") };
        let source = source.chars().take(SOURCE_MAX).collect::<String>().trim_end_matches('-').to_string();
        let shown = info.get("title").and_then(Value::as_str).filter(|title| !title.trim().is_empty()).unwrap_or(id).trim();
        let name = if shown.is_empty() { "MCP".to_string() } else { shown.chars().take(NAME_MAX).collect() };
        Self { source, name }
    }
}

fn slug(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            out.push(character);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

pub fn list() -> Value {
    let mut tools = json!([
        {
            "name": "notify",
            "title": "Show a message on the Fuyu island",
            "description": "Show a short message on the Fuyu floating island, for example when a long task finishes. Needs \"Allow messages\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string", "maxLength": TITLE_MAX, "description": "Message title (up to 120 characters)." },
                    "body": { "type": "string", "maxLength": BODY_MAX, "description": "Optional message body (up to 500 characters)." },
                    "durationMs": { "type": "integer", "minimum": 1000, "maximum": 30000, "description": "How long it stays, in milliseconds (default 5000)." }
                }
            }
        },
        {
            "name": "list_todos",
            "title": "List todos in Fuyu",
            "description": "List Fuyu's todos (today's list and the later scheduled list). Pass date (YYYY-MM-DD) for a specific future or archived day, or source (and optional externalId) to filter synced todos. Read only.",
            "annotations": { "readOnlyHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Optional YYYY-MM-DD for a specific future or archived day." },
                    "source": { "type": "string", "pattern": "^[a-z0-9-]{1,32}$", "description": "Optional external sync source filter." },
                    "externalId": { "type": "string", "maxLength": EXTERNAL_ID_MAX, "description": "Optional external id filter (requires source)." }
                }
            }
        },
        {
            "name": "add_todo",
            "title": "Add a todo in Fuyu",
            "description": "Add a todo to the top of today's list in Fuyu, or to the later list when date is after today. When both source and externalId are given, updates the matching active todo in place if it already exists. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string", "maxLength": TODO_TITLE_MAX, "description": "Todo title." },
                    "date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Optional YYYY-MM-DD; a later date puts it on the later list." },
                    "project": { "type": "string", "description": "Optional project name." },
                    "note": { "type": "string", "maxLength": TODO_NOTE_MAX, "description": "Optional todo note (up to 1000 characters)." },
                    "deadline": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Optional deadline date (YYYY-MM-DD)." },
                    "source": { "type": "string", "pattern": "^[a-z0-9-]{1,32}$", "description": "Optional external sync source (must be paired with externalId)." },
                    "externalId": { "type": "string", "maxLength": EXTERNAL_ID_MAX, "description": "Optional external sync id (must be paired with source)." }
                }
            }
        },
        {
            "name": "update_todo",
            "title": "Update a todo in Fuyu",
            "description": "Update a todo in Fuyu (today's list or later scheduled list) by id: rename, mark completed or incomplete, reschedule with date, change or clear project/note/deadline, or add focus minutes. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "maxLength": TODO_ID_MAX, "description": "Todo id from list_todos or add_todo." },
                    "title": { "type": "string", "maxLength": TODO_TITLE_MAX, "description": "New todo title." },
                    "completed": { "type": "boolean", "description": "Completion state (today's list, or pair with date=today for a scheduled todo)." },
                    "date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Move to today or reschedule to a later YYYY-MM-DD." },
                    "project": { "type": ["string", "null"], "description": "Project name, or null/empty to clear." },
                    "note": { "type": ["string", "null"], "maxLength": TODO_NOTE_MAX, "description": "Todo note, or null/empty to clear." },
                    "deadline": { "type": ["string", "null"], "description": "Deadline YYYY-MM-DD, or null/empty to clear." },
                    "addFocusMinutes": { "type": "integer", "minimum": 1, "maximum": FOCUS_MINUTES_MAX, "description": "Focus minutes to add (1-600, today's list only)." }
                }
            }
        },
        {
            "name": "delete_todo",
            "title": "Delete a todo in Fuyu",
            "description": "Delete a todo from today's list or the later scheduled list in Fuyu by id. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "annotations": { "destructiveHint": true },
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string", "maxLength": TODO_ID_MAX, "description": "Todo id from list_todos or add_todo." }
                }
            }
        },
        {
            "name": "append_note",
            "title": "Append to today's note in Fuyu",
            "description": "Append one line to today's daily note in Fuyu. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["text"],
                "properties": {
                    "text": { "type": "string", "description": "The line to append." }
                }
            }
        },
        {
            "name": "read_clipboard",
            "title": "Read Fuyu's clipboard history",
            "description": "Recent text entries of Fuyu's clipboard history, newest first, each with an id for change_clipboard; masked secrets stay masked. Read only. Needs \"Allow the local API to read history\" in Fuyu > Settings > Clipboard.",
            "annotations": { "readOnlyHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": CLIPBOARD_MAX, "description": "How many entries (default 20)." },
                    "query": { "type": "string", "description": "Only entries containing this text (case-insensitive)." }
                }
            }
        }
    ]);
    if let Some(list) = tools.as_array_mut() {
        list.push(crate::activity_tool::schema());
        list.push(crate::ask_tool::schema());
        list.push(crate::clipboard_tool::schema());
    }
    tools
}

fn text(args: &Map<String, Value>, field: &str, max: usize, required: bool) -> Result<Option<String>, ToolError> {
    match args.get(field) {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() || !required => {
            let value = value.trim();
            if value.chars().count() > max {
                return Err(ToolError::Invalid(format!("{field} is longer than {max} characters")));
            }
            Ok((!value.is_empty()).then(|| value.to_string()))
        }
        _ => Err(ToolError::Invalid(format!("{field} must be a non-empty string"))),
    }
}

fn integer(args: &Map<String, Value>, field: &str, min: u64, max: u64) -> Result<Option<u64>, ToolError> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .filter(|number| (min..=max).contains(number))
            .map(Some)
            .ok_or_else(|| ToolError::Invalid(format!("{field} must be a whole number from {min} to {max}"))),
    }
}

fn todo_id(args: &Map<String, Value>) -> Result<String, ToolError> {
    let Some(id) = args.get("id").and_then(Value::as_str) else {
        return Err(ToolError::Invalid("id must be a non-empty string".into()));
    };
    let valid = !id.is_empty()
        && id.len() <= TODO_ID_MAX
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.');
    if valid {
        Ok(id.to_string())
    } else {
        Err(ToolError::Invalid("id has characters that are not allowed in a todo id".into()))
    }
}

fn date_field(args: &Map<String, Value>, field: &str) -> Result<Option<String>, ToolError> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if is_date_shape(value) => Ok(Some(value.clone())),
        Some(_) => Err(ToolError::Invalid(format!("{field} must look like YYYY-MM-DD"))),
    }
}

fn is_date_shape(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(idx, byte)| idx == 4 || idx == 7 || byte.is_ascii_digit())
}

fn source_field(args: &Map<String, Value>) -> Result<Option<String>, ToolError> {
    match args.get("source") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value))
            if !value.is_empty()
                && value.len() <= SOURCE_MAX
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-') =>
        {
            Ok(Some(value.clone()))
        }
        Some(_) => Err(ToolError::Invalid("source must be 1 to 32 lowercase letters, digits, or '-'".into())),
    }
}

fn external_id_field(args: &Map<String, Value>) -> Result<Option<String>, ToolError> {
    match args.get("externalId") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value))
            if (1..=EXTERNAL_ID_MAX).contains(&value.chars().count())
                && value.chars().all(|ch| !ch.is_control() && !ch.is_whitespace()) =>
        {
            Ok(Some(value.clone()))
        }
        Some(_) => Err(ToolError::Invalid("externalId must be 1 to 128 non-whitespace characters".into())),
    }
}

fn encode_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub struct Request {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
    pub needs: Needs,
}

pub fn request_for(name: &str, args: &Map<String, Value>, caller: &Caller) -> Result<Request, ToolError> {
    match name {
        "notify" => {
            let mut body = json!({ "source": caller.source, "name": caller.name });
            body["title"] = json!(text(args, "title", TITLE_MAX, true)?);
            if let Some(value) = text(args, "body", BODY_MAX, false)? {
                body["body"] = json!(value);
            }
            if let Some(value) = integer(args, "durationMs", 1000, 30000)? {
                body["durationMs"] = json!(value);
            }
            Ok(Request { method: "POST", path: "/v1/notify".into(), body: Some(body), needs: Needs::Notify })
        }
        "list_todos" => {
            let date = date_field(args, "date")?;
            let source = source_field(args)?;
            let external_id = external_id_field(args)?;
            if external_id.is_some() && source.is_none() {
                return Err(ToolError::Invalid("externalId requires source".into()));
            }
            let mut pairs = Vec::new();
            if let Some(date) = date {
                pairs.push(format!("date={}", encode_query_value(&date)));
            }
            if let Some(source) = source {
                pairs.push(format!("source={}", encode_query_value(&source)));
            }
            if let Some(external_id) = external_id {
                pairs.push(format!("externalId={}", encode_query_value(&external_id)));
            }
            let path = if pairs.is_empty() {
                "/v1/todos".to_string()
            } else {
                format!("/v1/todos?{}", pairs.join("&"))
            };
            Ok(Request { method: "GET", path, body: None, needs: Needs::Nothing })
        }
        "add_todo" => {
            let mut body = json!({ "title": text(args, "title", TODO_TITLE_MAX, true)? });
            if let Some(date) = date_field(args, "date")? {
                body["date"] = json!(date);
            }
            if let Some(project) = text(args, "project", TODO_TITLE_MAX, false)? {
                body["project"] = json!(project);
            }
            if let Some(note) = text(args, "note", TODO_NOTE_MAX, false)? {
                body["note"] = json!(note);
            }
            if let Some(deadline) = date_field(args, "deadline")? {
                body["deadline"] = json!(deadline);
            }
            let source = source_field(args)?;
            let external_id = external_id_field(args)?;
            match (source, external_id) {
                (Some(source), Some(external_id)) => {
                    body["source"] = json!(source);
                    body["externalId"] = json!(external_id);
                }
                (None, None) => {}
                _ => return Err(ToolError::Invalid("source and externalId must be provided together".into())),
            }
            Ok(Request { method: "POST", path: "/v1/todos".into(), body: Some(body), needs: Needs::Write })
        }
        "update_todo" => {
            let id = todo_id(args)?;
            let mut body = Map::new();
            if args.contains_key("title") {
                let title = text(args, "title", TODO_TITLE_MAX, true)?;
                body.insert("title".into(), json!(title));
            }
            if let Some(value) = args.get("completed") {
                let completed = value.as_bool().ok_or_else(|| ToolError::Invalid("completed must be true or false".into()))?;
                body.insert("completed".into(), Value::Bool(completed));
            }
            if args.contains_key("date") {
                let date = date_field(args, "date")?.ok_or_else(|| ToolError::Invalid("date must look like YYYY-MM-DD".into()))?;
                body.insert("date".into(), Value::String(date));
            }
            if let Some(value) = args.get("project") {
                match value {
                    Value::Null => {
                        body.insert("project".into(), Value::Null);
                    }
                    Value::String(project) => {
                        body.insert("project".into(), Value::String(project.clone()));
                    }
                    _ => return Err(ToolError::Invalid("project must be a string or null".into())),
                }
            }
            if let Some(value) = args.get("note") {
                match value {
                    Value::Null => {
                        body.insert("note".into(), Value::Null);
                    }
                    Value::String(note) if note.chars().count() <= TODO_NOTE_MAX => {
                        body.insert("note".into(), Value::String(note.clone()));
                    }
                    _ => return Err(ToolError::Invalid(format!("note must be a string of at most {TODO_NOTE_MAX} characters or null"))),
                }
            }
            if let Some(value) = args.get("deadline") {
                match value {
                    Value::Null => {
                        body.insert("deadline".into(), Value::Null);
                    }
                    Value::String(deadline) if deadline.trim().is_empty() || is_date_shape(deadline) => {
                        body.insert("deadline".into(), Value::String(deadline.clone()));
                    }
                    _ => return Err(ToolError::Invalid("deadline must look like YYYY-MM-DD or be empty/null".into())),
                }
            }
            if args.contains_key("addFocusMinutes") {
                let minutes = integer(args, "addFocusMinutes", 1, FOCUS_MINUTES_MAX)?
                    .ok_or_else(|| ToolError::Invalid(format!("addFocusMinutes must be a whole number from 1 to {FOCUS_MINUTES_MAX}")))?;
                body.insert("addFocusMinutes".into(), json!(minutes));
            }
            if body.is_empty() {
                return Err(ToolError::Invalid("update_todo needs at least one field to change".into()));
            }
            Ok(Request { method: "PATCH", path: format!("/v1/todos/{id}"), body: Some(Value::Object(body)), needs: Needs::Write })
        }
        "delete_todo" => {
            let id = todo_id(args)?;
            Ok(Request { method: "DELETE", path: format!("/v1/todos/{id}"), body: None, needs: Needs::Write })
        }
        "append_note" => {
            let line = text(args, "text", usize::MAX, true)?;
            Ok(Request { method: "PUT", path: "/v1/note".into(), body: Some(json!({ "append": line })), needs: Needs::Write })
        }
        "read_clipboard" => {
            integer(args, "limit", 1, CLIPBOARD_MAX)?;
            text(args, "query", usize::MAX, false)?;
            Ok(Request { method: "GET", path: format!("/v1/clipboard?limit={CLIPBOARD_MAX}"), body: None, needs: Needs::ClipboardRead })
        }
        other => Err(ToolError::Invalid(format!("Unknown tool: {other}"))),
    }
}

pub fn answer_for(name: &str, args: &Map<String, Value>, caller: &Caller, data: Value) -> String {
    match name {
        "notify" if data.get("shown").and_then(Value::as_bool) == Some(true) => "Shown on the Fuyu island.".to_string(),
        "notify" => format!(
            "Fuyu received the message but did not show it: the source \"{}\" is muted in Fuyu > Settings > Local API, or Do Not Disturb or game mode is on.",
            caller.name
        ),
        "list_todos" => serde_json::to_string_pretty(&data).unwrap_or_default(),
        "add_todo" => format!("Added to Fuyu's todos: {data}"),
        "update_todo" => format!("Updated todo in Fuyu: {data}"),
        "delete_todo" => format!("Deleted todo from Fuyu: {data}"),
        "append_note" => "Appended to today's note in Fuyu.".to_string(),
        "read_clipboard" => clipboard_answer(args, &data),
        _ => data.to_string(),
    }
}

fn clipboard_answer(args: &Map<String, Value>, data: &Value) -> String {
    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
    let query = args.get("query").and_then(Value::as_str).map(|query| query.trim().to_lowercase()).unwrap_or_default();
    let items: Vec<Value> = data
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| query.is_empty() || item.get("text").and_then(Value::as_str).is_some_and(|text| text.to_lowercase().contains(&query)))
        .take(limit)
        .map(|item| json!({ "id": item.get("id"), "text": item.get("text"), "copiedAt": item.get("copiedAt"), "favorite": item.get("favorite"), "truncated": item.get("truncated") }))
        .collect();
    if items.is_empty() {
        return "No matching text in Fuyu's clipboard history.".to_string();
    }
    serde_json::to_string_pretty(&items).unwrap_or_default()
}

pub fn call(client: &Client, name: &str, args: &Map<String, Value>, caller: &Caller) -> Result<String, ToolError> {
    if name == "activity" {
        return crate::activity_tool::call(client, args, caller);
    }
    if name == crate::ask_tool::NAME {
        return crate::ask_tool::call(client, args, caller);
    }
    if name == crate::clipboard_tool::NAME {
        return crate::clipboard_tool::call(client, args, caller);
    }
    if crate::plugin_tools::is_plugin_tool(name) {
        return crate::plugin_tools::call(client, name, args);
    }
    let request = request_for(name, args, caller)?;
    let data = client.call(request.method, &request.path, request.body.as_ref(), request.needs).map_err(ToolError::Failed)?;
    Ok(answer_for(name, args, caller, data))
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
