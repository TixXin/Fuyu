use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::{json, Value};

use super::{
    decision::{submittable, Agent, Decision, HookInput},
    queue::{CloseReason, Outcome, SubmittedBy},
};

const SETTLED_EVENT: &str = "approvals.submitted";
const MAX_OPEN_PER_PLUGIN: usize = 4;
const RATE_WINDOW: Duration = Duration::from_secs(10);
const MAX_PER_WINDOW: usize = 10;
const MAX_FIELD_CHARS: usize = 256;
const MAX_INPUT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostApprovalSubmitted {
    #[cfg_attr(test, ts(type = "number"))]
    pub(super) id: u64,
}

pub(super) struct Limiter {
    open: Vec<(String, u64)>,
    recent: Vec<(String, Instant)>,
}

impl Limiter {
    pub(super) const fn new() -> Self {
        Self { open: Vec::new(), recent: Vec::new() }
    }

    pub(super) fn admit(&mut self, plugin: &str, now: Instant) -> Result<(), ServeError> {
        self.recent.retain(|(_, at)| now.saturating_duration_since(*at) < RATE_WINDOW);
        if self.open.iter().filter(|(owner, _)| owner == plugin).count() >= MAX_OPEN_PER_PLUGIN {
            return Err(ServeError::new("rate-limited", "This plugin already has too many approvals waiting on the island."));
        }
        if self.recent.iter().filter(|(owner, _)| owner == plugin).count() >= MAX_PER_WINDOW {
            return Err(ServeError::new("rate-limited", "This plugin submitted too many approvals in a short time."));
        }
        self.recent.push((plugin.to_owned(), now));
        Ok(())
    }

    pub(super) fn opened(&mut self, plugin: &str, id: u64) {
        self.open.push((plugin.to_owned(), id));
    }

    pub(super) fn closed(&mut self, id: u64) {
        self.open.retain(|(_, known)| *known != id);
    }
}

static LIMITER: Mutex<Limiter> = Mutex::new(Limiter::new());

pub(super) struct SubmitInput {
    pub(super) plugin_id: String,
    pub(super) display_name: String,
    pub(super) agent: String,
    pub(super) session_id: String,
    pub(super) cwd: Option<String>,
    pub(super) tool_name: String,
    pub(super) tool_input: Value,
}

fn field(value: &str, name: &str) -> Result<String, ServeError> {
    let cleaned: String = value.chars().filter(|ch| !ch.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_FIELD_CHARS {
        return Err(ServeError::new("bad-params", format!("approvals/v1 submit needs a {name} of 1 to {MAX_FIELD_CHARS} characters.")));
    }
    Ok(trimmed.to_owned())
}

pub(super) fn prepare(input: SubmitInput) -> Result<(Agent, HookInput, SubmittedBy), ServeError> {
    let plugin_id = input.plugin_id.trim().to_owned();
    if plugin_id.is_empty() {
        return Err(ServeError::new("forbidden", "approvals/v1 submit requires a caller plugin identity."));
    }
    let Some(agent) = submittable(input.agent.trim()) else {
        return Err(ServeError::new("unsupported-agent", "approvals/v1 submit only takes agents that have no approval hook of their own."));
    };
    if !serde_json::to_vec(&input.tool_input).is_ok_and(|bytes| bytes.len() <= MAX_INPUT_BYTES) {
        return Err(ServeError::new("bad-params", "approvals/v1 submit toolInput must be at most 16 KB of JSON."));
    }
    let cwd = input.cwd.as_deref().map(|cwd| field(cwd, "cwd")).transpose()?;
    let hook = HookInput {
        session_id: field(&input.session_id, "sessionId")?,
        cwd,
        tool_name: field(&input.tool_name, "toolName")?,
        tool_input: input.tool_input,
        permission_suggestions: None,
        agent_id: None,
        remote_host: None,
    };
    let display_name = input.display_name.trim();
    let display_name = if display_name.is_empty() { plugin_id.clone() } else { display_name.chars().take(MAX_FIELD_CHARS).collect() };
    Ok((agent, hook, SubmittedBy { plugin_id, display_name }))
}

pub(super) fn verdict(outcome: Option<&Outcome>, reason: CloseReason) -> (&'static str, Option<String>) {
    match outcome.filter(|_| reason == CloseReason::Decided) {
        Some(Outcome { decision: Decision::Allow | Decision::AllowAlways | Decision::AcceptEdits, .. }) => ("allow", None),
        Some(Outcome { decision: Decision::Deny, message, .. }) => ("deny", message.clone()),
        _ => ("ask", None),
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

pub(super) fn settled_payload(id: u64, plugin_id: &str, outcome: Option<&Outcome>, reason: CloseReason) -> Value {
    let (decision, message) = verdict(outcome, reason);
    let mut payload = json!({ "id": id, "pluginId": plugin_id, "decision": decision, "reason": reason_str(reason) });
    if let Some(message) = message {
        payload["message"] = json!(message);
    }
    payload
}

#[host_service("approvals.submit")]
fn submit_for_host(
    plugin_id: String,
    display_name: String,
    agent: String,
    session_id: String,
    cwd: Option<String>,
    tool_name: String,
    tool_input: Value,
) -> Result<HostApprovalSubmitted, ServeError> {
    let service = super::host::require_ready()?;
    let (agent, hook, submitted_by) = prepare(SubmitInput { plugin_id, display_name, agent, session_id, cwd, tool_name, tool_input })?;
    let plugin = submitted_by.plugin_id.clone();
    let mut limiter = LIMITER.lock().unwrap_or_else(PoisonError::into_inner);
    limiter.admit(&plugin, Instant::now())?;
    let Some(request) = service.shared.offer_from(agent, hook, Some(submitted_by)) else {
        return Err(ServeError::new("not-ready", "Agent approvals are switched off."));
    };
    let id = request.id;
    limiter.opened(&plugin, id);
    drop(limiter);
    let shared = std::sync::Arc::clone(&service.shared);
    let waiter = plugin.clone();
    let spawned = thread::Builder::new().name("agent-approval-submitted".into()).spawn(move || {
        let (outcome, reason) = shared.wait_for(id);
        shared.close(id, reason);
        LIMITER.lock().unwrap_or_else(PoisonError::into_inner).closed(id);
        crate::plugin_kernel::emit_to_host(SETTLED_EVENT, settled_payload(id, &waiter, outcome.as_ref(), reason));
    });
    if spawned.is_err() {
        service.shared.close(id, CloseReason::Shutdown);
        LIMITER.lock().unwrap_or_else(PoisonError::into_inner).closed(id);
        return Err(ServeError::new("failed", "Could not wait for the approval."));
    }
    Ok(HostApprovalSubmitted { id })
}

#[cfg(test)]
#[path = "submit_tests.rs"]
mod tests;
