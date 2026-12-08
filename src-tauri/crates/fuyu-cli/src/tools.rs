use crate::api::{Client, Needs};
use serde_json::{json, Map, Value};

const TITLE_MAX: usize = 120;
const BODY_MAX: usize = 500;
const TODO_TITLE_MAX: usize = 500;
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
            "name": "add_todo",
            "title": "Add a todo in Fuyu",
            "description": "Add a todo to the top of today's list in Fuyu, or to the later list when date is after today. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "title": { "type": "string", "maxLength": TODO_TITLE_MAX, "description": "Todo title." },
                    "date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Optional YYYY-MM-DD; a later date puts it on the later list." },
                    "project": { "type": "string", "description": "Optional project name." }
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
        list.extend(crate::todo_tools::schemas());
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

pub struct Request {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
    pub needs: Needs,
}

pub fn request_for(name: &str, args: &Map<String, Value>, caller: &Caller) -> Result<Request, ToolError> {
    if let Some(result) = crate::todo_tools::request_for(name, args) {
        return result;
    }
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
        "add_todo" => {
            let mut body = json!({ "title": text(args, "title", TODO_TITLE_MAX, true)? });
            for field in ["date", "project"] {
                if let Some(value) = text(args, field, TODO_TITLE_MAX, false)? {
                    body[field] = json!(value);
                }
            }
            Ok(Request { method: "POST", path: "/v1/todos".into(), body: Some(body), needs: Needs::Write })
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
    if let Some(answer) = crate::todo_tools::answer_for(name, args, &data) {
        return answer;
    }
    match name {
        "notify" if data.get("shown").and_then(Value::as_bool) == Some(true) => "Shown on the Fuyu island.".to_string(),
        "notify" => format!(
            "Fuyu received the message but did not show it: the source \"{}\" is muted in Fuyu > Settings > Local API, or Do Not Disturb or game mode is on.",
            caller.name
        ),
        "add_todo" => format!("Added to Fuyu's todos: {data}"),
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
