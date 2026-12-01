use crate::api::{Client, Needs};
use crate::tools::{Caller, ToolError};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::time::Duration;

pub const NAME: &str = "ask_user";
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;
pub const MAX_TIMEOUT_SECS: u64 = 600;
const EXTRA_WAIT: Duration = Duration::from_secs(15);
const TITLE_MAX: usize = 200;
const BODY_MAX: usize = 1000;
const LABEL_MAX: usize = 40;

pub fn schema() -> Value {
    json!({
        "name": NAME,
        "title": "Ask the user a question on the Fuyu island",
        "description": "Ask the user a short question on the Fuyu floating island and wait for the answer, so they do not have to come back to the terminal. Give 2 to 4 options, or none for yes / no; set allowText to let them write a reply. The first time, Fuyu asks the user whether you may ask questions at all. If nobody answers before the timeout the result says the question went unanswered: decide for yourself what to do then, and never treat it as a yes.",
        "inputSchema": {
            "type": "object",
            "required": ["question"],
            "properties": {
                "question": { "type": "string", "maxLength": TITLE_MAX, "description": "The question, one sentence." },
                "detail": { "type": "string", "maxLength": BODY_MAX, "description": "Optional context shown under the question." },
                "options": {
                    "type": "array",
                    "minItems": 2,
                    "maxItems": 4,
                    "description": "2 to 4 choices. Leave out for yes / no (ids yes and no).",
                    "items": {
                        "type": "object",
                        "required": ["id", "label"],
                        "properties": {
                            "id": { "type": "string", "pattern": "^[a-z0-9_-]{1,32}$" },
                            "label": { "type": "string", "maxLength": LABEL_MAX }
                        }
                    }
                },
                "allowText": { "type": "boolean", "description": "Let the user write a reply instead of picking an option." },
                "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_SECS, "description": "How long to wait for an answer (default 300)." }
            }
        }
    })
}

fn invalid(text: impl Into<String>) -> ToolError {
    ToolError::Invalid(text.into())
}

fn text(args: &Map<String, Value>, field: &str, max: usize, required: bool) -> Result<Option<String>, ToolError> {
    match args.get(field) {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => {
            let value = value.trim();
            if value.chars().count() > max {
                return Err(invalid(format!("{field} is longer than {max} characters")));
            }
            Ok(Some(value.to_string()))
        }
        Some(Value::String(_)) if !required => Ok(None),
        _ => Err(invalid(format!("{field} must be a non-empty string"))),
    }
}

fn options(args: &Map<String, Value>) -> Result<Option<Vec<Value>>, ToolError> {
    let list = match args.get("options") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(list)) if (2..=4).contains(&list.len()) => list,
        Some(_) => return Err(invalid("options must be a list of 2 to 4 { id, label }, or left out for yes / no")),
    };
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for option in list {
        let id = option.get("id").and_then(Value::as_str).unwrap_or_default();
        if id.is_empty() || id.len() > 32 || !id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_') {
            return Err(invalid("each option id must be 1 to 32 lowercase letters, digits, - or _"));
        }
        if seen.contains(&id) {
            return Err(invalid(format!("option id {id} is used twice")));
        }
        seen.push(id);
        let label = option.get("label").and_then(Value::as_str).unwrap_or_default().trim();
        if label.is_empty() || label.chars().count() > LABEL_MAX {
            return Err(invalid(format!("each option needs a label of 1 to {LABEL_MAX} characters")));
        }
        out.push(json!({ "id": id, "label": label }));
    }
    Ok(Some(out))
}

pub fn timeout_of(args: &Map<String, Value>) -> Result<u64, ToolError> {
    match args.get("timeoutSeconds") {
        None | Some(Value::Null) => Ok(DEFAULT_TIMEOUT_SECS),
        Some(value) => value
            .as_u64()
            .filter(|seconds| (1..=MAX_TIMEOUT_SECS).contains(seconds))
            .ok_or_else(|| invalid(format!("timeoutSeconds must be a whole number from 1 to {MAX_TIMEOUT_SECS}"))),
    }
}

