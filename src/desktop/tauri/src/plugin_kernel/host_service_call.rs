use std::time::Duration;

use serde_json::{json, Value};

use crate::tray_menu::commands::TrayCommand;

const SERVICE_CALL_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) fn call_service(service: &str, method: &str, params: Value) -> Result<Value, String> {
    if service.trim().is_empty() || method.trim().is_empty() {
        return Err("service and method must not be empty".to_string());
    }
    let Some(supervisor) = super::supervisor().filter(|supervisor| super::ready_generation(supervisor).is_some()) else {
        return Err("the plugin host is not ready".to_string());
    };
    let payload = json!({
        "service": service,
        "method": method,
        "params": params,
    });
    supervisor.call("service.call", payload, SERVICE_CALL_TIMEOUT).map_err(|error| error.to_string())
}

pub(crate) fn run_command(plugin_id: &str, command: &str, args: Option<Value>) -> Result<Value, String> {
    let mut params = json!({
        "plugin": plugin_id,
        "command": command,
    });
    if let Some(args) = args {
        params["args"] = args;
    }
    match call_service("commands/v1", "run", params) {
        Ok(value) => Ok(value),
        Err(error) if error.contains("no-method") || error.contains("Unknown method") => {
            super::notify_hotkey(plugin_id, command, None);
            Ok(json!({ "ok": true, "fallback": "hotkey" }))
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn parse_tray_commands(response: &Value, locale: &str) -> Vec<TrayCommand> {
    fuyu_kernel::plugin_kernel::host_service_call::parse_tray_commands(response, locale)
        .into_iter()
        .map(|entry| TrayCommand { id: entry.id, name: entry.name })
        .collect()
}

pub(crate) fn list_tray_commands(locale: &str) -> Result<Vec<TrayCommand>, String> {
    let response = call_service("commands/v1", "list", json!({}))?;
    Ok(parse_tray_commands(&response, locale))
}
