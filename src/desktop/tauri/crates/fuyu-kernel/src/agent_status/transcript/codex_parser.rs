use std::collections::{HashMap, HashSet};

use serde_json::Value;

use super::{
    super::sessions::codex_message_content_text,
    clean::{clean_assistant_text, clean_user_text},
    codex_failure,
    line_parser::{LineOutcome, TurnEnd},
    parsers::{format_tool_input, format_tool_result, make_thinking, non_empty_str, timestamp_of},
    redact_secrets, tool_detail, ResultDetail, TranscriptBlock, TranscriptMessage,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodexTextOrigin {
    EventMsg,
    ResponseItem,
}

#[derive(Default)]
pub(super) struct CodexCalls {
    open: HashSet<String>,
    by_id: HashMap<String, ResultDetail>,
    unmatched: Vec<ResultDetail>,
    crowded: bool,
}

impl CodexCalls {
    pub(super) fn opened(&mut self, call_id: Option<String>) {
        let Some(id) = call_id else {
            self.crowded = true;
            return;
        };
        if !self.open.is_empty() {
            self.crowded = true;
        }
        self.open.insert(id);
    }

    pub(super) fn finished(&mut self, call_id: Option<String>, detail: ResultDetail) {
        match call_id {
            Some(id) if self.open.contains(&id) => {
                self.by_id.insert(id, detail);
            }
            _ => self.unmatched.push(detail),
        }
    }

    pub(super) fn closed(&mut self, call_id: Option<&str>) -> ResultDetail {
        let Some(id) = call_id else {
            return ResultDetail::default();
        };
        let lone = !self.crowded && self.open.len() == 1 && self.open.contains(id) && self.unmatched.len() == 1;
        let detail = self.by_id.remove(id).or_else(|| lone.then(|| self.unmatched[0])).unwrap_or_default();
        self.open.remove(id);
        if self.open.is_empty() {
            self.unmatched.clear();
            self.by_id.clear();
            self.crowded = false;
        }
        detail
    }
}

#[derive(Default)]
pub(super) struct CodexParserState {
    current_model: Option<String>,
    current_effort: Option<String>,
    calls: CodexCalls,
    last_text: Option<(CodexTextOrigin, &'static str, String)>,
}

impl CodexParserState {
    fn accept_text(&mut self, origin: CodexTextOrigin, role: &'static str, text: String) -> Option<String> {
        if let Some((prev_origin, prev_role, prev_text)) = &self.last_text {
            if *prev_origin != origin && *prev_role == role && *prev_text == text {
                self.last_text = None;
                return None;
            }
        }
        self.last_text = Some((origin, role, text.clone()));
        Some(text)
    }

    pub(super) fn seed(&mut self, tail_text: &str) {
        let mut dummy_seq = 0u64;
        for record in tail_text.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
            let _ = self.feed(&record, &mut dummy_seq);
        }
    }

    pub(super) fn feed(&mut self, record: &Value, seq: &mut u64) -> LineOutcome {
        let kind = record["type"].as_str().unwrap_or_default();
        let payload = &record["payload"];
        let payload_kind = payload["type"].as_str().unwrap_or_default();
        let ts = timestamp_of(&record["timestamp"]);
        if kind == "event_msg" {
            if let Some(detail) = tool_detail::codex_event(payload) {
                self.calls.finished(non_empty_str(&payload["call_id"]), detail);
                return LineOutcome::default();
            }
        }
        if kind == "turn_context" {
            if let Some(model) = non_empty_str(&payload["model"]) {
                self.current_model = Some(model);
            }
            if let Some(effort) = non_empty_str(&payload["effort"]) {
                self.current_effort = Some(effort);
            }
            return LineOutcome::default();
        }
        let mut blocks = Vec::new();
        let mut role = "assistant";
        let mut turn_end = None;
        match (kind, payload_kind) {
            ("event_msg", "user_message") => {
                role = "user";
                if let Some(cleaned) = payload["message"].as_str().and_then(clean_user_text) {
                    if let Some(text) = self.accept_text(CodexTextOrigin::EventMsg, "user", cleaned) {
                        blocks.push(TranscriptBlock::Text { text });
                    }
                }
            }
            ("event_msg", "agent_message") => {
                if let Some(cleaned) = payload["message"].as_str().and_then(clean_assistant_text) {
                    if let Some(text) = self.accept_text(CodexTextOrigin::EventMsg, "assistant", cleaned) {
                        blocks.push(TranscriptBlock::Text { text });
                    }
                }
            }
            ("event_msg", "agent_reasoning") => {
                if let Some(block) = payload["text"].as_str().or_else(|| payload["message"].as_str()).and_then(make_thinking) {
                    blocks.push(block);
                }
            }
            ("event_msg", "task_complete") if !payload["error"].is_null() => {
                self.last_text = None;
                role = "system";
                let msg = payload["error"]
                    .as_str()
                    .or_else(|| payload["error"]["message"].as_str())
                    .unwrap_or("Task failed");
                blocks.push(TranscriptBlock::Error { message: redact_secrets(msg) });
                turn_end = Some(TurnEnd::Abort);
            }
            ("event_msg", "task_complete") => {
                self.last_text = None;
                return LineOutcome { message: None, turn_end: Some(TurnEnd::Done) };
            }
            ("event_msg", "turn_aborted") => {
                self.last_text = None;
                return LineOutcome { message: None, turn_end: Some(TurnEnd::Abort) };
            }
            ("response_item", "message") => {
                let msg_role = match payload["role"].as_str() {
                    Some("user") => "user",
                    Some("assistant") => "assistant",
                    _ => return LineOutcome::default(),
                };
                role = msg_role;
                if msg_role == "assistant" && payload["phase"].as_str() == Some("final_answer") {
                    turn_end = Some(TurnEnd::Done);
                }
                if let Some(raw) = codex_message_content_text(&payload["content"], msg_role == "user") {
                    let cleaned = if msg_role == "user" {
                        clean_user_text(&raw)
                    } else {
                        clean_assistant_text(&raw)
                    };
                    if let Some(cleaned) = cleaned {
                        if let Some(text) = self.accept_text(CodexTextOrigin::ResponseItem, msg_role, cleaned) {
                            blocks.push(TranscriptBlock::Text { text });
                        }
                    }
                }
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                self.last_text = None;
                let name = payload["name"].as_str().unwrap_or("tool").to_string();
                let args = if !payload["arguments"].is_null() { &payload["arguments"] } else { &payload["input"] };
                let call_id = non_empty_str(&payload["call_id"]).or_else(|| non_empty_str(&payload["id"]));
                self.calls.opened(call_id.clone());
                let edit = tool_detail::patch_edit(&name, args);
                blocks.push(TranscriptBlock::ToolUse { call_id, name, input: format_tool_input(args), edit });
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                self.last_text = None;
                role = "tool";
                let (output, truncated) = format_tool_result(&payload["output"]);
                let call_id = non_empty_str(&payload["call_id"]);
                let detail = self.calls.closed(call_id.as_deref());
                blocks.push(TranscriptBlock::ToolResult {
                    call_id,
                    name: non_empty_str(&payload["name"]),
                    output,
                    is_error: codex_failure::call_failed(payload),
                    truncated,
                    detail,
                });
            }
            ("response_item", "reasoning") => {
                if let Some(summary) = payload["summary"].as_array() {
                    let joined = summary.iter().filter_map(|item| item["text"].as_str()).collect::<Vec<_>>().join("\n");
                    if let Some(block) = make_thinking(&joined) {
                        blocks.push(block);
                    }
                }
            }
            _ => return LineOutcome::default(),
        }
        if blocks.is_empty() {
            return LineOutcome { message: None, turn_end };
        }
        *seq += 1;
        let message = TranscriptMessage {
            id: non_empty_str(&payload["id"]).unwrap_or_else(|| format!("codex-{}", *seq)),
            seq: *seq,
            role: role.to_string(),
            blocks,
            model: (role == "assistant").then(|| self.current_model.clone()).flatten(),
            effort: (role == "assistant").then(|| self.current_effort.clone()).flatten(),
            timestamp: ts,
        };
        LineOutcome { message: Some(message), turn_end }
    }
}
