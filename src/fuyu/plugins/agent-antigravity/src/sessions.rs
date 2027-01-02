use std::collections::BTreeMap;

use crate::list::Table;
use fuyu_contracts_agents::{Session, Status, jump};
use fuyu_libs_agents::text::headline;
use fuyu_system_relay::Ancestor;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{QUESTION_TOOL, clean_workspace_path};
use crate::transcript::{
    Annotation, Enrichment, HeadKind, Product, ReplyMark, StatuslineSnap, antigravity_window, brain_root,
    model_and_effort, product_of_transcript,
};

pub const AGENT: &str = "antigravity";
pub const KEPT_SESSIONS: usize = 50;
pub const TITLE_LIMIT: usize = 60;
pub const DETAIL_LIMIT: usize = 100;
pub const PROMPT_LIMIT: usize = 200;
pub const REPLY_LIMIT: usize = 200;
pub const SILENT_MS: u64 = 10 * 60_000;
pub const LOOK_MS: u64 = 2 * 60_000;
pub const BG_STALE_MS: u64 = 10 * 60_000;
pub const ORCA_WAITING_STALE_MS: u64 = 60 * 60_000;

const ORCA_ENV: [&str; 3] = ["ORCA_AGENT_SESSION_ID", "ORCA_PANE_KEY", "ORCA_TERMINAL_HANDLE"];
const INJECTED_TAGS: [&str; 6] = [
    "ADDITIONAL_METADATA",
    "SYSTEM_MESSAGE",
    "task-notification",
    "system-reminder",
    "side-sessions-event",
    "ci-monitor-event",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Happened {
    Nothing,
    Done,
    Failed,
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSummary {
    pub name: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionExtra {
    pub raw_model: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub context_used: u64,
    pub context_window: u64,
    pub speed: u32,
    pub product: Option<Product>,
    pub brain_dir: Option<String>,
    pub transcript_path: Option<String>,
    pub annotation_title: Option<String>,
    pub head_checked: bool,
    pub head_title: Option<String>,
    pub subagent: bool,
    pub archived: bool,
    pub headless: bool,
    pub bg_waiting_since: Option<u64>,
    pub question_waiting: bool,
    pub turn_over: bool,
    #[serde(skip)]
    pub looked_ms: u64,
}

impl SessionExtra {
    pub fn fills(&mut self, used: u64, window: u64) {
        (self.context_used, self.context_window) = (used, window);
    }
}

fn unseen_char(ch: char) -> bool {
    (ch.is_control() && ch != '\n' && ch != '\t')
        || matches!(
            u32::from(ch),
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F..=0x1160
                | 0x17B4..=0x17B5
                | 0x180B..=0x180F
                | 0x200B..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x206F
                | 0x2800
                | 0x3164
                | 0xFE00..=0xFE0E
                | 0xFEFF
                | 0xFFA0
                | 0xFFF9..=0xFFFB
                | 0xE0000..=0xE007F
                | 0xE0100..=0xE01EF
        )
}

pub fn shown(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if unseen_char(ch) {
                format!("\\u{{{:x}}}", u32::from(ch))
            } else {
                ch.to_string()
            }
        })
        .collect()
}

pub fn cut(text: &str, limit: usize) -> (String, bool) {
    match text.char_indices().nth(limit) {
        Some((end, _)) => (format!("{}…", &text[..end]), true),
        None => (text.to_owned(), false),
    }
}

pub fn first_line(text: &str, limit: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    cut(&shown(line), limit).0
}

pub fn ending(reply: &str) -> String {
    let trimmed = reply.trim_end();
    let skip = trimmed.chars().count().saturating_sub(REPLY_LIMIT);
    trimmed.chars().skip(skip).collect()
}

pub fn folder_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

pub fn one_line(raw: &str) -> String {
    let mut out = String::new();
    let mut continued = true;
    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str(if continued || starts_continuation(line) { " " } else { "; " });
        }
        if let Some(stripped) = line.strip_suffix('\\') {
            out.push_str(stripped.trim_end());
            continued = true;
        } else {
            out.push_str(line);
            continued = continues_line(line);
        }
    }
    out
}

