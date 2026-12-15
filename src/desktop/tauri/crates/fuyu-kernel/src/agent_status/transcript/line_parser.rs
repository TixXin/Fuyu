use std::collections::HashMap;

use serde_json::Value;

use super::{
    clean::should_skip_claude_record,
    locate::TranscriptFormat,
    parsers::{
        feed_antigravity_record, feed_claude_record, feed_codex_record, feed_cursor_record, feed_workbuddy_record,
        non_empty_str, timestamp_of, CodexCalls,
    },
    tool_detail, TranscriptMessage,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TurnEnd {
    Done,
    Abort,
}

#[derive(Default)]
pub(super) struct LineOutcome {
    pub(super) message: Option<TranscriptMessage>,
    pub(super) turn_end: Option<TurnEnd>,
}

enum ParserState {
    Claude {
        started: HashMap<String, i64>,
    },
    Antigravity,
    Codex {
        current_model: Option<String>,
        current_effort: Option<String>,
        calls: CodexCalls,
    },
    Workbuddy,
    Cursor,
}

pub(super) struct LineParser {
    state: ParserState,
    seq: u64,
}

impl LineParser {
    pub(super) fn new(format: TranscriptFormat, start_seq: u64) -> Option<Self> {
        let state = match format {
            TranscriptFormat::ClaudeJsonl => ParserState::Claude { started: HashMap::new() },
            TranscriptFormat::AntigravityJsonl => ParserState::Antigravity,
            TranscriptFormat::CodexJsonl => ParserState::Codex {
                current_model: None,
                current_effort: None,
                calls: CodexCalls::default(),
            },
            TranscriptFormat::WorkbuddyJsonl => ParserState::Workbuddy,
            TranscriptFormat::CursorJsonl => ParserState::Cursor,
            TranscriptFormat::DshCheckpoint => return None,
        };
        Some(Self { state, seq: start_seq })
    }

    pub(super) fn set_seq(&mut self, seq: u64) {
        self.seq = seq;
    }

    pub(super) fn seed_from_tail(&mut self, tail_text: &str) {
        let saved_seq = self.seq;
        match &mut self.state {
            ParserState::Claude { started } => seed_claude(started, tail_text),
            ParserState::Codex { current_model, current_effort, calls } => {
                seed_codex(current_model, current_effort, calls, tail_text);
            }
            ParserState::Antigravity | ParserState::Workbuddy | ParserState::Cursor => {}
        }
        self.seq = saved_seq;
    }

    pub(super) fn feed_line(&mut self, line: &str) -> LineOutcome {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return LineOutcome::default();
        };
        match &mut self.state {
            ParserState::Claude { started } => feed_claude_record(&record, &mut self.seq, started),
            ParserState::Antigravity => feed_antigravity_record(&record, &mut self.seq),
            ParserState::Codex { current_model, current_effort, calls } => {
                feed_codex_record(&record, &mut self.seq, current_model, current_effort, calls)
            }
            ParserState::Workbuddy => feed_workbuddy_record(&record, &mut self.seq),
            ParserState::Cursor => feed_cursor_record(&record, &mut self.seq),
        }
    }

    pub(super) fn parse_all(&mut self, text: &str) -> Vec<TranscriptMessage> {
        let mut out = Vec::new();
        for line in text.lines() {
            if let Some(message) = self.feed_line(line).message {
                out.push(message);
            }
        }
        out
    }
}

fn seed_claude(started: &mut HashMap<String, i64>, tail_text: &str) {
    for record in tail_text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let kind = record["type"].as_str().unwrap_or_default();
        if !matches!(kind, "user" | "assistant") || should_skip_claude_record(&record) {
            continue;
        }
        let Some(items) = record["message"]["content"].as_array() else {
            continue;
        };
        let ts = timestamp_of(&record["timestamp"]);
        for item in items {
            match item["type"].as_str().unwrap_or_default() {
                "tool_use" => {
                    if let (Some(id), Some(at)) = (non_empty_str(&item["id"]), ts) {
                        started.insert(id, at);
                    }
                }
                "tool_result" => {
                    if let Some(id) = non_empty_str(&item["tool_use_id"]) {
                        started.remove(&id);
                    }
                }
                _ => {}
            }
        }
    }
}

fn seed_codex(
    current_model: &mut Option<String>,
    current_effort: &mut Option<String>,
    calls: &mut CodexCalls,
    tail_text: &str,
) {
    for record in tail_text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let kind = record["type"].as_str().unwrap_or_default();
        let payload = &record["payload"];
        let payload_kind = payload["type"].as_str().unwrap_or_default();
        if kind == "turn_context" {
            if let Some(model) = non_empty_str(&payload["model"]) {
                *current_model = Some(model);
            }
            if let Some(effort) = non_empty_str(&payload["effort"]) {
                *current_effort = Some(effort);
            }
        } else if kind == "event_msg" {
            if let Some(detail) = tool_detail::codex_event(payload) {
                calls.finished(non_empty_str(&payload["call_id"]), detail);
            }
        } else if kind == "response_item" {
            match payload_kind {
                "function_call" | "custom_tool_call" => {
                    let call_id = non_empty_str(&payload["call_id"]).or_else(|| non_empty_str(&payload["id"]));
                    calls.opened(call_id);
                }
                "function_call_output" | "custom_tool_call_output" => {
                    let call_id = non_empty_str(&payload["call_id"]);
                    let _ = calls.closed(call_id.as_deref());
                }
                _ => {}
            }
        }
    }
}
