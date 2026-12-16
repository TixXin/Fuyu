use serde_json::json;

use super::*;

#[test]
fn classifies_quota_rate_limit_network_stopped_and_other_reasons() {
    assert_eq!(classify_error_text("You've hit your 5-hour usage limit"), Some(SessionFailureReason::Quota));
    assert_eq!(classify_error_text("API Error: 429 You've hit your limit"), Some(SessionFailureReason::Quota));
    assert_eq!(classify_error_text("insufficient_quota: billing limit reached"), Some(SessionFailureReason::Quota));
    assert_eq!(classify_error_text("额度已用完，请稍后再试"), Some(SessionFailureReason::Quota));

    assert_eq!(classify_error_text("API Error: 429 Too Many Requests"), Some(SessionFailureReason::RateLimit));
    assert_eq!(classify_error_text("overloaded_error"), Some(SessionFailureReason::RateLimit));
    assert_eq!(classify_error_text("触发限流，请稍后重试"), Some(SessionFailureReason::RateLimit));

    assert_eq!(classify_error_text("API Error: Connection error (ECONNRESET)"), Some(SessionFailureReason::Network));
    assert_eq!(classify_error_text("fetch failed: request timed out"), Some(SessionFailureReason::Network));
    assert_eq!(classify_error_text("网络超时"), Some(SessionFailureReason::Network));

    assert_eq!(classify_error_text("[Request interrupted by user]"), Some(SessionFailureReason::Stopped));
    assert_eq!(classify_error_text("MessageAbortedError"), Some(SessionFailureReason::Stopped));
    assert_eq!(classify_error_text("任务被用户停止"), Some(SessionFailureReason::Stopped));

    assert_eq!(classify_error_text("400 input length too long"), Some(SessionFailureReason::Other));
    assert_eq!(classify_error_text("   "), None);
}

#[test]
fn classifies_structured_error_values_and_omits_empty_payloads() {
    assert_eq!(classify_error_value(&json!({ "code": 402 }), None), Some(SessionFailureReason::Quota));
    assert_eq!(classify_error_value(&json!({ "statusCode": 429, "message": "slow down" }), None), Some(SessionFailureReason::RateLimit));
    assert_eq!(classify_error_value(&json!({ "status": 504 }), None), Some(SessionFailureReason::Network));
    assert_eq!(classify_error_value(&json!({ "name": "MessageAbortedError" }), None), Some(SessionFailureReason::Stopped));
    assert_eq!(
        classify_error_value(&json!({ "name": "APIError", "data": { "statusCode": 429, "message": "Rate limit exceeded" } }), None),
        Some(SessionFailureReason::RateLimit)
    );
    assert_eq!(classify_error_value(&json!({ "code": 400, "message": "invalid request" }), None), Some(SessionFailureReason::Other));
    assert_eq!(classify_error_value(&json!({ "failureReason": "quota" }), None), Some(SessionFailureReason::Quota));
    assert_eq!(classify_error_value(&json!(null), None), None);
    assert_eq!(classify_error_value(&json!({}), None), None);
}

#[test]
fn serializes_failure_reason_as_camel_case() {
    assert_eq!(serde_json::to_value(SessionFailureReason::Quota).unwrap(), json!("quota"));
    assert_eq!(serde_json::to_value(SessionFailureReason::RateLimit).unwrap(), json!("rateLimit"));
    assert_eq!(serde_json::to_value(SessionFailureReason::Network).unwrap(), json!("network"));
    assert_eq!(serde_json::to_value(SessionFailureReason::Stopped).unwrap(), json!("stopped"));
    assert_eq!(serde_json::to_value(SessionFailureReason::Other).unwrap(), json!("other"));
}

#[test]
fn session_tail_parsers_populate_failure_reason_only_when_failed_and_determinable() {
    use crate::agent_status::{
        copilot, grok, kimi_code,
        sessions::{parse_claude_tail, parse_codex_tail, TurnState},
    };

    let claude_quota = json!({
        "type": "assistant",
        "isApiErrorMessage": true,
        "error": "rate_limit",
        "message": { "content": [{ "type": "text", "text": "You've hit your 5-hour usage limit" }] }
    })
    .to_string();
    let claude_parsed = parse_claude_tail(&claude_quota);
    assert_eq!(claude_parsed.state, TurnState::Failed);
    assert_eq!(claude_parsed.failure_reason, Some(SessionFailureReason::Quota));

    let claude_ok = json!({
        "type": "assistant",
        "message": { "stop_reason": "end_turn", "content": [{ "type": "text", "text": "You've hit your 5-hour usage limit" }] }
    })
    .to_string();
    let claude_done = parse_claude_tail(&claude_ok);
    assert_eq!(claude_done.state, TurnState::Done);
    assert_eq!(claude_done.failure_reason, None);

    let codex_net = json!({
        "type": "event_msg",
        "payload": { "type": "task_complete", "error": { "message": "request timed out" } }
    })
    .to_string();
    let codex_parsed = parse_codex_tail(&codex_net);
    assert_eq!(codex_parsed.state, TurnState::Failed);
    assert_eq!(codex_parsed.failure_reason, Some(SessionFailureReason::Network));

    let copilot_rl = json!({
        "type": "session.error",
        "data": { "errorType": "rate_limit", "message": "HTTP 429 Too Many Requests" }
    })
    .to_string();
    let copilot_parsed = copilot::parse_events_tail(&copilot_rl);
    assert_eq!(copilot_parsed.state, TurnState::Failed);
    assert_eq!(copilot_parsed.inner.failure_reason, Some(SessionFailureReason::RateLimit));

    let grok_unknown = json!({ "type": "turn_ended", "outcome": "failed" }).to_string();
    let grok_parsed = grok::parse_events(&grok_unknown);
    assert_eq!(grok_parsed.state, TurnState::Failed);
    assert_eq!(grok_parsed.failure_reason, None);

    let kimi_stopped = json!({ "type": "turn.ended", "reason": "failed", "error": "user_aborted" }).to_string();
    let kimi_parsed = kimi_code::parse_wire_tail(&kimi_stopped);
    assert_eq!(kimi_parsed.state, TurnState::Failed);
    assert_eq!(kimi_parsed.failure_reason, Some(SessionFailureReason::Stopped));
}