fn starts_continuation(line: &str) -> bool {
    line.starts_with([';', '|', '}', ')'])
        || line.starts_with("&&")
        || matches!(
            line.split_whitespace().next(),
            Some("then" | "do" | "else" | "elif" | "fi" | "done" | "esac")
        )
}

fn continues_line(line: &str) -> bool {
    line.ends_with([';', '|', '{', '('])
        || line.ends_with("&&")
        || line.ends_with("||")
        || matches!(line.split_whitespace().last(), Some("then" | "do" | "else"))
}

fn extract_tag<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(&text[start..end])
}

fn without_tag(text: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        if !after.starts_with(['>', ' ', '\n', '\r']) {
            kept.push_str(&rest[..start + open.len()]);
            rest = after;
            continue;
        }
        kept.push_str(&rest[..start]);
        rest = after.find(&close).map_or("", |end| &after[end + close.len()..]);
    }
    kept.push_str(rest);
    kept
}

pub fn strip_injected(prompt: &str) -> String {
    let base = extract_tag(prompt, "USER_REQUEST").unwrap_or(prompt);
    INJECTED_TAGS
        .iter()
        .fold(base.to_owned(), |acc, tag| without_tag(&acc, tag))
}

pub fn antigravity_tool_call(call: &Value) -> Option<ToolSummary> {
    let raw_name = call["name"].as_str()?;
    let name = raw_name.rsplit("__").next().unwrap_or(raw_name).trim();
    if name.is_empty() {
        return None;
    }
    let args = &call["args"];
    let path = ["AbsolutePath", "Path", "TargetFile"]
        .iter()
        .find_map(|key| args[*key].as_str().filter(|s| !s.is_empty()))
        .map(|p| folder_name(p).to_owned());
    let detail = args["CommandLine"]
        .as_str()
        .or_else(|| args["command"].as_str())
        .filter(|s| !s.is_empty())
        .map(one_line)
        .or(path)
        .or_else(|| args["query"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
        .or_else(|| {
            args["questions"][0]["question"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .map(|s| first_line(&s, 80))
        .filter(|s| !s.is_empty());
    Some(ToolSummary {
        name: name.to_owned(),
        detail,
    })
}

pub fn format_tool_detail(tool: &ToolSummary) -> String {
    match &tool.detail {
        Some(detail) if !detail.is_empty() => first_line(&format!("{} {detail}", tool.name), DETAIL_LIMIT),
        _ => first_line(&tool.name, DETAIL_LIMIT),
    }
}

#[derive(Debug, Clone)]
pub struct HookPayload {
    pub session_id: String,
    pub phase: String,
    pub cwd: Option<String>,
    pub prompt: Option<String>,
    pub raw_model: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub brain_dir: Option<String>,
    pub transcript_path: Option<String>,
    pub tool: Option<ToolSummary>,
    pub last_reply: Option<String>,
    pub background_running: bool,
}

fn non_empty_str(val: &Value) -> Option<String> {
    val.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

pub fn parse_hook_payload(raw: &str, arg_phase: Option<&str>, fallback_cwd: &str) -> Option<HookPayload> {
    let clean = raw.trim_start_matches('\u{feff}').trim();
    let val: Value = serde_json::from_str(clean).ok()?;
    let obj = val.as_object()?;
    let session_id = non_empty_str(&val["conversationId"]).or_else(|| non_empty_str(&val["session_id"]))?;
    let event = non_empty_str(&val["hookEventName"])
        .or_else(|| non_empty_str(&val["hook_event_name"]))
        .unwrap_or_default();
    let tool = obj
        .get("toolCall")
        .and_then(antigravity_tool_call)
        .or_else(|| {
            let name = non_empty_str(&val["tool_name"])?;
            let args = val.get("tool_input").cloned().unwrap_or(Value::Null);
            antigravity_tool_call(&serde_json::json!({ "name": name, "args": args }))
        });
    let phase = match arg_phase.unwrap_or("") {
        "start" => "SessionStart".to_owned(),
        "running" => "PreInvocation".to_owned(),
        "ask" => "AskQuestion".to_owned(),
        "answered" => "AnsweredQuestion".to_owned(),
        "stop" if event != "StopFailure" => "Stop".to_owned(),
        _ if event == "PreToolUse" && tool.as_ref().is_some_and(|t| t.name == QUESTION_TOOL) => {
            "AskQuestion".to_owned()
        }
        _ if event == "PostToolUse" && tool.as_ref().is_some_and(|t| t.name == QUESTION_TOOL) => {
            "AnsweredQuestion".to_owned()
        }
        _ if !event.is_empty() => event,
        _ => "PreInvocation".to_owned(),
    };
    let workspace = val["workspacePaths"]
        .as_array()
        .and_then(|arr| arr.iter().find_map(non_empty_str))
        .map(|p| clean_workspace_path(&p));
    let cwd = non_empty_str(&val["cwd"])
        .or(workspace)
        .or_else(|| {
            let fb = fallback_cwd.trim();
            (!fb.is_empty()).then(|| fb.to_owned())
        });
    let prompt = val["lastUserInput"]
        .as_str()
        .or_else(|| val["prompt"].as_str())
        .map(strip_injected)
        .filter(|s| !s.trim().is_empty());
    let raw_model = non_empty_str(&val["modelName"]).or_else(|| non_empty_str(&val["model"]));
    let (model, effort) = match &raw_model {
        Some(m) => {
            let (label, eff) = model_and_effort(m);
            (Some(label), eff)
        }
        None => (None, None),
    };
    let transcript_path = non_empty_str(&val["transcriptPath"]).or_else(|| non_empty_str(&val["transcript_path"]));
    let brain_dir = non_empty_str(&val["artifactDirectoryPath"])
        .as_deref()
        .and_then(brain_root)
        .or_else(|| transcript_path.as_deref().and_then(brain_root));
    let last_reply = non_empty_str(&val["last_assistant_message"]).or_else(|| non_empty_str(&val["lastAssistantMessage"]));
    let background_running = val["background_tasks"]
        .as_array()
        .is_some_and(|tasks| tasks.iter().any(|task| task["status"] == "running"));
    Some(HookPayload {
        session_id,
        phase,
        cwd,
        prompt,
        raw_model,
        model,
        effort,
        brain_dir,
        transcript_path,
        tool,
        last_reply,
        background_running,
    })
}

pub fn find_or_insert<'a>(sessions: &'a mut Vec<Session>, id: &str, now: u64) -> &'a mut Session {
    let at = match sessions.iter().position(|one| one.id == id) {
        Some(at) => at,
        None => {
            sessions.push(Session::new(id.to_owned()).with_agent(AGENT.to_owned()).with_started_ms(now).with_updated_ms(now));
            sessions.len() - 1
        }
    };
    &mut sessions[at]
}

fn check_headless_cli(cwd: &str, extra: &SessionExtra, annotation_present: bool) -> bool {
    if !cwd.is_empty() || annotation_present {
        return false;
    }
    let from_cli = |p: &str| {
        p.replace('\\', "/")
            .split('/')
            .any(|seg| seg.eq_ignore_ascii_case("antigravity-cli"))
    };
    extra.brain_dir.as_deref().is_some_and(from_cli) || extra.transcript_path.as_deref().is_some_and(from_cli)
}

pub fn apply_hook(
    sessions: &mut Vec<Session>,
    extras: &mut Table<SessionExtra>,
    replies: &mut Table<String>,
    payload: &HookPayload,
    now: u64,
) -> Happened {
    let late = matches!(
        payload.phase.as_str(),
        "SessionEnd" | "Interrupt" | "PostToolUse" | "AnsweredQuestion"
    );
    if late && !sessions.iter().any(|s| s.id == payload.session_id) {
        return Happened::Nothing;
    }
    let session = find_or_insert(sessions, &payload.session_id, now);
    session.agent = AGENT.to_owned();
    session.updated_ms = now;
    let extra = extras.or_default(payload.session_id.clone());

    if let Some(cwd) = &payload.cwd {
        session.folder.clone_from(cwd);
    }
    if let Some(raw_m) = &payload.raw_model {
        extra.raw_model = Some(raw_m.clone());
    }
    if let Some(m) = &payload.model {
        extra.model = Some(m.clone());
    }
    if payload.effort.is_some() {
        extra.effort.clone_from(&payload.effort);
    }
    if let Some(brain) = &payload.brain_dir {
        extra.brain_dir = Some(brain.clone());
    }
    if let Some(tp) = &payload.transcript_path {
        if let Some(prod) = product_of_transcript(tp) {
            extra.product = Some(prod);
        }
        if extra.transcript_path.as_deref() != Some(tp.as_str()) {
            extra.transcript_path = Some(tp.clone());
        }
    }
    extra.headless = check_headless_cli(&session.folder, extra, extra.annotation_title.is_some());

    if let Some(prompt) = &payload.prompt {
        let p_short = first_line(prompt, PROMPT_LIMIT);
        if !p_short.is_empty() {
            session.last_prompt = p_short;
            if extra.annotation_title.is_none() && extra.head_title.is_none() && session.title.is_empty() {
                session.title = headline(prompt, TITLE_LIMIT);
            }
        }
    }

    if matches!(
        payload.phase.as_str(),
        "SessionStart" | "PreInvocation" | "UserPromptSubmit" | "PreToolUse" | "AskQuestion"
    ) {
        session.ended = false;
    }

    let was_over = std::mem::take(&mut extra.turn_over);
    let happened = match payload.phase.as_str() {
        "SessionStart" => {
            session.status = Status::Idle;
            extra.bg_waiting_since = None;
            extra.question_waiting = false;
            Happened::Nothing
        }
        "SessionEnd" => {
            session.ended = true;
            extra.bg_waiting_since = None;
            extra.question_waiting = false;
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
            }
            Happened::Nothing
        }
        "Interrupt" => {
            extra.bg_waiting_since = None;
            extra.question_waiting = false;
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
            }
            Happened::Nothing
        }
        "PreInvocation" | "UserPromptSubmit" => {
            let goes_on = match session.status {
                Status::Working => true,
                Status::Waiting => !was_over,
                _ => false,
            };
            if !goes_on || session.turn_ms == 0 || payload.phase == "UserPromptSubmit" {
                session.turn_ms = now;
            }
            session.status = Status::Working;
            extra.bg_waiting_since = None;
            extra.question_waiting = false;
            if let Some(prompt) = &payload.prompt {
                session.detail = first_line(prompt, DETAIL_LIMIT);
            }
            Happened::Nothing
        }
        "AskQuestion" => {
            let before = session.status.clone();
            session.status = Status::Waiting;
            extra.bg_waiting_since = None;
            extra.question_waiting = true;
            if let Some(tool) = &payload.tool {
                session.detail = format_tool_detail(tool);
            }
            if before == Status::Waiting {
                Happened::Nothing
            } else {
                Happened::Waiting
            }
        }
        "AnsweredQuestion" | "PostToolUse" | "PreToolUse" => {
            session.status = Status::Working;
            extra.bg_waiting_since = None;
            extra.question_waiting = false;
            if let Some(tool) = &payload.tool {
                session.detail = format_tool_detail(tool);
            }
            Happened::Nothing
        }
        "Notification" => {
            let before = session.status.clone();
            session.status = Status::Waiting;
            extra.question_waiting = true;
            if before == Status::Waiting {
                Happened::Nothing
            } else {
                Happened::Waiting
            }
        }
        "StopFailure" => {
            session.status = Status::Failed;
            extra.bg_waiting_since = None;
            extra.question_waiting = false;
            Happened::Failed
        }
        "Stop" => {
            extra.question_waiting = false;
            if let Some(reply_raw) = &payload.last_reply {
                let parsed = crate::transcript::parse_reply_ending(reply_raw);
                if !parsed.message.is_empty() {
                    replies.insert(session.id.clone(), ending(&parsed.message));
                    session.detail = first_line(&parsed.message, DETAIL_LIMIT);
                }
                if parsed.marker == Some(ReplyMark::Background) || (payload.background_running && parsed.marker.is_none()) {
                    session.status = Status::Working;
                    extra.bg_waiting_since = Some(now);
                    Happened::Nothing
                } else if parsed.marker == Some(ReplyMark::YourTurn) || parsed.asks {
                    session.status = Status::Waiting;
                    extra.bg_waiting_since = None;
                    extra.question_waiting = true;
                    extra.turn_over = true;
                    Happened::Waiting
                } else {
                    session.status = Status::Done;
                    extra.bg_waiting_since = None;
                    Happened::Done
                }
            } else if payload.background_running {
                session.status = Status::Working;
                extra.bg_waiting_since = Some(now);
                Happened::Nothing
            } else {
                session.status = Status::Done;
                extra.bg_waiting_since = None;
                Happened::Done
            }
        }
        _ => Happened::Nothing,
    };

    trim_sessions(sessions, extras, replies);
    happened
}

pub fn apply_enrichment(
    sessions: &mut [Session],
    extras: &mut Table<SessionExtra>,
    replies: &mut Table<String>,
    statuslines: &Table<StatuslineSnap>,
    enrichment: Enrichment,
    was_stop: bool,
    now: u64,
) -> Option<Happened> {
    let session = sessions.iter_mut().find(|s| s.id == enrichment.session_id)?;
    let extra = extras.or_default(enrichment.session_id.clone());
    let Annotation {
        present,
        title: ann_title,
        archived,
    } = enrichment.annotation;
    extra.archived = archived;
    if let Some(title) = ann_title {
        session.title.clone_from(&title);
        extra.annotation_title = Some(title);
    }
    extra.headless = check_headless_cli(&session.folder, extra, present);

    if let Some(head) = enrichment.head {
        extra.head_checked = true;
        match head {
            HeadKind::Subagent => {
                if extra.annotation_title.is_none() {
                    extra.subagent = true;
                }
            }
            HeadKind::Prompt(first) => {
                if let Some(title) = first {
                    if extra.annotation_title.is_none() {
                        session.title.clone_from(&title);
                    }
                    extra.head_title = Some(title);
                }
            }
        }
    }

    let mut adjusted = None;
    if let Some(tail) = enrichment.tail {
        if let Some(started) = tail.turn_started_ms {
            session.turn_ms = started;
        }
        if session.status == Status::Working && extra.bg_waiting_since.is_none() {
            session.updated_ms = session.updated_ms.max(tail.latest_ms.min(now));
            if tail.interrupted && now.saturating_sub(session.updated_ms) >= LOOK_MS {
                session.status = Status::Idle;
                extra.question_waiting = false;
            }
        }
        if session.status == Status::Working
            && !extra.question_waiting
            && let Some(tool) = &tail.running_tool
        {
            session.detail = format_tool_detail(tool);
        }
        if !tail.reply.message.is_empty() {
            replies.insert(session.id.clone(), ending(&tail.reply.message));
            if matches!(session.status, Status::Done | Status::Waiting) && !extra.question_waiting {
                session.detail = first_line(&tail.reply.message, DETAIL_LIMIT);
            }
        }
        if was_stop && matches!(session.status, Status::Done | Status::Working | Status::Waiting) {
            match tail.reply.marker {
                Some(ReplyMark::Background) => {
                    if now.saturating_sub(session.updated_ms) < BG_STALE_MS {
                        session.status = Status::Working;
                        extra.bg_waiting_since = Some(session.updated_ms);
                        adjusted = Some(Happened::Nothing);
                    }
                }
                Some(ReplyMark::YourTurn) => {
                    let changed = session.status != Status::Waiting;
                    session.status = Status::Waiting;
                    extra.bg_waiting_since = None;
                    extra.question_waiting = true;
                    extra.turn_over = true;
                    if changed {
                        adjusted = Some(Happened::Waiting);
                    }
                }
                None if tail.reply.asks => {
                    let changed = session.status != Status::Waiting;
                    session.status = Status::Waiting;
                    extra.bg_waiting_since = None;
                    extra.question_waiting = true;
                    extra.turn_over = true;
                    if changed {
                        adjusted = Some(Happened::Waiting);
                    }
                }
                Some(ReplyMark::Done) => {
                    let changed = session.status != Status::Done;
                    session.status = Status::Done;
                    extra.bg_waiting_since = None;
                    if changed {
                        adjusted = Some(Happened::Done);
                    }
                }
                None => {}
            }
        }

        let snap = statuslines.get(&session.id);
        let tokens = tail.context_tokens.or_else(|| snap.and_then(|s| s.current_tokens));
        let window = snap
            .map(|s| s.window_size)
            .or_else(|| {
                tail.context_model
                    .as_deref()
                    .or(extra.raw_model.as_deref())
                    .and_then(antigravity_window)
            });
        extra.fills(tokens.unwrap_or_default(), window.unwrap_or(extra.context_window));
        let is_over = session.status != Status::Working;
        let speed = tail.speed(is_over.then_some(session.updated_ms));
        if speed > 0 {
            extra.speed = speed;
        }
    } else if let Some(snap) = statuslines.get(&session.id) {
        extra.fills(snap.current_tokens.unwrap_or_default(), snap.window_size);
    }
    Some(adjusted.unwrap_or(Happened::Nothing))
}

pub fn place_host(
    sessions: &mut [Session],
    id: &str,
    ancestors: &[Ancestor],
    env: &BTreeMap<String, String>,
) {
    let processes = ancestors
        .iter()
        .map(|one| jump::Proc::new().with_pid(one.pid).with_name(one.name.clone()).with_started(one.started))
        .collect();
    let env_kept = jump::ENV
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), env.get(*name)?.clone())))
        .collect();
    let host = jump::Host::new().with_processes(processes).with_env(env_kept);
    if !host.is_empty()
        && let Some(session) = sessions.iter_mut().find(|one| one.id == id)
    {
        session.host = host;
    }
}

