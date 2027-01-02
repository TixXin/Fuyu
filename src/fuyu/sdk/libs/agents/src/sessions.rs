use fuyu_contracts_agents::{Session, Status};

use crate::harness::Helper;
use crate::headline::headline;
use crate::hook::{Body, closing, first_line, gist, one_line, plain, root_of, to_the_user, tool_text, typed};
use crate::mask::mask;

const KEPT: usize = 50;
pub const TITLE: usize = 60;
pub const DETAIL: usize = 100;
pub const PROMPT: usize = 200;
const CLOSING: usize = 400;
const ASKS_LEAVE: &str = "needs your permission to use";

pub const QUIET_MS: u64 = 60_000;
const REPLY_END: usize = 200;

pub fn ending(reply: &str) -> String {
    let reply = reply.trim_end();
    let skip = reply.chars().count().saturating_sub(REPLY_END);
    reply.chars().skip(skip).collect()
}

pub fn comes_to(closing: &str, reply: &str, your_turn: bool) -> String {
    match closing.trim() {
        "" => mask(&first_line(&gist(reply), PROMPT)),
        closing if your_turn => {
            let (told, last) = (to_the_user(closing), gist(reply));
            let asks = |text: &str| text.ends_with(['？', '?']);
            let told = if told == closing && !asks(closing) && asks(&last) { &last } else { told };
            mask(&first_line(told, PROMPT))
        }
        closing => mask(&first_line(closing, PROMPT)),
    }
}

pub fn find<'a>(sessions: &'a mut Vec<Session>, id: &str, now: u64) -> &'a mut Session {
    let at = match sessions.iter().position(|one| one.id == id) {
        Some(at) => at,
        None => {
            sessions.push(Session::new(id.to_owned()).with_started_ms(now));
            sessions.len() - 1
        }
    };
    &mut sessions[at]
}

fn subagent_id(sessions: &[Session], parent_id: &str, agent_id: &str) -> String {
    let taken = sessions
        .iter()
        .any(|one| one.id == agent_id && one.parent_id != parent_id);
    if taken {
        format!("{parent_id}:{agent_id}")
    } else {
        agent_id.to_owned()
    }
}

const KINDS: [&str; 5] = ["Agent", "Task", "Skill", "TodoWrite", "update_plan"];
const TELLING: [&str; 9] = ["description", "intro", "title", "recap", "summary", "prompt", "question", "skill", "message"];

fn tool_detail(body: &Body) -> String {
    let field = |key: &str| body.tool_input[key].as_str().filter(|text| !text.trim().is_empty());
    let name = body.tool_name.strip_prefix("mcp__").and_then(|rest| rest.rsplit("__").next()).unwrap_or(&body.tool_name);
    let shell = matches!(body.tool_name.as_str(), "Bash" | "PowerShell");
    let mut named = true;
    let text = match field("description").filter(|_| shell) {
        Some(said) => said.to_owned(),
        None => tool_text(&body.tool_name, &body.tool_input),
    };
    let text = match text.starts_with('{') && !shell {
        true => {
            let question = body.tool_input["questions"][0]["question"].as_str();
            let told = TELLING.iter().find_map(|key| field(key)).or(question).unwrap_or_default().to_owned();
            if question.is_some() {
                return first_line(&format!("{name} {}", plain(&told)), DETAIL);
            }
            named = told.is_empty() || KINDS.contains(&name);
            told
        }
        false if shell => one_line(&text),
        false => text,
    };
    if !named {
        return first_line(&plain(&text), DETAIL);
    }
    first_line(&format!("{name} {text}"), DETAIL)
}

