use serde::Serialize;
use serde_json::Value;

use super::routes::ApiError;

pub(super) const MAX_TITLE_CHARS: usize = 120;
pub(super) const MAX_BODY_CHARS: usize = 500;
pub(super) const MAX_NAME_CHARS: usize = 40;
pub(super) const MAX_BUTTONS: usize = 3;
const MAX_BUTTON_LABEL_CHARS: usize = 24;
const KEYS: &[&str] = &["source", "title", "body", "name", "progress", "state", "icon", "buttons"];
pub(super) const STATES: &[&str] = &["running", "waiting", "success", "failed"];
pub(super) const ICONS: &[&str] = &["download", "upload", "build", "test", "deploy", "sync", "terminal", "bell"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Button {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Field<T> {
    Keep,
    Clear,
    Set(T),
}

impl<T> Field<T> {
    pub fn apply(self, current: Option<T>) -> Option<T> {
        match self {
            Field::Keep => current,
            Field::Clear => None,
            Field::Set(value) => Some(value),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Patch {
    pub source: Option<String>,
    pub title: Option<String>,
    pub body: Field<String>,
    pub name: Field<String>,
    pub progress: Field<f64>,
    pub state: Option<String>,
    pub icon: Field<String>,
    pub buttons: Field<Vec<Button>>,
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new(400, message)
}

pub(super) fn is_valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.')
}

pub(super) fn is_valid_source(source: &str) -> bool {
    (1..=32).contains(&source.len())
        && source.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub(super) fn is_valid_button_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_')
}

fn text_field(params: &Value, key: &str, max_chars: usize) -> Result<Field<String>, ApiError> {
    match params.get(key) {
        None => Ok(Field::Keep),
        Some(Value::Null) => Ok(Field::Clear),
        Some(Value::String(text)) => {
            let text = text.trim();
            if text.chars().count() > max_chars {
                Err(bad(format!("\"{key}\" can be at most {max_chars} characters.")))
            } else if text.is_empty() {
                Ok(Field::Clear)
            } else {
                Ok(Field::Set(text.to_string()))
            }
        }
        Some(_) => Err(bad(format!("\"{key}\" must be a string."))),
    }
}

fn choice_field(params: &Value, key: &str, allowed: &[&str]) -> Result<Field<String>, ApiError> {
    match params.get(key) {
        None => Ok(Field::Keep),
        Some(Value::Null) => Ok(Field::Clear),
        Some(Value::String(text)) if allowed.contains(&text.as_str()) => Ok(Field::Set(text.clone())),
        Some(_) => Err(bad(format!("\"{key}\" must be one of {}.", allowed.join(", ")))),
    }
}

fn progress_field(params: &Value) -> Result<Field<f64>, ApiError> {
    match params.get("progress") {
        None => Ok(Field::Keep),
        Some(Value::Null) => Ok(Field::Clear),
        Some(value) => match value.as_f64() {
            Some(progress) if (0.0..=1.0).contains(&progress) => Ok(Field::Set(progress)),
            _ => Err(bad("\"progress\" must be a number from 0 to 1, or null.")),
        },
    }
}

fn button(value: &Value) -> Result<Button, ApiError> {
    let Some(fields) = value.as_object() else {
        return Err(bad("Each button must be an object with id and label."));
    };
    if let Some(unknown) = fields.keys().find(|key| *key != "id" && *key != "label") {
        return Err(bad(format!("Unknown button field \"{unknown}\". A button takes id and label.")));
    }
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_button_id(id) {
        return Err(bad("A button \"id\" must be 1-32 lowercase letters, digits, '-' or '_'."));
    }
    let label = value.get("label").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    if label.is_empty() || label.chars().count() > MAX_BUTTON_LABEL_CHARS {
        return Err(bad(format!("A button \"label\" must be 1-{MAX_BUTTON_LABEL_CHARS} characters.")));
    }
    Ok(Button { id: id.to_string(), label: label.to_string() })
}

fn buttons_field(params: &Value) -> Result<Field<Vec<Button>>, ApiError> {
    let list = match params.get("buttons") {
        None => return Ok(Field::Keep),
        Some(Value::Null) => return Ok(Field::Clear),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(bad("\"buttons\" must be a list.")),
    };
    if list.len() > MAX_BUTTONS {
        return Err(bad(format!("An activity can have at most {MAX_BUTTONS} buttons.")));
    }
    let buttons = list.iter().map(button).collect::<Result<Vec<_>, _>>()?;
    if buttons.iter().enumerate().any(|(index, item)| buttons[..index].iter().any(|other| other.id == item.id)) {
        return Err(bad("Button ids must be different."));
    }
    Ok(if buttons.is_empty() { Field::Clear } else { Field::Set(buttons) })
}

pub(super) fn parse(params: &Value) -> Result<Patch, ApiError> {
    let Some(fields) = params.as_object() else {
        return Err(bad("The body must be a JSON object."));
    };
    if let Some(unknown) = fields.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(bad(format!(
            "Unknown field \"{unknown}\". An activity takes source, title, body, name, progress, state, icon and buttons."
        )));
    }
    let source = match params.get("source") {
        None | Some(Value::Null) => None,
        Some(Value::String(source)) if is_valid_source(source) => Some(source.clone()),
        Some(_) => return Err(bad("\"source\" must be 1-32 lowercase letters, digits or '-'.")),
    };
    let title = match text_field(params, "title", MAX_TITLE_CHARS)? {
        Field::Keep => None,
        Field::Clear => return Err(bad("\"title\" must not be empty.")),
        Field::Set(title) => Some(title),
    };
    let state = match choice_field(params, "state", STATES)? {
        Field::Keep => None,
        Field::Clear => return Err(bad(format!("\"state\" must be one of {}.", STATES.join(", ")))),
        Field::Set(state) => Some(state),
    };
    Ok(Patch {
        source,
        title,
        body: text_field(params, "body", MAX_BODY_CHARS)?,
        name: text_field(params, "name", MAX_NAME_CHARS)?,
        progress: progress_field(params)?,
        state,
        icon: choice_field(params, "icon", ICONS)?,
        buttons: buttons_field(params)?,
    })
}

pub(super) fn is_finished(state: &str) -> bool {
    state == "success" || state == "failed"
}
