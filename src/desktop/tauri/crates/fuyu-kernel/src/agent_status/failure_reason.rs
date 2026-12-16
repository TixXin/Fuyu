use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SessionFailureReason {
    Quota,
    RateLimit,
    Network,
    Stopped,
    Other,
}

const STOPPED_HINTS: &[&str] = &[
    "interrupted by user",
    "request interrupted",
    "user interrupted",
    "user aborted",
    "aborted by user",
    "messageabortederror",
    "cancelled by user",
    "canceled by user",
    "operation cancelled",
    "operation canceled",
    "task aborted",
    "turn_aborted",
    "stop_by_user",
    "user_cancelled",
    "user_canceled",
    "user_aborted",
    "被用户停止",
    "用户已停止",
    "已由用户取消",
    "用户已中断",
];

const QUOTA_HINTS: &[&str] = &[
    "insufficient_quota",
    "quota_exceeded",
    "billing_error",
    "billing_hard_limit",
    "credit balance is too low",
    "out of quota",
    "out of credits",
    "out of credit",
    "out of usage",
    "usage limit",
    "5-hour limit",
    "5 hour limit",
    "weekly limit",
    "daily limit",
    "monthly limit",
    "hit your limit",
    "hit the limit",
    "quota exceeded",
    "quota reached",
    "quota exhausted",
    "quota depleted",
    "usage exhausted",
    "usage reached",
    "insufficient balance",
    "额度用完",
    "额度已用完",
    "用量已达上限",
    "达到额度上限",
    "超出配额",
    "余额不足",
];

const RATE_LIMIT_HINTS: &[&str] = &[
    "rate_limit",
    "rate limit",
    "ratelimit",
    "too many requests",
    "overloaded_error",
    "overloaded",
    "requests per minute",
    "tokens per minute",
    "throttl",
    "请求过于频繁",
    "触发限流",
    "限流",
];

const NETWORK_HINTS: &[&str] = &[
    "network",
    "econnrefused",
    "econnreset",
    "etimedout",
    "enotfound",
    "ehostunreach",
    "enetunreach",
    "socket hang up",
    "fetch failed",
    "connection refused",
    "connection reset",
    "connection error",
    "connection closed",
    "connection timed out",
    "request timed out",
    "timed out",
    "timeout",
    "dns",
    "tls",
    "ssl",
    "broken pipe",
    "offline",
    "网络错误",
    "网络超时",
    "连接失败",
    "连接超时",
    "连接断开",
];

pub fn parse_reason(raw: &str) -> Option<SessionFailureReason> {
    match raw.trim() {
        "quota" => Some(SessionFailureReason::Quota),
        "rateLimit" | "rate_limit" => Some(SessionFailureReason::RateLimit),
        "network" => Some(SessionFailureReason::Network),
        "stopped" => Some(SessionFailureReason::Stopped),
        "other" => Some(SessionFailureReason::Other),
        _ => None,
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn has_status_429(lower: &str) -> bool {
    lower.split(|ch: char| !ch.is_ascii_alphanumeric()).any(|part| part == "429")
}

pub fn classify_error_text(raw: &str) -> Option<SessionFailureReason> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if contains_any(&lower, STOPPED_HINTS) {
        return Some(SessionFailureReason::Stopped);
    }
    if contains_any(&lower, QUOTA_HINTS) {
        return Some(SessionFailureReason::Quota);
    }
    if contains_any(&lower, RATE_LIMIT_HINTS) || has_status_429(&lower) {
        return Some(SessionFailureReason::RateLimit);
    }
    if contains_any(&lower, NETWORK_HINTS) {
        return Some(SessionFailureReason::Network);
    }
    Some(SessionFailureReason::Other)
}

fn push_text(parts: &mut Vec<String>, value: &Value) {
    if let Some(text) = value.as_str().map(str::trim).filter(|text| !text.is_empty()) {
        parts.push(text.to_string());
    }
}

fn status_code(value: &Value) -> Option<u16> {
    for candidate in [
        &value["status"],
        &value["statusCode"],
        &value["status_code"],
        &value["code"],
        &value["data"]["status"],
        &value["data"]["statusCode"],
        &value["data"]["status_code"],
    ] {
        if let Some(code) = candidate.as_u64().and_then(|num| u16::try_from(num).ok()) {
            if (100..=599).contains(&code) {
                return Some(code);
            }
        }
    }
    None
}

pub fn classify_error_value(value: &Value, fallback_text: Option<&str>) -> Option<SessionFailureReason> {
    let mut parts = Vec::new();
    let mut http_status = None;
    match value {
        Value::String(text) => {
            if let Some(reason) = parse_reason(text) {
                return Some(reason);
            }
            push_text(&mut parts, value);
        }
        Value::Object(_) => {
            for key in ["failureReason", "failure_reason"] {
                if let Some(reason) = value[key].as_str().and_then(parse_reason) {
                    return Some(reason);
                }
            }
            http_status = status_code(value);
            for key in ["code", "type", "name", "errorType", "error_type", "reason", "message"] {
                push_text(&mut parts, &value[key]);
            }
            if let Some(nested) = value.get("error") {
                match nested {
                    Value::String(_) => push_text(&mut parts, nested),
                    Value::Object(_) => {
                        http_status = http_status.or_else(|| status_code(nested));
                        for key in ["code", "type", "name", "reason", "message"] {
                            push_text(&mut parts, &nested[key]);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(data) = value.get("data").filter(|item| item.is_object()) {
                for key in ["code", "type", "reason", "message"] {
                    push_text(&mut parts, &data[key]);
                }
            }
        }
        _ => {}
    }
    if let Some(text) = fallback_text.map(str::trim).filter(|text| !text.is_empty()) {
        parts.push(text.to_string());
    }
    let combined = parts.join(" ");
    let from_text = classify_error_text(&combined);
    match from_text {
        Some(SessionFailureReason::Stopped | SessionFailureReason::Quota | SessionFailureReason::RateLimit | SessionFailureReason::Network) => from_text,
        _ => match http_status {
            Some(402) => Some(SessionFailureReason::Quota),
            Some(429) => Some(SessionFailureReason::RateLimit),
            Some(408 | 502 | 503 | 504) => Some(SessionFailureReason::Network),
            Some(_) => Some(SessionFailureReason::Other),
            None => from_text,
        },
    }
}

#[cfg(test)]
#[path = "failure_reason_tests.rs"]
mod tests;
