use serde_json::Value;

use super::super::{
    sessions::{claude_model_label, parse_timestamp_ms},
    title::tag_content,
};
use std::collections::{HashMap, HashSet};

use super::{
    clean::{clean_assistant_text, clean_user_text, should_skip_claude_record},
    line_parser::{LineOutcome, LineParser, TurnEnd},
    locate::TranscriptFormat,
    redact_secrets, tool_detail, truncate_utf8, ResultDetail, TranscriptBlock, TranscriptMessage, MAX_THINKING_BYTES,
    MAX_TOOL_INPUT_BYTES, MAX_TOOL_RESULT_BYTES,
};

const APPROVAL_TOOLS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

pub(super) fn slice_tail(
    messages: Vec<TranscriptMessage>,
    limit: usize,
    cursor: Option<u64>,
) -> (Vec<TranscriptMessage>, Option<String>, bool) {
    if let Some(after_seq) = cursor {
        let newer: Vec<TranscriptMessage> = messages.into_iter().filter(|item| item.seq > after_seq).collect();
        let has_more = newer.len() > limit;
        let taken: Vec<TranscriptMessage> = newer.into_iter().take(limit).collect();
        let next_cursor = taken.last().map(|item| item.seq.to_string()).or_else(|| Some(after_seq.to_string()));
        return (taken, next_cursor, has_more);
    }
    let total = messages.len();
    let has_more = total > limit;
    let skip = total.saturating_sub(limit);
    let taken: Vec<TranscriptMessage> = messages.into_iter().skip(skip).collect();
    let next_cursor = taken.last().map(|item| item.seq.to_string());
    (taken, next_cursor, has_more)
}

fn clean_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| redact_secrets(trimmed))
}

fn format_tool_input(value: &Value) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let raw = match value.as_str() {
        Some(text) => text.to_string(),
        None => serde_json::to_string(value).ok()?,
    };
    let redacted = redact_secrets(raw.trim());
    if redacted.is_empty() {
        return None;
    }
    let (truncated, _) = truncate_utf8(&redacted, MAX_TOOL_INPUT_BYTES);
    Some(truncated)
}

pub(super) fn tool_result_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item["text"].as_str().or_else(|| item.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn format_tool_result(value: &Value) -> (String, bool) {
    let redacted = redact_secrets(tool_result_text(value).trim());
    truncate_utf8(&redacted, MAX_TOOL_RESULT_BYTES)
}

fn make_thinking(raw: &str) -> Option<TranscriptBlock> {
    let cleaned = clean_text(raw)?;
    let (summary, _) = truncate_utf8(&cleaned, MAX_THINKING_BYTES);
    Some(TranscriptBlock::Thinking { summary })
}

pub(super) fn timestamp_of(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(parse_timestamp_ms))
}

pub(super) fn non_empty_str(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.trim().is_empty()).map(|text| text.trim().to_string())
}

fn clean_text_for_role(role: &str, raw: &str) -> Option<String> {
    if role == "user" {
        clean_user_text(raw)
    } else {
        clean_assistant_text(raw)
    }
}

fn parse_with_format(format: TranscriptFormat, text: &str) -> Vec<TranscriptMessage> {
    LineParser::new(format, 0).map_or_else(Vec::new, |mut parser| parser.parse_all(text))
}

pub(super) fn parse_claude_jsonl(text: &str) -> Vec<TranscriptMessage> {
    parse_with_format(TranscriptFormat::ClaudeJsonl, text)
}

