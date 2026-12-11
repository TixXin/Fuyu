use plugin_base::{host_service, ServeError};
use serde::Serialize;

use crate::computer_control::{
    guards::{self, ComputerErrorCode},
    keys::{self, Key, Modifiers},
    NativeWindow,
};
use crate::platform::{desktop_ax, input};

use super::computer_control::stopped_at;
use super::system_control::{require_plugin_id, with_grants};
use super::system_control_grants::{
    unix_millis, GrantStore, RateBucket, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    WriteCheckError,
};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostInputResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub error_code: Option<ComputerErrorCode>,
}

pub(crate) struct InputGate<'a> {
    pub(crate) plugin_id: &'a str,
    pub(crate) restricted_host: bool,
    pub(crate) foreground: Option<&'a NativeWindow>,
    pub(crate) locked: bool,
    pub(crate) stopped: bool,
    pub(crate) own_pid: u32,
    pub(crate) action: &'a str,
}

fn audit(store: &mut GrantStore, gate: &InputGate, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: gate.plugin_id.to_owned(),
        scope: SystemControlScope::Input,
        action: gate.action.to_owned(),
        outcome,
        target: gate.foreground.map(|window| window.app_name.clone()),
    });
}

fn deny(store: &mut GrantStore, gate: &InputGate, now_ms: i64, code: ComputerErrorCode, outcome: SystemControlAuditOutcome) -> ComputerErrorCode {
    audit(store, gate, now_ms, outcome);
    code
}

pub(crate) fn gate_input(store: &mut GrantStore, gate: &InputGate, now_ms: i64) -> Result<(), ComputerErrorCode> {
    if gate.restricted_host {
        return Err(deny(store, gate, now_ms, ComputerErrorCode::NoPermission, SystemControlAuditOutcome::Denied));
    }
    let Some(window) = gate.foreground else {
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
        .check_write_on(gate.plugin_id, SystemControlScope::Input, gate.action, Some(&window.app_name), RateBucket::Computer, now_ms)
        .map_err(|error| match error {
            WriteCheckError::PermissionDenied => ComputerErrorCode::NoPermission,
            WriteCheckError::RateLimited => ComputerErrorCode::RateLimited,
        })
}

fn run_gated(plugin_id: &str, restricted: bool, action: &str, send: impl FnOnce() -> bool) -> HostInputResult {
    let foreground = desktop_ax::list_windows().into_iter().find(|window| window.focused);
    let now_ms = unix_millis();
    let gate = InputGate {
        plugin_id,
        restricted_host: restricted,
        foreground: foreground.as_ref(),
        locked: crate::platform::session::is_locked(),
        stopped: stopped_at(now_ms),
        own_pid: std::process::id(),
        action,
    };
    if let Err(code) = with_grants(|store| gate_input(store, &gate, now_ms)) {
        return HostInputResult { ok: false, error_code: Some(code) };
    }
    let sent = send();
    let outcome = if sent { SystemControlAuditOutcome::Succeeded } else { SystemControlAuditOutcome::Failed };
    with_grants(|store| audit(store, &gate, unix_millis(), outcome));
    HostInputResult { ok: sent, error_code: (!sent).then_some(ComputerErrorCode::NoPermission) }
}

#[host_service("inputControl.typeText", timeout_ms = 15_000)]
fn host_type_text(plugin_id: String, restricted: Option<bool>, text: String) -> Result<HostInputResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let text = keys::typed_text(&text)
        .ok_or_else(|| ServeError::new("bad-params", "input/v1 typeText takes 1-2000 characters without control characters other than newline and tab."))?;
    Ok(run_gated(plugin_id, restricted.unwrap_or(false), "typeText", || input::type_text(text)))
}

#[host_service("inputControl.keyTap")]
fn host_key_tap(plugin_id: String, restricted: Option<bool>, key: String, modifiers: Option<Vec<String>>) -> Result<HostInputResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let parsed: Key = keys::parse_key(&key).ok_or_else(|| ServeError::new("bad-params", "input/v1 keyTap does not know that key."))?;
    let held: Modifiers = keys::parse_modifiers(&modifiers.unwrap_or_default())
        .ok_or_else(|| ServeError::new("bad-params", "input/v1 keyTap modifiers are ctrl, shift, alt and meta."))?;
    Ok(run_gated(plugin_id, restricted.unwrap_or(false), "keyTap", || input::send_key(parsed, held)))
}

#[cfg(test)]
#[path = "input_control_tests.rs"]
mod tests;
