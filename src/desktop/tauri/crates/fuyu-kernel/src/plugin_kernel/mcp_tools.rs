use plugin_base::{RpcError, Supervisor};
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

const LIST_TIMEOUT: Duration = Duration::from_secs(5);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(120);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(5);
const NOT_RUNNING: &str = "Fuyu's plugin host is not running, so plugin tools are unavailable right now.";

static NEXT_CALL: AtomicU64 = AtomicU64::new(0);

fn ready(host: Option<Arc<Supervisor>>) -> Result<Arc<Supervisor>, String> {
    host.ok_or_else(|| NOT_RUNNING.to_string())
}

fn said(error: RpcError) -> String {
    match error {
        RpcError::Remote { message, .. } => message,
        other => other.to_string(),
    }
}

pub fn list(host: Option<Arc<Supervisor>>, plugin: Option<&str>) -> Result<Vec<Value>, String> {
    let reply = ready(host)?.call("mcpToolsList", json!({ "plugin": plugin }), LIST_TIMEOUT).map_err(said)?;
    Ok(reply.get("tools").and_then(Value::as_array).cloned().unwrap_or_default())
}

pub fn call(host: Option<Arc<Supervisor>>, plugin: &str, tool: &str, arguments: Value, call_id: Option<&str>) -> Result<String, String> {
    let host = ready(host)?;
    let call_id = call_id.map_or_else(|| format!("local-{}", NEXT_CALL.fetch_add(1, Ordering::SeqCst)), str::to_string);
    let params = json!({ "plugin": plugin, "tool": tool, "arguments": arguments, "callId": call_id });
    let reply = host.call("mcpToolCall", params, CALL_TIMEOUT).map_err(|error| {
        if matches!(error, RpcError::Timeout { .. }) {
            let _ = host.call("mcpToolCancel", json!({ "callId": call_id }), CANCEL_TIMEOUT);
        }
        said(error)
    })?;
    Ok(reply.get("text").and_then(Value::as_str).unwrap_or("Done.").to_string())
}

pub fn cancel(host: Option<Arc<Supervisor>>, call_id: &str) -> Result<bool, String> {
    let reply = ready(host)?.call("mcpToolCancel", json!({ "callId": call_id }), CANCEL_TIMEOUT).map_err(said)?;
    Ok(reply.get("canceled").and_then(Value::as_bool).unwrap_or(false))
}

#[cfg(test)]
#[path = "mcp_tools_tests.rs"]
mod tests;
