use plugin_base::RpcError;
use serde_json::{json, Value};
use std::time::Duration;

const LIST_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(120);
const NOT_RUNNING: &str = "Fuyu's plugin host is not running, so plugin tools are unavailable right now.";

fn host_call(method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
    let supervisor = super::supervisor()
        .filter(|supervisor| super::ready_generation(supervisor).is_some())
        .ok_or_else(|| NOT_RUNNING.to_string())?;
    supervisor.call(method, params, timeout).map_err(|error| match error {
        RpcError::Remote { message, .. } => message,
        other => other.to_string(),
    })
}

pub(crate) fn list() -> Result<Vec<Value>, String> {
    let reply = host_call("mcpToolsList", json!({}), LIST_TIMEOUT)?;
    Ok(reply.get("tools").and_then(Value::as_array).cloned().unwrap_or_default())
}

pub(crate) fn call(plugin: &str, tool: &str, arguments: Value) -> Result<String, String> {
    let reply = host_call("mcpToolCall", json!({ "plugin": plugin, "tool": tool, "arguments": arguments }), CALL_TIMEOUT)?;
    Ok(reply.get("text").and_then(Value::as_str).unwrap_or("Done.").to_string())
}
