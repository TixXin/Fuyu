use serde_json::{json, Value};

pub const REQUEST_EVENT: &str = "builtin-diagnostics-request";
pub const REPORT_EVENT: &str = "builtin-diagnostics-report";

pub fn summary(plugin: &Value) -> Value {
    let mut out = json!({ "id": plugin.get("id"), "state": plugin.get("state"), "usage": plugin.get("usage") });
    for key in ["reason", "blocked"] {
        if let Some(value) = plugin.get(key).filter(|value| !value.is_null()) {
            out[key] = value.clone();
        }
    }
    out
}

pub fn matching_report(payload: &str, id: u64) -> Option<Value> {
    let report: Value = serde_json::from_str(payload).ok()?;
    (report.get("id").and_then(Value::as_u64) == Some(id)).then_some(report)
}

#[cfg(test)]
mod tests {
    use super::{matching_report, summary};
    use serde_json::json;

    #[test]
    fn only_the_report_for_this_request_counts() {
        assert!(matching_report(r#"{"id":7,"window":"main"}"#, 7).is_some());
        assert!(matching_report(r#"{"id":8,"window":"main"}"#, 7).is_none());
        assert!(matching_report("not json", 7).is_none());
    }

    #[test]
    fn a_plugin_that_did_not_load_says_why() {
        let failed = json!({ "id": "@ann/bad", "state": "failed", "reason": "license is required", "blocked": { "by": "manifest", "errors": [{ "path": "license" }] }, "usage": { "calls": 0 }, "name": "file:///x" });
        assert_eq!(summary(&failed), json!({ "id": "@ann/bad", "state": "failed", "reason": "license is required", "blocked": { "by": "manifest", "errors": [{ "path": "license" }] }, "usage": { "calls": 0 } }));
        let running = json!({ "id": "timer", "state": "running", "usage": { "calls": 3 } });
        assert_eq!(summary(&running), json!({ "id": "timer", "state": "running", "usage": { "calls": 3 } }));
    }
}
