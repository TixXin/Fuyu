use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use super::session_host::SessionHost;
use super::session_mode::{claude_permission_mode, claude_subagent_calls, claude_tool_results, codex_permission_mode};
use super::background_tasks::{ended_tasks, started_tasks};
use super::context_window::{claude_percent, claude_window, codex_percent};
use super::reply_text::reply_ending;
use super::title::{display_title, prompt_title, user_prompt_in_record};
use super::todo_list::{claude_todo_list, codex_plan, unfinished, TodoProgress};
use super::tool_call::{claude_tool_call, codex_tool_call, ToolCall};

pub(super) const LAST_MESSAGE_MAX_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionSummary {
    pub(super) provider: &'static str,
    pub(super) session_id: String,
    pub(super) cwd: Option<String>,
    pub(super) title: Option<String>,
    pub(super) title_source: Option<&'static str>,
    pub(super) model: Option<String>,
    pub(super) effort: Option<String>,
    pub(super) phase: &'static str,
    pub(super) last_message: Option<String>,
    pub(super) reply_marker: Option<&'static str>,
    pub(super) reply_asks: bool,
    pub(super) updated_at: i64,
    pub(super) host: Option<SessionHost>,
    pub(super) turn_started_at: Option<i64>,
    pub(super) last_prompt: Option<String>,
    pub(super) current_tool: Option<ToolCall>,
    pub(super) permission_mode: Option<&'static str>,
    pub(super) subagents: u32,
    pub(super) background_tasks: u32,
    pub(super) compacting: bool,
    pub(super) todos: Option<TodoProgress>,
    pub(super) closed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) remote_host: Option<String>,
    pub(super) context_tokens: Option<u64>,
    pub(super) context_percent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) parent_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum TurnState {
    #[default]
    Unknown,
    Working,
    AwaitingUser,
    Done,
    Failed,
}

const USER_BLOCKING_TOOLS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct SessionTail {
    pub(super) session_id: Option<String>,
    pub(super) cwd: Option<String>,
    pub(super) title: Option<String>,
    pub(super) custom_title: Option<String>,
    pub(super) model: Option<String>,
    pub(super) effort: Option<String>,
    pub(super) last_message: Option<String>,
    pub(super) reply_marker: Option<&'static str>,
    pub(super) reply_asks: bool,
    pub(super) state: TurnState,
    pub(super) turn_started_at: Option<i64>,
    pub(super) earliest_turn_at: Option<i64>,
    pub(super) last_prompt: Option<String>,
    pub(super) current_tool: Option<ToolCall>,
    pub(super) permission_mode: Option<&'static str>,
    pub(super) subagents: u32,
    pub(super) background_tasks: u32,
    pub(super) todos: Option<TodoProgress>,
    todos_seen: bool,
    pub(super) context_tokens: Option<u64>,
    pub(super) context_percent: Option<u8>,
}

impl SessionTail {
    pub(super) fn take_reply(&mut self, text: &str) {
        let ending = reply_ending(text);
        self.reply_marker = ending.marker;
        self.reply_asks = ending.asks;
        self.last_message = ending.message;
    }

    pub(super) fn settle(mut self) -> Self {
        if !matches!(self.state, TurnState::Working | TurnState::AwaitingUser) {
            self.current_tool = None;
            self.subagents = 0;
        }
        self
    }
}

pub(crate) fn parse_timestamp_ms(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let bytes = text.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || !matches!(bytes[10], b'T' | b' ') {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut rest = &text[19..];
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.chars().take_while(char::is_ascii_digit).count();
        let first3: String = fraction[..digits].chars().chain("000".chars()).take(3).collect();
        millis = first3.parse::<i64>().ok()?;
        rest = &fraction[digits..];
    }
    let offset_minutes = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] { b'+' => 1, b'-' => -1, _ => return None };
            let digits: String = rest[1..].chars().filter(char::is_ascii_digit).collect();
            if digits.len() != 4 { return None; }
            sign * (digits[..2].parse::<i64>().ok()? * 60 + digits[2..].parse::<i64>().ok()?)
        }
    };
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000 + millis)
}

