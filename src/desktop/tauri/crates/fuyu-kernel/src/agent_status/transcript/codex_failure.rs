use serde_json::Value;

use super::parsers::tool_result_text;

const PATCH_REJECTED: &str = "apply_patch verification failed:";

fn rejected(text: &str) -> bool {
    text.trim_start().starts_with(PATCH_REJECTED)
}

fn legacy_wrapper_rejected(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed.starts_with('{') && serde_json::from_str::<Value>(trimmed).is_ok_and(|value| value["output"].as_str().is_some_and(rejected))
}

pub(super) fn call_failed(payload: &Value) -> bool {
    if payload["is_error"].as_bool() == Some(true) || payload["success"].as_bool() == Some(false) || payload["output"]["success"].as_bool() == Some(false) {
        return true;
    }
    let text = tool_result_text(&payload["output"]);
    rejected(&text) || legacy_wrapper_rejected(&text)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::call_failed;

    fn output(value: serde_json::Value) -> serde_json::Value {
        json!({"type": "custom_tool_call_output", "call_id": "p1", "output": value})
    }

    #[test]
    fn a_rejected_patch_is_a_failure_in_text_and_in_content_items() {
        assert!(call_failed(&output(json!("apply_patch verification failed: invalid hunk at line 3"))));
        assert!(call_failed(&output(json!("\n  apply_patch verification failed: no such file"))));
        assert!(call_failed(&output(json!([{"type": "input_text", "text": "apply_patch verification failed: x"}]))));
        assert!(call_failed(&output(json!("{\"output\":\"apply_patch verification failed: x\",\"metadata\":{\"exit_code\":1}}"))));
    }

    #[test]
    fn explicit_failure_flags_count() {
        assert!(call_failed(&json!({"output": "anything", "is_error": true})));
        assert!(call_failed(&json!({"output": "anything", "success": false})));
        assert!(call_failed(&json!({"output": {"content": "anything", "success": false}})));
    }

    #[test]
    fn only_certain_signals_count_so_text_that_merely_mentions_a_failure_stays_ok() {
        assert!(!call_failed(&output(json!("Exit code: 0\nWall time: 0.1 seconds\nOutput:\nSuccess. Updated the following files:\nM a.rs"))));
        assert!(!call_failed(&output(json!("Exit code: 1\nWall time: 0.1 seconds\nOutput:\ntests failed"))));
        assert!(!call_failed(&output(json!("The earlier apply_patch verification failed: so I retried"))));
        assert!(!call_failed(&output(json!("Exit code: 0\nWall time: 1 seconds\nOutput:\napply_patch verification failed: quoted from a log"))));
        assert!(!call_failed(&output(json!("{\"output\":\"fine\",\"metadata\":{\"exit_code\":0}}"))));
        assert!(!call_failed(&json!({"output": "ok", "is_error": false, "success": true})));
        assert!(!call_failed(&output(json!(null))));
    }
}
