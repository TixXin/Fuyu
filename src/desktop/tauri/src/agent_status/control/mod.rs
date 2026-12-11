use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::host::{dirs, switched_on};
use super::transcript;
use crate::system::windows_home_dir;

mod interrupt;
mod l1;
mod vscode_bridge;

pub(crate) use interrupt::ControlInterruptResult;

#[cfg(test)]
mod tests;

pub(super) const MAX_PROMPT_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlProbe {
    pub(crate) provider: String,
    pub(crate) session_id: String,
    pub(crate) control_tier: String,
    pub(crate) can_read_history: bool,
    pub(crate) can_approve: bool,
    pub(crate) can_send_prompt: bool,
    pub(crate) can_switch_effort: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) effort_options: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) permission_modes: Option<Vec<String>>,
    pub(crate) can_interrupt: bool,
    pub(crate) needs_unlock: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) host_app: Option<String>,
    pub(crate) running: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ControlSendResult {
    pub(crate) accepted: bool,
    pub(crate) tier_used: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub(crate) message: Option<String>,
}

impl ControlSendResult {
    pub(super) fn accepted_l1(mode: String) -> Self {
        Self {
            accepted: true,
            tier_used: Some("L1".to_string()),
            mode: Some(mode),
            error_code: None,
            message: None,
        }
    }

    pub(super) fn rejected(error_code: &str, message: &str) -> Self {
        Self {
            accepted: false,
            tier_used: None,
            mode: None,
            error_code: Some(error_code.to_string()),
            message: Some(message.to_string()),
        }
    }
}

pub(super) fn validate_identity(method: &str, provider: &str, session_id: &str) -> Result<(), ServeError> {
    if provider.trim().is_empty() || session_id.trim().is_empty() {
        return Err(ServeError::bad_params(method, "provider and sessionId must be non-empty strings"));
    }
    if !transcript::valid_session_id(session_id) {
        return Err(ServeError::bad_params(method, "sessionId contains invalid characters"));
    }
    Ok(())
}

pub(super) fn validate_send_inputs(
    method: &str,
    provider: &str,
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> Result<(), ServeError> {
    validate_identity(method, provider, session_id)?;
    if text.trim().is_empty() {
        return Err(ServeError::bad_params(method, "text must be a non-empty string"));
    }
    if text.len() > MAX_PROMPT_BYTES {
        return Err(ServeError::bad_params(method, "text exceeds 32 KB limit"));
    }
    if let Some(effort) = effort.filter(|value| !value.is_empty()) {
        if !l1::is_safe_effort_arg(effort) {
            return Err(ServeError::bad_params(method, "effort contains invalid characters"));
        }
    }
    if let Some(model) = model.filter(|value| !value.is_empty()) {
        if !l1::is_safe_model_arg(model) {
            return Err(ServeError::bad_params(method, "model contains invalid characters"));
        }
    }
    if let Some(mode) = permission_mode.filter(|value| !value.is_empty()) {
        if !l1::is_permission_mode(mode) {
            return Err(ServeError::bad_params(method, "permissionMode must be default, acceptEdits or plan"));
        }
    }
    Ok(())
}

#[host_service("agents.control.probe")]
pub(crate) fn probe(provider: String, session_id: String) -> Result<ControlProbe, ServeError> {
    switched_on()?;
    validate_identity("agents.control.probe", &provider, &session_id)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(l1::probe_in(&home_dir, &app_dir, &agent_dir, &provider, &session_id))
}

#[host_service("agents.control.sendL1")]
pub(crate) fn send_l1(
    provider: String,
    session_id: String,
    text: String,
    effort: Option<String>,
    model: Option<String>,
    permission_mode: Option<String>,
) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs(
        "agents.control.sendL1",
        &provider,
        &session_id,
        &text,
        effort.as_deref(),
        model.as_deref(),
        permission_mode.as_deref(),
    )?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(l1::send_l1_in(
        l1::ControlDirs {
            home: &home_dir,
            app: &app_dir,
            agent: &agent_dir,
        },
        &provider,
        &session_id,
        &text,
        effort.as_deref(),
        model.as_deref(),
        permission_mode.as_deref(),
    ))
}

#[host_service("agents.control.interrupt")]
pub(crate) fn interrupt(provider: String, session_id: String) -> Result<ControlInterruptResult, ServeError> {
    switched_on()?;
    validate_identity("agents.control.interrupt", &provider, &session_id)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(interrupt::interrupt_in(
        l1::ControlDirs {
            home: &home_dir,
            app: &app_dir,
            agent: &agent_dir,
        },
        &provider,
        &session_id,
    ))
}
