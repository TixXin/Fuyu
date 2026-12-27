use fuyu_plugin::sort_few;
use fuyu_contracts_agents::{Session, Status};
use serde::{Deserialize, Serialize};

use crate::hook::{Body, first_line, one_line, tool_text, typed};
use crate::mask::mask;

const KEPT: usize = 50;
pub const TITLE: usize = 60;
pub const DETAIL: usize = 100;
pub const PROMPT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Happened {
    Nothing,
    Done,
    Failed,
    Waiting,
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

fn tool_detail(body: &Body) -> String {
    let text = tool_text(&body.tool_name, &body.tool_input);
    let text = if matches!(body.tool_name.as_str(), "Bash" | "PowerShell") { one_line(&text) } else { text };
    first_line(&format!("{} {text}", body.tool_name), DETAIL)
}

fn apply_subagent(
    sessions: &mut Vec<Session>,
    body: &Body,
    agent_id: &str,
    now: u64,
    late_results: bool,
) -> (String, Happened) {
    let id = subagent_id(sessions, &body.session_id, agent_id);
    let event = body.hook_event_name.as_str();
    let late = matches!(
        event,
        "SessionEnd" | "Interrupt" | "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" | "SubagentStop"
    );
    if late && !sessions.iter().any(|one| one.id == id && one.parent_id == body.session_id) {
        return (id, Happened::Nothing);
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
        sub.folder.clone_from(&body.cwd);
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
            sub.detail = first_line(&body.message, DETAIL);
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
    (id, Happened::Nothing)
}

pub fn apply(
    sessions: &mut Vec<Session>,
    body: &Body,
    now: u64,
    late_results: bool,
    subagents: bool,
) -> (String, Happened) {
    if body.session_id.is_empty() {
        return (String::new(), Happened::Nothing);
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
        return (body.session_id.clone(), Happened::Nothing);
    }
    let session = find(sessions, &body.session_id, now);
    session.updated_ms = now;
    if matches!(event, "SessionStart" | "UserPromptSubmit" | "PreToolUse") {
        session.ended = false;
    }
    if !body.cwd.is_empty() && (session.folder.is_empty() || !subagent) {
        session.folder.clone_from(&body.cwd);
    }
    if !body.transcript_path.is_empty() && !subagent {
        session.record = body.transcript_path.replace('\\', "/");
    }
    if !body.given_title.trim().is_empty() {
        session.title = first_line(&body.given_title, TITLE);
    }
    let happened = match event {
        "SessionStart" => {
            if body.source != "compact" {
                session.status = Status::Idle;
                session.your_turn = false;
            }
            Happened::Nothing
        }
        "SessionEnd" => {
            session.ended = true;
            session.your_turn = false;
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
            }
            Happened::Nothing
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
                    session.title = first_line(&prompt, TITLE);
                }
            }
            Happened::Nothing
        }
        "PreToolUse" => {
            session.status = Status::Working;
            session.your_turn = false;
            session.detail = tool_detail(body);
            Happened::Nothing
        }
        "PermissionRequest" => {
            let before = session.status.clone();
            session.status = Status::Waiting;
            session.detail = tool_detail(body);
            if before == Status::Waiting { Happened::Nothing } else { Happened::Waiting }
        }
        "PermissionResult" => {
            if session.status == Status::Waiting {
                session.status = Status::Working;
            }
            Happened::Nothing
        }
        "PostToolUse" if late_results && matches!(session.status, Status::Idle | Status::Done | Status::Failed) => Happened::Nothing,
        "Interrupt" => {
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
                session.your_turn = false;
            }
            Happened::Nothing
        }
        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" | "PreCompact" | "PostCompact" => {
            session.status = Status::Working;
            session.your_turn = false;
            Happened::Nothing
        }
        "Notification" => {
            let before = session.status.clone();
            session.status = Status::Waiting;
            session.your_turn = false;
            session.detail = first_line(&body.message, DETAIL);
            if before == Status::Waiting { Happened::Nothing } else { Happened::Waiting }
        }
        "Stop" if body.waits_for_itself() => {
            session.status = Status::Working;
            session.your_turn = false;
            Happened::Nothing
        }
        "Stop" => {
            session.last_reply = mask(&first_line(&body.last_assistant_message, PROMPT));
            session.status = Status::Done;
            session.your_turn = body.your_turn();
            Happened::Done
        }
        "StopFailure" => {
            session.status = Status::Failed;
            session.your_turn = false;
            Happened::Failed
        }
        _ => Happened::Nothing,
    };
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
    (body.session_id.clone(), happened)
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

pub fn ordered(sessions: &[Session]) -> Vec<&Session> {
    let rank = |one: &Session| match one.status {
        _ if one.ended => 4,
        Status::Waiting => 0,
        Status::Done if one.your_turn => 1,
        Status::Working => 2,
        _ => 3,
    };
    let mut ordered: Vec<&Session> = sessions.iter().collect();
    sort_few(&mut ordered, |a, b| (rank(a), b.updated_ms).cmp(&(rank(b), a.updated_ms)));
    ordered
}
