use std::time::Duration;

use fuyu_base::log_redact::redact_sensitive;
use fuyu_base::user_error::UserError;
use reqwest::Response;
use serde_json::Value;

const MAX_BODY: usize = 64 * 1024;
const MAX_REASON: usize = 200;
const REASON_WAIT: Duration = Duration::from_secs(5);
const KEY_START: usize = 6;

#[derive(Clone, Copy)]
pub struct Service<'a> {
    pub name: &'a str,
    pub secret: Option<&'a str>,
}

impl Service<'_> {
    pub fn unsent(&self, error: reqwest::Error) -> UserError {
        if error.is_connect() {
            let name = self.name;
            return UserError::new("net.unreachable", format!("Could not reach {name}.")).arg("service", name).detail(error.without_url());
        }
        self.unread(error)
    }

    pub fn unread(&self, error: reqwest::Error) -> UserError {
        let name = self.name;
        if error.is_timeout() {
            UserError::new("net.timeout", format!("{name} took too long to answer; try again later.")).arg("service", name)
        } else {
            UserError::new("net.interrupted", format!("The connection to {name} broke off before the answer was complete.")).arg("service", name).detail(error.without_url())
        }
    }

    pub async fn json(&self, response: Response) -> Result<Value, UserError> {
        let name = self.name;
        let body = response.bytes().await.map_err(|error| self.unread(error))?;
        let answer = serde_json::from_slice(&body)
            .map_err(|error| UserError::new("net.unreadable", format!("Could not read {name}'s answer.")).arg("service", name).detail(error))?;
        match self.said(&answer) {
            Some(error) => Err(error),
            None => Ok(answer),
        }
    }

    pub async fn refused(&self, mut response: Response) -> UserError {
        let status = response.status().as_u16();
        let mut body = Vec::new();
        let _ = tokio::time::timeout(REASON_WAIT, async {
            while let Ok(Some(chunk)) = response.chunk().await {
                body.extend_from_slice(&chunk[..chunk.len().min(MAX_BODY - body.len())]);
                if body.len() >= MAX_BODY {
                    break;
                }
            }
        })
        .await;
        let text = String::from_utf8_lossy(&body);
        let answer = serde_json::from_str(&text).unwrap_or_else(|_| {
            let plain = text.trim();
            if plain.starts_with(['<', '{', '[']) { Value::Null } else { Value::from(plain) }
        });
        self.explain(Some(status), &answer)
    }

    pub fn said(&self, answer: &Value) -> Option<UserError> {
        let error = answer.get(0).unwrap_or(answer).get("error")?;
        let empty = match error {
            Value::Null | Value::Bool(false) => true,
            Value::String(text) => text.trim().is_empty(),
            Value::Object(fields) => fields.is_empty(),
            _ => false,
        };
        (!empty).then(|| self.explain(None, answer))
    }

    fn explain(&self, status: Option<u16>, answer: &Value) -> UserError {
        let name = self.name;
        let answer = answer.get(0).unwrap_or(answer);
        let error = answer.get("error").filter(|error| !error.is_null()).unwrap_or(answer);
        let message = message_of(error).or_else(|| message_of(answer)).unwrap_or_default();
        let failure = match kind_of(status, error, message) {
            Kind::Key => UserError::new("translation.keyRejected", format!("{name} did not accept the API key; check it in Settings > AI services.")),
            Kind::Busy => UserError::new("translation.rateLimited", format!("{name} is limiting requests, or the quota is used up; try again later.")),
            Kind::Long => UserError::new("translation.inputTooLong", format!("The content is too long for this model of {name}; shorten it and try again.")),
            Kind::Down => UserError::new("translation.serviceDown", format!("{name} has a problem of its own right now; try again later.")),
            Kind::Other => match status.filter(|&status| status != 403) {
                Some(status) => UserError::new("translation.status", format!("{name} answered HTTP {status}; check the key, the model name or the quota.")),
                None => UserError::new("translation.refused", format!("{name} answered with an error.")),
            },
        };
        let failure = failure.arg("service", name).detail(self.shown(message));
        match status {
            Some(status) => failure.arg("status", status),
            None => failure,
        }
    }

    fn shown(&self, message: &str) -> String {
        let secret = self.secret.map(str::trim).filter(|secret| !secret.is_empty());
        let mut text = secret.map_or_else(|| message.to_owned(), |secret| message.replace(secret, "***"));
        let start = secret.filter(|secret| secret.len() > KEY_START * 2).and_then(|secret| secret.get(..KEY_START));
        text = hide_words(&text, start);
        text = redact_sensitive(&text).split(|part: char| part.is_whitespace() || part.is_control()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        match text.char_indices().nth(MAX_REASON) {
            Some((end, _)) => format!("{}…", text[..end].trim_end()),
            None => text,
        }
    }
}

