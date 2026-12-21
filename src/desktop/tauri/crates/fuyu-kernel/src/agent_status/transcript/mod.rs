use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use serde::{Deserialize, Serialize};

use super::host::{local_and_remote, HostServiceError};

mod clean;
mod codex_failure;
mod codex_parser;
mod line_parser;
mod locate;
mod paging;
mod parsers;
mod stream;
mod tool_detail;
mod tool_output;
mod watch;
mod watch_tail;

pub use stream::{start_relay, start_relay_with_session_observer};
#[cfg(test)]
pub(crate) use stream::{run_relay_with_session_observer, StreamRelay};
#[cfg(test)]
use stream::{run_relay, TranscriptStreamEvent};
pub use tool_detail::{ResultDetail, ToolEdit};
pub use tool_output::{tool_output_in, ToolOutput};
pub use watch::{on_connection_gone, set_subscriptions};

#[cfg(test)]
mod paging_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod watch_tests;

pub(super) const MAX_TOOL_RESULT_BYTES: usize = 8 * 1024;
pub(super) const MAX_TOOL_INPUT_BYTES: usize = 4 * 1024;
pub(super) const MAX_THINKING_BYTES: usize = 1024;
pub(super) const DEFAULT_LIMIT: usize = 50;
pub(super) const MAX_LIMIT: usize = 200;
const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_SUMMARY_WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TranscriptBlock {
    Text {
        text: String,
    },
    Thinking {
        summary: String,
    },
    #[serde(rename_all = "camelCase")]
    ToolUse {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-rs", ts(optional))]
        call_id: Option<String>,
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-rs", ts(optional))]
        input: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-rs", ts(optional))]
        edit: Option<ToolEdit>,
    },
    #[serde(rename_all = "camelCase")]
    ToolResult {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-rs", ts(optional))]
        call_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts-rs", ts(optional))]
        name: Option<String>,
        output: String,
        is_error: bool,
        truncated: bool,
        #[serde(flatten)]
        detail: ResultDetail,
    },
    Approval {
        text: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TranscriptMessage {
    pub id: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub seq: u64,
    pub role: String,
    pub blocks: Vec<TranscriptBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "number"))]
    pub timestamp: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TranscriptTail {
    pub provider: String,
    pub session_id: String,
    pub mode: String,
    pub messages: Vec<TranscriptMessage>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TranscriptWatchEntry {
    pub provider: String,
    pub session_id: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TranscriptWatch {
    pub watching: bool,
    pub subscriptions: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptAppended {
    pub provider: String,
    pub session_id: String,
    pub messages: Vec<TranscriptMessage>,
    pub next_cursor: Option<String>,
}

pub(super) fn truncate_utf8(input: &str, max_bytes: usize) -> (String, bool) {
    if input.len() <= max_bytes {
        return (input.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = input[..end].to_string();
    out.push_str("\n...[truncated]");
    (out, true)
}

pub(super) fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (idx, line) in input.split_inclusive('\n').enumerate() {
        let _ = idx;
        out.push_str(&redact_line(line));
    }
    out
}

fn redact_line(line: &str) -> String {
    let step1 = redact_env_assignments(line);
    let step2 = redact_json_secret_fields(&step1);
    redact_known_prefixes(&step2)
}

fn is_secret_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    [
        "API_KEY",
        "APIKEY",
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "PRIVATE_KEY",
        "ACCESS_KEY",
        "AUTHORIZATION",
        "AUTH_HEADER",
        "COOKIE",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
}

fn redact_env_assignments(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-') {
                i += 1;
            }
            let ident = &line[start..i];
            if i < bytes.len() && bytes[i] == b'=' && is_secret_key(ident) {
                out.push_str(ident);
                out.push('=');
                i += 1;
                if i < bytes.len() && matches!(bytes[i], b'"' | b'\'') {
                    let quote = bytes[i];
                    out.push(quote as char);
                    i += 1;
                    while i < bytes.len() && bytes[i] != quote && bytes[i] != b'\n' {
                        i += 1;
                    }
                    out.push_str("[REDACTED]");
                    if i < bytes.len() && bytes[i] == quote {
                        out.push(quote as char);
                        i += 1;
                    }
                } else {
                    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b';' | b',' | b')' | b']' | b'}') {
                        i += 1;
                    }
                    out.push_str("[REDACTED]");
                }
            } else {
                out.push_str(ident);
            }
        } else {
            let ch = line[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn redact_json_secret_fields(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let key_start = i + 1;
            let mut j = key_start;
            while j < bytes.len() && bytes[j] != b'"' && bytes[j] != b'\n' {
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    j += 2;
                } else {
                    j += 1;
                }
            }
            if j < bytes.len() && bytes[j] == b'"' {
                let key = &line[key_start..j];
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < bytes.len() && bytes[k] == b':' && is_secret_key(key) {
                    k += 1;
                    while k < bytes.len() && bytes[k].is_ascii_whitespace() {
                        k += 1;
                    }
                    if k < bytes.len() && bytes[k] == b'"' {
                        let mut val_end = k + 1;
                        while val_end < bytes.len() && bytes[val_end] != b'"' && bytes[val_end] != b'\n' {
                            if bytes[val_end] == b'\\' && val_end + 1 < bytes.len() {
                                val_end += 2;
                            } else {
                                val_end += 1;
                            }
                        }
                        if val_end < bytes.len() && bytes[val_end] == b'"' {
                            out.push_str(&line[i..=k]);
                            out.push_str("[REDACTED]\"");
                            i = val_end + 1;
                            continue;
                        }
                    }
                }
            }
        }
        let ch = line[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_known_prefixes(line: &str) -> String {
    let prefixes = [
        ("Bearer ", 12usize, true),
        ("sk-ant-", 12, false),
        ("sk-proj-", 12, false),
        ("sk-", 20, false),
        ("ghp_", 16, false),
        ("gho_", 16, false),
        ("github_pat_", 16, false),
        ("AIza", 20, false),
        ("xoxb-", 16, false),
        ("xoxp-", 16, false),
        ("AKIA", 12, false),
    ];
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let mut matched = false;
        for (prefix, min_tail, keep_prefix) in prefixes {
            if let Some(after) = rest.strip_prefix(prefix) {
                let tail_len = after
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+' | b'/' | b'='))
                    .count();
                if tail_len >= min_tail {
                    if keep_prefix {
                        out.push_str(prefix);
                    }
                    out.push_str("[REDACTED]");
                    i += prefix.len() + tail_len;
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            let ch = rest.chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn read_bounded_file(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    let mut file = File::open(path).ok()?;
    let len = meta.len();
    let skip_first_line = len > MAX_READ_BYTES;
    if skip_first_line {
        file.seek(SeekFrom::Start(len - MAX_READ_BYTES)).ok()?;
    }
    let mut bytes = Vec::with_capacity(usize::try_from(len.min(MAX_READ_BYTES)).unwrap_or(0));
    file.take(MAX_READ_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    if skip_first_line {
        if let Some((_, tail)) = text.split_once('\n') {
            return Some(tail.to_string());
        }
    }
    Some(text.into_owned())
}

pub fn valid_session_id(session_id: &str) -> bool {
    locate::valid_session_id(session_id)
}

pub fn has_transcript(home_dir: &Path, agent_dir: &Path, provider: &str, session_id: &str) -> bool {
    locate::valid_session_id(session_id) && locate::locate_transcript(home_dir, agent_dir, provider, session_id).is_some()
}

fn parse_text(format: locate::TranscriptFormat, text: &str) -> Vec<TranscriptMessage> {
    match format {
        locate::TranscriptFormat::ClaudeJsonl => parsers::parse_claude_jsonl(text),
        locate::TranscriptFormat::AntigravityJsonl => parsers::parse_antigravity_jsonl(text),
        locate::TranscriptFormat::CodexJsonl => parsers::parse_codex_jsonl(text),
        locate::TranscriptFormat::DshCheckpoint => parsers::parse_dsh_checkpoint(text),
        locate::TranscriptFormat::WorkbuddyJsonl => parsers::parse_workbuddy_jsonl(text),
        locate::TranscriptFormat::CursorJsonl => parsers::parse_cursor_jsonl(text),
    }
}

pub fn tail_in(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    limit: Option<usize>,
    cursor: Option<&str>,
) -> Result<TranscriptTail, HostServiceError> {
    let window = match parse_position("cursor", cursor)? {
        Some(after) => paging::Window::After(after),
        None => paging::Window::Latest,
    };
    tail_window(home_dir, app_dir, agent_dir, provider, session_id, limit, window)
}

pub fn tail_before_in(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    limit: Option<usize>,
    before: &str,
) -> Result<TranscriptTail, HostServiceError> {
    let position = parse_position("before", Some(before))?
        .ok_or_else(|| HostServiceError::bad_params("agents.transcript.tail", "before must be a non-negative integer string"))?;
    tail_window(home_dir, app_dir, agent_dir, provider, session_id, limit, paging::Window::Before(position))
}

fn parse_position(name: &str, raw: Option<&str>) -> Result<Option<u64>, HostServiceError> {
    match raw {
        Some(raw) if !raw.is_empty() => raw
            .parse::<u64>()
            .map(Some)
            .map_err(|_| HostServiceError::bad_params("agents.transcript.tail", format!("{name} must be a non-negative integer string"))),
        _ => Ok(None),
    }
}

fn tail_window(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    limit: Option<usize>,
    window: paging::Window,
) -> Result<TranscriptTail, HostServiceError> {
    if provider.trim().is_empty() || session_id.trim().is_empty() {
        return Err(HostServiceError::bad_params("agents.transcript.tail", "provider and sessionId must be non-empty strings"));
    }
    if !locate::valid_session_id(session_id) {
        return Err(HostServiceError::bad_params("agents.transcript.tail", "sessionId contains invalid path characters"));
    }
    let effective_limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    if let Some(located) = locate::locate_transcript(home_dir, agent_dir, provider, session_id) {
        if let Some(page) = paging::read_page(&located, window, effective_limit) {
            let next_cursor = match window {
                paging::Window::After(after) => Some(page.messages.last().map_or(after, |item| item.seq).to_string()),
                _ => page.messages.last().map(|item| item.seq.to_string()),
            };
            return Ok(TranscriptTail {
                provider: provider.to_string(),
                session_id: session_id.to_string(),
                mode: "full".to_string(),
                messages: page.messages,
                next_cursor,
                has_more: page.has_more,
            });
        }
    }
    Ok(summary_fallback(home_dir, app_dir, agent_dir, provider, session_id, effective_limit, window))
}

fn summary_fallback(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    limit: usize,
    window: paging::Window,
) -> TranscriptTail {
    let sessions = local_and_remote(home_dir, app_dir, agent_dir, DEFAULT_SUMMARY_WINDOW_MS);
    let Some(found) = sessions
        .into_iter()
        .find(|item| item.provider == provider && item.session_id == session_id)
    else {
        return TranscriptTail {
            provider: provider.to_string(),
            session_id: session_id.to_string(),
            mode: "unavailable".to_string(),
            messages: Vec::new(),
            next_cursor: match window {
                paging::Window::After(after) => Some(after.to_string()),
                _ => None,
            },
            has_more: false,
        };
    };
    let mut messages = Vec::new();
    let mut seq = 0u64;
    if let Some(prompt) = found.last_prompt.as_deref().and_then(clean::clean_user_text) {
        seq += 1;
        messages.push(TranscriptMessage {
            id: format!("summary-{seq}"),
            seq,
            role: "user".to_string(),
            blocks: vec![TranscriptBlock::Text { text: prompt }],
            model: None,
            effort: None,
            timestamp: found.turn_started_at.or(Some(found.updated_at)),
        });
    }
    if let Some(reply) = found.last_message.as_deref().and_then(clean::clean_assistant_text) {
        seq += 1;
        messages.push(TranscriptMessage {
            id: format!("summary-{seq}"),
            seq,
            role: "assistant".to_string(),
            blocks: vec![TranscriptBlock::Text { text: reply }],
            model: found.model,
            effort: found.effort,
            timestamp: Some(found.updated_at),
        });
    }
    let (sliced, next_cursor, has_more) = match window {
        paging::Window::Before(before) => {
            let (taken, has_more) = paging::slice_before(messages, before, limit);
            let next_cursor = taken.last().map(|item| item.seq.to_string());
            (taken, next_cursor, has_more)
        }
        paging::Window::After(after) => parsers::slice_tail(messages, limit, Some(after)),
        paging::Window::Latest => parsers::slice_tail(messages, limit, None),
    };
    TranscriptTail {
        provider: provider.to_string(),
        session_id: session_id.to_string(),
        mode: "summary".to_string(),
        messages: sliced,
        next_cursor,
        has_more,
    }
}
