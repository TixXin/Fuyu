use serde::Serialize;

use super::host::HostServiceError;
use super::transcript;

pub mod claude_desktop;
#[cfg(target_os = "macos")]
pub mod claude_desktop_ax;
mod interrupt;
mod l1;
mod vscode_bridge;

pub use interrupt::{interrupt_in, ControlInterruptResult};
pub use l1::{probe_in, send_l1_in, ControlDirs};

#[cfg(test)]
mod tests;

pub(super) const MAX_PROMPT_BYTES: usize = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ControlProbe {
    pub provider: String,
    pub session_id: String,
    pub control_tier: String,
    pub can_read_history: bool,
    pub can_approve: bool,
    pub can_send_prompt: bool,
    pub can_switch_effort: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub effort_options: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub permission_modes: Option<Vec<String>>,
    pub can_interrupt: bool,
    pub needs_unlock: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub host_app: Option<String>,
    pub running: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub desktop_app: Option<String>,
    pub screen_locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ControlSendResult {
    pub accepted: bool,
    pub tier_used: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub message: Option<String>,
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

    pub fn accepted_l2(mode: &str) -> Self {
        Self {
            accepted: true,
            tier_used: Some("L2".to_string()),
            mode: Some(mode.to_string()),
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

pub fn validate_identity(method: &'static str, provider: &str, session_id: &str) -> Result<(), HostServiceError> {
    if provider.trim().is_empty() || session_id.trim().is_empty() {
        return Err(HostServiceError::bad_params(method, "provider and sessionId must be non-empty strings"));
    }
    if !transcript::valid_session_id(session_id) {
        return Err(HostServiceError::bad_params(method, "sessionId contains invalid characters"));
    }
    Ok(())
}

pub fn validate_send_inputs(
    method: &'static str,
    provider: &str,
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> Result<(), HostServiceError> {
    validate_identity(method, provider, session_id)?;
    if text.trim().is_empty() {
        return Err(HostServiceError::bad_params(method, "text must be a non-empty string"));
    }
    if text.len() > MAX_PROMPT_BYTES {
        return Err(HostServiceError::bad_params(method, "text exceeds 32 KB limit"));
    }
    if let Some(effort) = effort.filter(|value| !value.is_empty()) {
        if !l1::is_safe_effort_arg(effort) {
            return Err(HostServiceError::bad_params(method, "effort contains invalid characters"));
        }
    }
    if let Some(model) = model.filter(|value| !value.is_empty()) {
        if !l1::is_safe_model_arg(model) {
            return Err(HostServiceError::bad_params(method, "model contains invalid characters"));
        }
    }
    if let Some(mode) = permission_mode.filter(|value| !value.is_empty()) {
        if !l1::is_permission_mode(mode) {
            return Err(HostServiceError::bad_params(method, "permissionMode must be default, acceptEdits or plan"));
        }
    }
    Ok(())
}