pub(super) fn feed_claude_record(record: &Value, seq: &mut u64, started: &mut HashMap<String, i64>) -> LineOutcome {
    let kind = record["type"].as_str().unwrap_or_default();
    if !matches!(kind, "user" | "assistant") || should_skip_claude_record(record) {
        return LineOutcome::default();
    }
    let message = &record["message"];
    let mut blocks = Vec::new();
    let mut role = kind.to_string();
    let mut turn_end = None;
    if record["isApiErrorMessage"] == Value::Bool(true) {
        let err_text = extract_claude_plain_text(&message["content"]).unwrap_or_else(|| "API error".to_string());
        blocks.push(TranscriptBlock::Error { message: redact_secrets(&err_text) });
        turn_end = Some(TurnEnd::Abort);
    } else if let Some(text_content) = message["content"].as_str() {
        if kind == "user" && text_content.contains("[Request interrupted by user") {
            turn_end = Some(TurnEnd::Abort);
        }
        if let Some(cleaned) = clean_text_for_role(kind, text_content) {
            blocks.push(TranscriptBlock::Text { text: cleaned });
        }
    } else if let Some(items) = message["content"].as_array() {
        let mut only_tool_results = true;
        let results = items.iter().filter(|item| item["type"].as_str() == Some("tool_result")).count();
        for item in items {
            match item["type"].as_str().unwrap_or_default() {
                "text" => {
                    if let Some(raw) = item["text"].as_str() {
                        if kind == "user" && raw.contains("[Request interrupted by user") {
                            turn_end = Some(TurnEnd::Abort);
                        }
                        if let Some(cleaned) = clean_text_for_role(kind, raw) {
                            only_tool_results = false;
                            blocks.push(TranscriptBlock::Text { text: cleaned });
                        }
                    }
                }
                "thinking" => {
                    only_tool_results = false;
                    if let Some(block) = item["thinking"].as_str().or_else(|| item["text"].as_str()).and_then(make_thinking) {
                        blocks.push(block);
                    }
                }
                "tool_use" => {
                    only_tool_results = false;
                    let name = item["name"].as_str().unwrap_or("tool").to_string();
                    let input = format_tool_input(&item["input"]);
                    let is_approval = APPROVAL_TOOLS.contains(&name.as_str());
                    let call_id = non_empty_str(&item["id"]);
                    if let (Some(id), Some(at)) = (&call_id, timestamp_of(&record["timestamp"])) {
                        started.insert(id.clone(), at);
                    }
                    blocks.push(TranscriptBlock::ToolUse {
                        call_id,
                        name: name.clone(),
                        input: input.clone(),
                        edit: tool_detail::claude_edit(&name, &item["input"]),
                    });
                    if is_approval {
                        blocks.push(TranscriptBlock::Approval {
                            text: input.unwrap_or(name),
                        });
                    }
                }
                "tool_result" => {
                    let (output, truncated) = format_tool_result(&item["content"]);
                    let call_id = non_empty_str(&item["tool_use_id"]);
                    let is_error = item["is_error"].as_bool().unwrap_or(false);
                    let detail = if results == 1 {
                        let begun = call_id.as_ref().and_then(|id| started.remove(id));
                        tool_detail::claude_result(&record["toolUseResult"], is_error, &output, begun, timestamp_of(&record["timestamp"]))
                    } else {
                        ResultDetail::default()
                    };
                    blocks.push(TranscriptBlock::ToolResult {
                        call_id,
                        name: non_empty_str(&item["name"]),
                        output,
                        is_error,
                        truncated,
                        detail,
                    });
                }
                _ => {}
            }
        }
        if kind == "user" && only_tool_results && !blocks.is_empty() {
            role = "tool".to_string();
        }
    }
    if kind == "assistant"
        && turn_end.is_none()
        && matches!(message["stop_reason"].as_str(), Some("end_turn" | "stop_sequence" | "max_tokens" | "refusal"))
    {
        turn_end = Some(TurnEnd::Done);
    }
    if blocks.is_empty() {
        return LineOutcome { message: None, turn_end };
    }
    *seq += 1;
    let model = message["model"]
        .as_str()
        .filter(|name| *name != "<synthetic>" && !name.is_empty())
        .map(claude_model_label);
    let message = TranscriptMessage {
        id: non_empty_str(&record["uuid"]).unwrap_or_else(|| format!("claude-{}", *seq)),
        seq: *seq,
        role,
        blocks,
        model,
        effort: non_empty_str(&record["effort"]),
        timestamp: timestamp_of(&record["timestamp"]),
    };
    LineOutcome { message: Some(message), turn_end }
}