fn apply_subagent(
    sessions: &mut Vec<Session>,
    body: &Body,
    agent_id: &str,
    now: u64,
    late_results: bool,
) -> String {
    let id = subagent_id(sessions, &body.session_id, agent_id);
    let event = body.hook_event_name.as_str();
    let late = matches!(
        event,
        "SessionEnd" | "Interrupt" | "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" | "SubagentStop"
    );
    if late && !sessions.iter().any(|one| one.id == id && one.parent_id == body.session_id) {
        return id;
    }
    let parent_folder = sessions
        .iter()
        .find(|one| one.id == body.session_id)
        .map(|one| one.folder.clone())
        .unwrap_or_default();
    let sub = find(sessions, &id, now);
    sub.parent_id.clone_from(&body.session_id);
    sub.updated_ms = now;
    sub.your_turn = false;
    if matches!(event, "SubagentStart" | "SessionStart" | "UserPromptSubmit" | "PreToolUse") {
        sub.ended = false;
    }
    if !body.cwd.is_empty() {
        sub.folder = root_of(&body.cwd, &body.transcript_path, &sub.folder);
    } else if sub.folder.is_empty() {
        sub.folder = parent_folder;
    }
    if sub.title.is_empty() && !body.agent_type.trim().is_empty() {
        sub.title = first_line(&body.agent_type, TITLE);
    }
    match event {
        "SubagentStart" | "SessionStart" => sub.status = Status::Working,
        "PreToolUse" => {
            sub.status = Status::Working;
            sub.detail = tool_detail(body);
        }
        "PostToolUse" if late_results && matches!(sub.status, Status::Idle | Status::Done | Status::Failed) => {}
        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
            if !sub.ended {
                sub.status = Status::Working;
            }
        }
        "Notification" => {
            sub.status = Status::Waiting;
            if sub.detail.is_empty() || !body.message.contains(ASKS_LEAVE) {
                sub.detail = first_line(&body.message, DETAIL);
            }
        }
        "SubagentStop" => {
            sub.status = Status::Done;
            sub.ended = true;
        }
        "SessionEnd" => {
            sub.ended = true;
            if matches!(sub.status, Status::Working | Status::Waiting) {
                sub.status = Status::Idle;
            }
        }
        "Interrupt" => {
            if matches!(sub.status, Status::Working | Status::Waiting) {
                sub.status = Status::Idle;
            }
        }
        _ => {}
    }
    trim(sessions);
    id
}

