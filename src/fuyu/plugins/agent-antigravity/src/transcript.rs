use fuyu_libs_agents::text::headline;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Kind, Read, Stat, State};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::clean_workspace_path;
use crate::services::Fs;
use crate::sessions::{ToolSummary, antigravity_tool_call, first_line, strip_injected};

const DATA_DIRS: [&str; 3] = ["antigravity", "antigravity-ide", "antigravity-cli"];
const EFFORTS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];
const MAX_ANNOTATION_BYTES: u64 = 64 * 1024;
const HEAD_READ_BYTES: u64 = 256 * 1024;
const TAIL_READ_BYTES: u64 = 256 * 1024;
const HEAD_READ_LINES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Product {
    Ide,
    Desktop,
    Cli,
}

pub fn product_of_transcript(path: &str) -> Option<Product> {
    let parts: Vec<String> = path
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    parts.windows(2).find_map(|pair| match (pair[0].as_str(), pair[1].as_str()) {
        (".gemini", "antigravity-ide") => Some(Product::Ide),
        (".gemini", "antigravity") => Some(Product::Desktop),
        (".gemini", "antigravity-cli") => Some(Product::Cli),
        _ => None,
    })
}

pub fn apps_for_product(product: Option<Product>) -> Vec<String> {
    let order: &[&str] = match product {
        Some(Product::Cli) => &[],
        Some(Product::Desktop) => &["antigravity", "antigravity ide", "antigravity-ide"],
        Some(Product::Ide) | None => &["antigravity ide", "antigravity-ide", "antigravity"],
    };
    order.iter().map(|s| (*s).to_owned()).collect()
}

pub fn model_and_effort(name: &str) -> (String, Option<String>) {
    let effort_of = |level: &str| {
        let low = level.to_ascii_lowercase();
        EFFORTS.contains(&low.as_str()).then_some(low)
    };
    let (base, level) = if let Some((model, level)) = name.strip_suffix(')').and_then(|rest| rest.rsplit_once(" (")) {
        match effort_of(level) {
            Some(lv) => (model.trim(), Some(lv)),
            None => (name, None),
        }
    } else if !name.contains(' ') {
        match name.rsplit_once('-') {
            Some((model, level)) => match effort_of(level) {
                Some(lv) => (model, Some(lv)),
                None => (name, None),
            },
            None => (name, None),
        }
    } else {
        (name, None)
    };
    (format_model_name(base), level)
}

fn title_token(token: &str) -> String {
    let mut chars = token.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {
            format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
        }
        _ => token.to_owned(),
    }
}

fn claude_model_label(bare: &str) -> String {
    let rest = bare.strip_prefix("claude-").unwrap_or(bare);
    let parts: Vec<&str> = rest
        .split('-')
        .filter(|part| !part.is_empty() && !(part.len() == 8 && part.chars().all(|c| c.is_ascii_digit())))
        .collect();
    if let Some((&family, nums)) = parts.split_first()
        && matches!(family, "opus" | "sonnet" | "haiku")
    {
        if nums.is_empty() {
            return title_token(family);
        }
        if nums.iter().all(|n| n.chars().all(|c| c.is_ascii_digit())) {
            return format!("{} {}", title_token(family), nums.join("."));
        }
    }
    bare.split('-').filter(|p| !p.is_empty()).map(title_token).collect::<Vec<_>>().join(" ")
}

pub fn format_model_name(name: &str) -> String {
    if name.contains(' ') {
        return name.to_owned();
    }
    let bare = name.rsplit('/').next().unwrap_or(name);
    let lower = bare.to_ascii_lowercase();
    if lower.starts_with("claude-") {
        return claude_model_label(&lower);
    }
    if lower.starts_with("gemini-") {
        return lower
            .split('-')
            .filter(|part| !part.is_empty())
            .map(title_token)
            .collect::<Vec<_>>()
            .join(" ");
    }
    name.to_owned()
}

