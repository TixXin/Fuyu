use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, PoisonError,
};

use serde::Serialize;
use serde_json::{json, Value};

use super::{
    decision::{Agent, Answers, Decision, Kind},
    grants::{
        self, ApprovalGrantLevel, DecideCheck, DecideCheckError, GrantStore, PluginApprovalAuditEntry,
        PluginApprovalAuditOutcome,
    },
    question::{validate_answers, HostApprovalQuestion, MAX_QUESTIONS},
    queue::{ApprovalRequest, CloseReason, DecideError, Outcome},
    server::{ApprovalEvent, Shared},
    session_allow::{shortened, SessionAllow},
    ApprovalServeError,
};

const HOST_ARRIVED_EVENT: &str = "approvals.arrived";
const HOST_CLOSED_EVENT: &str = "approvals.closed";
const MAX_MESSAGE_CHARS: usize = 500;
const MAX_SCOPE_ID_CHARS: usize = 256;
const MAX_WATCH_CONNECTIONS: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalItem {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub(super) id: u64,
    pub(super) kind: String,
    pub(super) agent: String,
    pub(super) session_id: String,
    pub(super) cwd: Option<String>,
    pub(super) tool_name: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "unknown"))]
    pub(super) tool_input: Value,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub(super) received_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub(super) remote_host: Option<String>,
    pub(super) can_decide: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub(super) session_allow: Option<SessionAllow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub(super) questions: Option<Vec<HostApprovalQuestion>>,
}

