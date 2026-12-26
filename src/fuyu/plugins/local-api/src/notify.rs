use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::routes::ApiError;

pub const MAX_SOURCES: usize = 16;
pub const MAX_PER_WINDOW: usize = 10;
pub const WINDOW_MS: u64 = 60_000;
const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 500;
const MAX_NAME_CHARS: usize = 40;
pub const DEFAULT_DURATION_MS: u64 = 5_000;
pub const MIN_DURATION_MS: u64 = 1_000;
pub const MAX_DURATION_MS: u64 = 30_000;
const KEYS: &[&str] = &["source", "title", "body", "name", "durationMs"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub source: String,
    pub name: Option<String>,
    pub title: String,
    pub body: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderSummary {
    pub source: String,
    pub name: String,
}

#[derive(Debug, Clone)]
struct Sender {
    name: String,
    sent: Vec<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct Senders {
    sources: BTreeMap<String, Sender>,
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new(400, message)
}

pub fn is_valid_source(source: &str) -> bool {
    (1..=32).contains(&source.len())
        && source
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn text_field(params: &Value, key: &str, max_chars: usize) -> Result<Option<String>, ApiError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.chars().nth(max_chars).is_some() {
                Err(bad(format!("\"{key}\" can be at most {max_chars} characters.")))
            } else {
                Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
            }
        }
        Some(_) => Err(bad(format!("\"{key}\" must be a string."))),
    }
}

pub fn parse(params: &Value) -> Result<Notice, ApiError> {
    let Some(fields) = params.as_object() else {
        return Err(bad("The body must be a JSON object."));
    };
    if let Some(unknown) = fields.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(bad(format!(
            "Unknown field \"{unknown}\". A message takes source, title, body, name and durationMs."
        )));
    }
    let source = params.get("source").and_then(Value::as_str).unwrap_or_default();
    if !is_valid_source(source) {
        return Err(bad("\"source\" must be 1-32 lowercase letters, digits or '-'."));
    }
    let Some(title) = text_field(params, "title", MAX_TITLE_CHARS)? else {
        return Err(bad("\"title\" must not be empty."));
    };
    let duration_ms = match params.get("durationMs") {
        None | Some(Value::Null) => DEFAULT_DURATION_MS,
        Some(value) => match value.as_u64() {
            Some(ms) if (MIN_DURATION_MS..=MAX_DURATION_MS).contains(&ms) => ms,
            _ => {
                return Err(bad(format!(
                    "\"durationMs\" must be a whole number from {MIN_DURATION_MS} to {MAX_DURATION_MS}."
                )));
            }
        },
    };
    Ok(Notice {
        source: source.to_owned(),
        name: text_field(params, "name", MAX_NAME_CHARS)?,
        title,
        body: text_field(params, "body", MAX_BODY_CHARS)?.unwrap_or_default(),
        duration_ms,
    })
}

impl Senders {
    pub fn admit(&mut self, source: &str, name: Option<&str>, now_ms: u64) -> Result<String, ApiError> {
        let recent = |sent_ms: &u64| now_ms.saturating_sub(*sent_ms) < WINDOW_MS;
        if !self.sources.contains_key(source) && self.sources.len() >= MAX_SOURCES {
            let idle = self
                .sources
                .iter()
                .filter(|(_, sender)| !sender.sent.iter().any(recent))
                .min_by_key(|(_, sender)| sender.sent.last().copied().unwrap_or(0))
                .map(|(id, _)| id.clone());
            match idle {
                Some(id) => {
                    self.sources.remove(&id);
                }
                None => {
                    return Err(ApiError::new(
                        429,
                        format!("At most {MAX_SOURCES} sources can send messages at once."),
                    ));
                }
            }
        }
        let sender = self.sources.entry(source.to_owned()).or_insert_with(|| Sender {
            name: source.to_owned(),
            sent: Vec::new(),
        });
        sender.sent.retain(recent);
        if sender.sent.len() >= MAX_PER_WINDOW {
            return Err(ApiError::new(
                429,
                format!("At most {MAX_PER_WINDOW} messages a minute from one source."),
            ));
        }
        sender.sent.push(now_ms);
        if let Some(custom) = name.filter(|custom| !custom.trim().is_empty()) {
            sender.name = custom.to_owned();
        }
        Ok(sender.name.clone())
    }

    pub fn seen(&self, muted: &BTreeSet<String>) -> Vec<SenderSummary> {
        let mut all: BTreeMap<String, String> = self
            .sources
            .iter()
            .map(|(source, sender)| (source.clone(), sender.name.clone()))
            .collect();
        for source in muted {
            if is_valid_source(source) {
                all.entry(source.clone()).or_insert_with(|| source.clone());
            }
        }
        all.into_iter()
            .map(|(source, name)| SenderSummary { source, name })
            .collect()
    }

    pub fn clear(&mut self) {
        self.sources.clear();
    }
}