pub fn body_for(args: &Map<String, Value>, caller: &Caller, cwd: Option<&Path>) -> Result<Value, ToolError> {
    let mut body = json!({ "source": caller.source, "name": caller.name, "title": text(args, "question", TITLE_MAX, true)? });
    if let Some(detail) = text(args, "detail", BODY_MAX, false)? {
        body["body"] = json!(detail);
    }
    if let Some(options) = options(args)? {
        body["options"] = json!(options);
    }
    match args.get("allowText") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(allow)) => body["allowText"] = json!(allow),
        Some(_) => return Err(invalid("allowText must be true or false")),
    }
    body["timeoutSeconds"] = json!(timeout_of(args)?);
    if let Some(cwd) = cwd.and_then(Path::to_str) {
        body["cwd"] = json!(cwd);
    }
    Ok(body)
}

pub fn answer(args: &Map<String, Value>, data: &Value) -> String {
    if data.get("status").and_then(Value::as_str) != Some("answered") {
        return "The user did not answer in time (or put the question aside). Nothing was chosen: decide for yourself how to go on, and do not treat this as a yes.".to_string();
    }
    let option = data.get("option").and_then(Value::as_str);
    let label = option.and_then(|id| {
        args.get("options")
            .and_then(Value::as_array)
            .and_then(|list| list.iter().find(|item| item.get("id").and_then(Value::as_str) == Some(id)))
            .and_then(|item| item.get("label").and_then(Value::as_str))
    });
    let picked = match (option, label) {
        (Some(id), Some(label)) => Some(format!("The user chose \"{label}\" (id {id}).")),
        (Some(id), None) => Some(format!("The user answered {id}.")),
        _ => None,
    };
    let wrote = data.get("text").and_then(Value::as_str).map(|text| format!("The user wrote: {text}"));
    [picked, wrote].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

pub fn call(client: &Client, args: &Map<String, Value>, caller: &Caller) -> Result<String, ToolError> {
    let cwd = std::env::current_dir().ok();
    let body = body_for(args, caller, cwd.as_deref())?;
    let wait = Duration::from_secs(timeout_of(args)?) + EXTRA_WAIT;
    let data = client.call_with("POST", "/v1/ask", Some(&body), Needs::Nothing, wait).map_err(ToolError::Failed)?;
    Ok(answer(args, &data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    fn caller() -> Caller {
        Caller { source: "mcp-claude-code".into(), name: "Claude Code".into() }
    }

    #[test]
    fn body_carries_the_caller_and_working_folder() {
        let body = body_for(&args(json!({ "question": "Ship it?", "allowText": true })), &caller(), Some(Path::new("/work/fuyu"))).unwrap();
        assert_eq!(body, json!({ "source": "mcp-claude-code", "name": "Claude Code", "title": "Ship it?", "allowText": true, "timeoutSeconds": DEFAULT_TIMEOUT_SECS, "cwd": "/work/fuyu" }));
        let picked = body_for(&args(json!({ "question": "Which?", "options": [{ "id": "a", "label": "A" }, { "id": "b", "label": "B" }], "timeoutSeconds": 60 })), &caller(), None).unwrap();
        assert_eq!(picked["options"][1], json!({ "id": "b", "label": "B" }));
        assert_eq!(picked["timeoutSeconds"], 60);
    }

    #[test]
    fn bad_arguments_are_refused_before_asking() {
        for bad in [
            json!({}),
            json!({ "question": "  " }),
            json!({ "question": "q", "options": [{ "id": "a", "label": "A" }] }),
            json!({ "question": "q", "options": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }] }),
            json!({ "question": "q", "options": [{ "id": "A", "label": "A" }, { "id": "b", "label": "B" }] }),
            json!({ "question": "q", "timeoutSeconds": 601 }),
            json!({ "question": "q", "allowText": "yes" }),
        ] {
            assert!(matches!(body_for(&args(bad.clone()), &caller(), None), Err(ToolError::Invalid(_))), "{bad}");
        }
    }

    #[test]
    fn answers_name_the_choice_and_never_invent_one() {
        let asked = args(json!({ "question": "Which?", "options": [{ "id": "a", "label": "Alpha" }, { "id": "b", "label": "Beta" }] }));
        assert_eq!(answer(&asked, &json!({ "status": "answered", "option": "b", "text": null })), "The user chose \"Beta\" (id b).");
        assert_eq!(answer(&args(json!({ "question": "Ok?" })), &json!({ "status": "answered", "option": "yes", "text": null })), "The user answered yes.");
        assert_eq!(answer(&asked, &json!({ "status": "answered", "option": null, "text": "neither" })), "The user wrote: neither");
        let silent = answer(&asked, &json!({ "status": "unanswered" }));
        assert!(silent.contains("did not answer") && silent.contains("not treat this as a yes"));
    }
}
