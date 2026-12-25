use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::args::{Answer, Args, Refused};
use crate::local_api::{LocalApi, Needs};

const TO_LIST: Duration = Duration::from_secs(8);
const TO_RUN: Duration = Duration::from_secs(135);
const BETWEEN: &str = "__";
const KEPT: [&str; 5] = ["name", "title", "description", "inputSchema", "annotations"];

pub fn is_from_a_plugin(name: &str) -> bool {
    name.contains(BETWEEN)
}

fn known(data: &Value) -> Vec<Value> {
    let tools = data["tools"].as_array().into_iter().flatten();
    let tools = tools.filter(|tool| tool["name"].as_str().is_some_and(is_from_a_plugin));
    tools.map(|tool| KEPT.into_iter().filter_map(|key| Some((key.to_owned(), tool.get(key)?.clone()))).collect()).collect()
}

pub fn list(api: &LocalApi) -> Vec<Value> {
    api.call_within(TO_LIST, "GET", "/v1/mcp/tools", None, Needs::Nothing).map(|data| known(&data)).unwrap_or_default()
}

pub fn new_call() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("mcp-{}-{now}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst))
}

pub fn cancel(api: &LocalApi, call: &str) {
    drop(api.call("POST", "/v1/mcp/tools/cancel", Some(&json!({ "callId": call })), Needs::Nothing));
}

pub fn call(api: &LocalApi, name: &str, args: &Args, call: &str) -> Answer {
    let body = json!({ "name": name, "arguments": args.0, "callId": call });
    let data = api.call_within(TO_RUN, "POST", "/v1/mcp/tools/call", Some(&body), Needs::Nothing).map_err(Refused::Failed)?;
    Ok(data["text"].as_str().unwrap_or("Done.").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_tools_of_plugins_are_passed_on_with_what_mcp_knows() {
        let data = json!({ "tools": [
            { "name": "fuyu_weather__forecast", "title": "Forecast", "description": "Weather.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true }, "plugin": "@fuyu/weather" },
            { "name": "notify", "description": "not from a plugin" },
            "junk",
        ] });
        let forecast = json!({ "name": "fuyu_weather__forecast", "title": "Forecast", "description": "Weather.", "inputSchema": { "type": "object" }, "annotations": { "readOnlyHint": true } });
        assert_eq!(known(&data), [forecast]);
        assert!(known(&json!({})).is_empty() && known(&Value::Null).is_empty());
    }

    #[test]
    fn every_call_has_an_id_of_its_own_that_the_local_api_takes() {
        let (one, other) = (new_call(), new_call());
        assert_ne!(one, other);
        assert!(one.len() <= 64 && one.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'), "{one}");
    }
}
