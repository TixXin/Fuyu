use serde::Serialize;

use crate::computer_control::{
    guards::{self, ComputerErrorCode},
    NativeWindow,
};

use super::system_control_grants::{
    GrantStore, RateBucket, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    WriteCheckError,
};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostInputResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<ComputerErrorCode>,
}

pub struct InputGate<'a> {
    pub plugin_id: &'a str,
    pub restricted_host: bool,
    pub foreground: Option<&'a NativeWindow>,
    pub locked: bool,
    pub stopped: bool,
    pub own_pid: u32,
    pub action: &'a str,
}

pub fn audit(store: &mut GrantStore, gate: &InputGate, now_ms: i64, outcome: SystemControlAuditOutcome) {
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

pub fn gate_input(store: &mut GrantStore, gate: &InputGate, now_ms: i64) -> Result<(), ComputerErrorCode> {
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

#[cfg(test)]
#[path = "input_control_tests.rs"]
mod tests;
