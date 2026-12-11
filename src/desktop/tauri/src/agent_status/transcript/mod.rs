use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};

use super::host::{dirs, local_and_remote, switched_on};
use crate::system::windows_home_dir;

mod locate;
mod parsers;
mod tool_detail;
mod tool_output;
mod watch;

pub(crate) use tool_detail::{ResultDetail, ToolEdit};
pub(crate) use tool_output::ToolOutput;
#[cfg(test)]
use tool_output::tool_output_in;

#[cfg(test)]
mod tests;

pub(super) const MAX_TOOL_RESULT_BYTES: usize = 8 * 1024;
pub(super) const MAX_TOOL_INPUT_BYTES: usize = 4 * 1024;
pub(super) const MAX_THINKING_BYTES: usize = 1024;
pub(super) const DEFAULT_LIMIT: usize = 50;
pub(super) const MAX_LIMIT: usize = 200;
const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;
const DEFAULT_SUMMARY_WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum TranscriptBlock {
    Text {
        text: String,
    },
    Thinking {
        summary: String,
    },
    #[serde(rename_all = "camelCase")]
    ToolUse {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        call_id: Option<String>,
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        input: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        edit: Option<ToolEdit>,
    },
    #[serde(rename_all = "camelCase")]
    ToolResult {
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
        call_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranscriptMessage {
    pub(crate) id: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) seq: u64,
    pub(crate) role: String,
    pub(crate) blocks: Vec<TranscriptBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional, type = "number"))]
    pub(crate) timestamp: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranscriptTail {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    pub(crate) mode: String,
    pub(crate) messages: Vec<TranscriptMessage>,
    pub(crate) next_cursor: Option<String>,
    pub(crate) has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranscriptWatchEntry {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    #[serde(default)]
    #[cfg_attr(test, ts(optional))]
    pub(crate) cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranscriptWatch {
    pub(crate) watching: bool,
    pub(crate) subscriptions: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranscriptAppended {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    pub(crate) messages: Vec<TranscriptMessage>,
    pub(crate) next_cursor: Option<String>,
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

pub(super) fn valid_session_id(session_id: &str) -> bool {
    locate::valid_session_id(session_id)
}

pub(super) fn has_transcript(home_dir: &Path, agent_dir: &Path, provider: &str, session_id: &str) -> bool {
    locate::valid_session_id(session_id) && locate::locate_transcript(home_dir, agent_dir, provider, session_id).is_some()
}

fn parse_located(located: &locate::LocatedTranscript) -> Option<Vec<TranscriptMessage>> {
    let text = read_bounded_file(&located.path)?;
    Some(match located.format {
        locate::TranscriptFormat::ClaudeJsonl => parsers::parse_claude_jsonl(&text),
        locate::TranscriptFormat::AntigravityJsonl => parsers::parse_antigravity_jsonl(&text),
        locate::TranscriptFormat::CodexJsonl => parsers::parse_codex_jsonl(&text),
        locate::TranscriptFormat::DshCheckpoint => parsers::parse_dsh_checkpoint(&text),
        locate::TranscriptFormat::WorkbuddyJsonl => parsers::parse_workbuddy_jsonl(&text),
        locate::TranscriptFormat::CursorJsonl => parsers::parse_cursor_jsonl(&text),
    })
}

pub(super) fn tail_in(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    limit: Option<usize>,
    cursor: Option<&str>,
) -> Result<TranscriptTail, ServeError> {
    if provider.trim().is_empty() || session_id.trim().is_empty() {
        return Err(ServeError::bad_params("agents.transcript.tail", "provider and sessionId must be non-empty strings"));
    }
    if !locate::valid_session_id(session_id) {
        return Err(ServeError::bad_params("agents.transcript.tail", "sessionId contains invalid path characters"));
    }
    let parsed_cursor = match cursor {
        Some(raw) if !raw.is_empty() => Some(
            raw.parse::<u64>()
                .map_err(|_| ServeError::bad_params("agents.transcript.tail", "cursor must be a non-negative integer string"))?,
        ),
        _ => None,
    };
    let effective_limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    if let Some(located) = locate::locate_transcript(home_dir, agent_dir, provider, session_id) {
        if let Some(messages) = parse_located(&located) {
            let (sliced, next_cursor, has_more) = parsers::slice_tail(messages, effective_limit, parsed_cursor);
            return Ok(TranscriptTail {
                provider: provider.to_string(),
                session_id: session_id.to_string(),
                mode: "full".to_string(),
                messages: sliced,
                next_cursor,
                has_more,
            });
        }
    }
    Ok(summary_fallback(home_dir, app_dir, agent_dir, provider, session_id, effective_limit, parsed_cursor))
}

fn summary_fallback(
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    limit: usize,
    cursor: Option<u64>,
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
            next_cursor: cursor.map(|value| value.to_string()),
            has_more: false,
        };
    };
    let mut messages = Vec::new();
    let mut seq = 0u64;
    if let Some(prompt) = found.last_prompt.filter(|text| !text.trim().is_empty()) {
        seq += 1;
        messages.push(TranscriptMessage {
            id: format!("summary-{seq}"),
            seq,
            role: "user".to_string(),
            blocks: vec![TranscriptBlock::Text { text: redact_secrets(&prompt) }],
            model: None,
            effort: None,
            timestamp: found.turn_started_at.or(Some(found.updated_at)),
        });
    }
    if let Some(reply) = found.last_message.filter(|text| !text.trim().is_empty()) {
        seq += 1;
        messages.push(TranscriptMessage {
            id: format!("summary-{seq}"),
            seq,
            role: "assistant".to_string(),
            blocks: vec![TranscriptBlock::Text { text: redact_secrets(&reply) }],
            model: found.model,
            effort: found.effort,
            timestamp: Some(found.updated_at),
        });
    }
    let (sliced, next_cursor, has_more) = parsers::slice_tail(messages, limit, cursor);
    TranscriptTail {
        provider: provider.to_string(),
        session_id: session_id.to_string(),
        mode: "summary".to_string(),
        messages: sliced,
        next_cursor,
        has_more,
    }
}

#[host_service("agents.transcript.tail")]
fn tail_for_host(
    provider: String,
    session_id: String,
    limit: Option<u32>,
    cursor: Option<String>,
) -> Result<TranscriptTail, ServeError> {
    switched_on()?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    tail_in(
        &home_dir,
        &app_dir,
        &agent_dir,
        &provider,
        &session_id,
        limit.map(|value| value as usize),
        cursor.as_deref(),
    )
}

#[host_service("agents.transcript.toolOutput")]
fn tool_output_for_host(
    provider: String,
    session_id: String,
    call_id: String,
    max_bytes: Option<u32>,
) -> Result<ToolOutput, ServeError> {
    switched_on()?;
    let (_, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    tool_output::tool_output_in(&home_dir, &agent_dir, &provider, &session_id, &call_id, max_bytes.map(|value| value as usize))
}

#[host_service("agents.transcript.watch")]
fn watch_for_host(
    call: &plugin_base::Call,
    subscriptions: Vec<TranscriptWatchEntry>,
) -> Result<TranscriptWatch, ServeError> {
    let connection_id = call.connection_id();
    if !subscriptions.is_empty() && !call.peer_gone() {
        switched_on()?;
    }
    let active = if call.peer_gone() { Vec::new() } else { subscriptions };
    let (count, needs_hook) = watch::set_subscriptions(connection_id, active)?;
    if needs_hook {
        call.on_peer_gone(move || watch::on_connection_gone(connection_id));
    }
    Ok(TranscriptWatch {
        watching: count > 0,
        subscriptions: count,
    })
}
