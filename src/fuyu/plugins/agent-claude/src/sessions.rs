use fuyu_contracts_agents::{Session, Status};

use crate::hook::{Body, first_line, tool_text};

const KEPT: usize = 50;
const TITLE: usize = 60;
const DETAIL: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happened {
    Nothing,
    Done,
    Failed,
    Waiting,
}

fn find<'a>(sessions: &'a mut Vec<Session>, id: &str, now: u64) -> &'a mut Session {
    let at = match sessions.iter().position(|one| one.id == id) {
        Some(at) => at,
        None => {
            sessions.push(Session { id: id.to_owned(), started_ms: now, ..Session::default() });
            sessions.len() - 1
        }
    };
    &mut sessions[at]
}

pub fn apply(sessions: &mut Vec<Session>, body: &Body, now: u64) -> Happened {
    if body.session_id.is_empty() {
        return Happened::Nothing;
    }
    let subagent = body.agent_id.is_some();
    let session = find(sessions, &body.session_id, now);
    session.updated_ms = now;
    session.ended = false;
    if !body.cwd.is_empty() && (session.folder.is_empty() || !subagent) {
        session.folder.clone_from(&body.cwd);
    }
    let detail = || first_line(&format!("{} {}", body.tool_name, tool_text(&body.tool_name, &body.tool_input)), DETAIL);
    let happened = match body.hook_event_name.as_str() {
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
            session.detail = first_line(&body.prompt, DETAIL);
            if session.title.is_empty() {
                session.title = first_line(&body.prompt, TITLE);
            }
            Happened::Nothing
        }
        "PreToolUse" => {
            session.status = Status::Working;
            session.detail = detail();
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
        "Stop" => {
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

fn trim(sessions: &mut Vec<Session>) {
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
    ordered.sort_by_key(|one| (rank(one), std::cmp::Reverse(one.updated_ms)));
    ordered
}
