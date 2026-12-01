use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use super::{
    activity_parse::{is_valid_button_id, is_valid_source},
    routes::ApiError,
};

pub(super) const MAX_QUEUED: usize = 8;
pub(super) const DEFAULT_TIMEOUT_SECS: u64 = 300;
pub(super) const MAX_TIMEOUT_SECS: u64 = 600;
const MAX_TITLE_CHARS: usize = 200;
const MAX_BODY_CHARS: usize = 1000;
const MAX_NAME_CHARS: usize = 40;
const MAX_CWD_CHARS: usize = 1024;
const MAX_LABEL_CHARS: usize = 40;
const MAX_TEXT_CHARS: usize = 2000;
const MIN_OPTIONS: usize = 2;
const MAX_OPTIONS: usize = 4;
const YES_NO: &[&str] = &["yes", "no"];
const KEYS: &[&str] = &["source", "name", "cwd", "title", "body", "options", "allowText", "timeoutSeconds"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct Choice {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Question {
    pub source: String,
    pub name: String,
    pub cwd: Option<String>,
    pub title: String,
    pub body: Option<String>,
    pub options: Vec<Choice>,
    pub allow_text: bool,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Ask {
    pub id: u64,
    pub source: String,
    pub name: String,
    pub cwd: Option<String>,
    pub title: String,
    pub body: Option<String>,
    pub options: Vec<Choice>,
    pub allow_text: bool,
    pub asked_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Outcome {
    Answered { option: Option<String>, text: Option<String> },
    Declined,
    Unanswered,
}

#[derive(Default)]
pub(super) struct Store {
    next_id: u64,
    asks: Vec<(Ask, Instant)>,
    outcomes: HashMap<u64, Outcome>,
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new(400, message)
}

fn text(params: &Value, key: &str, max_chars: usize, required: bool) -> Result<Option<String>, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::String(value)) => {
            let value = value.trim();
            if value.chars().count() > max_chars {
                return Err(bad(format!("\"{key}\" can be at most {max_chars} characters.")));
            }
            if value.is_empty() && required {
                return Err(bad(format!("\"{key}\" cannot be empty.")));
            }
            Ok((!value.is_empty()).then(|| value.to_string()))
        }
        None | Some(Value::Null) => Err(bad(format!("\"{key}\" is required."))),
        Some(_) => Err(bad(format!("\"{key}\" must be a string."))),
    }
}

fn choice(value: &Value) -> Result<Choice, ApiError> {
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_button_id(id) {
        return Err(bad("Each option needs an \"id\" of 1 to 32 lowercase letters, digits, \"-\" or \"_\"."));
    }
    let label = value.get("label").and_then(Value::as_str).unwrap_or_default().trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL_CHARS {
        return Err(bad(format!("Each option needs a \"label\" of 1 to {MAX_LABEL_CHARS} characters.")));
    }
    Ok(Choice { id: id.to_string(), label: label.to_string() })
}

fn options(params: &Value) -> Result<Vec<Choice>, ApiError> {
    let list = match params.get("options") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(bad("\"options\" must be a list.")),
    };
    if !(MIN_OPTIONS..=MAX_OPTIONS).contains(&list.len()) {
        return Err(bad(format!("Give {MIN_OPTIONS} to {MAX_OPTIONS} options, or leave \"options\" out for yes / no.")));
    }
    let choices = list.iter().map(choice).collect::<Result<Vec<_>, _>>()?;
    for (index, choice) in choices.iter().enumerate() {
        if choices[..index].iter().any(|earlier| earlier.id == choice.id) {
            return Err(bad(format!("Option id \"{}\" is used twice.", choice.id)));
        }
    }
    Ok(choices)
}

pub(super) fn parse(params: &Value) -> Result<Question, ApiError> {
    let object = params.as_object().ok_or_else(|| bad("The body must be a JSON object."))?;
    if let Some(key) = object.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(bad(format!("Unknown field \"{key}\". Use {}.", KEYS.join(", "))));
    }
    let source = object.get("source").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_source(source) {
        return Err(bad("\"source\" must be 1 to 32 lowercase letters, digits or \"-\"."));
    }
    let allow_text = match object.get("allowText") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => return Err(bad("\"allowText\" must be true or false.")),
    };
    let timeout = match object.get("timeoutSeconds") {
        None | Some(Value::Null) => DEFAULT_TIMEOUT_SECS,
        Some(value) => match value.as_u64() {
            Some(seconds) if (1..=MAX_TIMEOUT_SECS).contains(&seconds) => seconds,
            _ => return Err(bad(format!("\"timeoutSeconds\" must be a whole number from 1 to {MAX_TIMEOUT_SECS}."))),
        },
    };
    Ok(Question {
        source: source.to_string(),
        name: text(params, "name", MAX_NAME_CHARS, false)?.unwrap_or_else(|| source.to_string()),
        cwd: text(params, "cwd", MAX_CWD_CHARS, false)?,
        title: text(params, "title", MAX_TITLE_CHARS, true)?.unwrap_or_default(),
        body: text(params, "body", MAX_BODY_CHARS, false)?,
        options: options(params)?,
        allow_text,
        timeout: Duration::from_secs(timeout),
    })
}

