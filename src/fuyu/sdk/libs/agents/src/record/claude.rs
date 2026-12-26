use serde_json::Value;

use super::{
    SessionAcc,
    text::{clean_assistant_text, clean_user_text},
    time::parse_timestamp_ms,
};

#[derive(Default)]
pub(crate) struct ClaudeState;

impl ClaudeState {
    pub(crate) fn feed(&mut self, record: &Value, acc: &mut SessionAcc) {
        let kind = record["type"].as_str().unwrap_or_default();
        if kind == "system" {
            if record["subtype"].as_str() == Some("turn_duration")
                && let Some(ms) = record["durationMs"].as_u64()
            {
                acc.set_fallback_duration(ms);
            }
            return;
        }
        if !matches!(kind, "user" | "assistant") || should_skip(record) {
            return;
        }
        let ts = parse_timestamp_ms(&record["timestamp"]);
        match kind {
            "user" => feed_user(record, ts, acc),
            "assistant" => feed_assistant(record, ts, acc),
            _ => {}
        }
    }
}

fn should_skip(record: &Value) -> bool {
    if record["isMeta"].as_bool() == Some(true)
        || record["isCompactSummary"].as_bool() == Some(true)
        || record["isSidechain"].as_bool() == Some(true)
    {
        return true;
    }
    if matches!(record["origin"]["kind"].as_str(), Some("task-notification" | "peer")) {
        return true;
    }
    matches!(record["turnOrigin"].as_str(), Some("peer" | "task_notification"))
}

fn feed_user(record: &Value, ts: Option<u64>, acc: &mut SessionAcc) {
    let content = &record["message"]["content"];
    if let Some(raw) = content.as_str() {
        if is_interrupt(raw) {
            acc.close_turn(ts);
            return;
        }
        if let Some(cleaned) = clean_user_text(raw) {
            acc.start_turn(&cleaned, ts);
        }
        return;
    }
    let Some(blocks) = content.as_array() else {
        return;
    };
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut saw_tool_result = false;
    let mut interrupted = false;
    for block in blocks {
        match block["type"].as_str().unwrap_or_default() {
            "tool_result" => {
                saw_tool_result = true;
                if block["is_error"].as_bool() == Some(true)
                    && let Some(call_id) = non_empty_str(&block["tool_use_id"])
                {
                    acc.revert_call_edits(call_id);
                }
            }
            "text" => {
                if let Some(raw) = block["text"].as_str() {
                    if is_interrupt(raw) {
                        interrupted = true;
                    } else if let Some(cleaned) = clean_user_text(raw) {
                        prompt_parts.push(cleaned);
                    }
                }
            }
            _ => {}
        }
    }
    if interrupted {
        acc.close_turn(ts);
        return;
    }
    if !prompt_parts.is_empty() {
        acc.start_turn(&prompt_parts.join("\n\n"), ts);
    } else if saw_tool_result {
        acc.touch_turn(ts);
    }
}

fn feed_assistant(record: &Value, ts: Option<u64>, acc: &mut SessionAcc) {
    if record["isApiErrorMessage"].as_bool() == Some(true) {
        acc.close_turn(ts);
        return;
    }
    let content = &record["message"]["content"];
    let mut touched = false;
    if let Some(raw) = content.as_str() {
        if let Some(cleaned) = clean_assistant_text(raw) {
            acc.append_reply(&cleaned, ts);
            touched = true;
        }
    } else if let Some(blocks) = content.as_array() {
        for block in blocks {
            match block["type"].as_str().unwrap_or_default() {
                "text" => {
                    if let Some(cleaned) = block["text"].as_str().and_then(clean_assistant_text) {
                        acc.append_reply(&cleaned, ts);
                        touched = true;
                    }
                }
                "tool_use" => {
                    acc.touch_turn(ts);
                    touched = true;
                    if let Some(path) = edit_tool_path(block) {
                        let call_id = non_empty_str(&block["id"]);
                        acc.record_file_edits(call_id, &[path]);
                    }
                }
                _ => {}
            }
        }
    }
    if !touched {
        acc.touch_turn(ts);
    }
}

fn edit_tool_path(block: &Value) -> Option<String> {
    let name = block["name"].as_str()?;
    let input = &block["input"];
    let raw = match name {
        "Edit" | "Write" | "MultiEdit" => non_empty_str(&input["file_path"])
            .or_else(|| non_empty_str(&input["path"]))
            .or_else(|| non_empty_str(&input["filePath"])),
        "NotebookEdit" => non_empty_str(&input["notebook_path"])
            .or_else(|| non_empty_str(&input["file_path"]))
            .or_else(|| non_empty_str(&input["path"])),
        _ => None,
    }?;
    Some(raw.to_owned())
}

fn is_interrupt(raw: &str) -> bool {
    raw.trim_start().starts_with("[Request interrupted by user")
}

fn non_empty_str(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}