impl HostApprovalItem {
    pub(super) fn from_request(request: &ApprovalRequest) -> Self {
        let questions = (request.kind == Kind::Question).then(|| request.questions.clone()).flatten();
        let can_decide = match request.kind {
            Kind::Permission => request.agent != Agent::Cursor,
            Kind::Question => questions.is_some(),
        };
        Self {
            id: request.id,
            kind: match request.kind {
                Kind::Permission => "permission".to_owned(),
                Kind::Question => "question".to_owned(),
            },
            agent: request.agent.id().to_owned(),
            session_id: request.session_id.clone(),
            cwd: request.cwd.clone(),
            tool_name: request.tool_name.clone(),
            tool_input: request.tool_input.clone(),
            received_at: request.received_at,
            remote_host: request.remote_host.clone(),
            can_decide,
            session_allow: (request.kind == Kind::Permission && can_decide)
                .then(|| request.session_allow.clone())
                .flatten(),
            questions,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalList {
    pub(super) approvals: Vec<HostApprovalItem>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub(super) at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalDecideResult {
    pub(super) accepted: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub(super) id: u64,
    pub(super) decision: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalWatch {
    pub(super) watching: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalGrantStatus {
    pub(super) grant: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalGrantClear {
    pub(super) cleared: bool,
}

#[derive(Default)]
struct WatchSlot {
    owner_connection: Option<u64>,
    hooked_connection: Option<u64>,
    last_seq: Vec<(u64, u64)>,
}

static WATCHING: AtomicBool = AtomicBool::new(false);
static WATCH_SLOT: Mutex<WatchSlot> = Mutex::new(WatchSlot {
    owner_connection: None,
    hooked_connection: None,
    last_seq: Vec::new(),
});

fn decision_str(decision: Decision) -> Option<&'static str> {
    match decision {
        Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits => Some("allow"),
        Decision::AllowSession => Some("allowSession"),
        Decision::Deny => Some("deny"),
        Decision::Answer => Some("answer"),
        Decision::Terminal => None,
    }
}

fn reason_str(reason: CloseReason) -> &'static str {
    match reason {
        CloseReason::Decided => "decided",
        CloseReason::Timeout => "timeout",
        CloseReason::Disconnected => "disconnected",
        CloseReason::HandedBack => "handedBack",
        CloseReason::Shutdown => "shutdown",
        CloseReason::AnsweredElsewhere => "answeredElsewhere",
    }
}

fn grant_label(level: Option<ApprovalGrantLevel>) -> &'static str {
    match level {
        None => "none",
        Some(ApprovalGrantLevel::DenyOnly) => "deny-only",
        Some(ApprovalGrantLevel::AllowAndDeny) => "allow-and-deny",
        Some(ApprovalGrantLevel::AllowSessionAndDeny) => "allow-session-and-deny",
    }
}

fn emit_event(name: &'static str, payload: Value) {
    #[cfg(test)]
    TEST_EVENTS.with(|events| events.borrow_mut().push((name, payload.clone())));
    super::emit_to_plugin_host(name, payload);
}

pub(super) fn notify_event(event: &ApprovalEvent) {
    if !WATCHING.load(Ordering::Relaxed) {
        return;
    }
    let at = grants::unix_millis();
    match event {
        ApprovalEvent::Requested(request) => {
            let payload = json!({
                "approval": HostApprovalItem::from_request(request),
                "at": at,
            });
            emit_event(HOST_ARRIVED_EVENT, payload);
        }
        ApprovalEvent::Closed { id, reason, decision, decided_by, .. } => {
            let mut payload = serde_json::Map::new();
            payload.insert("id".to_owned(), json!(id));
            payload.insert("reason".to_owned(), json!(reason_str(*reason)));
            if let Some(code) = decision.and_then(decision_str) {
                payload.insert("decision".to_owned(), json!(code));
                if let Some(by) = decided_by {
                    if let Ok(encoded) = serde_json::to_value(by) {
                        payload.insert("decidedBy".to_owned(), encoded);
                    }
                }
            }
            payload.insert("at".to_owned(), json!(at));
            emit_event(HOST_CLOSED_EVENT, Value::Object(payload));
        }
    }
}

fn is_stale(slot: &mut WatchSlot, connection_id: Option<u64>, seq: Option<u64>) -> bool {
    let (Some(connection), Some(seq)) = (connection_id, seq) else {
        return false;
    };
    match slot.last_seq.iter_mut().find(|(known, _)| *known == connection) {
        Some((_, last)) if seq <= *last => return true,
        Some((_, last)) => *last = seq,
        None => {
            if slot.last_seq.len() >= MAX_WATCH_CONNECTIONS {
                slot.last_seq.remove(0);
            }
            slot.last_seq.push((connection, seq));
        }
    }
    false
}

pub(super) fn set_watching_for_connection(watching: bool, connection_id: Option<u64>, seq: Option<u64>) -> bool {
    let mut slot = WATCH_SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    if is_stale(&mut slot, connection_id, seq) {
        return false;
    }
    if !watching {
        if connection_id.is_none() || slot.owner_connection == connection_id || slot.owner_connection.is_none() {
            WATCHING.store(false, Ordering::SeqCst);
            slot.owner_connection = None;
        }
        return false;
    }
    WATCHING.store(true, Ordering::SeqCst);
    slot.owner_connection = connection_id;
    let needs_hook = connection_id.is_some() && slot.hooked_connection != connection_id;
    if needs_hook {
        slot.hooked_connection = connection_id;
    }
    needs_hook
}

pub fn on_host_disconnected(connection_id: u64) {
    let mut slot = WATCH_SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    slot.last_seq.retain(|(known, _)| *known != connection_id);
    if slot.hooked_connection == Some(connection_id) {
        slot.hooked_connection = None;
    }
    if slot.owner_connection == Some(connection_id) {
        WATCHING.store(false, Ordering::SeqCst);
        slot.owner_connection = None;
    }
}

fn sanitize_message(message: Option<String>) -> Result<Option<String>, ApprovalServeError> {
    let Some(raw) = message else {
        return Ok(None);
    };
    if raw.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApprovalServeError::new("bad-params", "Approval message must be at most 500 characters."));
    }
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
}

fn parse_decision(raw: &str) -> Result<Decision, ApprovalServeError> {
    match raw {
        "allow" => Ok(Decision::Allow),
        "deny" => Ok(Decision::Deny),
        "allowSession" => Ok(Decision::AllowSession),
        "answer" => Ok(Decision::Answer),
        _ => Err(ApprovalServeError::new(
            "bad-params",
            "approvals/v1 decide only accepts \"allow\", \"deny\", \"allowSession\", or \"answer\".",
        )),
    }
}

fn sanitize_scope_id(decision: Decision, raw: Option<String>) -> Result<Option<String>, ApprovalServeError> {
    if decision == Decision::AllowSession {
        let Some(text) = raw else {
            return Err(ApprovalServeError::new(
                "bad-params",
                "approvals/v1 decide with allowSession requires a sessionAllowId.",
            ));
        };
        if text.chars().any(char::is_control) {
            return Err(ApprovalServeError::new(
                "bad-params",
                "approvals/v1 decide sessionAllowId cannot contain control characters.",
            ));
        }
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.chars().count() > MAX_SCOPE_ID_CHARS {
            return Err(ApprovalServeError::new(
                "bad-params",
                "approvals/v1 decide sessionAllowId must be 1 to 256 characters.",
            ));
        }
        return Ok(Some(trimmed.to_owned()));
    }
    if raw.is_some() {
        return Err(ApprovalServeError::new(
            "bad-params",
            "approvals/v1 decide sessionAllowId is only accepted when decision is allowSession.",
        ));
    }
    Ok(None)
}

fn check_answers_shape(decision: Decision, raw: Option<Answers>, has_message: bool) -> Result<Option<Answers>, ApprovalServeError> {
    if decision == Decision::Answer {
        if has_message {
            return Err(ApprovalServeError::new(
                "bad-params",
                "approvals/v1 decide message is not accepted when decision is answer.",
            ));
        }
        let Some(map) = raw.filter(|map| !map.is_empty() && map.len() <= MAX_QUESTIONS) else {
            return Err(ApprovalServeError::new(
                "bad-params",
                "approvals/v1 decide with answer requires non-empty answers.",
            ));
        };
        return Ok(Some(map));
    }
    if raw.is_some() {
        return Err(ApprovalServeError::new(
            "bad-params",
            "approvals/v1 decide answers is only accepted when decision is answer.",
        ));
    }
    Ok(None)
}

pub(super) struct DecideInput<'a> {
    pub(super) plugin_id: &'a str,
    pub(super) display_name: &'a str,
    pub(super) id: u64,
    pub(super) decision: &'a str,
    pub(super) message: Option<String>,
    pub(super) session_allow_id: Option<String>,
    pub(super) answers: Option<Answers>,
    pub(super) now_ms: i64,
}

pub(super) fn decide_in(
    shared: &Shared,
    grants: &mut GrantStore,
    input: DecideInput<'_>,
) -> Result<HostApprovalDecideResult, ApprovalServeError> {
    let DecideInput { plugin_id, display_name, id, decision, message, session_allow_id, answers, now_ms } = input;
    let plugin = plugin_id.trim();
    if plugin.is_empty() {
        return Err(ApprovalServeError::new("forbidden", "approvals/v1 decide requires a caller plugin identity."));
    }
    if id == 0 {
        return Err(ApprovalServeError::new("bad-params", "approvals/v1 decide requires a positive approval id."));
    }
    let parsed_decision = parse_decision(decision)?;
    let clean_message = sanitize_message(message)?;
    let clean_scope_id = sanitize_scope_id(parsed_decision, session_allow_id)?;
    let raw_answers = check_answers_shape(parsed_decision, answers, clean_message.is_some())?;

    let Some(level) = grants.level_of(plugin) else {
        return Err(ApprovalServeError::new("permission-denied", "This plugin is not authorized to decide agent approvals."));
    };
    let shown = shared.find_shown(id);
    if !level.allows(parsed_decision) {
        let (agent, tool, active_scope) = shown
            .as_ref()
            .map(|(req, _)| {
                (
                    req.agent.id(),
                    req.tool_name.as_str(),
                    req.session_allow.as_ref().map(|item| item.audit_scope()),
                )
            })
            .unwrap_or(("", "", None));
        let audit_scope = (parsed_decision == Decision::AllowSession)
            .then(|| active_scope.or_else(|| clean_scope_id.as_deref().map(shortened)))
            .flatten();
        let _ = grants.check_decide(DecideCheck {
            plugin_id: plugin,
            decision: parsed_decision,
            approval_id: id,
            agent,
            tool_name: tool,
            scope: audit_scope,
            now_ms,
        });
        let msg = if parsed_decision == Decision::AllowSession {
            "This plugin is not authorized to approve actions for the whole session."
        } else {
            "This plugin is only authorized to deny agent approvals."
        };
        return Err(ApprovalServeError::new("not-permitted", msg));
    }
    let Some((request, already_decided)) = shown else {
        return Err(ApprovalServeError::new("not-found", "This approval request was not found or is not active."));
    };
    if already_decided {
        return Err(ApprovalServeError::new("already-decided", "This approval request has already been decided."));
    }
    let validated_answers = if parsed_decision == Decision::Answer {
        if request.kind != Kind::Question {
            return Err(ApprovalServeError::new("unsupported-kind", "Only question requests accept answer."));
        }
        let Some(questions) = request.questions.as_deref() else {
            return Err(ApprovalServeError::new("unsupported-kind", "This question cannot be answered by a plugin."));
        };
        let Some(submitted) = raw_answers.as_ref() else {
            return Err(ApprovalServeError::new("bad-params", "approvals/v1 decide with answer requires non-empty answers."));
        };
        Some(validate_answers(questions, submitted).map_err(|msg| ApprovalServeError::new("bad-params", msg))?)
    } else {
        if request.kind != Kind::Permission || request.agent == Agent::Cursor {
            return Err(ApprovalServeError::new("unsupported-kind", "This approval request cannot be decided by a plugin."));
        }
        None
    };

    let request_scope = (parsed_decision == Decision::AllowSession)
        .then(|| {
            request
                .session_allow
                .as_ref()
                .map(|item| item.audit_scope())
                .or_else(|| clean_scope_id.as_deref().map(shortened))
        })
        .flatten();

    match grants.check_decide(DecideCheck {
        plugin_id: plugin,
        decision: parsed_decision,
        approval_id: id,
        agent: request.agent.id(),
        tool_name: &request.tool_name,
        scope: request_scope.clone(),
        now_ms,
    }) {
        Ok(_) => {}
        Err(DecideCheckError::PermissionDenied) => {
            return Err(ApprovalServeError::new("permission-denied", "This plugin is not authorized to decide agent approvals."));
        }
        Err(DecideCheckError::NotPermitted) => {
            return Err(ApprovalServeError::new("not-permitted", "This plugin is only authorized to deny agent approvals."));
        }
        Err(DecideCheckError::RateLimited) => {
            return Err(ApprovalServeError::new("rate-limited", "This plugin exceeded the approval decision rate limit."));
        }
    }

    let label = display_name.trim();
    let label = if label.is_empty() { plugin } else { label };
    let outcome = match validated_answers {
        Some(answers) => Outcome::plugin_answered(answers, plugin.to_owned(), label.to_owned()),
        None => Outcome::plugin_scoped(
            parsed_decision,
            clean_message,
            plugin.to_owned(),
            label.to_owned(),
            clean_scope_id.clone(),
        ),
    };
    match shared.decide_typed(id, outcome) {
        Ok(()) => {
            grants.record_audit(PluginApprovalAuditEntry {
                at: now_ms,
                plugin_id: plugin.to_owned(),
                approval_id: id,
                agent: request.agent.id().to_owned(),
                tool_name: request.tool_name,
                decision: parsed_decision,
                outcome: match parsed_decision {
                    Decision::Allow | Decision::AllowSession | Decision::Answer => PluginApprovalAuditOutcome::Allowed,
                    _ => PluginApprovalAuditOutcome::Denied,
                },
                scope: request_scope,
            });
            Ok(HostApprovalDecideResult { accepted: true, id, decision: decision.to_owned() })
        }
        Err(error) => {
            let rejected_scope = match &error {
                DecideError::ScopeMismatch => clean_scope_id.as_deref().map(shortened),
                _ => request_scope,
            };
            grants.record_audit(PluginApprovalAuditEntry {
                at: now_ms,
                plugin_id: plugin.to_owned(),
                approval_id: id,
                agent: request.agent.id().to_owned(),
                tool_name: request.tool_name,
                decision: parsed_decision,
                outcome: PluginApprovalAuditOutcome::Rejected,
                scope: rejected_scope,
            });
            let code = match error {
                DecideError::AlreadyDecided => "already-decided",
                DecideError::NotFound | DecideError::Queued => "not-found",
                DecideError::UnsupportedKind(_, _) | DecideError::MissingAnswers => "unsupported-kind",
                DecideError::ScopeMismatch => "scope-mismatch",
            };
            Err(ApprovalServeError::new(code, error.to_string()))
        }
    }
}

pub(super) fn require_ready() -> Result<&'static super::Service, ApprovalServeError> {
    if !super::switched_on() {
        return Err(ApprovalServeError::new("not-ready", "The agents plugin is switched off."));
    }
    let service = super::service().map_err(|error| ApprovalServeError::new("not-ready", error))?;
    if !service.shared.is_enabled() {
        return Err(ApprovalServeError::new("not-ready", "Agent approvals are switched off."));
    }
    Ok(service)
}

