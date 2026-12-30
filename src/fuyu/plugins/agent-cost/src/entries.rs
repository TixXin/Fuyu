use std::sync::Arc;

use serde_json::Value;

use crate::day::parse_timestamp_ms;

pub const CODEX_FALLBACK_MODEL: &str = "gpt-5";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentSource {
    #[default]
    Claude,
    Codex,
}

impl AgentSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn parse(raw: Option<&str>) -> Self {
        match raw {
            Some("codex") => Self::Codex,
            _ => Self::Claude,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_write_hour: u64,
    pub cache_read: u64,
}

impl Tokens {
    pub fn is_empty(&self) -> bool {
        self.input == 0
            && self.output == 0
            && self.cache_write == 0
            && self.cache_write_hour == 0
            && self.cache_read == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostEntry {
    pub at_ms: i64,
    pub model: Arc<str>,
    pub cwd: Option<Arc<str>>,
    pub tokens: Tokens,
    pub fast: bool,
    pub cost_usd: Option<f64>,
    pub key: Option<u64>,
}

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClaudeState {
    pub cwd: Option<String>,
}

fn clean_str(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn claude_entry(state: &mut ClaudeState, line: &str) -> Option<CostEntry> {
    if !line.contains("\"usage\"") || !line.contains("\"output_tokens\"") {
        if state.cwd.is_none()
            && line.contains("\"cwd\"")
            && let Ok(parsed) = serde_json::from_str::<Value>(line)
        {
            state.cwd = clean_str(&parsed["cwd"]);
        }
        return None;
    }
    let parsed = serde_json::from_str::<Value>(line).ok()?;
    let found_cwd = clean_str(&parsed["cwd"]);
    if let Some(cwd) = &found_cwd {
        state.cwd = Some(cwd.clone());
    }
    let message = parsed.get("message")?;
    let usage = message.get("usage")?;
    let input = usage["input_tokens"].as_u64()?;
    let output = usage["output_tokens"].as_u64()?;
    let at_ms = parse_timestamp_ms(parsed["timestamp"].as_str()?)?;
    let written = usage["cache_creation_input_tokens"].as_u64().unwrap_or(0);
    let hour = usage["cache_creation"]["ephemeral_1h_input_tokens"]
        .as_u64()
        .unwrap_or(0)
        .min(written);
    let key = match (message["id"].as_str(), parsed["requestId"].as_str()) {
        (Some(id), Some(req)) if !id.is_empty() && !req.is_empty() => Some(fnv1a_64(format!("{id}:{req}").as_bytes())),
        _ => None,
    };
    Some(CostEntry {
        at_ms,
        model: message["model"].as_str().unwrap_or_default().into(),
        cwd: found_cwd.or_else(|| state.cwd.clone()).map(Into::into),
        tokens: Tokens {
            input,
            output,
            cache_write: written - hour,
            cache_write_hour: hour,
            cache_read: usage["cache_read_input_tokens"].as_u64().unwrap_or(0),
        },
        fast: usage["speed"].as_str() == Some("fast"),
        cost_usd: parsed["costUSD"]
            .as_f64()
            .filter(|cost| cost.is_finite() && *cost >= 0.0),
        key,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodexTotals {
    pub input: u64,
    pub cached: u64,
    pub written: u64,
    pub output: u64,
}

impl CodexTotals {
    fn read(value: &Value) -> Option<Self> {
        let count = |key: &str| value[key].as_u64();
        let input = count("input_tokens")?;
        let cached = count("cached_input_tokens")
            .or_else(|| count("cache_read_input_tokens"))
            .unwrap_or(0);
        Some(Self {
            input,
            cached,
            written: count("cache_write_input_tokens").unwrap_or(0),
            output: count("output_tokens").unwrap_or(0),
        })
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodexState {
    pub model: Option<String>,
    pub cwd: Option<String>,
    pub totals: Option<CodexTotals>,
}

fn edge_has(line: &str, needle: &str) -> bool {
    const EDGE: usize = 512;
    if line.len() <= EDGE * 2 {
        return line.contains(needle);
    }
    let head_end = line.floor_char_boundary(EDGE);
    let tail_start = line.ceil_char_boundary(line.len() - EDGE);
    line[..head_end].contains(needle) || line[tail_start..].contains(needle)
}

pub fn codex_entry(state: &mut CodexState, line: &str) -> Option<CostEntry> {
    let session_meta = edge_has(line, "\"session_meta\"");
    let turn = edge_has(line, "\"turn_context\"");
    if !session_meta
        && !turn
        && !(edge_has(line, "\"event_msg\"") && line.contains("\"token_count\""))
    {
        return None;
    }
    let value = serde_json::from_str::<Value>(line).ok()?;
    let payload = &value["payload"];
    if value["type"] == "session_meta" {
        if let Some(cwd) = clean_str(&payload["cwd"]) {
            state.cwd = Some(cwd);
        }
        return None;
    }
    if value["type"] == "turn_context" {
        if let Some(found) = clean_str(&payload["model"]) {
            state.model = Some(found);
        }
        if let Some(cwd) = clean_str(&payload["cwd"]) {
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
    let tokens = Tokens {
        input: delta.input - cached - written,
        output: delta.output,
        cache_write: written,
        cache_write_hour: 0,
        cache_read: cached,
    };
    if tokens.is_empty() {
        return None;
    }
    let found = clean_str(&info["model"]).or_else(|| clean_str(&payload["model"]));
    if let Some(found) = &found {
        state.model = Some(found.clone());
    }
    Some(CostEntry {
        at_ms,
        model: found
            .or_else(|| state.model.clone())
            .unwrap_or_else(|| CODEX_FALLBACK_MODEL.to_owned())
            .into(),
        cwd: state.cwd.as_deref().map(Into::into),
        tokens,
        fast: false,
        cost_usd: None,
        key: None,
    })
}
