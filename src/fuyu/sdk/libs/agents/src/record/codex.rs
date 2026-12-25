use std::collections::VecDeque;

use serde_json::Value;

use super::{
    SessionAcc,
    text::{clean_assistant_text, clean_user_text, extract_codex_content, fingerprint, is_codex_injected_user_text},
    time::parse_timestamp_ms,
};

const MAX_OPEN_PATCH_CALLS: usize = 32;
const PATCH_REJECTED_PREFIX: &str = "apply_patch verification failed:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    EventMsg,
    ItemCompleted,
    ResponseItem,
}

impl Origin {
    fn bit(self) -> u8 {
        match self {
            Self::EventMsg => 1,
            Self::ItemCompleted => 2,
            Self::ResponseItem => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy)]
struct RecentText {
    role: Role,
    fingerprint: (u128, usize),
    origins: u8,
}

#[derive(Default)]
pub(crate) struct CodexState {
    recent: Option<RecentText>,
    pending_start_ms: Option<u64>,
    open_patch_calls: VecDeque<String>,
    unnamed_patch_open: bool,
}

impl CodexState {
    pub(crate) fn feed(&mut self, record: &Value, acc: &mut SessionAcc) {
        let kind = record["type"].as_str().unwrap_or_default();
        let payload = &record["payload"];
        let payload_kind = payload["type"].as_str().unwrap_or_default();
        let ts = parse_timestamp_ms(&record["timestamp"]);
        match (kind, payload_kind) {
            ("event_msg", "task_started") => {
                self.pending_start_ms = ts;
            }
            ("event_msg", "user_message") => {
                if let Some(raw) = payload["message"].as_str()
                    && !is_codex_injected_user_text(raw)
                    && let Some(cleaned) = clean_user_text(raw)
                {
                    self.accept_user(Origin::EventMsg, &cleaned, ts, acc);
                }
            }
            ("event_msg", "agent_message") => {
                if let Some(cleaned) = payload["message"].as_str().and_then(clean_assistant_text) {
                    self.accept_assistant(Origin::EventMsg, &cleaned, ts, acc);
                }
            }
            ("event_msg", "item_completed") => {
                self.feed_item_completed(&payload["item"], ts, acc);
            }
            ("event_msg", "exec_command_end") => {
                acc.touch_turn(ts);
            }
            ("event_msg", "task_complete") => {
                self.recent = None;
                self.clear_patch_tracking();
                self.pending_start_ms = None;
                if acc.current_reply_empty()
                    && let Some(cleaned) = payload["last_agent_message"].as_str().and_then(clean_assistant_text)
                {
                    acc.append_reply(&cleaned, ts);
                }
                acc.close_turn(ts);
            }
            ("event_msg", "turn_aborted") => {
                self.recent = None;
                self.clear_patch_tracking();
                self.pending_start_ms = None;
                acc.close_turn(ts);
            }
            ("response_item", "message") => {
                self.feed_response_message(payload, ts, acc);
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                self.recent = None;
                acc.touch_turn(ts);
                let name = payload["name"].as_str().unwrap_or_default();
                if name == "apply_patch" {
                    let source = if !payload["input"].is_null() { &payload["input"] } else { &payload["arguments"] };
                    let paths = extract_patch_paths(source);
                    if !paths.is_empty() {
                        let call_id = non_empty_str(&payload["call_id"]).or_else(|| non_empty_str(&payload["id"]));
                        acc.record_file_edits(call_id, &paths);
                        self.note_open_patch(call_id);
                    }
                }
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                self.recent = None;
                acc.touch_turn(ts);
                let call_id = non_empty_str(&payload["call_id"]);
                self.close_open_patch(call_id);
                if call_failed(payload)
                    && let Some(id) = call_id
                {
                    acc.revert_call_edits(id);
                }
            }
            _ => {}
        }
    }

    fn feed_item_completed(&mut self, item: &Value, ts: Option<u64>, acc: &mut SessionAcc) {
        match item["type"].as_str().unwrap_or_default() {
            "UserMessage" => {
                if let Some(raw) = extract_codex_content(&item["content"], true)
                    && let Some(cleaned) = clean_user_text(&raw)
                {
                    self.accept_user(Origin::ItemCompleted, &cleaned, ts, acc);
                }
            }
            "AgentMessage" => {
                if let Some(raw) = extract_codex_content(&item["content"], false)
                    && let Some(cleaned) = clean_assistant_text(&raw)
                {
                    self.accept_assistant(Origin::ItemCompleted, &cleaned, ts, acc);
                }
            }
            "FileChange" => {
                acc.touch_turn(ts);
                if self.open_patch_calls.is_empty() && !self.unnamed_patch_open {
                    let paths = extract_file_change_paths(&item["changes"]);
                    if !paths.is_empty() {
                        acc.record_file_edits(None, &paths);
                    }
                }
            }
            "CommandExecution" => {
                acc.touch_turn(ts);
            }
            _ => {}
        }
    }