pub(super) fn session_phase(state: TurnState, idle_ms: i64, stale_after_ms: i64) -> &'static str {
    match state {
        TurnState::Failed => "failed",
        TurnState::Working if idle_ms >= stale_after_ms => "stale",
        TurnState::Working => "running",
        TurnState::AwaitingUser => "waiting",
        TurnState::Done | TurnState::Unknown => "completed",
    }
}

pub(super) fn expire_stale_background(summary: &mut AgentSessionSummary, now: i64, stale_after_ms: i64) {
    if summary.closed {
        summary.background_tasks = 0;
        if summary.reply_marker == Some("background") {
            summary.reply_marker = None;
        }
        return;
    }
    if summary.phase == "completed"
        && summary.reply_marker == Some("background")
        && summary.background_tasks == 0
        && summary.subagents == 0
        && now - summary.updated_at >= stale_after_ms
    {
        summary.reply_marker = None;
    }
}

pub(super) fn claude_turn_started_at(tail: &str) -> Option<i64> {
    let mut fallback: Option<i64> = None;
    let mut seen_turn_record = false;
    let mut hit_prev_turn = false;
    for record in tail.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let kind = record["type"].as_str().unwrap_or_default();
        if !matches!(kind, "user" | "assistant") || record["isMeta"] == Value::Bool(true) {
            continue;
        }
        let ts = record["timestamp"].as_str().and_then(parse_timestamp_ms);
        if kind == "assistant" {
            if seen_turn_record && is_claude_turn_end(&record["message"]) {
                hit_prev_turn = true;
            }
            seen_turn_record = true;
            continue;
        }
        if user_prompt_in_record(&record.to_string()).is_some() {
            return ts;
        }
        if !hit_prev_turn && fallback.is_none() && is_claude_turn_trigger(&record) {
            fallback = ts;
        }
        seen_turn_record = true;
    }
    fallback
}

fn is_claude_turn_end(message: &Value) -> bool {
    matches!(message["stop_reason"].as_str(), Some("end_turn" | "stop_sequence" | "max_tokens" | "refusal"))
}

fn is_claude_turn_trigger(record: &Value) -> bool {
    match &record["message"]["content"] {
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(blocks) => !blocks.is_empty() && !blocks.iter().any(|block| block["type"] == "tool_result"),
        _ => false,
    }
}