impl Store {
    pub fn push(&mut self, question: Question, now: Instant, now_ms: u64) -> Result<Ask, ApiError> {
        if self.asks.len() >= MAX_QUEUED {
            return Err(ApiError::new(429, format!("At most {MAX_QUEUED} questions can wait on the island at once.")));
        }
        self.next_id += 1;
        let timeout_ms = u64::try_from(question.timeout.as_millis()).unwrap_or(u64::MAX);
        let ask = Ask {
            id: self.next_id,
            source: question.source,
            name: question.name,
            cwd: question.cwd,
            title: question.title,
            body: question.body,
            options: question.options,
            allow_text: question.allow_text,
            asked_at: now_ms,
            expires_at: now_ms.saturating_add(timeout_ms),
        };
        self.asks.push((ask.clone(), now + question.timeout));
        Ok(ask)
    }

    fn settle(&mut self, id: u64, outcome: Outcome) -> Result<(), String> {
        let at = self.asks.iter().position(|(ask, _)| ask.id == id).ok_or("This question is no longer waiting.")?;
        self.asks.remove(at);
        self.outcomes.insert(id, outcome);
        Ok(())
    }

    pub fn answer(&mut self, id: u64, option: Option<&str>, text: Option<&str>) -> Result<(), String> {
        let ask = &self.asks.iter().find(|(ask, _)| ask.id == id).ok_or("This question is no longer waiting.")?.0;
        let text = text.map(str::trim).filter(|text| !text.is_empty());
        if text.is_some_and(|text| text.chars().count() > MAX_TEXT_CHARS) {
            return Err(format!("A reply can be at most {MAX_TEXT_CHARS} characters."));
        }
        if text.is_some() && !ask.allow_text {
            return Err("This question does not take a written reply.".into());
        }
        let known = |option: &str| if ask.options.is_empty() { YES_NO.contains(&option) } else { ask.options.iter().any(|choice| choice.id == option) };
        match option {
            Some(option) if !known(option) => return Err(format!("\"{option}\" is not one of the options.")),
            None if text.is_none() => return Err("Pick an option or write a reply.".into()),
            _ => {}
        }
        let outcome = Outcome::Answered { option: option.map(str::to_string), text: text.map(str::to_string) };
        self.settle(id, outcome)
    }

    pub fn decline(&mut self, id: u64) -> Result<(), String> {
        self.settle(id, Outcome::Declined)
    }

    pub fn dismiss(&mut self, id: u64) -> Result<(), String> {
        self.settle(id, Outcome::Unanswered)
    }

    pub fn take(&mut self, id: u64) -> Option<Outcome> {
        self.outcomes.remove(&id)
    }

    #[cfg(test)]
    pub fn is_waiting(&self, id: u64) -> bool {
        self.asks.iter().any(|(ask, _)| ask.id == id)
    }

    pub fn cancel(&mut self, id: u64) -> bool {
        self.outcomes.remove(&id);
        let before = self.asks.len();
        self.asks.retain(|(ask, _)| ask.id != id);
        self.asks.len() != before
    }

    pub fn deadline(&self, id: u64) -> Option<Instant> {
        self.asks.iter().find(|(ask, _)| ask.id == id).map(|(_, deadline)| *deadline)
    }

    pub fn list(&self) -> Vec<Ask> {
        self.asks.iter().map(|(ask, _)| ask.clone()).collect()
    }

    pub fn clear(&mut self) -> bool {
        let ids: Vec<u64> = self.asks.iter().map(|(ask, _)| ask.id).collect();
        for id in &ids {
            self.outcomes.insert(*id, Outcome::Unanswered);
        }
        self.asks.clear();
        !ids.is_empty()
    }
}
