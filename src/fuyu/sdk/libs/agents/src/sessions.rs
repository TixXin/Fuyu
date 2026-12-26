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
            sessions.push(Session { id: id.to_owned(), started_ms: now, ..Session::default() });
            sessions.len() - 1
        }
    };
    &mut sessions[at]
}

pub fn apply(sessions: &mut Vec<Session>, body: &Body, now: u64, late_results: bool) -> Happened {
    if body.session_id.is_empty() {
        return Happened::Nothing;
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
        return Happened::Nothing;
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
    let detail = || {
        let text = tool_text(&body.tool_name, &body.tool_input);
        let text = if matches!(body.tool_name.as_str(), "Bash" | "PowerShell") { one_line(&text) } else { text };
        first_line(&format!("{} {text}", body.tool_name), DETAIL)
    };
    let happened = match event {
        "SessionStart" => {
            if body.source != "compact" {
                session.status = Status::Idle;
            }
            Happened::Nothing
        }
        "SessionEnd" => {
            session.ended = true;
            if matches!(session.status, Status::Working | Status::Waiting) {
                session.status = Status::Idle;
            }
            Happened::Nothing
        }
        "UserPromptSubmit" => {
            session.status = Status::Working;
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
            session.detail = detail();
            Happened::Nothing
        }
        "PermissionRequest" => {
            let before = session.status;
            session.status = Status::Waiting;
            session.detail = detail();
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
            }
            Happened::Nothing
        }
        "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" | "PreCompact" | "PostCompact" => {
            session.status = Status::Working;
            Happened::Nothing
        }
        "Notification" => {
            let before = session.status;
            session.status = Status::Waiting;
            session.detail = first_line(&body.message, DETAIL);
            if before == Status::Waiting { Happened::Nothing } else { Happened::Waiting }
        }
        "Stop" if body.waits_for_itself() => {
            session.status = Status::Working;
            Happened::Nothing
        }
        "Stop" => {
            session.last_reply = mask(&first_line(&body.last_assistant_message, PROMPT));
            session.status = Status::Done;
            Happened::Done
        }
        "StopFailure" => {
            session.status = Status::Failed;
            Happened::Failed
        }
        _ => Happened::Nothing,
    };
    trim(sessions);
    happened
}

pub fn set(sessions: &mut Vec<Session>, id: &str, status: Status, now: u64) {
    let session = find(sessions, id, now);
    session.status = status;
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
        _ if one.ended => 3,
        Status::Waiting => 0,
        Status::Working => 1,
        _ => 2,
    };
    let mut ordered: Vec<&Session> = sessions.iter().collect();
    sort_few(&mut ordered, |a, b| (rank(a), b.updated_ms).cmp(&(rank(b), a.updated_ms)));
    ordered
}
