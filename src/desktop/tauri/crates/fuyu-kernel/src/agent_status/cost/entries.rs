use serde::Deserialize;
use serde_json::Value;

use crate::agent_status::parse_timestamp_ms;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::agent_status) struct Tokens {
    pub(in crate::agent_status) input: u64,
    pub(in crate::agent_status) output: u64,
    pub(in crate::agent_status) cache_write: u64,
    pub(in crate::agent_status) cache_write_hour: u64,
    pub(in crate::agent_status) cache_read: u64,
}

impl Tokens {
    pub(super) fn is_empty(&self) -> bool {
        self.input == 0 && self.output == 0 && self.cache_write == 0 && self.cache_write_hour == 0 && self.cache_read == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::agent_status) struct Entry {
    pub(in crate::agent_status) at_ms: i64,
    pub(super) model: String,
    pub(super) cwd: Option<String>,
    pub(in crate::agent_status) tokens: Tokens,
    pub(super) fast: bool,
    pub(super) cost_usd: Option<f64>,
    pub(in crate::agent_status) key: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::agent_status) struct ClaudeState {
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeCwdOnly {
    cwd: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeLine {
    timestamp: Option<String>,
    cwd: Option<String>,
    message: Option<ClaudeMessage>,
    #[serde(rename = "costUSD")]
    cost_usd: Option<f64>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeUsage>,
}

#[derive(Deserialize)]
struct ClaudeUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation: Option<CacheCreation>,
    speed: Option<String>,
}

#[derive(Deserialize)]
struct CacheCreation {
    ephemeral_1h_input_tokens: Option<u64>,
}

fn clean_cwd(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|cwd| !cwd.is_empty()).map(str::to_string)
}

pub(in crate::agent_status) fn claude_entry(state: &mut ClaudeState, line: &str) -> Option<Entry> {
    if !line.contains("\"usage\"") || !line.contains("\"output_tokens\"") {
        if state.cwd.is_none() && line.contains("\"cwd\"") {
            if let Ok(parsed) = serde_json::from_str::<ClaudeCwdOnly>(line) {
                state.cwd = clean_cwd(parsed.cwd.as_deref());
            }
        }
        return None;
    }
    let line = serde_json::from_str::<ClaudeLine>(line).ok()?;
    let found_cwd = clean_cwd(line.cwd.as_deref());
    if let Some(cwd) = &found_cwd {
        state.cwd = Some(cwd.clone());
    }
    let message = line.message?;
    let usage = message.usage?;
    let (input, output) = (usage.input_tokens?, usage.output_tokens?);
    let at_ms = parse_timestamp_ms(line.timestamp.as_deref()?)?;
    let written = usage.cache_creation_input_tokens.unwrap_or(0);
    let hour = usage.cache_creation.and_then(|split| split.ephemeral_1h_input_tokens).unwrap_or(0).min(written);
    let key = match (&message.id, &line.request_id) {
        (Some(id), Some(request)) => Some(format!("{id}:{request}")),
        _ => None,
    };
    Some(Entry {
        at_ms,
        model: message.model.unwrap_or_default(),
        cwd: found_cwd.or_else(|| state.cwd.clone()),
        tokens: Tokens { input, output, cache_write: written - hour, cache_write_hour: hour, cache_read: usage.cache_read_input_tokens.unwrap_or(0) },
        fast: usage.speed.as_deref() == Some("fast"),
        cost_usd: line.cost_usd.filter(|cost| cost.is_finite() && *cost >= 0.0),
        key,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CodexTotals {
    input: u64,
    cached: u64,
    written: u64,
    output: u64,
}

impl CodexTotals {
    fn read(value: &Value) -> Option<Self> {
        let count = |key: &str| value[key].as_u64();
        let input = count("input_tokens")?;
        let cached = count("cached_input_tokens").or_else(|| count("cache_read_input_tokens")).unwrap_or(0);
        Some(Self { input, cached, written: count("cache_write_input_tokens").unwrap_or(0), output: count("output_tokens").unwrap_or(0) })
    }

    fn minus(self, earlier: Option<Self>) -> Self {
        let earlier = earlier.unwrap_or_default();
        Self {
            input: self.input.saturating_sub(earlier.input),
            cached: self.cached.saturating_sub(earlier.cached),
            written: self.written.saturating_sub(earlier.written),
            output: self.output.saturating_sub(earlier.output),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::agent_status) struct CodexState {
    model: Option<String>,
    cwd: Option<String>,
    totals: Option<CodexTotals>,
}

pub(super) const CODEX_FALLBACK_MODEL: &str = "gpt-5";

fn head_has(line: &str, needle: &str) -> bool {
    let end = line.char_indices().nth(200).map_or(line.len(), |(index, _)| index);
    line[..end].contains(needle)
}

pub(in crate::agent_status) fn codex_entry(state: &mut CodexState, line: &str) -> Option<Entry> {
    let session_meta = head_has(line, "\"session_meta\"");
    let turn = head_has(line, "\"turn_context\"");
    if !session_meta && !turn && !(head_has(line, "\"event_msg\"") && line.contains("\"token_count\"")) {
        return None;
    }
    let value = serde_json::from_str::<Value>(line).ok()?;
    let payload = &value["payload"];
    let text = |value: &Value| value.as_str().map(str::trim).filter(|item| !item.is_empty()).map(str::to_string);
    if value["type"] == "session_meta" {
        if let Some(cwd) = text(&payload["cwd"]) {
            state.cwd = Some(cwd);
        }
        return None;
    }
    if value["type"] == "turn_context" {
        if let Some(found) = text(&payload["model"]) {
            state.model = Some(found);
        }
        if let Some(cwd) = text(&payload["cwd"]) {
            state.cwd = Some(cwd);
        }
        return None;
    }
    if value["type"] != "event_msg" || payload["type"] != "token_count" {
        return None;
    }
    let info = &payload["info"];
    let total = CodexTotals::read(&info["total_token_usage"]);
    if total.is_some() && total == state.totals {
        return None;
    }
    let last = CodexTotals::read(&info["last_token_usage"]);
    let delta = last.or_else(|| total.map(|total| total.minus(state.totals)))?;
    if total.is_some() {
        state.totals = total;
    }
    let at_ms = parse_timestamp_ms(value["timestamp"].as_str()?)?;
    let cached = delta.cached.min(delta.input);
    let written = delta.written.min(delta.input - cached);
    let tokens = Tokens { input: delta.input - cached - written, output: delta.output, cache_write: written, cache_read: cached, ..Tokens::default() };
    if tokens.is_empty() {
        return None;
    }
    let found = text(&info["model"]).or_else(|| text(&payload["model"]));
    if let Some(found) = &found {
        state.model = Some(found.clone());
    }
    Some(Entry {
        at_ms,
        model: found.or_else(|| state.model.clone()).unwrap_or_else(|| CODEX_FALLBACK_MODEL.to_string()),
        cwd: state.cwd.clone(),
        tokens,
        fast: false,
        cost_usd: None,
        key: None,
    })
}
