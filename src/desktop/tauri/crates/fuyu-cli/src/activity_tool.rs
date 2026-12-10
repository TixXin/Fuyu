use crate::activity::{self, Outcome, MAX_WAIT_SECS};
use crate::api::Client;
use crate::tools::{Caller, ToolError};
use serde_json::{json, Map, Value};

const FIELDS: [&str; 6] = ["title", "body", "progress", "state", "icon", "buttons"];
const DEFAULT_WAIT_SECS: u64 = 60;

pub fn schema() -> Value {
    json!({
        "name": "activity",
        "title": "Show ongoing work on the Fuyu island",
        "description": "Put a long-running task (build, download, test run, deploy) on the Fuyu floating island as a live activity with progress and up to 3 buttons, update it, end it, or wait for the user to press one of its buttons. Use one id per task. Needs \"Allow live activities\" in Fuyu > Settings > Local API.",
        "inputSchema": {
            "type": "object",
            "required": ["action", "id"],
            "properties": {
                "action": { "type": "string", "enum": ["start", "update", "end", "wait", "remove"], "description": "start creates it (title needed); update changes the given fields; end marks it success or failed and clears the buttons; wait blocks until a button is pressed, it ends, or timeoutSeconds pass; remove takes it off the island at once." },
                "id": { "type": "string", "pattern": "^[A-Za-z0-9._-]{1,64}$", "description": "Your id for this activity, e.g. build-main." },
                "title": { "type": "string", "maxLength": 120 },
                "body": { "type": ["string", "null"], "maxLength": 500, "description": "Detail shown on hover; null clears it." },
                "progress": { "type": ["number", "null"], "minimum": 0, "maximum": 1, "description": "0 to 1; null when unknown." },
                "state": { "type": "string", "enum": ["running", "waiting", "success", "failed"], "description": "For end: success (default) or failed." },
                "icon": { "type": ["string", "null"], "enum": ["download", "upload", "build", "test", "deploy", "sync", "terminal", "bell", null] },
                "buttons": {
                    "type": ["array", "null"],
                    "maxItems": 3,
                    "items": {
                        "type": "object",
                        "required": ["id", "label"],
                        "properties": { "id": { "type": "string", "pattern": "^[a-z0-9_-]{1,32}$" }, "label": { "type": "string", "maxLength": 24 } }
                    }
                },
                "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": MAX_WAIT_SECS, "description": "For wait: how long to wait (default 60)." }
            }
        }
    })
}

fn invalid(text: impl Into<String>) -> ToolError {
    ToolError::Invalid(text.into())
}

pub fn body_for(action: &str, args: &Map<String, Value>, caller: &Caller) -> Result<Map<String, Value>, ToolError> {
    let mut body = Map::new();
    for field in FIELDS {
        if let Some(value) = args.get(field) {
            body.insert(field.into(), value.clone());
        }
    }
    if let Some(state) = body.get("state").and_then(Value::as_str) {
        activity::check_state(state).map_err(invalid)?;
    }
    match action {
        "start" => {
            if !body.get("title").and_then(Value::as_str).is_some_and(|title| !title.trim().is_empty()) {
                return Err(invalid("start needs a title"));
            }
            body.insert("source".into(), json!(caller.source));
            body.insert("name".into(), json!(caller.name));
        }
        "end" => {
            let state = body.get("state").and_then(Value::as_str).unwrap_or("success").to_string();
            if !matches!(state.as_str(), "success" | "failed") {
                return Err(invalid("end takes state success or failed"));
            }
            if state == "success" && !body.contains_key("progress") {
                body.insert("progress".into(), json!(1));
            }
            body.insert("state".into(), json!(state));
            body.entry("buttons").or_insert_with(|| json!([]));
        }
        _ => {}
    }
    if action != "start" && !body.is_empty() {
        body.insert("source".into(), json!(caller.source));
    }
    Ok(body)
}

pub fn answer(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Pressed(button) => format!("The user pressed the button \"{button}\"."),
        Outcome::Ended(state) => format!("The activity ended ({state}) before a button was pressed."),
        Outcome::TimedOut(state) => format!("No button was pressed in time; the activity is still {state}. Call wait again to keep waiting."),
    }
}

pub fn call(client: &Client, args: &Map<String, Value>, caller: &Caller) -> Result<String, ToolError> {
    let action = args.get("action").and_then(Value::as_str).ok_or_else(|| invalid("action must be start, update, end, wait or remove"))?;
    let id = args.get("id").and_then(Value::as_str).ok_or_else(|| invalid("id is required"))?;
    activity::check_id(id).map_err(invalid)?;
    match action {
        "start" | "update" | "end" => {
            let body = body_for(action, args, caller)?;
            if body.is_empty() {
                return Err(invalid("update needs at least one field to change"));
            }
            let data = activity::put(client, id, &body).map_err(ToolError::Failed)?;
            let state = data.pointer("/activity/state").and_then(Value::as_str).unwrap_or("running");
            Ok(match action {
                "start" if data.get("created").and_then(Value::as_bool) == Some(false) => format!("Updated the existing activity \"{id}\" on the Fuyu island ({state})."),
                "start" => format!("Showing \"{id}\" on the Fuyu island."),
                "update" => format!("Updated \"{id}\" ({state})."),
                _ => format!("Ended \"{id}\" ({state}); it leaves the island in a few seconds."),
            })
        }
        "wait" => {
            let seconds = match args.get("timeoutSeconds") {
                None | Some(Value::Null) => DEFAULT_WAIT_SECS,
                Some(value) => value.as_u64().filter(|value| (1..=MAX_WAIT_SECS).contains(value)).ok_or_else(|| invalid(format!("timeoutSeconds must be from 1 to {MAX_WAIT_SECS}")))?,
            };
            activity::wait_once(client, id, seconds).map(|outcome| answer(&outcome)).map_err(ToolError::Failed)
        }
        "remove" => activity::remove(client, id).map(|_| format!("Removed \"{id}\" from the Fuyu island.")).map_err(ToolError::Failed),
        other => Err(invalid(format!("unknown action {other}"))),
    }
}