enum Kind {
    Key,
    Busy,
    Long,
    Down,
    Other,
}

fn kind_of(status: Option<u16>, error: &Value, message: &str) -> Kind {
    let named = ["code", "status", "type"].map(|field| match &error[field] {
        Value::String(text) => text.to_ascii_lowercase(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    });
    let status = status.or_else(|| named.iter().find_map(|name| name.parse().ok()));
    let words = format!("{} {}", named.join(" "), message.to_ascii_lowercase());
    let says = |signs: &[&str]| signs.iter().any(|sign| words.contains(sign));
    match status {
        Some(401) => return Kind::Key,
        Some(429) => return Kind::Busy,
        Some(413) => return Kind::Long,
        Some(500..=599) => return Kind::Down,
        _ => {}
    }
    if status == Some(403) {
        return if says(&["region", "country", "territory", "your location", "地区", "国家"]) {
            Kind::Other
        } else if says(&["quota", "insufficient balance", "insufficient_balance", "account balance", "insufficient credit", "insufficient fund", "billing", "payment", "arrear", "overdue", "rate limit", "rate_limit", "too many requests", "余额", "额度", "欠费"]) {
            Kind::Busy
        } else if message.is_empty() || says(&["api key", "api_key", "apikey", "api-key", "authentication", "unauthorized", "credential", "invalid token", "密钥", "令牌"]) {
            Kind::Key
        } else {
            Kind::Other
        };
    }
    if says(&["context_length", "context length", "context window", "maximum context", "too many tokens", "prompt is too long", "input is too long", "string_above_max_length"]) {
        Kind::Long
    } else if says(&["invalid_api_key", "invalid api key", "incorrect api key", "api key not valid", "authentication_error"]) {
        Kind::Key
    } else if status.is_some_and(|status| (400..500).contains(&status)) {
        Kind::Other
    } else if says(&["rate_limit", "rate limit", "insufficient_quota", "too many requests"]) {
        Kind::Busy
    } else if says(&["overloaded", "server_error", "internal server error", "service unavailable"]) {
        Kind::Down
    } else {
        Kind::Other
    }
}

fn message_of(value: &Value) -> Option<&str> {
    let text = |value: &'_ Value| value.as_str().is_some_and(|text| !text.trim().is_empty());
    if text(value) {
        return value.as_str();
    }
    ["message", "msg", "detail", "error"].iter().map(|field| &value[*field]).chain([&value["detail"][0]["msg"]]).find(|found| text(found)).and_then(Value::as_str)
}

fn hide_words(text: &str, key_start: Option<&str>) -> String {
    let in_word = |letter: char| letter.is_ascii_graphic() && !matches!(letter, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';');
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let inside = in_word(first);
        let end = rest.find(|letter| in_word(letter) != inside).unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        rest = after;
        if !inside {
            shown.push_str(part);
        } else if part.contains("**") || part.contains("sk-") || key_start.is_some_and(|start| part.contains(start)) {
            shown.push_str("***");
        } else {
            let address = part.contains("://");
            let cut = part.find(|letter| letter == '?' || (address && letter == '#')).filter(|&at| address || part[at..].contains('='));
            shown.push_str(&part[..cut.unwrap_or(part.len())]);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SECRET: &str = "abcdef-0123456789-secret";
    const ENGINE: Service<'_> = Service { name: "Engine", secret: Some(SECRET) };

    fn code(status: u16, answer: Value) -> &'static str {
        ENGINE.explain(Some(status), &answer).code()
    }

    #[test]
    fn each_kind_of_refusal_has_its_own_code() {
        assert_eq!(code(401, Value::Null), "translation.keyRejected");
        assert_eq!(code(400, json!([{ "error": { "code": 400, "message": "API key not valid. Please pass a valid API key." } }])), "translation.keyRejected");
        assert_eq!(code(429, json!({ "error": { "code": "insufficient_quota" } })), "translation.rateLimited");
        assert_eq!(code(400, json!({ "error": { "code": "context_length_exceeded" } })), "translation.inputTooLong");
        assert_eq!(code(400, json!({ "error": "This model's maximum context length is 8192 tokens" })), "translation.inputTooLong");
        assert_eq!(code(413, Value::Null), "translation.inputTooLong");
        assert_eq!(code(503, json!("busy")), "translation.serviceDown");
        assert_eq!(code(404, json!({ "error": { "message": "no such model" } })), "translation.status");
    }

    #[test]
    fn a_403_goes_by_what_the_service_says() {
        let said = |message: &str| code(403, json!({ "error": { "message": message } }));
        assert_eq!(code(403, Value::Null), "translation.keyRejected");
        assert_eq!(said("Your API key has no access to this model"), "translation.keyRejected");
        assert_eq!(said("用户额度不足，剩余额度 0"), "translation.rateLimited");
        assert_eq!(said("Account in arrears, please top up"), "translation.rateLimited");
        assert_eq!(said("Country, region, or territory not supported"), "translation.refused");
        assert_eq!(said("The model is not open to you yet"), "translation.refused");
    }

    #[test]
    fn an_error_inside_a_successful_answer_counts_unless_it_is_empty() {
        let said = |answer: Value| ENGINE.said(&answer).map(|error| error.code());
        assert_eq!(said(json!({ "error": { "code": 429, "message": "slow down" } })), Some("translation.rateLimited"));
        assert_eq!(said(json!({ "error": { "type": "overloaded_error" } })), Some("translation.serviceDown"));
        assert_eq!(said(json!({ "error": "model not found" })), Some("translation.refused"));
        for empty in [json!({ "choices": [] }), json!({ "error": null }), json!({ "error": "" }), json!({ "error": {} }), json!({ "error": false })] {
            assert_eq!(said(empty), None);
        }
    }

    #[test]
    fn the_reason_is_short_and_carries_no_key_or_address_parameter() {
        assert_eq!(ENGINE.shown(&format!("bad key {SECRET}")), "bad key ***");
        assert_eq!(ENGINE.shown("密钥abcdef...cret无效，见 https://a.example/help?token=1#x 。"), "密钥***无效，见 https://a.example/help 。");
        assert_eq!(ENGINE.shown("key: ****cret, or sk-ab1 is\n wrong"), "key: [REDACTED], or *** is wrong");
        assert_eq!(ENGINE.shown("POST /v1/chat?key=zzz failed. Why?"), "POST /v1/chat failed. Why?");
        assert_eq!(ENGINE.shown(&"字".repeat(500)).chars().count(), MAX_REASON + 1);
    }

    #[test]
    fn a_connection_that_cannot_be_made_in_time_is_unreachable_not_slow() {
        struct NoAnswer;
        impl reqwest::dns::Resolve for NoAnswer {
            fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
                Box::pin(std::future::pending())
            }
        }
        let error = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let client = reqwest::Client::builder().no_proxy().dns_resolver(std::sync::Arc::new(NoAnswer)).connect_timeout(Duration::from_millis(50)).timeout(Duration::from_secs(5)).build().unwrap();
            client.get("http://engine.example/").send().await.unwrap_err()
        });
        assert_eq!(ENGINE.unsent(error).code(), "net.unreachable");
    }
}