pub fn in_orca(session: &Session) -> bool {
    ORCA_ENV
        .iter()
        .any(|name| session.host.env.get(*name).is_some_and(|v| !v.is_empty()))
}

pub fn visible_session(session: &Session, extras: &Table<SessionExtra>) -> bool {
    let Some(extra) = extras.get(&session.id) else {
        return true;
    };
    !extra.archived && !extra.headless && !(extra.subagent && extra.annotation_title.is_none())
}

fn trim_sessions(
    sessions: &mut Vec<Session>,
    extras: &mut Table<SessionExtra>,
    replies: &mut Table<String>,
) {
    while sessions.len() > KEPT_SESSIONS {
        let oldest = sessions
            .iter()
            .enumerate()
            .min_by_key(|(_, one)| (!one.ended, one.updated_ms))
            .map(|(at, _)| at);
        let Some(at) = oldest else { return };
        let gone = sessions.remove(at);
        extras.remove(&gone.id);
        replies.remove(&gone.id);
    }
}

pub fn ordered_sessions<'a>(
    sessions: &'a [Session],
    extras: &Table<SessionExtra>,
) -> Vec<&'a Session> {
    let rank = |one: &Session| match one.status {
        _ if one.ended => 3,
        Status::Waiting => 0,
        Status::Working => 1,
        _ => 2,
    };
    let mut list: Vec<&Session> = sessions
        .iter()
        .filter(|one| visible_session(one, extras))
        .collect();
    fuyu_plugin::sort_few(&mut list, |a, b| (rank(a), std::cmp::Reverse(a.updated_ms)).cmp(&(rank(b), std::cmp::Reverse(b.updated_ms))));
    list
}
