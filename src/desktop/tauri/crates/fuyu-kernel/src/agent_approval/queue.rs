use serde::Serialize;
use serde_json::Value;

use super::{
    decision::{Activity, Agent, Answers, Decision, HookInput, Kind, Settled},
    question::{extract_questions, HostApprovalQuestion},
    session_allow::{extract_session_allow, Asked, SessionAllow},
};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub id: u64,
    pub agent: Agent,
    pub kind: Kind,
    pub session_id: String,
    pub cwd: Option<String>,
    pub tool_name: String,
    pub tool_input: Value,
    pub permission_suggestions: Option<Value>,
    pub received_at: i64,
    #[serde(skip)]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submitted_by: Option<SubmittedBy>,
    #[serde(skip)]
    pub(super) session_allow: Option<SessionAllow>,
    #[serde(skip)]
    pub(super) questions: Option<Vec<HostApprovalQuestion>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmittedBy {
    pub plugin_id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CloseReason {
    Decided,
    Timeout,
    Disconnected,
    HandedBack,
    Shutdown,
    AnsweredElsewhere,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DecidedBy {
    User,
    #[serde(rename_all = "camelCase")]
    Plugin {
        plugin_id: String,
        display_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub decision: Decision,
    pub message: Option<String>,
    pub answers: Option<Answers>,
    pub decided_by: DecidedBy,
    pub(super) session_allow_id: Option<String>,
}

impl Outcome {
    pub fn user(decision: Decision, message: Option<String>, answers: Option<Answers>) -> Self {
        Self { decision, message, answers, decided_by: DecidedBy::User, session_allow_id: None }
    }

    pub fn plugin(decision: Decision, message: Option<String>, plugin_id: String, display_name: String) -> Self {
        Self::plugin_scoped(decision, message, plugin_id, display_name, None)
    }

    pub fn plugin_scoped(
        decision: Decision,
        message: Option<String>,
        plugin_id: String,
        display_name: String,
        session_allow_id: Option<String>,
    ) -> Self {
        Self {
            decision,
            message,
            answers: None,
            decided_by: DecidedBy::Plugin { plugin_id, display_name },
            session_allow_id,
        }
    }

    pub fn plugin_answered(answers: Answers, plugin_id: String, display_name: String) -> Self {
        Self {
            decision: Decision::Answer,
            message: None,
            answers: Some(answers),
            decided_by: DecidedBy::Plugin { plugin_id, display_name },
            session_allow_id: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DecideError {
    NotFound,
    Queued,
    AlreadyDecided,
    UnsupportedKind(Kind, Decision),
    MissingAnswers,
    ScopeMismatch,
}

impl std::fmt::Display for DecideError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(f, "This approval request has already closed."),
            Self::Queued => write!(f, "This approval request is still queued behind another one."),
            Self::AlreadyDecided => write!(f, "This approval request has already been decided."),
            Self::UnsupportedKind(kind, decision) => write!(f, "A {kind:?} request cannot take {decision:?}."),
            Self::MissingAnswers => write!(f, "Answering needs at least one answer."),
            Self::ScopeMismatch => write!(f, "The approval scope does not match the active request."),
        }
    }
}

struct Entry {
    request: ApprovalRequest,
    outcome: Option<Outcome>,
    elsewhere: bool,
}

#[derive(Default)]
pub(super) struct Queue {
    entries: Vec<Entry>,
    last_id: u64,
    shutting_down: bool,
}

impl Queue {
    #[cfg(test)]
    pub fn push(&mut self, agent: Agent, kind: Kind, input: HookInput, received_at: i64) -> (ApprovalRequest, bool) {
        let questions = extract_questions(agent, kind, &input.tool_input);
        self.push_entry(agent, kind, input, received_at, None, questions)
    }

    pub fn push_from(
        &mut self,
        agent: Agent,
        kind: Kind,
        input: HookInput,
        received_at: i64,
        submitted_by: Option<SubmittedBy>,
    ) -> (ApprovalRequest, bool) {
        let questions = extract_questions(agent, kind, &input.tool_input);
        self.push_entry(agent, kind, input, received_at, submitted_by, questions)
    }

    pub fn push_with_questions(
        &mut self,
        agent: Agent,
        kind: Kind,
        input: HookInput,
        received_at: i64,
        questions: Option<Vec<HostApprovalQuestion>>,
    ) -> (ApprovalRequest, bool) {
        self.push_entry(agent, kind, input, received_at, None, questions)
    }

    fn push_entry(
        &mut self,
        agent: Agent,
        kind: Kind,
        input: HookInput,
        received_at: i64,
        submitted_by: Option<SubmittedBy>,
        questions: Option<Vec<HostApprovalQuestion>>,
    ) -> (ApprovalRequest, bool) {
        self.last_id += 1;
        let session_allow = extract_session_allow(&Asked {
            agent,
            kind,
            tool_name: &input.tool_name,
            cwd: input.cwd.as_deref(),
            suggestions: input.permission_suggestions.as_ref(),
        });
        let request = ApprovalRequest {
            id: self.last_id,
            agent,
            kind,
            session_id: input.session_id,
            cwd: input.cwd,
            tool_name: input.tool_name,
            tool_input: input.tool_input,
            permission_suggestions: input.permission_suggestions,
            received_at,
            agent_id: input.agent_id,
            remote_host: input.remote_host,
            submitted_by,
            session_allow,
            questions,
        };
        let shown = !self.entries.iter().any(|entry| same_session(&entry.request, &request));
        self.entries.push(Entry { request: request.clone(), outcome: None, elsewhere: false });
        (request, shown)
    }

    pub fn settle_elsewhere(&mut self, agent: Agent, activity: &Activity) -> Vec<u64> {
        let open = |entry: &&mut Entry| {
            let request = &entry.request;
            entry.outcome.is_none()
                && !entry.elsewhere
                && request.agent == agent
                && request.session_id == activity.session_id
                && request.agent_id == activity.agent_id
        };
        let mut settled: Vec<u64> = Vec::new();
        match &activity.settled {
            Settled::Turn => {
                for entry in self.entries.iter_mut().filter(|entry| open(entry)) {
                    entry.elsewhere = true;
                    settled.push(entry.request.id);
                }
            }
            Settled::ToolCall { tool_name, tool_input } => {
                let same_tool: Vec<&mut Entry> =
                    self.entries.iter_mut().filter(|entry| open(entry) && entry.request.tool_name == *tool_name).collect();
                let exact = same_tool.iter().position(|entry| entry.request.tool_input == *tool_input);
                let index = exact.or((same_tool.len() == 1).then_some(0));
                if let Some(entry) = index.and_then(|index| same_tool.into_iter().nth(index)) {
                    entry.elsewhere = true;
                    settled.push(entry.request.id);
                }
            }
        }
        settled
    }

    pub fn mark_elsewhere(&mut self, id: u64) -> bool {
        let entry = self.entries.iter_mut().find(|entry| entry.request.id == id && entry.outcome.is_none());
        entry.map(|entry| entry.elsewhere = true).is_some()
    }

    pub fn answered_elsewhere(&self, id: u64) -> bool {
        self.entries.iter().any(|entry| entry.request.id == id && entry.elsewhere)
    }

    pub fn hand_back(&mut self, id: u64) -> Option<Outcome> {
        let entry = self.entries.iter_mut().find(|entry| entry.request.id == id && !entry.elsewhere)?;
        Some(entry.outcome.get_or_insert_with(|| Outcome::user(Decision::Terminal, None, None)).clone())
    }

    pub fn decide(&mut self, id: u64, mut outcome: Outcome) -> Result<(), DecideError> {
        let shown = self.shown_ids();
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| entry.request.id == id)
            .filter(|entry| !entry.elsewhere)
            .ok_or(DecideError::NotFound)?;
        if !shown.contains(&id) {
            return Err(DecideError::Queued);
        }
        if entry.outcome.is_some() {
            return Err(DecideError::AlreadyDecided);
        }
        if !outcome.decision.fits(entry.request.kind) {
            return Err(DecideError::UnsupportedKind(entry.request.kind, outcome.decision));
        }
        if outcome.decision == Decision::Answer && outcome.answers.as_ref().is_none_or(Answers::is_empty) {
            return Err(DecideError::MissingAnswers);
        }
        if outcome.decision == Decision::AllowSession {
            let active_scope = entry.request.session_allow.as_ref().map(|allow| allow.id.as_str());
            let expected_scope = outcome.session_allow_id.as_deref();
            if active_scope.is_none() || active_scope != expected_scope {
                return Err(DecideError::ScopeMismatch);
            }
        }
        if outcome.decision == Decision::AllowAlways && entry.request.agent != Agent::ClaudeCode {
            outcome.decision = Decision::Allow;
        }
        entry.outcome = Some(outcome);
        Ok(())
    }

    pub fn outcome(&self, id: u64) -> Option<Outcome> {
        self.entries.iter().find(|entry| entry.request.id == id)?.outcome.clone()
    }

    pub fn remove(&mut self, id: u64) -> Option<(ApprovalRequest, Option<Outcome>, Option<ApprovalRequest>)> {
        let index = self.entries.iter().position(|entry| entry.request.id == id)?;
        let entry = self.entries.remove(index);
        let removed = entry.request;
        let was_shown = !self.entries[..index].iter().any(|item| same_session(&item.request, &removed));
        let next = was_shown
            .then(|| self.entries.iter().find(|item| same_session(&item.request, &removed)).map(|item| item.request.clone()))
            .flatten();
        Some((removed, entry.outcome, next))
    }

    pub fn shown(&self) -> Vec<ApprovalRequest> {
        let ids = self.shown_ids();
        self.entries.iter().filter(|entry| ids.contains(&entry.request.id)).map(|entry| entry.request.clone()).collect()
    }

    pub fn find_shown(&self, id: u64) -> Option<(ApprovalRequest, bool)> {
        if !self.shown_ids().contains(&id) {
            return None;
        }
        self.entries.iter().find(|entry| entry.request.id == id).map(|entry| (entry.request.clone(), entry.outcome.is_some()))
    }

    fn shown_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if !self.entries[..index].iter().any(|before| same_session(&before.request, &entry.request)) {
                ids.push(entry.request.id);
            }
        }
        ids
    }

    pub fn shut_down(&mut self) {
        self.shutting_down = true;
    }

    pub fn reopen(&mut self) {
        self.shutting_down = false;
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

fn same_session(a: &ApprovalRequest, b: &ApprovalRequest) -> bool {
    a.agent == b.agent && a.session_id == b.session_id
}
