use fuyu_kernel::plugin_kernel::input_control::{audit, gate_input, HostInputResult, InputGate};
use plugin_base::{host_service, ServeError};

use crate::computer_control::{
    guards::ComputerErrorCode,
    keys::{self, Key, Modifiers},
};
use crate::platform::{desktop_ax, input};

use super::computer_control::stopped_at;
use super::system_control::{require_plugin_id, with_grants};
use super::system_control_grants::{unix_millis, SystemControlAuditOutcome};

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
