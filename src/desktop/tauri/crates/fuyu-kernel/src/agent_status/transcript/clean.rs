use serde_json::Value;

use super::super::{reply_text::split_reply, title::tag_content};
use super::redact_secrets;

const INJECTED_TAGS: [&str; 11] = [
    "system-reminder",
    "side-sessions-event",
    "ci-monitor-event",
    "task-notification",
    "cross-session-message",
    "local-command-caveat",
    "local-command-stdout",
    "local-command-stderr",
    "environment_context",
    "turn_aborted",
    "user-prompt-submit-hook",
];

const BASH_OUTPUT_TAGS: [&str; 2] = ["bash-stdout", "bash-stderr"];

pub(super) fn should_skip_claude_record(record: &Value) -> bool {
    if record["isMeta"] == Value::Bool(true) || record["isCompactSummary"] == Value::Bool(true) {
        return true;
    }
    if matches!(record["origin"]["kind"].as_str(), Some("task-notification" | "peer")) {
        return true;
    }
    matches!(record["turnOrigin"].as_str(), Some("peer" | "task_notification"))
}

pub(super) fn clean_user_text(raw: &str) -> Option<String> {
    let stripped = strip_tags(raw, &INJECTED_TAGS);
    let stripped = strip_peer_header(&stripped);
    let trimmed = stripped.trim();
    if trimmed.is_empty() || is_local_caveat(trimmed) {
        return None;
    }
    if trimmed.contains("<command-name>") {
        let formatted = format_slash_command(trimmed)?;
        return non_empty_redacted(&formatted);
    }
    if trimmed.contains("<bash-input>") {
        let without_out = strip_tags(trimmed, &BASH_OUTPUT_TAGS);
        if let Some(cmd) = tag_content(&without_out, "bash-input") {
            return non_empty_redacted(cmd);
        }
    }
    let normalized = collapse_blank_lines(trimmed);
    non_empty_redacted(&normalized)
}

pub(super) fn clean_assistant_text(raw: &str) -> Option<String> {
    let stripped = strip_tags(raw, &["system-reminder"]);
    let (_, body) = split_reply(stripped.trim());
    let normalized = collapse_blank_lines(body.trim());
    non_empty_redacted(&normalized)
}

fn non_empty_redacted(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| redact_secrets(trimmed))
}

fn strip_tags(text: &str, tags: &[&str]) -> String {
    tags.iter().fold(text.to_string(), |acc, tag| strip_tag_spans(&acc, tag))
}

fn strip_tag_spans(text: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        if !after.starts_with(['>', ' ', '\t', '\r', '\n']) {
            out.push_str(&rest[..start + open.len()]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..start]);
        let Some(open_end) = after.find('>') else {
            return out;
        };
        let body = &after[open_end + 1..];
        rest = body.find(&close).map_or("", |end| &body[end + close.len()..]);
    }
    out.push_str(rest);
    out
}

fn strip_peer_header(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed == "Another Claude session sent a message:" {
        return String::new();
    }
    trimmed
        .strip_prefix("Another Claude session sent a message:")
        .map_or_else(|| text.to_string(), |rest| rest.trim_start().to_string())
}

fn is_local_caveat(trimmed: &str) -> bool {
    trimmed.starts_with("Caveat:") && trimmed.contains("local commands")
}

fn format_slash_command(text: &str) -> Option<String> {
    let name = tag_content(text, "command-name")?.trim();
    if name.is_empty() {
        return None;
    }
    let args = tag_content(text, "command-args").map(str::trim).unwrap_or_default();
    if args.is_empty() {
        Some(name.to_string())
    } else {
        Some(format!("{name} {args}"))
    }
}

fn collapse_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blanks = 0usize;
    for line in text.lines() {
        if line.trim().is_empty() {
            blanks += 1;
            if blanks <= 1 {
                out.push('\n');
            }
        } else {
            blanks = 0;
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(line);
        }
    }
    out.trim().to_string()
}