pub(super) fn parse_claude_tail(tail: &str) -> SessionTail {
    let mut result = SessionTail::default();
    let mut answered = HashSet::new();
    let mut ended: HashSet<String> = HashSet::new();
    let mut seen_turn_record = false;
    let mut turn_boundary_hit = false;
    for (line, record) in tail
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok().map(|record| (line, record)))
    {
        ended.extend(ended_tasks(line).into_iter().map(str::to_string));
        let kind = record["type"].as_str().unwrap_or_default();
        if result.permission_mode.is_none() {
            result.permission_mode = record["permissionMode"].as_str().map(claude_permission_mode);
        }
        if result.title.is_none() && kind == "ai-title" {
            result.title = record["aiTitle"].as_str().and_then(display_title);
        }
        if result.custom_title.is_none() && kind == "custom-title" {
            result.custom_title = record["customTitle"].as_str().and_then(display_title);
        }
        if result.session_id.is_none() {
            result.session_id = string_field(&record, "sessionId");
        }
        if result.cwd.is_none() {
            result.cwd = string_field(&record, "cwd");
        }
        if !matches!(kind, "user" | "assistant") || record["isMeta"] == Value::Bool(true) {
            continue;
        }
        let message = &record["message"];
        let record_ts = record["timestamp"].as_str().and_then(parse_timestamp_ms);
        if kind == "assistant" {
            if !turn_boundary_hit && seen_turn_record && is_claude_turn_end(message) {
                turn_boundary_hit = true;
            }
            if !turn_boundary_hit && record_ts.is_some() {
                result.earliest_turn_at = record_ts;
            }
            let model = message["model"]
                .as_str()
                .filter(|model| *model != "<synthetic>");
            if result.model.is_none() {
                result.model = model.map(claude_model_label);
            }
            if result.effort.is_none() && model.is_some() {
                result.effort = string_field(&record, "effort");
            }
            if let Some(model) = model.filter(|_| result.context_tokens.is_none()) {
                result.context_tokens = claude_context_tokens(&message["usage"]);
                result.context_percent = result.context_tokens.zip(claude_window(model)).and_then(|(tokens, window)| claude_percent(tokens, window));
            }
            if result.last_message.is_none() {
                if let Some(text) = text_blocks(&message["content"]) {
                    result.take_reply(&text);
                }
            }
            if result.current_tool.is_none() && result.last_prompt.is_none() {
                result.current_tool = claude_tool_call(&message["content"]);
            }
            if !result.todos_seen {
                if let Some(list) = claude_todo_list(&message["content"]) {
                    result.todos_seen = true;
                    result.todos = unfinished(Some(list));
                }
            }
            if result.last_prompt.is_none() {
                let running = claude_subagent_calls(&message["content"]).filter(|id| !answered.contains(*id)).count();
                result.subagents += u32::try_from(running).unwrap_or(0);
            }
        }
        if kind == "user" && result.last_prompt.is_none() {
            answered.extend(claude_tool_results(&message["content"]).map(str::to_string));
            let running = started_tasks(&message["content"]).into_iter().filter(|id| !ended.contains(id)).count();
            result.background_tasks += u32::try_from(running).unwrap_or(0);
        }
        if result.state == TurnState::Unknown {
            result.state = claude_turn_state(kind, &record);
        }
        if kind == "user" {
            if result.last_prompt.is_none() {
                if let Some(prompt) = user_prompt_in_record(&record.to_string()) {
                    result.last_prompt = Some(prompt);
                    result.turn_started_at = record_ts;
                }
            }
            if !turn_boundary_hit {
                if record_ts.is_some() {
                    result.earliest_turn_at = record_ts;
                }
                if is_claude_turn_trigger(&record) {
                    turn_boundary_hit = true;
                }
            }
        }
        seen_turn_record = true;
    }
    result.settle()
}

fn claude_turn_state(kind: &str, record: &Value) -> TurnState {
    let message = &record["message"];
    if kind == "assistant" {
        if record["isApiErrorMessage"] == Value::Bool(true) {
            return TurnState::Failed;
        }
        return match message["stop_reason"].as_str() {
            Some("end_turn" | "stop_sequence" | "max_tokens" | "refusal") => TurnState::Done,
            _ if calls_user_blocking_tool(&message["content"]) => TurnState::AwaitingUser,
            _ => TurnState::Working,
        };
    }
    let interrupted = text_blocks(&message["content"])
        .or_else(|| message["content"].as_str().map(str::to_string))
        .is_some_and(|text| text.contains("[Request interrupted by user"));
    if interrupted {
        TurnState::Done
    } else {
        TurnState::Working
    }
}

pub(super) fn claude_model_label(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model);
    let Some(rest) = name.split_once("claude-").map(|(_, rest)| rest) else {
        return name.to_string();
    };
    let mut parts = rest.split('-');
    let family = parts.next().unwrap_or_default();
    let version = parts
        .take_while(|part| part.chars().all(|c| c.is_ascii_digit()) && part.len() <= 2)
        .collect::<Vec<_>>()
        .join(".");
    let mut family_chars = family.chars();
    let family = family_chars
        .next()
        .map(|first| first.to_uppercase().chain(family_chars).collect::<String>())
        .unwrap_or_default();
    if version.is_empty() {
        family
    } else {
        format!("{family} {version}")
    }
}