pub fn antigravity_window(raw_model: &str) -> Option<u64> {
    let lower = raw_model.to_ascii_lowercase();
    if lower.contains("gemini") || lower.contains("neon") || lower.contains("carbon") || lower.contains("helium") || lower.contains("hydrogen") || lower.contains("orchestrator") {
        Some(1_048_576)
    } else if lower.contains("claude") || lower.contains("opus") || lower.contains("sonnet") || lower.contains("haiku") {
        Some(1_000_000)
    } else {
        None
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotation {
    pub present: bool,
    pub title: Option<String>,
    pub archived: bool,
}

fn skip_ws(bytes: &[u8], index: &mut usize) {
    while bytes.get(*index).is_some_and(u8::is_ascii_whitespace) {
        *index += 1;
    }
}

fn read_ident<'a>(bytes: &'a [u8], index: &mut usize) -> &'a str {
    let start = *index;
    while bytes
        .get(*index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    {
        *index += 1;
    }
    std::str::from_utf8(&bytes[start..*index]).unwrap_or_default()
}

fn read_pbtxt_string(bytes: &[u8], index: &mut usize) -> String {
    let Some(&quote) = bytes.get(*index) else {
        return String::new();
    };
    *index += 1;
    let mut out = Vec::new();
    while let Some(&byte) = bytes.get(*index) {
        *index += 1;
        if byte == quote {
            break;
        }
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        let Some(&esc) = bytes.get(*index) else {
            out.push(b'\\');
            break;
        };
        match esc {
            b'n' => {
                *index += 1;
                out.push(b'\n');
            }
            b'r' => {
                *index += 1;
                out.push(b'\r');
            }
            b't' => {
                *index += 1;
                out.push(b'\t');
            }
            b'x' | b'X' => {
                *index += 1;
                let decoded = bytes
                    .get(*index..*index + 2)
                    .and_then(|pair| std::str::from_utf8(pair).ok())
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                if let Some(hex) = decoded {
                    *index += 2;
                    out.push(hex);
                } else {
                    out.push(esc);
                }
            }
            b'0'..=b'7' => {
                let (mut value, mut digits) = (0u32, 0usize);
                while digits < 3 {
                    let Some(&digit @ b'0'..=b'7') = bytes.get(*index) else { break };
                    value = value * 8 + u32::from(digit - b'0');
                    *index += 1;
                    digits += 1;
                }
                if let Ok(decoded) = u8::try_from(value) {
                    out.push(decoded);
                }
            }
            _ => {
                *index += 1;
                out.push(esc);
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_annotation(text: &str) -> Annotation {
    let bytes = text.as_bytes();
    let mut out = Annotation {
        present: true,
        ..Annotation::default()
    };
    let mut index = 0usize;
    let mut depth = 0usize;
    while let Some(&byte) = bytes.get(index) {
        if byte.is_ascii_whitespace() {
            index += 1;
        } else if byte == b'{' {
            depth += 1;
            index += 1;
        } else if byte == b'}' {
            depth = depth.saturating_sub(1);
            index += 1;
        } else if byte == b'"' || byte == b'\'' {
            let _ = read_pbtxt_string(bytes, &mut index);
        } else if depth == 0 && (byte.is_ascii_alphabetic() || byte == b'_') {
            let key = read_ident(bytes, &mut index);
            skip_ws(bytes, &mut index);
            if bytes.get(index) == Some(&b':') {
                index += 1;
                skip_ws(bytes, &mut index);
            }
            if key == "title" && matches!(bytes.get(index), Some(b'"' | b'\'')) {
                let raw = read_pbtxt_string(bytes, &mut index);
                let clean = first_line(&raw, 60);
                if !clean.is_empty() {
                    out.title = Some(clean);
                }
            } else if key == "archived" && read_ident(bytes, &mut index) == "true" {
                out.archived = true;
            }
        } else {
            index += 1;
        }
    }
    out
}

pub fn brain_root(path: &str) -> Option<String> {
    let norm = clean_workspace_path(path).replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').collect();
    let idx = parts.iter().rposition(|&seg| seg == "brain")?;
    (idx > 0).then(|| parts[..idx].join("/"))
}

pub fn valid_session_id(session_id: &str) -> bool {
    !session_id.is_empty()
        && session_id != "."
        && session_id != ".."
        && !session_id.contains(['/', '\\', ':'])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadKind {
    Subagent,
    Prompt(Option<String>),
}

pub fn parse_transcript_head(text: &str) -> Option<HeadKind> {
    let mut saw_record = false;
    for line in text.lines().take(HEAD_READ_LINES) {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if !saw_record {
            saw_record = true;
            if record["type"] == "SYSTEM_MESSAGE" {
                return Some(HeadKind::Subagent);
            }
        }
        if record["type"] == "USER_INPUT" {
            let prompt = record["content"]
                .as_str()
                .map(strip_injected)
                .map(|s| headline(&s, 60))
                .filter(|s| !s.is_empty());
            return Some(HeadKind::Prompt(prompt));
        }
    }
    saw_record.then_some(HeadKind::Prompt(None))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplyMark {
    Done,
    YourTurn,
    Background,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplyEnding {
    pub message: String,
    pub marker: Option<ReplyMark>,
    pub asks: bool,
}

const OFFER_LENGTH: usize = 40;
const OFFERS: [&str; 10] = [
    "有什么我可以帮", "有什么可以帮", "有什么能帮", "还有什么", "还有其他", "随时告诉我",
    "how can i help", "what can i help", "anything else", "what would you like to work on",
];

pub(crate) fn offers_help(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    line.chars().count() <= OFFER_LENGTH && OFFERS.iter().any(|offer| lower.contains(offer))
}

fn question_like(line: &str) -> bool {
    let trimmed = line.trim();
    if offers_help(trimmed) {
        return false;
    }
    trimmed.ends_with('?')
        || trimmed.ends_with('？')
        || ["同意的话", "要的话", "需要我", "要我", "want me to", "would you like", "shall i"]
            .iter()
            .any(|phrase| trimmed.to_ascii_lowercase().contains(phrase))
}

pub fn parse_reply_ending(raw: &str) -> ReplyEnding {
    let mut lines: Vec<&str> = raw.lines().collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let marker = match lines.last().map(|l| l.trim()) {
        Some("✓") => {
            lines.pop();
            Some(ReplyMark::Done)
        }
        Some("↩") => {
            lines.pop();
            Some(ReplyMark::YourTurn)
        }
        Some("⋯") => {
            lines.pop();
            Some(ReplyMark::Background)
        }
        _ => None,
    };
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let body = lines.join("\n").trim().to_owned();
    let offers = lines.last().is_some_and(|last| offers_help(last));
    let marker = if offers && marker == Some(ReplyMark::YourTurn) { Some(ReplyMark::Done) } else { marker };
    let asks = marker.is_none()
        && lines
            .last()
            .is_some_and(|last| question_like(last));
    ReplyEnding {
        message: body,
        marker,
        asks,
    }
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let m = month;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + i64::from(doe) - 719_468
}

pub fn parse_rfc3339_ms(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.len() < 20 {
        return None;
    }
    let year: i64 = trimmed.get(0..4)?.parse().ok()?;
    if trimmed.as_bytes().get(4) != Some(&b'-') || trimmed.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let month: u32 = trimmed.get(5..7)?.parse().ok()?;
    let day: u32 = trimmed.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if !matches!(trimmed.as_bytes().get(10), Some(b'T' | b't' | b' ')) {
        return None;
    }
    let hour: u64 = trimmed.get(11..13)?.parse().ok()?;
    let minute: u64 = trimmed.get(14..16)?.parse().ok()?;
    let second: u64 = trimmed.get(17..19)?.parse().ok()?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut rest = &trimmed[19..];
    let mut millis = 0u64;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits_len = after_dot.find(|c: char| !c.is_ascii_digit()).unwrap_or(after_dot.len());
        let frac = &after_dot[..digits_len];
        let mut padded = [b'0'; 3];
        for (i, &b) in frac.as_bytes().iter().take(3).enumerate() {
            padded[i] = b;
        }
        millis = std::str::from_utf8(&padded).ok()?.parse().ok()?;
        rest = &after_dot[digits_len..];
    }
    let offset_sec: i64 = if matches!(rest, "Z" | "z") {
        0
    } else if rest.len() >= 6 && matches!(rest.as_bytes()[0], b'+' | b'-') {
        let sign = if rest.as_bytes()[0] == b'+' { 1i64 } else { -1i64 };
        let oh: i64 = rest.get(1..3)?.parse().ok()?;
        let om: i64 = rest.get(4..6)?.parse().ok()?;
        sign * (oh * 3600 + om * 60)
    } else {
        return None;
    };
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + (hour as i64) * 3600 + (minute as i64) * 60 + (second as i64) - offset_sec;
    let total_ms = secs.checked_mul(1_000)?.checked_add(millis as i64)?;
    u64::try_from(total_ms).ok()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranscriptTail {
    pub reply: ReplyEnding,
    pub running_tool: Option<ToolSummary>,
    pub turn_started_ms: Option<u64>,
    pub context_tokens: Option<u64>,
    pub context_model: Option<String>,
    pub answers: Vec<(u64, Option<u64>, u64)>,
    pub latest_ms: u64,
    pub interrupted: bool,
}

const PACED: usize = 5;

impl TranscriptTail {
    pub fn speed(&self, ended_ms: Option<u64>) -> u32 {
        let timed = self.answers.iter().filter_map(|(from, until, tokens)| Some((until.or(ended_ms)?.checked_sub(*from).filter(|ms| *ms > 0)?, *tokens)));
        let (ms, tokens) = timed.take(PACED).fold((0, 0), |(ms, tokens), one| (ms + one.0, tokens + one.1));
        (tokens * 1_000 + ms / 2).checked_div(ms).and_then(|speed| u32::try_from(speed).ok()).unwrap_or(0)
    }
}

pub fn parse_transcript_tail(tail: &str, partial_first_line: bool) -> TranscriptTail {
    let mut lines: Vec<&str> = tail.lines().collect();
    if partial_first_line && !lines.is_empty() {
        lines.remove(0);
    }
    let records: Vec<Value> = lines
        .into_iter()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .collect();

    let mut last_reply = None;
    for rec in &records {
        match rec["type"].as_str() {
            Some("USER_INPUT") => break,
            Some("PLANNER_RESPONSE") => {
                if let Some(content) = rec["content"].as_str().filter(|s| !s.trim().is_empty()) {
                    last_reply = Some(parse_reply_ending(content));
                    break;
                }
            }
            _ => {}
        }
    }

    let mut running_tool = None;
    for rec in &records {
        match rec["type"].as_str() {
            Some("USER_INPUT") => break,
            Some("PLANNER_RESPONSE") => {
                if let Some(call) = rec["tool_calls"].as_array().and_then(|calls| calls.last()) {
                    running_tool = antigravity_tool_call(call);
                    break;
                }
            }
            _ => {}
        }
    }

    let turn_started_ms = records
        .iter()
        .find(|rec| rec["type"] == "USER_INPUT")
        .and_then(|rec| rec["created_at"].as_str())
        .and_then(parse_rfc3339_ms);

    let mut context_tokens = None;
    let mut context_model = None;
    for rec in &records {
        match rec["type"].as_str() {
            Some("CHECKPOINT") => break,
            Some("PLANNER_RESPONSE") if rec["input_tokens"].is_u64() => {
                let total: u64 = ["input_tokens", "cache_read_tokens"]
                    .iter()
                    .filter_map(|key| rec[*key].as_u64())
                    .sum();
                if total > 0 {
                    context_tokens = Some(total);
                    context_model = rec["model"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
                }
                break;
            }
            _ => {}
        }
    }

    let mut answers = Vec::new();
    let mut later = None;
    let mut is_latest = true;
    for rec in &records {
        let at = rec["created_at"].as_str().and_then(parse_rfc3339_ms);
        if let (Some(at), Some(tokens)) = (at, rec["output_tokens"].as_u64().filter(|tokens| *tokens > 0))
            && (is_latest || later.is_some())
        {
            answers.push((at, later, tokens));
        }
        is_latest = false;
        later = if rec["type"] == "USER_INPUT" { None } else { at.or(later) };
    }

    TranscriptTail {
        latest_ms: records.iter().filter_map(|rec| rec["created_at"].as_str()).find_map(parse_rfc3339_ms).unwrap_or(0),
        interrupted: records.first().is_some_and(|rec| rec["status"] == "CANCELED"),
        answers,
        reply: last_reply.unwrap_or_default(),
        running_tool,
        turn_started_ms,
        context_tokens,
        context_model,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatuslineSnap {
    pub session_id: String,
    pub window_size: u64,
    pub current_tokens: Option<u64>,
}

pub fn parse_statusline_snapshot(text: &str) -> Option<StatuslineSnap> {
    let input: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let session_id = input["conversation_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .or_else(|| input["session_id"].as_str().filter(|id| !id.is_empty()))?
        .to_owned();
    let window = &input["context_window"];
    let window_size = window["context_window_size"].as_u64().filter(|&size| size > 0)?;
    let usage = &window["current_usage"];
    let total: u64 = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]
        .iter()
        .filter_map(|key| usage[*key].as_u64())
        .sum();
    Some(StatuslineSnap {
        session_id,
        window_size,
        current_tokens: (total > 0).then_some(total),
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Enrichment {
    pub session_id: String,
    pub annotation: Annotation,
    pub head: Option<HeadKind>,
    pub tail: Option<TranscriptTail>,
}

async fn read_slice(fs: &dyn Fs, path: &str, offset: u64, length: u64) -> Option<String> {
    let res = fs
        .read(
            Caller::default(),
            Read::new(path.to_owned()).with_offset(offset).with_length(Some(length)).with_blob(false),
        )
        .await
        .ok()?;
    let bytes = match res.content {
        Content::Bytes(b) => b.0,
        Content::Text(t) => t.into_bytes(),
        Content::Blob(_) => return None,
    };
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

async fn file_size(fs: &dyn Fs, path: &str) -> Option<u64> {
    let stats = fs
        .stat(Caller::default(), Stat::new(vec![path.to_owned()]))
        .await
        .ok()?;
    let first = stats.first()?;
    (first.state == State::Present && first.kind == Some(Kind::File)).then_some(first.size)
}

async fn resolve_transcript(fs: &dyn Fs, given: Option<&str>) -> Option<(String, u64)> {
    let raw = given?.trim();
    if raw.is_empty() {
        return None;
    }
    let norm = clean_workspace_path(raw).replace('\\', "/");
    if let Some(size) = file_size(fs, &norm).await {
        return Some((norm, size));
    }
    if let Some((dir, name)) = norm.rsplit_once('/')
        && name != "transcript.jsonl"
    {
        let fallback = format!("{dir}/transcript.jsonl");
        if let Some(size) = file_size(fs, &fallback).await {
            return Some((fallback, size));
        }
    }
    None
}

pub async fn enrich_session(
    fs: &dyn Fs,
    session_id: String,
    gemini: String,
    brain_dir: Option<String>,
    transcript_path: Option<String>,
    need_head: bool,
) -> Enrichment {
    let mut annotation = Annotation::default();
    if valid_session_id(&session_id) {
        let mut candidates = Vec::new();
        if let Some(brain) = &brain_dir {
            candidates.push(format!("{brain}/annotations/{session_id}.pbtxt"));
        }
        if !gemini.is_empty() {
            for sub in DATA_DIRS {
                let candidate = format!("{gemini}/{sub}/annotations/{session_id}.pbtxt");
                if !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
            }
        }
        for path in candidates {
            if file_size(fs, &path).await.is_some()
                && let Some(text) = read_slice(fs, &path, 0, MAX_ANNOTATION_BYTES).await
            {
                annotation = parse_annotation(&text);
                break;
            }
        }
    }

    if annotation.archived {
        return Enrichment {
            session_id,
            annotation,
            head: None,
            tail: None,
        };
    }

    let resolved = resolve_transcript(fs, transcript_path.as_deref()).await;
    let head = if need_head && annotation.title.is_none() {
        if let Some((ref path, _)) = resolved {
            read_slice(fs, path, 0, HEAD_READ_BYTES)
                .await
                .and_then(|text| parse_transcript_head(&text))
        } else {
            None
        }
    } else {
        None
    };

    let tail = if let Some((ref path, size)) = resolved {
        let offset = size.saturating_sub(TAIL_READ_BYTES);
        read_slice(fs, path, offset, TAIL_READ_BYTES)
            .await
            .map(|text| parse_transcript_tail(&text, offset > 0))
    } else {
        None
    };

    Enrichment {
        session_id,
        annotation,
        head,
        tail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offer_to_help_is_not_a_question_that_waits() {
        for (reply, asks) in [
            ("你好！有什么我可以帮你的？", false),
            ("改好了。\n\n还有什么需要处理的吗？", false),
            ("Hi! How can I help you today?", false),
            ("用 A 还是 B？", true),
            ("要我现在提交吗？", true),
        ] {
            assert_eq!(parse_reply_ending(reply).asks, asks, "{reply}");
        }
        assert_eq!(parse_reply_ending("你好！有什么我可以帮你的？\n\n↩").marker, Some(ReplyMark::Done));
        assert_eq!(parse_reply_ending("用 A 还是 B？\n\n↩").marker, Some(ReplyMark::YourTurn));
    }
}
