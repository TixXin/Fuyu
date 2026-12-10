use crate::api::{Client, Needs};
use crate::tools::{Caller, ToolError};
use serde_json::{json, Map, Value};
use std::time::Duration;

pub const NAME: &str = "change_clipboard";
const ACTIONS: [&str; 4] = ["copy", "pin", "unpin", "delete"];
const ID_MAX: usize = 128;
const APPROVAL_WAIT: Duration = Duration::from_secs(135);

pub fn schema() -> Value {
    json!({
        "name": NAME,
        "title": "Change an entry in Fuyu's clipboard history",
        "description": "Put an entry from Fuyu's clipboard history back on the clipboard, star or unstar it, or delete it. Take the id from read_clipboard. Every call asks the user on the Fuyu island first and waits up to two minutes; if they decline or nobody answers, nothing changes, so do not retry without asking them. Needs \"Allow the local API to read history\" in Fuyu > Settings > Clipboard.",
        "annotations": { "destructiveHint": true },
        "inputSchema": {
            "type": "object",
            "required": ["id", "action"],
            "properties": {
                "id": { "type": "string", "maxLength": ID_MAX, "description": "Entry id from read_clipboard." },
                "action": { "type": "string", "enum": ACTIONS, "description": "copy puts it back on the clipboard; pin / unpin stars it; delete removes it." }
            }
        }
    })
}

pub fn request_body(args: &Map<String, Value>, caller: &Caller) -> Result<(String, Value), ToolError> {
    let id = args.get("id").and_then(Value::as_str).map(str::trim).filter(|id| !id.is_empty() && id.len() <= ID_MAX);
    let id = id.ok_or_else(|| ToolError::Invalid(format!("id must be a non-empty string of at most {ID_MAX} characters")))?;
    if !id.chars().all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_') {
        return Err(ToolError::Invalid("id must come from read_clipboard".into()));
    }
    let action = args.get("action").and_then(Value::as_str).filter(|action| ACTIONS.contains(action));
    let action = action.ok_or_else(|| ToolError::Invalid("action must be copy, pin, unpin or delete".into()))?;
    Ok((format!("/v1/clipboard/{id}"), json!({ "action": action, "source": caller.source, "name": caller.name })))
}

pub fn answer(data: &Value) -> String {
    match data.get("status").and_then(Value::as_str) {
        Some("allowed") => "Done: the user allowed it on the Fuyu island.".to_string(),
        Some("denied") => "The user declined on the Fuyu island; nothing was changed.".to_string(),
        _ => "Nobody answered on the Fuyu island in time; nothing was changed.".to_string(),
    }
}

pub fn call(client: &Client, args: &Map<String, Value>, caller: &Caller) -> Result<String, ToolError> {
    let (path, body) = request_body(args, caller)?;
    let data = client.call_with("POST", &path, Some(&body), Needs::ClipboardRead, APPROVAL_WAIT).map_err(ToolError::Failed)?;
    Ok(answer(&data))
}
