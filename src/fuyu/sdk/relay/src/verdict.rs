use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use serde_json::{Value, json};

use crate::desk::Decision;
use crate::message::Request;

const DENIED: &str = "Denied in Fuyu";
const TAIL: u64 = 256 * 1024;

/// What the user clicked on an approval card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Deny,
    /// The agent asks the user itself.
    HandBack,
}

#[derive(Clone, Copy)]
enum Format {
    PermissionRequest,
    PreToolUse,
    Dsh,
    Behavior,
}

fn format_of(agent: &str) -> Option<Format> {
    match agent {
        "claudeCode" | "codex" | "workbuddy" | "qoder" | "codebuddy" | "qwen" | "zcode" => {
            Some(Format::PermissionRequest)
        }
        "trae" | "traeCn" | "droid" => Some(Format::PreToolUse),
        "dsh" => Some(Format::Dsh),
        "copilot" => Some(Format::Behavior),
        _ => None,
    }
}

fn asked(request: &Request) -> Option<(&str, Format, Value)> {
    let [agent] = request.args.as_slice() else { return None };
    if request.channel != "approval" || !request.wait {
        return None;
    }
    let body: Value = serde_json::from_slice(&request.body).ok()?;
    let named = |key: &str| body[key].as_str().is_some_and(|text| !text.is_empty());
    if !named("session_id") || !named("tool_name") || body["tool_name"] == "AskUserQuestion" {
        return None;
    }
    Some((agent, format_of(agent)?, body))
}

fn codex_reviews_itself(body: &Value) -> bool {
    let Some(path) = body["transcript_path"].as_str() else { return false };
    let Ok(mut file) = File::open(path) else { return false };
    let length = file.metadata().map_or(0, |found| found.len());
    let mut tail = Vec::new();
    if file.seek(SeekFrom::Start(length.saturating_sub(TAIL))).is_err() || file.read_to_end(&mut tail).is_err() {
        return false;
    }
    String::from_utf8_lossy(&tail)
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|record| record["type"] == "turn_context")
        .find(|record| record["payload"]["approval_policy"].is_string())
        .is_some_and(|record| {
            record["payload"]["approval_policy"] == "never" || record["payload"]["approvals_reviewer"] == "auto_review"
        })
}

/// Whether a card may answer this request. When not, hand it back without showing one.
///
/// Reads the Codex transcript, so call it where reading a file is fine.
pub fn approvable(request: &Request) -> bool {
    asked(request).is_some_and(|(agent, _, body)| agent != "codex" || !codex_reviews_itself(&body))
}

fn reply(format: Format, verdict: Verdict, body: &Value) -> Option<Value> {
    let pre_tool = |decision: &str, reason: Option<&str>| {
        let mut output = json!({ "hookEventName": "PreToolUse", "permissionDecision": decision });
        if let Some(reason) = reason {
            output["permissionDecisionReason"] = json!(reason);
        }
        output
    };
    Some(match (format, verdict) {
        (Format::PreToolUse, Verdict::HandBack) => json!({ "hookSpecificOutput": pre_tool("ask", None) }),
        (_, Verdict::HandBack) => return None,
        (Format::PermissionRequest, Verdict::Allow) => {
            let mut decision = json!({ "behavior": "allow" });
            if body["tool_name"] == "ExitPlanMode" {
                decision["updatedInput"] = body["tool_input"].clone();
            }
            json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
        }
        (Format::PermissionRequest, Verdict::Deny) => json!({ "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": { "behavior": "deny", "message": DENIED },
        } }),
        (Format::PreToolUse, Verdict::Allow) => json!({ "hookSpecificOutput": pre_tool("allow", None) }),
        (Format::PreToolUse, Verdict::Deny) => json!({ "hookSpecificOutput": pre_tool("deny", Some(DENIED)) }),
        (Format::Dsh, Verdict::Allow) => {
            json!({ "outcome": "allowed-once", "hookSpecificOutput": pre_tool("allow", None) })
        }
        (Format::Dsh, Verdict::Deny) => json!({
            "outcome": "rejected",
            "reason": DENIED,
            "hookSpecificOutput": pre_tool("deny", Some(DENIED)),
        }),
        (Format::Behavior, Verdict::Allow) => json!({ "behavior": "allow" }),
        (Format::Behavior, Verdict::Deny) => json!({ "behavior": "deny", "message": DENIED, "interrupt": false }),
    })
}

/// What [`Desk::decide`](crate::Desk::decide) takes for a click, in the words of the asking agent.
///
/// A request that is not [`approvable`] is handed back whatever was clicked.
pub fn decision(request: &Request, verdict: Verdict) -> Decision {
    let Some((_, format, body)) = asked(request).filter(|_| approvable(request)) else { return Decision::HandBack };
    match reply(format, verdict, &body) {
        Some(answer) => Decision::Answer(answer.to_string().into_bytes()),
        None => Decision::HandBack,
    }
}