pub fn apply(
    sessions: &mut Vec<Session>,
    body: &Body,
    now: u64,
    late_results: bool,
    subagents: bool,
) -> String {
    if body.session_id.is_empty() {
        return String::new();
    }
    if subagents
        && let Some(agent_id) = body.agent_id.as_deref().map(str::trim)
        && !agent_id.is_empty()
        && agent_id != body.session_id
    {
        return apply_subagent(sessions, body, agent_id, now, late_results);
    }
    let subagent = body.agent_id.is_some();
    let event = body.hook_event_name.as_str();
    let late = matches!(
        event,
        "SessionEnd"
            | "Interrupt"
            | "PermissionResult"
            | "PostToolUse"
            | "PostToolUseFailure"
            | "PermissionDenied"
            | "SubagentStop"
    );
    if late && !sessions.iter().any(|one| one.id == body.session_id) {
        return body.session_id.clone();
    }
    let compacts = matches!(event, "PreCompact" | "PostCompact") || (event == "SessionStart" && body.source == "compact");
    if compacts && !sessions.iter().any(|one| one.id == body.session_id && one.status == Status::Working) {
        return body.session_id.clone();
    }
    let session = find(sessions, &body.session_id, now);
    session.updated_ms = now;
    if matches!(event, "SessionStart" | "UserPromptSubmit" | "PreToolUse") {
        session.ended = false;
    }
    if !body.cwd.is_empty() && (session.folder.is_empty() || !subagent) {
        session.folder = root_of(&body.cwd, &body.transcript_path, &session.folder);
    }
    if !body.transcript_path.is_empty() && !subagent {
        session.record = body.transcript_path.replace('\\', "/");
    }
    if !body.given_title.trim().is_empty() {
        session.title = first_line(&body.given_title, TITLE);
    }
    match event {
        "SessionStart" => {
            if body.source != "compact" {
                session.status = Status::Idle;
                session.your_turn = false;
            }
        }
        "SessionEnd" => {
            session.ended = true;
            session.your_turn = false;
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
            }
        }
        "UserPromptSubmit" => {
            session.status = Status::Working;
            session.your_turn = false;
            session.turn_ms = now;
            session.last_reply.clear();
            let prompt = typed(&body.prompt);
            if !prompt.trim().is_empty() {
                session.last_prompt = first_line(&prompt, PROMPT);
                session.detail = first_line(&prompt, DETAIL);
                if session.title.is_empty() {
                    session.title = headline(&prompt, TITLE);
                }
            } else if !body.prompt.trim().is_empty() {
                session.last_prompt.clear();
                session.detail.clear();
            }
        }
        "PreToolUse" => {
            if !matches!(session.status, Status::Working | Status::Waiting) {
                session.turn_ms = now;
                session.last_reply.clear();
            }
            let closing = closing(&body.tool_name, &body.tool_input);
            if !closing.is_empty() {
                session.last_reply = mask(&first_line(&closing, CLOSING));
            }
            session.status = Status::Working;
            session.your_turn = false;
            session.detail = tool_detail(body);
        }
        "PermissionRequest" => {
            session.status = Status::Waiting;
            session.detail = tool_detail(body);
        }
        "PermissionResult" => {
            if session.status == Status::Waiting {
                session.status = Status::Working;
            }
        }
        "PostToolUse" if late_results && matches!(session.status, Status::Idle | Status::Done | Status::Failed) => {}
        "Interrupt" => {
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
                session.your_turn = false;
            }
        }
        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
            session.status = Status::Working;
            session.your_turn = false;
        }
        "Notification" => {
            session.status = Status::Waiting;
            session.your_turn = false;
            if session.detail.is_empty() || !body.message.contains(ASKS_LEAVE) {
                session.detail = first_line(&body.message, DETAIL);
            }
        }
        "Stop" if body.waits_for_itself() => {
            session.last_reply.clear();
            session.status = Status::Working;
            session.your_turn = false;
        }
        "Stop" => {
            session.your_turn = body.your_turn();
            let closing = if session.status == Status::Done { String::new() } else { std::mem::take(&mut session.last_reply) };
            session.last_reply = comes_to(&closing, &body.last_assistant_message, session.your_turn);
            session.status = Status::Done;
        }
        "StopFailure" => {
            session.status = Status::Failed;
            session.your_turn = false;
        }
        _ => {}
    }
    if event == "SessionEnd" && !subagent {
        for child in sessions.iter_mut() {
            if child.parent_id == body.session_id && child.turn_ms == 0 {
                child.ended = true;
                if matches!(child.status, Status::Working | Status::Waiting) {
                    child.status = Status::Idle;
                }
            }
        }
    }
    trim(sessions);
    body.session_id.clone()
}

pub fn is_helper(session: &Session) -> bool {
    !session.parent_id.is_empty() && session.turn_ms == 0 && session.link.is_empty()
}

pub fn runs_for_another(session: &Session) -> bool {
    is_helper(session) && !session.ended && session.status == Status::Working
}

pub fn is_bare(session: &Session) -> bool {
    is_helper(session) && session.title.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
}

pub fn is_unnamed(sessions: &[Session], id: &str, body: &Body) -> bool {
    let bare = first_line(&body.agent_type, TITLE);
    matches!(body.hook_event_name.as_str(), "PostToolUse" | "SubagentStop")
        && sessions.iter().any(|one| one.id == id && one.parent_id == body.session_id && (one.title.is_empty() || one.title == bare))
}

pub fn helped(sessions: &mut [Session], id: &str, helper: &Helper, now: u64) {
    let Some(session) = sessions.iter_mut().find(|one| one.id == id) else { return };
    if !helper.title.trim().is_empty() {
        session.title = first_line(&helper.title, TITLE);
    }
    if helper.over && runs_for_another(session) && now.saturating_sub(session.updated_ms) >= QUIET_MS {
        session.status = Status::Done;
        session.ended = true;
    }
}

pub fn set(sessions: &mut Vec<Session>, id: &str, status: Status, now: u64) {
    let session = find(sessions, id, now);
    session.status = status;
    if session.status != Status::Done {
        session.your_turn = false;
    }
    session.updated_ms = now;
}

pub fn trim(sessions: &mut Vec<Session>) {
    while sessions.len() > KEPT {
        let oldest = sessions.iter().enumerate().min_by_key(|(_, one)| (!one.ended, one.updated_ms)).map(|(at, _)| at);
        let Some(at) = oldest else { return };
        sessions.remove(at);
    }
}
