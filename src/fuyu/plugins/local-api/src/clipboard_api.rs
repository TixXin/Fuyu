use std::sync::Arc;

use fuyu_contracts_clipboard::{CopyEntry, Entry, Id, Ids, Kind, List, Only, PAGE, SetFavorite};
use fuyu_plugin::api::{Caller, Failure};
use serde::Serialize;
use serde_json::{Value, json};

use crate::ask::{Choice, Question};
use crate::config::TurnPace;
use crate::notify::is_valid_source;
use crate::routes::ApiError;
use crate::services::{History, Timer};

pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 50;
pub const MAX_TEXT_CHARS: usize = 4_000;
const MAX_SUMMARY_CHARS: usize = 200;
const MAX_NAME_CHARS: usize = 40;
pub const APPROVAL_TIMEOUT_SECS: u64 = 120;
const PAGE_SCAN_CAP: u32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardAction {
    Copy,
    Pin,
    Unpin,
    Delete,
}

impl ClipboardAction {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "copy" => Some(Self::Copy),
            "pin" => Some(Self::Pin),
            "unpin" => Some(Self::Unpin),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardTextItem {
    pub id: String,
    pub text: String,
    pub truncated: bool,
    pub copied_at: i64,
    pub favorite: bool,
    pub masked: bool,
    pub kind: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedChange {
    pub entry_id: String,
    pub action: ClipboardAction,
    pub source: String,
    pub name: String,
    pub summary: String,
}

pub fn truncate_prefix(value: &str, max_chars: usize) -> (String, bool) {
    match value.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => (value[..byte_idx].to_owned(), true),
        None => (value.to_owned(), false),
    }
}

fn map_history_failure(failure: Failure) -> ApiError {
    let status = match failure.code.as_str() {
        Failure::BAD_PARAMS => 400,
        Failure::NOT_FOUND => 404,
        Failure::NOT_READY | Failure::PEER_GONE => 503,
        _ => 500,
    };
    ApiError::new(status, failure.message)
}

async fn ensure_readable(history: &dyn History, allow_read: bool) -> Result<(), ApiError> {
    if !allow_read {
        return Err(ApiError::new(
            403,
            "Reading the clipboard history is off in Fuyu settings (Clipboard, Local API).",
        ));
    }
    let status = history
        .status(Caller::default(), ())
        .await
        .map_err(map_history_failure)?;
    if !status.enabled {
        return Err(ApiError::new(409, "Clipboard history is switched off."));
    }
    Ok(())
}

fn format_entry(entry: &Entry, full_text: Option<&str>, fallback_truncated: bool) -> ClipboardTextItem {
    let raw = if entry.masked {
        entry.preview.as_str()
    } else {
        full_text.unwrap_or(entry.preview.as_str())
    };
    let (text, cut) = truncate_prefix(raw, MAX_TEXT_CHARS);
    ClipboardTextItem {
        id: entry.id.clone(),
        text,
        truncated: cut || entry.truncated || fallback_truncated,
        copied_at: entry.copied_at,
        favorite: entry.favorite,
        masked: entry.masked,
        kind: "text",
    }
}

pub async fn list_items(
    history: &dyn History,
    timer: Option<Arc<dyn Timer>>,
    allow_read: bool,
    limit_param: u64,
) -> Result<Value, ApiError> {
    ensure_readable(history, allow_read).await?;
    let wanted = if limit_param == 0 {
        DEFAULT_LIMIT
    } else {
        usize::try_from(limit_param).unwrap_or(MAX_LIMIT).min(MAX_LIMIT)
    };
    let mut pace = TurnPace::new(timer);
    let mut items = Vec::with_capacity(wanted);
    let mut offset = 0_u32;
    let mut pages = 0_u32;
    let mut page_size = PAGE;
    while items.len() < wanted && pages < PAGE_SCAN_CAP {
        let listing = match history
            .list(
                Caller::default(),
                List {
                    query: String::new(),
                    only: Only::All,
                    offset,
                    limit: page_size,
                },
            )
            .await
        {
            Ok(listing) => {
                page_size = PAGE;
                listing
            }
            Err(failure) if failure.code == Failure::TOO_LARGE => {
                if page_size > 1 {
                    page_size = 1;
                } else {
                    offset = offset.saturating_add(1);
                    page_size = PAGE;
                    pages += 1;
                }
                continue;
            }
            Err(failure) => return Err(map_history_failure(failure)),
        };
        if listing.entries.is_empty() {
            break;
        }
        let fetched = u32::try_from(listing.entries.len()).unwrap_or(PAGE);
        pace.spend(listing.entries.len().saturating_mul(256)).await;
        for entry in &listing.entries {
            if items.len() >= wanted {
                break;
            }
            if entry.kind != Kind::Text {
                continue;
            }
            if entry.masked {
                items.push(format_entry(entry, None, false));
                continue;
            }
            match history.get(Caller::default(), Id { id: entry.id.clone() }).await {
                Ok(detail) => {
                    let spent = detail.text.as_ref().map_or(256, |txt| txt.len().max(256));
                    pace.spend(spent).await;
                    let text = detail.text.as_deref().unwrap_or(detail.entry.preview.as_str());
                    items.push(format_entry(&detail.entry, Some(text), false));
                }
                Err(failure) if failure.code == Failure::NOT_FOUND => continue,
                Err(_) => {
                    items.push(format_entry(entry, None, true));
                }
            }
        }
        offset = offset.saturating_add(fetched);
        pages += 1;
        if offset >= listing.total {
            break;
        }
    }
    Ok(json!({ "items": items }))
}

fn trimmed_field<'a>(params: &'a Value, field: &str) -> Option<&'a str> {
    params
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn parse_change_request(params: &Value) -> Result<(String, ClipboardAction, String, String), ApiError> {
    let id = trimmed_field(params, "id")
        .ok_or_else(|| ApiError::new(400, "\"id\" is required."))?
        .to_owned();
    let action = trimmed_field(params, "action")
        .and_then(ClipboardAction::parse)
        .ok_or_else(|| ApiError::new(400, "\"action\" must be copy, pin, unpin or delete."))?;
    let source = match params.get("source") {
        None | Some(Value::Null) => "agent".to_owned(),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                "agent".to_owned()
            } else if is_valid_source(trimmed) {
                trimmed.to_owned()
            } else {
                return Err(ApiError::new(
                    400,
                    "\"source\" must be 1 to 32 lowercase letters, digits or \"-\".",
                ));
            }
        }
        Some(_) => return Err(ApiError::new(400, "\"source\" must be a string.")),
    };
    let name = match params.get("name") {
        None | Some(Value::Null) => source.clone(),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.chars().nth(MAX_NAME_CHARS).is_some() {
                return Err(ApiError::new(
                    400,
                    format!("\"name\" can be at most {MAX_NAME_CHARS} characters."),
                ));
            }
            if trimmed.is_empty() {
                source.clone()
            } else {
                trimmed.to_owned()
            }
        }
        Some(_) => return Err(ApiError::new(400, "\"name\" must be a string.")),
    };
    Ok((id, action, source, name))
}

