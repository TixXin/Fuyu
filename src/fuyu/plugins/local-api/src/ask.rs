use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::activities::is_valid_button_id;
use crate::clipboard_api::ClipboardAction;
use crate::notify::is_valid_source;
use crate::routes::ApiError;

pub const MAX_QUEUED: usize = 8;
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;
pub const MAX_TIMEOUT_SECS: u64 = 600;
const MAX_TITLE_CHARS: usize = 200;
const MAX_BODY_CHARS: usize = 1_000;
const MAX_NAME_CHARS: usize = 40;
const MAX_CWD_CHARS: usize = 1_024;
const MAX_LABEL_CHARS: usize = 40;
pub const MAX_TEXT_CHARS: usize = 2_000;
const MIN_OPTIONS: usize = 2;
const MAX_OPTIONS: usize = 4;
const YES_NO: &[&str] = &["yes", "no"];
const KEYS: &[&str] = &[
    "source",
    "name",
    "cwd",
    "title",
    "body",
    "options",
    "allowText",
    "timeoutSeconds",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub source: String,
    pub name: String,
    pub cwd: Option<String>,
    pub title: String,
    pub body: Option<String>,
    pub options: Vec<Choice>,
    pub allow_text: bool,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskKind {
    UserQuestion,
    Clipboard {
        entry_id: String,
        action: ClipboardAction,
    },
}

#[derive(Debug, Clone)]
pub struct PendingAsk {
    pub ask: Ask,
    pub request_id: u64,
    pub kind: AskKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AskSettlement {
    Respond {
        request_id: u64,
        outcome: Result<Value, ApiError>,
    },
    ExecuteClipboard {
        request_id: u64,
        entry_id: String,
        action: ClipboardAction,
    },
}

#[derive(Debug, Clone, Default)]
pub struct AskStore {
    next_id: u64,
    pending: Vec<PendingAsk>,
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new(400, message)
}

pub fn caller_key(source: &str, cwd: Option<&str>) -> String {
    match cwd.map(str::trim).filter(|dir| !dir.is_empty()) {
        Some(dir) => format!("{source} · {dir}"),
        None => source.to_owned(),
    }
}

fn text_field(params: &Value, key: &str, max_chars: usize, required: bool) -> Result<Option<String>, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.chars().nth(max_chars).is_some() {
                return Err(bad(format!("\"{key}\" can be at most {max_chars} characters.")));
            }
            if trimmed.is_empty() && required {
                return Err(bad(format!("\"{key}\" cannot be empty.")));
            }
            Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
        }
        None | Some(Value::Null) => Err(bad(format!("\"{key}\" is required."))),
        Some(_) => Err(bad(format!("\"{key}\" must be a string."))),
    }
}

fn parse_choice(value: &Value) -> Result<Choice, ApiError> {
    let id = value.get("id").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_button_id(id) {
        return Err(bad(
            "Each option needs an \"id\" of 1 to 32 lowercase letters, digits, \"-\" or \"_\".",
        ));
    }
    let label = value.get("label").and_then(Value::as_str).unwrap_or_default().trim();
    if label.is_empty() || label.chars().nth(MAX_LABEL_CHARS).is_some() {
        return Err(bad(format!(
            "Each option needs a \"label\" of 1 to {MAX_LABEL_CHARS} characters."
        )));
    }
    Ok(Choice {
        id: id.to_owned(),
        label: label.to_owned(),
    })
}

fn parse_options(params: &Value) -> Result<Vec<Choice>, ApiError> {
    let list = match params.get("options") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(bad("\"options\" must be a list.")),
    };
    if !(MIN_OPTIONS..=MAX_OPTIONS).contains(&list.len()) {
        return Err(bad(format!(
            "Give {MIN_OPTIONS} to {MAX_OPTIONS} options, or leave \"options\" out for yes / no."
        )));
    }
    let choices = list.iter().map(parse_choice).collect::<Result<Vec<_>, _>>()?;
    for (index, item) in choices.iter().enumerate() {
        if choices[..index].iter().any(|earlier| earlier.id == item.id) {
            return Err(bad(format!("Option id \"{}\" is used twice.", item.id)));
        }
    }
    Ok(choices)
}

pub fn parse_question(params: &Value) -> Result<Question, ApiError> {
    let object = params
        .as_object()
        .ok_or_else(|| bad("The body must be a JSON object."))?;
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
    let timeout_secs = match object.get("timeoutSeconds") {
        None | Some(Value::Null) => DEFAULT_TIMEOUT_SECS,
        Some(value) => match value.as_u64() {
            Some(seconds) if (1..=MAX_TIMEOUT_SECS).contains(&seconds) => seconds,
            _ => {
                return Err(bad(format!(
                    "\"timeoutSeconds\" must be a whole number from 1 to {MAX_TIMEOUT_SECS}."
                )));
            }
        },
    };
    Ok(Question {
        source: source.to_owned(),
        name: text_field(params, "name", MAX_NAME_CHARS, false)?.unwrap_or_else(|| source.to_owned()),
        cwd: text_field(params, "cwd", MAX_CWD_CHARS, false)?,
        title: text_field(params, "title", MAX_TITLE_CHARS, true)?.unwrap_or_default(),
        body: text_field(params, "body", MAX_BODY_CHARS, false)?,
        options: parse_options(params)?,
        allow_text,
        timeout_secs,
    })
}

