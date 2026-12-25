use serde_json::Value;

use super::Body;

const USER_INJECTED_TAGS: [&str; 11] = [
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

const CODEX_WRAPPERS: [(&str, &str); 7] = [
    ("<INSTRUCTIONS>", "</INSTRUCTIONS>"),
    ("<environment_context>", "</environment_context>"),
    ("<user_instructions>", "</user_instructions>"),
    ("<permissions instructions>", "</permissions instructions>"),
    ("<collaboration_mode>", "</collaboration_mode>"),
    ("<skills_instructions>", "</skills_instructions>"),
    ("<turn_aborted>", "</turn_aborted>"),
];

pub(crate) fn append_bounded(body: &mut Body, piece: &str, max_bytes: usize) {
    if piece.is_empty() || body.truncated {
        return;
    }
    if max_bytes == 0 {
        body.truncated = true;
        return;
    }
    let sep = if body.text.is_empty() { "" } else { "\n\n" };
    if body.text.len().saturating_add(sep.len()).saturating_add(piece.len()) <= max_bytes {
        body.text.push_str(sep);
        body.text.push_str(piece);
        return;
    }
    body.truncated = true;
    let remaining = max_bytes.saturating_sub(body.text.len());
    if remaining <= sep.len() {
        return;
    }
    body.text.push_str(sep);
    let room = max_bytes - body.text.len();
    let end = floor_char_boundary(piece, room);
    body.text.push_str(&piece[..end]);
}

fn floor_char_boundary(text: &str, max_bytes: usize) -> usize {
    if max_bytes >= text.len() {
        return text.len();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

pub(crate) fn clean_user_text(raw: &str) -> Option<String> {
    let stripped = strip_tags(raw, &USER_INJECTED_TAGS);
    let stripped = strip_peer_prefix(&stripped);
    let trimmed = stripped.trim();
    if trimmed.is_empty() || is_local_command_caveat(trimmed) {
        return None;
    }
    if trimmed.contains("<command-name>") {
        let formatted = format_slash_command(trimmed)?;
        return non_empty(&formatted);
    }
    if trimmed.contains("<bash-input>") {
        let without_out = strip_tags(trimmed, &BASH_OUTPUT_TAGS);
        if let Some(cmd) = tag_inner(&without_out, "bash-input") {
            return non_empty(cmd);
        }
    }
    let collapsed = collapse_blank_lines(trimmed);
    non_empty(&collapsed)
}

pub(crate) fn clean_assistant_text(raw: &str) -> Option<String> {
    let stripped = strip_tags(raw, &["system-reminder"]);
    let without_marker = strip_reply_marker(stripped.trim());
    let collapsed = collapse_blank_lines(without_marker.trim());
    non_empty(&collapsed)
}

pub(crate) fn is_codex_injected_user_text(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with("# AGENTS.md instructions") && trimmed.contains("<INSTRUCTIONS>") {
        return true;
    }
    CODEX_WRAPPERS
        .iter()
        .any(|(open, close)| trimmed.starts_with(open) && trimmed.ends_with(close))
}

pub(crate) fn extract_codex_content(content: &Value, is_user: bool) -> Option<String> {
    if let Some(raw) = content.as_str() {
        if is_user && is_codex_injected_user_text(raw) {
            return None;
        }
        return non_empty(raw);
    }
    let parts = content.as_array()?;
    let collected: Vec<&str> = parts
        .iter()
        .filter(|part| {
            matches!(
                part["type"].as_str(),
                None | Some("text" | "Text" | "input_text" | "output_text")
            )
        })
        .filter_map(|part| part["text"].as_str())
        .filter(|text| !is_user || !is_codex_injected_user_text(text))
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect();
    (!collected.is_empty()).then(|| collected.join("\n"))
}

pub(crate) fn fingerprint(text: &str) -> (u128, usize) {
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in text.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    (hash, text.len())
}

fn non_empty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn strip_reply_marker(text: &str) -> &str {
    let trimmed = text.trim_end();
    let (rest, last) = match trimmed.rfind('\n') {
        Some(at) => (&trimmed[..at], &trimmed[at + 1..]),
        None => ("", trimmed),
    };
    let clean_last = last.trim().trim_end_matches(['\u{FE0E}', '\u{FE0F}']);
    if matches!(clean_last, "↩" | "⋯" | "✓") {
        rest.trim_end()
    } else {
        text
    }
}

fn strip_tags(text: &str, tags: &[&str]) -> String {
    tags.iter()
        .fold(text.to_owned(), |acc, tag| strip_tag_spans(&acc, tag))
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

fn tag_inner<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&format!("</{tag}>"))?;
    Some(&text[start..start + end])
}

fn strip_peer_prefix(text: &str) -> String {
    let trimmed = text.trim();
    const HEADER: &str = "Another Claude session sent a message:";
    if trimmed == HEADER {
        return String::new();
    }
    trimmed
        .strip_prefix(HEADER)
        .map_or_else(|| text.to_owned(), |rest| rest.trim_start().to_owned())
}

fn is_local_command_caveat(trimmed: &str) -> bool {
    trimmed.starts_with("Caveat:") && trimmed.contains("local commands")
}

fn format_slash_command(text: &str) -> Option<String> {
    let name = tag_inner(text, "command-name")?.trim();
    if name.is_empty() {
        return None;
    }
    let args = tag_inner(text, "command-args").map(str::trim).unwrap_or_default();
    if args.is_empty() {
        Some(name.to_owned())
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
            if blanks <= 1 && !out.is_empty() {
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
    out.trim().to_owned()
}