fn extract_claude_plain_text(content: &Value) -> Option<String> {
    if let Some(text) = content.as_str() {
        let trimmed = text.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    let joined = content
        .as_array()?
        .iter()
        .filter_map(|item| item["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = joined.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub(super) fn parse_antigravity_jsonl(text: &str) -> Vec<TranscriptMessage> {
    parse_with_format(TranscriptFormat::AntigravityJsonl, text)
}

pub(super) fn feed_antigravity_record(record: &Value, seq: &mut u64) -> LineOutcome {
    let kind = record["type"].as_str().unwrap_or_default();
    let mut blocks = Vec::new();
    let mut turn_end = None;
    let role = match kind {
        "USER_INPUT" => {
            if let Some(raw) = record["content"].as_str() {
                let unwrapped = tag_content(raw, "USER_REQUEST").unwrap_or(raw);
                if let Some(cleaned) = clean_user_text(unwrapped) {
                    blocks.push(TranscriptBlock::Text { text: cleaned });
                }
            }
            "user"
        }
        "PLANNER_RESPONSE" => {
            if let Some(thought) = record["thought"].as_str().or_else(|| record["thinking"].as_str()).and_then(make_thinking) {
                blocks.push(thought);
            }
            let mut has_text = false;
            if let Some(cleaned) = record["content"].as_str().and_then(clean_assistant_text) {
                has_text = true;
                blocks.push(TranscriptBlock::Text { text: cleaned });
            }
            let mut has_calls = false;
            if let Some(calls) = record["tool_calls"].as_array() {
                for call in calls {
                    has_calls = true;
                    let name = call["name"].as_str().unwrap_or("tool").to_string();
                    blocks.push(TranscriptBlock::ToolUse {
                        call_id: non_empty_str(&call["id"]),
                        name,
                        input: format_tool_input(&call["args"]),
                        edit: None,
                    });
                }
            }
            if has_text && !has_calls {
                turn_end = Some(TurnEnd::Done);
            }
            "assistant"
        }
        "TOOL_CALL" => {
            let name = record["name"].as_str().or_else(|| record["tool_name"].as_str()).unwrap_or("tool").to_string();
            blocks.push(TranscriptBlock::ToolUse {
                call_id: non_empty_str(&record["id"]).or_else(|| non_empty_str(&record["call_id"])),
                name,
                input: format_tool_input(&record["args"]).or_else(|| format_tool_input(&record["input"])),
                edit: None,
            });
            "assistant"
        }
        "TOOL_RESULT" => {
            let val = if !record["output"].is_null() { &record["output"] } else { &record["content"] };
            let (output, truncated) = format_tool_result(val);
            blocks.push(TranscriptBlock::ToolResult {
                call_id: non_empty_str(&record["call_id"]).or_else(|| non_empty_str(&record["id"])),
                name: non_empty_str(&record["name"]).or_else(|| non_empty_str(&record["tool_name"])),
                output,
                is_error: record["is_error"].as_bool().unwrap_or(false) || !record["error"].is_null(),
                truncated,
                detail: ResultDetail::default(),
            });
            "tool"
        }
        "ERROR" => {
            let msg = record["error"]
                .as_str()
                .or_else(|| record["content"].as_str())
                .or_else(|| record["message"].as_str())
                .unwrap_or("Agent error");
            blocks.push(TranscriptBlock::Error { message: redact_secrets(msg) });
            turn_end = Some(TurnEnd::Abort);
            "system"
        }
        _ => return LineOutcome::default(),
    };
    if blocks.is_empty() {
        return LineOutcome { message: None, turn_end };
    }
    *seq += 1;
    let message = TranscriptMessage {
        id: non_empty_str(&record["id"]).unwrap_or_else(|| format!("ag-{}", *seq)),
        seq: *seq,
        role: role.to_string(),
        blocks,
        model: non_empty_str(&record["model"]).or_else(|| non_empty_str(&record["modelName"])),
        effort: non_empty_str(&record["effort"]),
        timestamp: timestamp_of(&record["timestamp"]),
    };
    LineOutcome { message: Some(message), turn_end }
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

pub(super) fn parse_codex_jsonl(text: &str) -> Vec<TranscriptMessage> {
    parse_with_format(TranscriptFormat::CodexJsonl, text)
}

pub(super) fn feed_codex_record(
    record: &Value,
    seq: &mut u64,
    current_model: &mut Option<String>,
    current_effort: &mut Option<String>,
    calls: &mut CodexCalls,
) -> LineOutcome {
    let kind = record["type"].as_str().unwrap_or_default();
    let payload = &record["payload"];
    let payload_kind = payload["type"].as_str().unwrap_or_default();
    let ts = timestamp_of(&record["timestamp"]);
    if kind == "event_msg" {
        if let Some(detail) = tool_detail::codex_event(payload) {
            calls.finished(non_empty_str(&payload["call_id"]), detail);
            return LineOutcome::default();
        }
    }
    if kind == "turn_context" {
        if let Some(model) = non_empty_str(&payload["model"]) {
            *current_model = Some(model);
        }
        if let Some(effort) = non_empty_str(&payload["effort"]) {
            *current_effort = Some(effort);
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
                blocks.push(TranscriptBlock::Text { text: cleaned });
            }
        }
        ("event_msg", "agent_message") => {
            if let Some(cleaned) = payload["message"].as_str().and_then(clean_assistant_text) {
                blocks.push(TranscriptBlock::Text { text: cleaned });
            }
        }
        ("event_msg", "agent_reasoning") => {
            if let Some(block) = payload["text"].as_str().or_else(|| payload["message"].as_str()).and_then(make_thinking) {
                blocks.push(block);
            }
        }
        ("event_msg", "task_complete") if !payload["error"].is_null() => {
            role = "system";
            let msg = payload["error"]
                .as_str()
                .or_else(|| payload["error"]["message"].as_str())
                .unwrap_or("Task failed");
            blocks.push(TranscriptBlock::Error { message: redact_secrets(msg) });
            turn_end = Some(TurnEnd::Abort);
        }
        ("event_msg", "task_complete") => {
            return LineOutcome { message: None, turn_end: Some(TurnEnd::Done) };
        }
        ("event_msg", "turn_aborted") => {
            return LineOutcome { message: None, turn_end: Some(TurnEnd::Abort) };
        }
        ("response_item", "function_call" | "custom_tool_call") => {
            let name = payload["name"].as_str().unwrap_or("tool").to_string();
            let args = if !payload["arguments"].is_null() { &payload["arguments"] } else { &payload["input"] };
            let call_id = non_empty_str(&payload["call_id"]).or_else(|| non_empty_str(&payload["id"]));
            calls.opened(call_id.clone());
            let edit = tool_detail::patch_edit(&name, args);
            blocks.push(TranscriptBlock::ToolUse { call_id, name, input: format_tool_input(args), edit });
        }
        ("response_item", "function_call_output" | "custom_tool_call_output") => {
            role = "tool";
            let (output, truncated) = format_tool_result(&payload["output"]);
            let call_id = non_empty_str(&payload["call_id"]);
            let detail = calls.closed(call_id.as_deref());
            blocks.push(TranscriptBlock::ToolResult {
                call_id,
                name: non_empty_str(&payload["name"]),
                output,
                is_error: payload["is_error"].as_bool().unwrap_or(false),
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
        model: (role == "assistant").then(|| current_model.clone()).flatten(),
        effort: (role == "assistant").then(|| current_effort.clone()).flatten(),
        timestamp: ts,
    };
    LineOutcome { message: Some(message), turn_end }
}

pub(super) fn parse_dsh_checkpoint(text: &str) -> Vec<TranscriptMessage> {
    let Ok(value) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let rows = &value["record"]["rows"];
    let selection = &rows["modelSelection"]["val"]["lastUsed"];
    let model = non_empty_str(&selection["model"]);
    let effort = non_empty_str(&selection["reasoningEffort"]);
    let mut out = Vec::new();
    let mut seq = 0u64;
    if let Some(turns) = rows["turnOutline"]["val"]["turns"].as_array() {
        for turn in turns {
            let ts = timestamp_of(&turn["timestamp"]).or_else(|| timestamp_of(&turn["startedAt"]));
            if let Some(prompt) = turn["prompt"].as_str().and_then(clean_user_text) {
                seq += 1;
                out.push(TranscriptMessage {
                    id: format!("dsh-{seq}"),
                    seq,
                    role: "user".to_string(),
                    blocks: vec![TranscriptBlock::Text { text: prompt }],
                    model: None,
                    effort: None,
                    timestamp: ts,
                });
            }
            if let Some(response) = turn["response"].as_str().and_then(clean_assistant_text) {
                seq += 1;
                out.push(TranscriptMessage {
                    id: format!("dsh-{seq}"),
                    seq,
                    role: "assistant".to_string(),
                    blocks: vec![TranscriptBlock::Text { text: response }],
                    model: model.clone(),
                    effort: effort.clone(),
                    timestamp: timestamp_of(&turn["completedAt"]).or(ts),
                });
            }
        }
    }
    if let Some(active) = rows["userQuestions"]["val"]["questions"]["active"].as_array() {
        for question in active.iter().filter(|item| item["state"] == "open") {
            let prompt = question["prompt"]
                .as_str()
                .or_else(|| question["question"].as_str())
                .or_else(|| question["title"].as_str())
                .unwrap_or("Awaiting user input");
            seq += 1;
            out.push(TranscriptMessage {
                id: format!("dsh-approval-{seq}"),
                seq,
                role: "assistant".to_string(),
                blocks: vec![TranscriptBlock::Approval { text: redact_secrets(prompt) }],
                model: model.clone(),
                effort: effort.clone(),
                timestamp: timestamp_of(&question["createdAt"]),
            });
        }
    }
    out
}

pub(super) fn parse_workbuddy_jsonl(text: &str) -> Vec<TranscriptMessage> {
    parse_with_format(TranscriptFormat::WorkbuddyJsonl, text)
}

pub(super) fn feed_workbuddy_record(record: &Value, seq: &mut u64) -> LineOutcome {
    let kind = record["type"].as_str().unwrap_or_default();
    let ts = timestamp_of(&record["timestamp"]);
    let model = non_empty_str(&record["providerData"]["requestModelName"]);
    let mut blocks = Vec::new();
    let mut turn_end = None;
    let role = match kind {
        "message" => {
            let msg_role = record["role"].as_str().unwrap_or("assistant");
            if let Some(parts) = record["content"].as_array() {
                for part in parts {
                    if let Some(raw) = part["text"].as_str() {
                        let body = if msg_role == "user" {
                            tag_content(raw, "user_query").unwrap_or(raw)
                        } else {
                            raw
                        };
                        if let Some(cleaned) = clean_text_for_role(msg_role, body) {
                            blocks.push(TranscriptBlock::Text { text: cleaned });
                        }
                    }
                }
            }
            if record["status"] == "incomplete" {
                if let Some(err) = record["providerData"]["error"]["message"].as_str() {
                    blocks.push(TranscriptBlock::Error { message: redact_secrets(err) });
                }
                if msg_role == "assistant" {
                    turn_end = Some(TurnEnd::Abort);
                }
            } else if msg_role == "assistant" && record["status"] == "completed" {
                turn_end = Some(TurnEnd::Done);
            }
            msg_role
        }
        "reasoning" => {
            let raw = record["text"].as_str().or_else(|| record["summary"].as_str()).unwrap_or_default();
            if let Some(block) = make_thinking(raw) {
                blocks.push(block);
            }
            "assistant"
        }
        "function_call" => {
            let name = record["name"].as_str().unwrap_or("tool").to_string();
            blocks.push(TranscriptBlock::ToolUse {
                call_id: non_empty_str(&record["callId"]).or_else(|| non_empty_str(&record["call_id"])),
                name,
                input: format_tool_input(&record["arguments"]),
                edit: None,
            });
            "assistant"
        }
        "function_call_result" => {
            let val = if !record["output"].is_null() { &record["output"] } else { &record["result"] };
            let (output, truncated) = format_tool_result(val);
            blocks.push(TranscriptBlock::ToolResult {
                call_id: non_empty_str(&record["callId"]).or_else(|| non_empty_str(&record["call_id"])),
                name: non_empty_str(&record["name"]),
                output,
                is_error: record["isError"].as_bool().unwrap_or(false) || record["is_error"].as_bool().unwrap_or(false),
                truncated,
                detail: ResultDetail::default(),
            });
            "tool"
        }
        _ => return LineOutcome::default(),
    };
    if blocks.is_empty() {
        return LineOutcome { message: None, turn_end };
    }
    *seq += 1;
    let message = TranscriptMessage {
        id: non_empty_str(&record["id"]).unwrap_or_else(|| format!("wb-{}", *seq)),
        seq: *seq,
        role: role.to_string(),
        blocks,
        model: (role == "assistant").then_some(model).flatten(),
        effort: None,
        timestamp: ts,
    };
    LineOutcome { message: Some(message), turn_end }
}

pub(super) fn parse_cursor_jsonl(text: &str) -> Vec<TranscriptMessage> {
    parse_with_format(TranscriptFormat::CursorJsonl, text)
}

pub(super) fn feed_cursor_record(record: &Value, seq: &mut u64) -> LineOutcome {
    if record["type"] == "turn_ended" {
        if record["status"] == "error" {
            let msg = record["error"].as_str().unwrap_or("Cursor turn ended with error");
            *seq += 1;
            return LineOutcome {
                message: Some(TranscriptMessage {
                    id: format!("cursor-{}", *seq),
                    seq: *seq,
                    role: "system".to_string(),
                    blocks: vec![TranscriptBlock::Error { message: redact_secrets(msg) }],
                    model: None,
                    effort: None,
                    timestamp: timestamp_of(&record["timestamp"]),
                }),
                turn_end: Some(TurnEnd::Abort),
            };
        }
        return LineOutcome { message: None, turn_end: Some(TurnEnd::Done) };
    }
    let Some(role_raw) = record["role"].as_str().filter(|r| matches!(*r, "user" | "assistant")) else {
        return LineOutcome::default();
    };
    let content = &record["message"]["content"];
    let mut blocks = Vec::new();
    let mut role = role_raw;
    if let Some(raw) = content.as_str() {
        if let Some(cleaned) = clean_text_for_role(role, raw) {
            blocks.push(TranscriptBlock::Text { text: cleaned });
        }
    } else if let Some(items) = content.as_array() {
        let mut only_results = true;
        for item in items {
            match item["type"].as_str().unwrap_or("text") {
                "tool_use" => {
                    only_results = false;
                    let name = item["name"].as_str().unwrap_or("tool").to_string();
                    blocks.push(TranscriptBlock::ToolUse {
                        call_id: non_empty_str(&item["id"]),
                        name,
                        input: format_tool_input(&item["input"]),
                        edit: None,
                    });
                }
                "tool_result" => {
                    let (output, truncated) = format_tool_result(&item["content"]);
                    blocks.push(TranscriptBlock::ToolResult {
                        call_id: non_empty_str(&item["tool_use_id"]),
                        name: non_empty_str(&item["name"]),
                        output,
                        is_error: item["is_error"].as_bool().unwrap_or(false),
                        truncated,
                        detail: ResultDetail::default(),
                    });
                }
                "thinking" => {
                    only_results = false;
                    if let Some(block) = item["thinking"].as_str().or_else(|| item["text"].as_str()).and_then(make_thinking) {
                        blocks.push(block);
                    }
                }
                _ => {
                    if let Some(cleaned) = item["text"].as_str().and_then(|raw| clean_text_for_role(role, raw)) {
                        only_results = false;
                        blocks.push(TranscriptBlock::Text { text: cleaned });
                    }
                }
            }
        }
        if role == "user" && only_results && !blocks.is_empty() {
            role = "tool";
        }
    }
    if blocks.is_empty() {
        return LineOutcome::default();
    }
    *seq += 1;
    let message = TranscriptMessage {
        id: non_empty_str(&record["id"]).unwrap_or_else(|| format!("cursor-{}", *seq)),
        seq: *seq,
        role: role.to_string(),
        blocks,
        model: non_empty_str(&record["model"]),
        effort: non_empty_str(&record["effort"]),
        timestamp: timestamp_of(&record["timestamp"]),
    };
    LineOutcome { message: Some(message), turn_end: None }
}