pub(super) fn parse_codex_tail(tail: &str) -> SessionTail {
    let mut result = SessionTail::default();
    for record in tail
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    {
        let payload = &record["payload"];
        let kind = record["type"].as_str().unwrap_or_default();
        let payload_kind = payload["type"].as_str().unwrap_or_default();
        if kind == "turn_context" {
            if result.model.is_none() {
                result.model = string_field(payload, "model");
            }
            if result.effort.is_none() {
                result.effort = string_field(payload, "effort");
            }
            if result.cwd.is_none() {
                result.cwd = string_field(payload, "cwd");
            }
            if result.permission_mode.is_none() {
                result.permission_mode = codex_permission_mode(payload);
            }
        }
        if kind == "response_item" && result.current_tool.is_none() && result.last_prompt.is_none() {
            result.current_tool = codex_tool_call(payload);
        }
        if kind == "response_item" && !result.todos_seen {
            if let Some(plan) = codex_plan(payload) {
                result.todos_seen = true;
                result.todos = unfinished(Some(plan));
            }
        }
        if kind != "event_msg" {
            continue;
        }
        if result.context_tokens.is_none() && payload_kind == "token_count" {
            let info = &payload["info"];
            result.context_tokens = info["last_token_usage"]["total_tokens"].as_u64();
            result.context_percent = result.context_tokens.zip(info["model_context_window"].as_u64()).and_then(|(tokens, window)| codex_percent(tokens, window));
        }
        if result.last_prompt.is_none() && payload_kind == "user_message" {
            result.last_prompt = payload["message"].as_str().and_then(prompt_title);
        }
        if result.last_message.is_none() {
            let text = match payload_kind {
                "agent_message" => payload["message"].as_str(),
                "task_complete" => payload["last_agent_message"].as_str(),
                _ => None,
            };
            if let Some(text) = text {
                result.take_reply(text);
            }
        }
        if result.turn_started_at.is_none() && matches!(payload_kind, "user_message" | "task_started") {
            result.turn_started_at = record["timestamp"].as_str().and_then(parse_timestamp_ms);
        }
        if result.state == TurnState::Unknown {
            result.state = match payload_kind {
                "task_complete" if !payload["error"].is_null() => TurnState::Failed,
                "task_complete" | "turn_aborted" => TurnState::Done,
                "task_started" | "user_message" => TurnState::Working,
                _ => TurnState::Unknown,
            };
        }
    }
    result.settle()
}

pub(super) fn parse_codex_meta(first_line: &str) -> Option<(String, Option<String>)> {
    let record = serde_json::from_str::<Value>(first_line).ok()?;
    if record["type"] != "session_meta" {
        return None;
    }
    let payload = &record["payload"];
    let source = &payload["source"];
    if source.get("subagent").is_some() || source.get("internal").is_some() {
        return None;
    }
    let id = string_field(payload, "id").or_else(|| string_field(payload, "session_id"))?;
    Some((id, string_field(payload, "cwd")))
}

pub(super) fn codex_originator(first_line: &str) -> Option<String> {
    let record = serde_json::from_str::<Value>(first_line).ok()?;
    (record["type"] == "session_meta")
        .then(|| string_field(&record["payload"], "originator"))
        .flatten()
}

pub(super) fn codex_user_prompt(line: &str) -> Option<String> {
    if !line.contains("\"user_message\"") {
        return None;
    }
    let record = serde_json::from_str::<Value>(line).ok()?;
    let payload = &record["payload"];
    (record["type"] == "event_msg" && payload["type"] == "user_message")
        .then(|| payload["message"].as_str())
        .flatten()
        .and_then(super::title::prompt_title)
}

pub(super) fn record_cwd(line: &str) -> Option<String> {
    if !line.contains("\"cwd\"") {
        return None;
    }
    let record = serde_json::from_str::<Value>(line).ok()?;
    string_field(&record, "cwd")
}

fn claude_context_tokens(usage: &Value) -> Option<u64> {
    let fields = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"];
    let total: u64 = fields.iter().filter_map(|field| usage[*field].as_u64()).sum();
    (total > 0).then_some(total)
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value[key]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn calls_user_blocking_tool(content: &Value) -> bool {
    content.as_array().is_some_and(|blocks| {
        blocks.iter().any(|block| {
            block["type"] == "tool_use" && block["name"].as_str().is_some_and(|name| USER_BLOCKING_TOOLS.contains(&name))
        })
    })
}

fn text_blocks(content: &Value) -> Option<String> {
    let blocks = content.as_array()?;
    let text = blocks
        .iter()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join(" ");
    (!text.trim().is_empty()).then_some(text)
}