    fn feed_response_message(&mut self, payload: &Value, ts: Option<u64>, acc: &mut SessionAcc) {
        match payload["role"].as_str() {
            Some("user") => {
                if let Some(raw) = extract_codex_content(&payload["content"], true)
                    && let Some(cleaned) = clean_user_text(&raw)
                {
                    self.accept_user(Origin::ResponseItem, &cleaned, ts, acc);
                }
            }
            Some("assistant") => {
                if let Some(raw) = extract_codex_content(&payload["content"], false)
                    && let Some(cleaned) = clean_assistant_text(&raw)
                {
                    self.accept_assistant(Origin::ResponseItem, &cleaned, ts, acc);
                }
            }
            _ => {}
        }
    }

    fn accept_user(&mut self, origin: Origin, text: &str, ts: Option<u64>, acc: &mut SessionAcc) {
        if !self.is_new_text(origin, Role::User, text) {
            return;
        }
        let started = ts.or(self.pending_start_ms.take());
        self.clear_patch_tracking();
        acc.start_turn(text, started);
    }

    fn accept_assistant(&mut self, origin: Origin, text: &str, ts: Option<u64>, acc: &mut SessionAcc) {
        if !self.is_new_text(origin, Role::Assistant, text) {
            acc.touch_turn(ts);
            return;
        }
        acc.append_reply(text, ts);
    }

    fn is_new_text(&mut self, origin: Origin, role: Role, text: &str) -> bool {
        let fp = fingerprint(text);
        if let Some(recent) = &mut self.recent
            && recent.role == role
            && recent.fingerprint == fp
            && recent.origins & origin.bit() == 0
        {
            recent.origins |= origin.bit();
            return false;
        }
        self.recent = Some(RecentText {
            role,
            fingerprint: fp,
            origins: origin.bit(),
        });
        true
    }

    fn note_open_patch(&mut self, call_id: Option<&str>) {
        match call_id {
            Some(id) => {
                if self.open_patch_calls.len() >= MAX_OPEN_PATCH_CALLS {
                    self.open_patch_calls.pop_front();
                }
                self.open_patch_calls.push_back(id.to_owned());
            }
            None => self.unnamed_patch_open = true,
        }
    }

    fn close_open_patch(&mut self, call_id: Option<&str>) {
        match call_id {
            Some(id) => {
                if let Some(pos) = self.open_patch_calls.iter().position(|open| open == id) {
                    self.open_patch_calls.remove(pos);
                }
            }
            None => self.unnamed_patch_open = false,
        }
    }

    fn clear_patch_tracking(&mut self) {
        self.open_patch_calls.clear();
        self.unnamed_patch_open = false;
    }
}

fn extract_patch_paths(value: &Value) -> Vec<String> {
    let owned;
    let patch = match value {
        Value::String(raw) => {
            let trimmed = raw.trim_start();
            if trimmed.starts_with('{')
                && let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
                && let Some(inner) = parsed["patch"].as_str().or_else(|| parsed["input"].as_str())
            {
                owned = inner.to_owned();
                owned.as_str()
            } else {
                raw.as_str()
            }
        }
        Value::Object(_) => match value["patch"].as_str().or_else(|| value["input"].as_str()) {
            Some(inner) => inner,
            None => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut paths: Vec<String> = Vec::new();
    for line in patch.lines() {
        let candidate = [
            "*** Update File: ",
            "*** Add File: ",
            "*** Delete File: ",
            "*** Move to: ",
        ]
        .iter()
        .find_map(|prefix| line.strip_prefix(prefix))
        .map(str::trim)
        .filter(|path| !path.is_empty() && *path != "/dev/null");
        if let Some(path) = candidate
            && !paths.iter().any(|seen| seen == path)
        {
            paths.push(path.to_owned());
        }
    }
    if paths.is_empty() {
        for line in patch.lines() {
            if let Some(path) = line
                .strip_prefix("+++ b/")
                .map(str::trim)
                .filter(|path| !path.is_empty() && *path != "/dev/null")
                && !paths.iter().any(|seen| seen == path)
            {
                paths.push(path.to_owned());
            }
        }
    }
    paths
}

fn extract_file_change_paths(changes: &Value) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    if let Some(map) = changes.as_object() {
        for key in map.keys() {
            let path = key.trim();
            if !path.is_empty() && !paths.iter().any(|seen| seen == path) {
                paths.push(path.to_owned());
            }
        }
    } else if let Some(items) = changes.as_array() {
        for item in items {
            if let Some(path) = non_empty_str(&item["path"])
                && !paths.iter().any(|seen| seen == path)
            {
                paths.push(path.to_owned());
            }
        }
    }
    paths
}

fn call_failed(payload: &Value) -> bool {
    if payload["is_error"].as_bool() == Some(true)
        || payload["success"].as_bool() == Some(false)
        || payload["output"]["success"].as_bool() == Some(false)
    {
        return true;
    }
    let output = output_text(&payload["output"]);
    let trimmed = output.trim_start();
    if trimmed.starts_with(PATCH_REJECTED_PREFIX) {
        return true;
    }
    trimmed.starts_with('{')
        && serde_json::from_str::<Value>(trimmed).ok().is_some_and(|parsed| {
            parsed["output"]
                .as_str()
                .is_some_and(|inner| inner.trim_start().starts_with(PATCH_REJECTED_PREFIX))
        })
}

fn output_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item["text"].as_str().or_else(|| item.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn non_empty_str(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}
