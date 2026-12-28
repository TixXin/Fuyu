use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use serde_json::{Value, json};

use crate::message::Request;

const DENIED: &str = "Denied in Fuyu";
const TAIL: u64 = 256 * 1024;
const FARTHEST: u64 = 16 * 1024 * 1024;

/// What a card can say about a request without reading it itself. A field that could not be
/// read is empty; show [`Request::body`] then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// The agent's id, such as `claudeCode` or `codex`.
    pub agent: String,
    pub tool: String,
    /// The command or plan as sent, or for a file tool only its path.
    pub text: String,
    /// The folder the agent works in.
    pub folder: String,
}

/// Which of the two buttons can be given to this agent. With neither, the card offers only
/// handing back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Buttons {
    pub allow: bool,
    pub deny: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    PermissionRequest,
    PreToolUse,
    Dsh,
    Behavior,
    Reply,
}

#[derive(Debug, Clone)]
pub(crate) struct Reading {
    pub show: bool,
    pub summary: Summary,
    pub buttons: Buttons,
}

fn format_of(agent: &str) -> Option<Format> {
    match agent {
        "claudeCode" | "codex" | "workbuddy" | "qoder" | "codebuddy" | "qwen" | "zcode" => {
            Some(Format::PermissionRequest)
        }
        "trae" | "traeCn" | "droid" => Some(Format::PreToolUse),
        "dsh" => Some(Format::Dsh),
        "copilot" => Some(Format::Behavior),
        "opencode" | "mimo" => Some(Format::Reply),
        _ => None,
    }
}

fn body_of(request: &Request) -> Value {
    serde_json::from_slice(&request.body).unwrap_or(Value::Null)
}

fn string(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
}

fn words(input: &Value) -> Option<String> {
    let command = &input["command"];
    let listed = command.as_array().and_then(|parts| {
        parts.iter().map(Value::as_str).collect::<Option<Vec<_>>>().map(|parts| parts.join(" "))
    });
    string(command)
        .or(listed)
        .or_else(|| ["file_path", "path", "url", "plan"].iter().find_map(|key| string(&input[*key])))
}

fn on_this_machine(path: &str) -> bool {
    let doubled = matches!(path.as_bytes(), [b'\\' | b'/', b'\\' | b'/', ..]);
    let drive = path.strip_prefix(r"\\?\").is_some_and(|rest| rest.as_bytes().get(1) == Some(&b':'));
    !doubled || drive
}

fn last_turn(tail: &[u8]) -> Option<Value> {
    String::from_utf8_lossy(tail)
        .lines()
        .rev()
        .filter(|line| line.contains("turn_context"))
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|record| record["type"] == "turn_context")
        .find(|record| record["payload"]["approval_policy"].is_string())
}

fn codex_reviews_itself(body: &Value) -> bool {
    let Some(path) = body["transcript_path"].as_str().filter(|path| on_this_machine(path)) else { return false };
    if !std::fs::metadata(path).is_ok_and(|found| found.is_file()) {
        return false;
    }
    let Ok(mut file) = File::open(path) else { return false };
    let length = file.metadata().map_or(0, |found| found.len());
    let mut reach = TAIL;
    loop {
        let mut tail = Vec::new();
        if file.seek(SeekFrom::Start(length.saturating_sub(reach))).is_err() || file.read_to_end(&mut tail).is_err() {
            return false;
        }
        if let Some(record) = last_turn(&tail) {
            return record["payload"]["approval_policy"] == "never"
                || record["payload"]["approvals_reviewer"] == "auto_review";
        }
        if reach >= length || reach >= FARTHEST {
            return false;
        }
        reach *= 8;
    }
}

pub(crate) fn read(request: &Request) -> Reading {
    let body = body_of(request);
    let agent = request.args.first().cloned().unwrap_or_default();
    let tool = string(&body["tool_name"]).unwrap_or_default();
    let show = request.channel == "approval"
        && request.args.len() == 1
        && agent != "cursor"
        && tool != "AskUserQuestion"
        && !(agent == "codex" && codex_reviews_itself(&body));
    let known = show && format_of(&agent).is_some() && !tool.is_empty() && string(&body["session_id"]).is_some();
    let summary = Summary {
        text: words(&body["tool_input"]).unwrap_or_default(),
        folder: string(&body["cwd"]).unwrap_or_else(|| request.cwd.clone()),
        agent,
        tool,
    };
    Reading { show, summary, buttons: Buttons { allow: known, deny: known } }
}

fn pre_tool(decision: &str, reason: Option<&str>) -> Value {
    let mut output = json!({ "hookEventName": "PreToolUse", "permissionDecision": decision });
    if let Some(reason) = reason {
        output["permissionDecisionReason"] = json!(reason);
    }
    output
}

fn format(request: &Request) -> Option<Format> {
    format_of(request.args.first()?)
}

pub(crate) fn allow(request: &Request) -> Option<Vec<u8>> {
    let answer = match format(request)? {
        Format::PermissionRequest => {
            let body = body_of(request);
            let mut decision = json!({ "behavior": "allow" });
            if body["tool_name"] == "ExitPlanMode" && request.args.first().is_some_and(|agent| agent == "claudeCode") {
                decision["updatedInput"] = body["tool_input"].clone();
            }
            json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
        }
        Format::PreToolUse => json!({ "hookSpecificOutput": pre_tool("allow", None) }),
        Format::Dsh => json!({ "outcome": "allowed-once", "hookSpecificOutput": pre_tool("allow", None) }),
        Format::Behavior => json!({ "behavior": "allow" }),
        Format::Reply => json!({ "reply": "once" }),
    };
    Some(answer.to_string().into_bytes())
}

pub(crate) fn deny(request: &Request, reason: Option<&str>) -> Option<Vec<u8>> {
    let trimmed = reason.map(str::trim).filter(|text| !text.is_empty());
    let reason = trimmed.unwrap_or(DENIED);
    let answer = match format(request)? {
        Format::PermissionRequest => json!({ "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "deny", "message": reason },
        } }),
        Format::PreToolUse => json!({ "hookSpecificOutput": pre_tool("deny", Some(reason)) }),
        Format::Dsh => json!({
            "outcome": "rejected",
            "reason": reason,
            "hookSpecificOutput": pre_tool("deny", Some(reason)),
        }),
        Format::Behavior => json!({ "behavior": "deny", "message": reason, "interrupt": false }),
        Format::Reply => json!({ "reply": "reject", "message": trimmed.unwrap_or_default() }),
    };
    Some(answer.to_string().into_bytes())
}

pub(crate) fn hand_back(request: &Request) -> Option<Vec<u8>> {
    (format(request)? == Format::PreToolUse)
        .then(|| json!({ "hookSpecificOutput": pre_tool("ask", None) }).to_string().into_bytes())
}
