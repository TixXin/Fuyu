use std::{
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};

use plugin_base::ServeError;
use serde::Serialize;
use serde_json::Value;

use super::{
    locate::{self, TranscriptFormat},
    parsers::tool_result_text,
    redact_secrets, truncate_utf8,
};

const METHOD: &str = "agents.transcript.toolOutput";
pub(super) const DEFAULT_OUTPUT_BYTES: usize = 64 * 1024;
pub(super) const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
const MAX_CALL_ID_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolOutput {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    pub(crate) call_id: String,
    pub(crate) found: bool,
    pub(crate) output: String,
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) total_bytes: u64,
    pub(crate) truncated: bool,
}

fn claude_output(record: &Value, call_id: &str) -> Option<String> {
    if record["type"].as_str() != Some("user") {
        return None;
    }
    record["message"]["content"]
        .as_array()?
        .iter()
        .find(|item| item["type"].as_str() == Some("tool_result") && item["tool_use_id"].as_str() == Some(call_id))
        .map(|item| tool_result_text(&item["content"]))
}

fn codex_output(record: &Value, call_id: &str) -> Option<String> {
    let payload = &record["payload"];
    let kind = payload["type"].as_str()?;
    let matches = matches!(kind, "function_call_output" | "custom_tool_call_output") && payload["call_id"].as_str() == Some(call_id);
    matches.then(|| tool_result_text(&payload["output"]))
}

fn find_output(path: &Path, format: TranscriptFormat, call_id: &str) -> Option<String> {
    let reader = BufReader::new(File::open(path).ok()?);
    let mut found = None;
    for line in reader.split(b'\n').map_while(Result::ok) {
        if !line.windows(call_id.len()).any(|window| window == call_id.as_bytes()) {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        let output = match format {
            TranscriptFormat::ClaudeJsonl => claude_output(&record, call_id),
            TranscriptFormat::CodexJsonl => codex_output(&record, call_id),
            _ => None,
        };
        if output.is_some() {
            found = output;
        }
    }
    found
}

pub(super) fn tool_output_in(
    home_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
    call_id: &str,
    max_bytes: Option<usize>,
) -> Result<ToolOutput, ServeError> {
    if provider.trim().is_empty() || !locate::valid_session_id(session_id) {
        return Err(ServeError::bad_params(METHOD, "provider and sessionId must be valid non-empty strings"));
    }
    if call_id.trim().is_empty() || call_id.chars().count() > MAX_CALL_ID_CHARS {
        return Err(ServeError::bad_params(METHOD, "callId must be a non-empty string of at most 200 characters"));
    }
    let limit = max_bytes.unwrap_or(DEFAULT_OUTPUT_BYTES).clamp(1, MAX_OUTPUT_BYTES);
    let raw = locate::locate_transcript(home_dir, agent_dir, provider, session_id)
        .filter(|located| matches!(located.format, TranscriptFormat::ClaudeJsonl | TranscriptFormat::CodexJsonl))
        .and_then(|located| find_output(&located.path, located.format, call_id));
    let redacted = raw.map(|text| redact_secrets(text.trim()));
    let total_bytes = redacted.as_ref().map_or(0, |text| text.len() as u64);
    let (output, truncated) = redacted.as_deref().map_or((String::new(), false), |text| truncate_utf8(text, limit));
    Ok(ToolOutput {
        provider: provider.to_string(),
        session_id: session_id.to_string(),
        call_id: call_id.to_string(),
        found: redacted.is_some(),
        output,
        total_bytes,
        truncated,
    })
}
