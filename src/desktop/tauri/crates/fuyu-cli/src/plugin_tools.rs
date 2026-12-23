use crate::api::{Client, Needs};
use crate::tools::ToolError;
use serde_json::{json, Map, Value};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const LIST_TIMEOUT: Duration = Duration::from_secs(8);
const CALL_TIMEOUT: Duration = Duration::from_secs(135);
const SEPARATOR: &str = "__";
const KEPT: [&str; 5] = ["name", "title", "description", "inputSchema", "annotations"];

pub fn is_plugin_tool(name: &str) -> bool {
    name.contains(SEPARATOR)
}

pub fn for_mcp(data: &Value) -> Vec<Value> {
    data.get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .filter(|tool| tool.get("name").and_then(Value::as_str).is_some_and(is_plugin_tool))
        .map(|tool| Value::Object(KEPT.iter().filter_map(|key| tool.get(*key).map(|value| (key.to_string(), value.clone()))).collect()))
        .collect()
}

pub fn fetch(client: &Client) -> Vec<Value> {
    client
        .call_with("GET", "/v1/mcp/tools", None, Needs::Nothing, LIST_TIMEOUT)
        .map(|data| for_mcp(&data))
        .unwrap_or_default()
}

pub fn new_call_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_nanos());
    format!("mcp-{}-{started}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst))
}

pub fn cancel(client: &Client, call_id: &str) {
    let _ = client.call("POST", "/v1/mcp/tools/cancel", Some(&json!({ "callId": call_id })), Needs::Nothing);
}

pub fn call(client: &Client, name: &str, args: &Map<String, Value>, call_id: &str) -> Result<String, ToolError> {
    let body = json!({ "name": name, "arguments": args, "callId": call_id });
    let data = client.call_with("POST", "/v1/mcp/tools/call", Some(&body), Needs::Nothing, CALL_TIMEOUT).map_err(ToolError::Failed)?;
    Ok(data.get("text").and_then(Value::as_str).unwrap_or("Done.").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plugin_tools_are_passed_on_and_only_the_fields_mcp_knows() {
        let data = json!({ "tools": [
            { "name": "fuyu_weather__forecast", "title": "Forecast", "description": "Weather.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true }, "plugin": "@fuyu/weather" },
            { "name": "notify", "description": "not a plugin tool" },
            "junk"
        ] });
        let tools = for_mcp(&data);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "fuyu_weather__forecast");
        assert!(tools[0].get("plugin").is_none());
        assert_eq!(tools[0]["annotations"]["readOnlyHint"], true);
        assert!(for_mcp(&json!({})).is_empty());
    }

    #[test]
    fn plugin_tools_never_collide_with_fuyus_own() {
        let own = crate::tools::list();
        assert!(own.as_array().unwrap().iter().all(|tool| !is_plugin_tool(tool["name"].as_str().unwrap())));
        assert!(is_plugin_tool("fuyu_weather__forecast"));
    }

    #[test]
    fn every_call_gets_an_id_of_its_own_that_the_local_api_takes() {
        let (first, second) = (new_call_id(), new_call_id());
        assert_ne!(first, second);
        assert!(first.len() <= 64 && first.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'), "{first}");
    }

    #[test]
    fn an_unreachable_fuyu_lists_no_plugin_tools_instead_of_failing_the_list() {
        let missing = std::env::temp_dir().join("fuyu-cli-missing-dir").join("local-api.json");
        assert!(fetch(&Client::new(missing)).is_empty());
    }
}
