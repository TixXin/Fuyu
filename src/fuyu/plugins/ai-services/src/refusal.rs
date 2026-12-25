use fuyu_contracts_ai::codes;
use serde_json::Value;

use crate::trouble::Trouble;

const REGION: [&str; 6] = ["region", "country", "territory", "your location", "地区", "国家"];
const MONEY: [&str; 16] = [
    "quota",
    "insufficient balance",
    "insufficient_balance",
    "account balance",
    "insufficient credit",
    "insufficient fund",
    "billing",
    "payment",
    "arrear",
    "overdue",
    "rate limit",
    "rate_limit",
    "too many requests",
    "余额",
    "额度",
    "欠费",
];
const KEYS: [&str; 10] =
    ["api key", "api_key", "apikey", "api-key", "authentication", "unauthorized", "credential", "invalid token", "密钥", "令牌"];
const LONG: [&str; 7] = [
    "context_length",
    "context length",
    "context window",
    "maximum context",
    "too many tokens",
    "prompt is too long",
    "input is too long",
];
const BAD_KEY: [&str; 5] = ["invalid_api_key", "invalid api key", "incorrect api key", "api key not valid", "authentication_error"];
const BUSY: [&str; 4] = ["rate_limit", "rate limit", "insufficient_quota", "too many requests"];
const DOWN: [&str; 4] = ["overloaded", "server_error", "internal server error", "service unavailable"];

pub fn refused(status: u16, body: &str) -> Trouble {
    let body = body.trim_start_matches('\u{feff}');
    let answer = serde_json::from_str(body).unwrap_or_else(|_| {
        let plain = body.trim();
        if plain.starts_with(['<', '{', '[']) { Value::Null } else { Value::from(plain) }
    });
    explain(Some(status), &answer)
}

pub fn said(answer: &Value) -> Option<Trouble> {
    let error = answer.get(0).unwrap_or(answer).get("error")?;
    let empty = match error {
        Value::Null | Value::Bool(false) => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    };
    (!empty).then(|| explain(None, answer))
}

fn explain(status: Option<u16>, answer: &Value) -> Trouble {
    let answer = answer.get(0).unwrap_or(answer);
    let error = answer.get("error").filter(|error| !error.is_null()).unwrap_or(answer);
    let message = message_of(error).or_else(|| message_of(answer)).unwrap_or_default();
    let code = code_of(status, error, message);
    Trouble { status, raw: message.to_owned(), ..Trouble::new(code) }
}

fn code_of(status: Option<u16>, error: &Value, message: &str) -> &'static str {
    let named = ["code", "status", "type"].map(|field| match &error[field] {
        Value::String(text) => text.to_ascii_lowercase(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    });
    let answered = status;
    let status = status.or_else(|| named.iter().find_map(|name| name.parse().ok()));
    let words = format!("{} {}", named.join(" "), message.to_ascii_lowercase());
    let says = |signs: &[&str]| signs.iter().any(|sign| words.contains(sign));
    match status {
        Some(401) => return codes::KEY_REJECTED,
        Some(429) => return codes::RATE_LIMITED,
        Some(413) => return codes::INPUT_TOO_LONG,
        Some(500..=599) => return codes::SERVICE_DOWN,
        Some(403) if says(&REGION) => return codes::REFUSED,
        Some(403) if says(&MONEY) => return codes::RATE_LIMITED,
        Some(403) if message.is_empty() || says(&KEYS) => return codes::KEY_REJECTED,
        Some(403) => return codes::REFUSED,
        _ => {}
    }
    let refused = status.is_some_and(|status| (400..500).contains(&status));
    if says(&LONG) || says(&["string_above_max_length"]) {
        codes::INPUT_TOO_LONG
    } else if says(&BAD_KEY) {
        codes::KEY_REJECTED
    } else if !refused && says(&BUSY) {
        codes::RATE_LIMITED
    } else if !refused && says(&DOWN) {
        codes::SERVICE_DOWN
    } else if answered.is_some() {
        codes::STATUS
    } else {
        codes::REFUSED
    }
}

fn message_of(value: &Value) -> Option<&str> {
    let says = |value: &Value| value.as_str().is_some_and(|text| !text.trim().is_empty());
    if says(value) {
        return value.as_str();
    }
    ["message", "msg", "detail", "error"]
        .iter()
        .map(|field| &value[*field])
        .chain([&value["detail"][0]["msg"]])
        .find(|found| says(found))
        .and_then(Value::as_str)
}
