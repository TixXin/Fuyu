use serde::Serialize;

use super::host::HostServiceError;
use super::transcript;

pub mod antigravity_desktop;
#[cfg(target_os = "macos")]
pub mod antigravity_desktop_ax;
pub mod claude_desktop;
#[cfg(target_os = "macos")]
pub mod claude_desktop_ax;
mod classify;
mod cli_stdin;
mod interrupt;
mod l1;
pub mod new_session;
mod new_session_spawn;
mod phone_follow_up;
mod terminal_guard;
pub mod terminal_session;
mod vscode_bridge;

pub use interrupt::{
    interrupt_in, running_mobile_new_session_count, stop_all_mobile_new_sessions,
    stop_mobile_new_sessions_for_device, stop_tracked_mobile_new_session, ControlInterruptResult,
};
pub use l1::{probe_in, ControlDirs};
pub use phone_follow_up::{probe_in_with_store, send_l1_in, send_l1_in_static};
pub use new_session::{
    build_claude_new_session_args, find_strict_cli_binary, find_strict_cli_binary_in_paths,
    new_session_log_for_phone, new_session_options_in, start_session_in, NewSessionAgentOption,
    NewSessionDirOption, NewSessionLimits, NewSessionOptionsResult, StartSessionRequest,
    StartSessionResult,
};

#[cfg(test)]
mod cli_stdin_tests;
#[cfg(test)]
mod new_session_tests;
#[cfg(test)]
mod phone_follow_up_tests;
#[cfg(test)]
mod terminal_guard_tests;
#[cfg(test)]
mod tests;

pub(super) const MAX_PROMPT_BYTES: usize = 32 * 1024;
pub const BAD_TEXT_CODE: &str = "BAD_TEXT";
pub const BAD_TEXT_MESSAGE: &str = "This message contains control characters that cannot be pasted into a terminal.";
const MATCH_CHARS: usize = 120;
const TAIL_AFTER: usize = 20;

pub fn validate_terminal_text(text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty() {
        return Err(BAD_TEXT_CODE);
    }
    if text.chars().any(|ch| ch.is_control() && !matches!(ch, '\n' | '\t')) {
        return Err(BAD_TEXT_CODE);
    }
    Ok(())
}

pub const STEER_PROVIDERS: &[&str] = &["claudeCode", "codex"];

pub fn busy_for(phase: &str, closed: bool, steer: bool) -> Result<bool, &'static str> {
    if closed {
        return Ok(false);
    }
    match phase {
        "waiting" => Err("SESSION_BUSY"),
        "running" if steer => Ok(true),
        "running" => Err("SESSION_BUSY"),
        _ => Ok(false),
    }
}

pub(super) fn latest_cursor_in(dirs: &ControlDirs, provider: &str, session_id: &str) -> Option<String> {
    transcript::tail_in(dirs.home, dirs.app, dirs.agent, provider, session_id, Some(1), None)
        .ok()
        .filter(|tail| tail.mode == "full")
        .and_then(|tail| tail.next_cursor)
}

pub fn turn_started_in(dirs: &ControlDirs, provider: &str, session_id: &str, cursor: &str, text: &str) -> bool {
    transcript::tail_in(dirs.home, dirs.app, dirs.agent, provider, session_id, Some(TAIL_AFTER), Some(cursor))
        .is_ok_and(|tail| turn_started(&tail.messages, text))
}

pub fn turn_started(messages: &[transcript::TranscriptMessage], text: &str) -> bool {
    let wanted = fingerprint(text);
    !wanted.is_empty()
        && messages
            .iter()
            .filter(|message| message.role == "user")
            .any(|message| collapse(&message_text(message)).contains(&wanted))
}

fn message_text(message: &transcript::TranscriptMessage) -> String {
    message
        .blocks
        .iter()
        .filter_map(|block| match block {
            transcript::TranscriptBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn fingerprint(text: &str) -> String {
    collapse(text).chars().take(MATCH_CHARS).collect::<String>().trim_end().to_string()
}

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
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub reason_code: Option<String>,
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