pub fn host_list() -> Result<HostApprovalList, ApprovalServeError> {
    let service = require_ready()?;
    let approvals = service.shared.pending().iter().map(HostApprovalItem::from_request).collect();
    Ok(HostApprovalList { approvals, at: grants::unix_millis() })
}

pub fn host_decide(
    plugin_id: &str,
    display_name: &str,
    id: u64,
    decision: &str,
    message: Option<String>,
    session_allow_id: Option<String>,
    answers: Option<Answers>,
) -> Result<HostApprovalDecideResult, ApprovalServeError> {
    let service = require_ready()?;
    let mut grants = service.grants.lock().unwrap_or_else(PoisonError::into_inner);
    decide_in(
        &service.shared,
        &mut grants,
        DecideInput {
            plugin_id,
            display_name,
            id,
            decision,
            message,
            session_allow_id,
            answers,
            now_ms: grants::unix_millis(),
        },
    )
}

pub fn host_watch(
    connection_id: u64,
    peer_gone: bool,
    watching: bool,
    seq: Option<u64>,
) -> Result<(bool, HostApprovalWatch), ApprovalServeError> {
    if watching && !peer_gone && !super::switched_on() {
        return Err(ApprovalServeError::new("not-ready", "The agents plugin is switched off."));
    }
    let wanted = watching && !peer_gone;
    let needs_hook = set_watching_for_connection(wanted, Some(connection_id), seq);
    Ok((needs_hook, HostApprovalWatch { watching: WATCHING.load(Ordering::SeqCst) }))
}

pub fn host_grant_status(plugin_id: &str) -> Result<HostApprovalGrantStatus, ApprovalServeError> {
    let service = super::service().map_err(|error| ApprovalServeError::new("not-ready", error))?;
    let grants = service.grants.lock().unwrap_or_else(PoisonError::into_inner);
    let level = grants.level_of(plugin_id.trim());
    Ok(HostApprovalGrantStatus { grant: grant_label(level).to_owned() })
}

pub fn host_clear_grant(plugin_id: &str) -> Result<HostApprovalGrantClear, ApprovalServeError> {
    let Some(service) = super::SERVICE.get() else {
        return Ok(HostApprovalGrantClear { cleared: false });
    };
    let mut grants = service.grants.lock().unwrap_or_else(PoisonError::into_inner);
    let cleared = grants.clear(plugin_id);
    if cleared != Ok(false) {
        let all = grants.list();
        drop(grants);
        (service.emit_grants)(all);
    }
    let cleared = cleared.map_err(|error| ApprovalServeError::new("failed", error))?;
    Ok(HostApprovalGrantClear { cleared })
}

#[cfg(test)]
thread_local! {
    static TEST_EVENTS: std::cell::RefCell<Vec<(&'static str, Value)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
static WATCH_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