fn unanswered_body(kind: &AskKind) -> Value {
    match kind {
        AskKind::UserQuestion => json!({ "status": "unanswered" }),
        AskKind::Clipboard { .. } => json!({ "status": "unanswered", "changed": false }),
    }
}

impl AskStore {
    pub fn push(
        &mut self,
        request_id: u64,
        question: Question,
        kind: AskKind,
        now_ms: u64,
    ) -> Result<Ask, ApiError> {
        if self.pending.len() >= MAX_QUEUED {
            return Err(ApiError::new(
                429,
                format!("At most {MAX_QUEUED} questions can wait on the island at once."),
            ));
        }
        self.next_id += 1;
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
            expires_at: now_ms.saturating_add(question.timeout_secs.saturating_mul(1_000)),
        };
        self.pending.push(PendingAsk {
            ask: ask.clone(),
            request_id,
            kind,
        });
        Ok(ask)
    }

    pub fn answer(&mut self, id: u64, option: Option<&str>, text: Option<&str>) -> Result<AskSettlement, String> {
        let index = self
            .pending
            .iter()
            .position(|entry| entry.ask.id == id)
            .ok_or_else(|| "This question is no longer waiting.".to_owned())?;
        let ask = &self.pending[index].ask;
        let cleaned_text = text.map(str::trim).filter(|value| !value.is_empty());
        if cleaned_text.is_some_and(|value| value.chars().nth(MAX_TEXT_CHARS).is_some()) {
            return Err(format!("A reply can be at most {MAX_TEXT_CHARS} characters."));
        }
        if cleaned_text.is_some() && !ask.allow_text {
            return Err("This question does not take a written reply.".into());
        }
        let known = |opt: &str| {
            if ask.options.is_empty() {
                YES_NO.contains(&opt)
            } else {
                ask.options.iter().any(|choice| choice.id == opt)
            }
        };
        match option {
            Some(opt) if !known(opt) => return Err(format!("\"{opt}\" is not one of the options.")),
            None if cleaned_text.is_none() => return Err("Pick an option or write a reply.".into()),
            _ => {}
        }
        let entry = self.pending.remove(index);
        match entry.kind {
            AskKind::UserQuestion => Ok(AskSettlement::Respond {
                request_id: entry.request_id,
                outcome: Ok(json!({
                    "status": "answered",
                    "option": option,
                    "text": cleaned_text,
                })),
            }),
            AskKind::Clipboard { entry_id, action } => {
                if option == Some("allow") {
                    Ok(AskSettlement::ExecuteClipboard {
                        request_id: entry.request_id,
                        entry_id,
                        action,
                    })
                } else {
                    Ok(AskSettlement::Respond {
                        request_id: entry.request_id,
                        outcome: Ok(json!({ "status": "denied", "changed": false })),
                    })
                }
            }
        }
    }

    pub fn decline(&mut self, id: u64) -> Result<AskSettlement, String> {
        let index = self
            .pending
            .iter()
            .position(|entry| entry.ask.id == id)
            .ok_or_else(|| "This question is no longer waiting.".to_owned())?;
        let entry = self.pending.remove(index);
        match entry.kind {
            AskKind::UserQuestion => Ok(AskSettlement::Respond {
                request_id: entry.request_id,
                outcome: Err(ApiError::new(
                    403,
                    format!("The user did not allow {} to ask questions here.", entry.ask.name),
                )),
            }),
            AskKind::Clipboard { .. } => Ok(AskSettlement::Respond {
                request_id: entry.request_id,
                outcome: Ok(json!({ "status": "denied", "changed": false })),
            }),
        }
    }

    pub fn dismiss(&mut self, id: u64) -> Result<AskSettlement, String> {
        let index = self
            .pending
            .iter()
            .position(|entry| entry.ask.id == id)
            .ok_or_else(|| "This question is no longer waiting.".to_owned())?;
        let entry = self.pending.remove(index);
        Ok(AskSettlement::Respond {
            request_id: entry.request_id,
            outcome: Ok(unanswered_body(&entry.kind)),
        })
    }

    pub fn expire(&mut self, now_ms: u64) -> Vec<AskSettlement> {
        let mut expired = Vec::new();
        let mut kept = Vec::with_capacity(self.pending.len());
        for entry in self.pending.drain(..) {
            if now_ms >= entry.ask.expires_at {
                expired.push(AskSettlement::Respond {
                    request_id: entry.request_id,
                    outcome: Ok(unanswered_body(&entry.kind)),
                });
            } else {
                kept.push(entry);
            }
        }
        self.pending = kept;
        expired
    }

    pub fn gone(&mut self, request_id: u64) -> bool {
        let before = self.pending.len();
        self.pending.retain(|entry| entry.request_id != request_id);
        self.pending.len() != before
    }

    pub fn clear_all(&mut self) -> Vec<AskSettlement> {
        self.pending
            .drain(..)
            .map(|entry| AskSettlement::Respond {
                request_id: entry.request_id,
                outcome: Ok(unanswered_body(&entry.kind)),
            })
            .collect()
    }

    pub fn entries(&self) -> &[PendingAsk] {
        &self.pending
    }

    pub fn find(&self, id: u64) -> Option<&PendingAsk> {
        self.pending.iter().find(|entry| entry.ask.id == id)
    }

    pub fn next_wakeup_ms(&self) -> Option<u64> {
        self.pending.iter().map(|entry| entry.ask.expires_at).min()
    }
}
