use plugin_base::ServeError;
use serde::Serialize;

use crate::computer_control::{
    guards::{self, ComputerErrorCode, RefTable, RefTarget},
    Bounds, NativeAction, NativeError, NativeWindow,
};

use super::system_control_grants::{
    GrantStore, RateBucket, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    WriteCheckError,
};

pub const STOP_COOLDOWN_MS: i64 = 30_000;
pub const DEFAULT_CAPTURE_WIDTH: u32 = 1280;
pub const MAX_CAPTURE_WIDTH: u32 = 3840;
pub const DEFAULT_QUALITY: u8 = 70;
pub const MAX_VALUE_CHARS: usize = 4000;
pub const NAME_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostComputerWindow {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub window_id: u64,
    pub pid: u32,
    pub app_name: String,
    pub bundle_or_exe: String,
    pub title: String,
    pub bounds: Bounds,
    pub is_focused: bool,
    pub is_minimized: bool,
    pub restricted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostComputerWindows {
    pub windows: Vec<HostComputerWindow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostComputerNode {
    #[serde(rename = "ref")]
    #[cfg_attr(feature = "ts-rs", ts(rename = "ref"))]
    pub reference: String,
    pub role: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub value: Option<String>,
    pub bounds: Bounds,
    pub actions: Vec<String>,
    pub enabled: bool,
    pub focused: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostComputerSnapshot {
    pub generation_id: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub window_id: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub taken_at: i64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub elapsed_ms: u64,
    pub truncated: bool,
    pub nodes: Vec<HostComputerNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostComputerActResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "\"background\""))]
    pub mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<ComputerErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostComputerCapture {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub base64: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostComputerStop {
    pub stopped: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub until: i64,
}

pub struct ActGate<'a> {
    pub plugin_id: &'a str,
    pub restricted_host: bool,
    pub window: Option<&'a NativeWindow>,
    pub locked: bool,
    pub stopped: bool,
    pub own_pid: u32,
    pub action: &'a str,
}

fn deny(
    store: &mut GrantStore,
    gate: &ActGate,
    now_ms: i64,
    code: ComputerErrorCode,
    outcome: SystemControlAuditOutcome,
) -> ComputerErrorCode {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: gate.plugin_id.to_owned(),
        scope: SystemControlScope::Computer,
        action: gate.action.to_owned(),
        outcome,
        target: gate.window.map(|window| window.app_name.clone()),
    });
    code
}

pub fn gate_act<I: Clone>(
    store: &mut GrantStore,
    refs: &RefTable<I>,
    gate: &ActGate,
    generation_id: &str,
    reference: &str,
    now_ms: i64,
) -> Result<RefTarget<I>, ComputerErrorCode> {
    if gate.restricted_host {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::NoPermission, SystemControlAuditOutcome::Denied));
    }
    let Some(window) = gate.window else {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::WindowGone, SystemControlAuditOutcome::Failed));
    };
    if guards::is_restricted_app(window, gate.own_pid) {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::RestrictedApp, SystemControlAuditOutcome::RestrictedApp));
    }
    if gate.locked {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::ScreenLocked, SystemControlAuditOutcome::ScreenLocked));
    }
    if gate.stopped {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::NoPermission, SystemControlAuditOutcome::Stopped));
    }
    store
        .check_write_on(
            gate.plugin_id,
            SystemControlScope::Computer,
            gate.action,
            Some(&window.app_name),
            RateBucket::Computer,
            now_ms,
        )
        .map_err(|error| match error {
            WriteCheckError::PermissionDenied => ComputerErrorCode::NoPermission,
            WriteCheckError::RateLimited => ComputerErrorCode::RateLimited,
        })?;
    refs.resolve(gate.plugin_id, generation_id, window.id, reference)
}

pub fn code_error(code: ComputerErrorCode, message: &str) -> ServeError {
    ServeError::new(code.as_str(), message)
}

pub fn native_code(error: &NativeError) -> ComputerErrorCode {
    match error {
        NativeError::WindowGone => ComputerErrorCode::WindowGone,
        NativeError::NoAccess => ComputerErrorCode::NoPermission,
        NativeError::Stale => ComputerErrorCode::StaleRef,
        NativeError::Unsupported => ComputerErrorCode::Unsupported,
        NativeError::Failed(_) => ComputerErrorCode::Failed,
    }
}

pub fn native_error(error: NativeError) -> ServeError {
    let code = native_code(&error);
    let message = match error {
        NativeError::NoAccess => "Fuyu has no accessibility or screen recording permission for this.".to_owned(),
        NativeError::Failed(detail) => detail,
        _ => format!("Desktop control failed: {}", code.as_str()),
    };
    code_error(code, &message)
}

pub fn parse_action(action: &str, value: Option<String>) -> Result<NativeAction, ServeError> {
    match action {
        "press" => Ok(NativeAction::Press),
        "focus" => Ok(NativeAction::Focus),
        "setValue" => {
            let value = value.ok_or_else(|| ServeError::new("bad-params", "setValue needs a value."))?;
            if value.chars().count() > MAX_VALUE_CHARS {
                return Err(ServeError::new("bad-params", "The value is too long."));
            }
            Ok(NativeAction::SetValue(value))
        }
        "pasteText" | "keyCombo" => Err(code_error(ComputerErrorCode::Unsupported, "This action is not available yet.")),
        _ => Err(ServeError::new("bad-params", "Unknown action.")),
    }
}

pub fn failed(code: ComputerErrorCode) -> HostComputerActResult {
    HostComputerActResult { ok: false, mode: None, error_code: Some(code) }
}

#[cfg(test)]
#[path = "computer_control_tests.rs"]
mod tests;