pub async fn prepare_change(
    history: &dyn History,
    allow_read: bool,
    params: &Value,
) -> Result<PreparedChange, ApiError> {
    let (entry_id, action, source, name) = parse_change_request(params)?;
    ensure_readable(history, allow_read).await?;
    let detail = history
        .get(Caller::default(), Id { id: entry_id.clone() })
        .await
        .map_err(|failure| {
            if failure.code == Failure::NOT_FOUND {
                ApiError::new(404, "That clipboard entry is gone.")
            } else {
                map_history_failure(failure)
            }
        })?;
    let (summary, _) = truncate_prefix(&detail.entry.preview, MAX_SUMMARY_CHARS);
    Ok(PreparedChange {
        entry_id,
        action,
        source,
        name,
        summary,
    })
}

pub fn build_prompt_question(
    prepared: &PreparedChange,
    title: String,
    allow_label: String,
    deny_label: String,
) -> Question {
    Question {
        source: prepared.source.clone(),
        name: prepared.name.clone(),
        cwd: None,
        title,
        body: (!prepared.summary.trim().is_empty()).then(|| prepared.summary.clone()),
        options: vec![
            Choice {
                id: "allow".into(),
                label: allow_label,
            },
            Choice {
                id: "deny".into(),
                label: deny_label,
            },
        ],
        allow_text: false,
        timeout_secs: APPROVAL_TIMEOUT_SECS,
    }
}

pub async fn apply_change(
    history: &dyn History,
    allow_read: bool,
    id: &str,
    action: ClipboardAction,
) -> Result<Value, ApiError> {
    ensure_readable(history, allow_read).await?;
    let detail = history
        .get(Caller::default(), Id { id: id.to_owned() })
        .await
        .map_err(|failure| {
            if failure.code == Failure::NOT_FOUND {
                ApiError::new(404, "That clipboard entry is gone.")
            } else {
                map_history_failure(failure)
            }
        })?;
    match action {
        ClipboardAction::Copy => {
            history
                .copy(
                    Caller::default(),
                    CopyEntry {
                        id: id.to_owned(),
                        plain: false,
                    },
                )
                .await
                .map_err(map_history_failure)?;
        }
        ClipboardAction::Pin | ClipboardAction::Unpin => {
            let wanted = action == ClipboardAction::Pin;
            if detail.entry.favorite != wanted {
                history
                    .set_favorite(
                        Caller::default(),
                        SetFavorite {
                            ids: vec![id.to_owned()],
                            favorite: wanted,
                        },
                    )
                    .await
                    .map_err(map_history_failure)?;
            }
        }
        ClipboardAction::Delete => {
            if detail.entry.favorite {
                history
                    .set_favorite(
                        Caller::default(),
                        SetFavorite {
                            ids: vec![id.to_owned()],
                            favorite: false,
                        },
                    )
                    .await
                    .map_err(map_history_failure)?;
            }
            history
                .remove(
                    Caller::default(),
                    Ids {
                        ids: vec![id.to_owned()],
                    },
                )
                .await
                .map_err(map_history_failure)?;
        }
    }
    Ok(json!({ "status": "allowed", "changed": true }))
}
