use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use base64::engine::DecodePaddingMode;
use base64::{Engine, alphabet};
use serde_json::Value;

use crate::clock::{date_time_text, read_date};
use crate::json::{Json, parse};
use crate::regex::{Fault, Regex};

pub const MOST_OUTPUT: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepError {
    pub code: String,
    pub detail: String,
}

impl StepError {
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        Self { code: code.into(), detail: detail.into() }
    }
}

impl From<Fault> for StepError {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Pattern(why) => Self::new("bad-input", why),
            Fault::TooSlow => Self::new("timeout", "the pattern took too long"),
        }
    }
}

pub fn js_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

pub fn js_trim(text: &str) -> &str {
    text.trim_matches(js_space)
}

pub fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let pair = bytes.get(at + 1..at + 3)?;
            if !pair.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            out.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn decode_base64(text: &str) -> Result<String, StepError> {
    let not = || StepError::new("bad-input", "not Base64");
    let clean: String = text.chars().filter(|c| !js_space(*c)).map(|c| if c == '-' { '+' } else if c == '_' { '/' } else { c }).collect();
    let body = clean.trim_end_matches('=');
    let padding = clean.len() - body.len();
    if padding > 2 || !body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/') || body.len() % 4 == 1 {
        return Err(not());
    }
    let config = GeneralPurposeConfig::new().with_decode_allow_trailing_bits(true).with_decode_padding_mode(DecodePaddingMode::Indifferent);
    let bytes = GeneralPurpose::new(&alphabet::STANDARD, config).decode(body).map_err(|_| not())?;
    String::from_utf8(bytes).map_err(|_| StepError::new("bad-input", "the Base64 is not UTF-8 text"))
}

fn plain_number(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match body.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (body, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && fraction.is_none_or(digits)
}

fn timestamp_to_date(text: &str, unit: &str, offset_min: i32) -> Result<String, StepError> {
    let trimmed = js_trim(text);
    if !plain_number(trimmed) {
        return Err(StepError::new("bad-input", "not a timestamp"));
    }
    let number: f64 = trimmed.parse().map_err(|_| StepError::new("bad-input", "not a timestamp"))?;
    let ms = if unit == "ms" || (unit != "s" && number.abs() >= 1e11) { number } else { number * 1000.0 };
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return Err(StepError::new("bad-input", "the timestamp is out of range"));
    }
    Ok(date_time_text(ms.trunc() as i64, offset_min))
}

fn date_to_timestamp(text: &str, unit: &str, offset_min: i32) -> Result<String, StepError> {
    let ms = read_date(js_trim(text), offset_min).ok_or_else(|| StepError::new("bad-input", "not a date"))?;
    Ok(if unit == "ms" { ms } else { ms.div_euclid(1000) }.to_string())
}

pub fn read_json(text: &str) -> Result<Json, StepError> {
    parse(text).map_err(|error| StepError::new("bad-input", format!("not JSON: {error}")))
}

pub fn pick(value: &Json, path: &str) -> Result<Json, StepError> {
    value.at(path).cloned().map_err(|why| StepError::new("not-found", why))
}

pub fn transform(step: &Value, text: &str, replacement: &str, offset_min: i32) -> Result<String, StepError> {
    let field = |key: &str| step.get(key).and_then(Value::as_str).unwrap_or_default();
    let regex = || Regex::new(field("pattern"), step.get("ignoreCase").and_then(Value::as_bool) == Some(true));
    let out = match field("op") {
        "trim" => js_trim(text).to_owned(),
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "template" => text.to_owned(),
        "url-encode" => encode_component(text),
        "url-decode" => decode_component(&text.replace('+', " ")).ok_or_else(|| StepError::new("bad-input", "not URL-encoded text"))?,
        "base64-encode" => STANDARD.encode(text),
        "base64-decode" => decode_base64(text)?,
        "json-format" => read_json(text)?.stringify(2),
        "json-get" => pick(&read_json(text)?, field("path"))?.text(),
        "replace" => regex()?.replace_all(text, replacement, MOST_OUTPUT)?.ok_or_else(too_large)?,
        "extract" => {
            let group = step.get("group").and_then(Value::as_u64).unwrap_or(0);
            let found = regex()?.group(text, usize::try_from(group).unwrap_or(0))?;
            found.ok_or_else(|| StepError::new("no-match", "the pattern found nothing"))?
        }
        "timestamp-to-date" => timestamp_to_date(text, field("unit"), offset_min)?,
        "date-to-timestamp" => date_to_timestamp(text, field("unit"), offset_min)?,
        other => return Err(StepError::new("bad-input", format!("unknown transform {other}"))),
    };
    if out.len() > MOST_OUTPUT {
        return Err(too_large());
    }
    Ok(out)
}

pub fn too_large() -> StepError {
    StepError::new("too-large", format!("the output is longer than {MOST_OUTPUT} bytes"))
}

fn digits(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

fn is_number(text: &str) -> bool {
    let mut rest = text.strip_prefix(['-', '+']).unwrap_or(text);
    let first = digits(rest);
    if first == 0 {
        return false;
    }
    rest = &rest[first..];
    if first <= 3 {
        while let Some(group) = rest.strip_prefix(',') {
            if digits(group) != 3 {
                return false;
            }
            rest = &group[3..];
        }
    }
    if let Some(fraction) = rest.strip_prefix('.') {
        let count = digits(fraction);
        if count == 0 {
            return false;
        }
        rest = &fraction[count..];
    }
    if let Some(power) = rest.strip_prefix(['e', 'E']) {
        let power = power.strip_prefix(['-', '+']).unwrap_or(power);
        return !power.is_empty() && digits(power) == power.len();
    }
    rest.is_empty()
}

fn is_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["http://", "https://", "www."].iter().any(|head| lower.strip_prefix(head).is_some_and(|rest| !rest.is_empty() && !rest.chars().any(js_space)))
}

fn is_email(text: &str) -> bool {
    let Some((name, domain)) = text.split_once('@') else { return false };
    let clean = |part: &str| !part.is_empty() && !part.contains('@') && !part.chars().any(js_space);
    clean(name) && clean(domain) && domain.char_indices().any(|(at, c)| c == '.' && at > 0 && at + 1 < domain.len())
}

fn is_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    let share = text.strip_prefix(r"\\").and_then(|rest| rest.chars().next()).is_some_and(|c| c != '\\' && !js_space(c));
    let home = text.starts_with("~/") || text.starts_with(r"~\");
    (drive || share || text.starts_with('/') || home) && !text.contains(['\r', '\n'])
}

pub fn matches_kind(kind: &str, text: &str) -> bool {
    let trimmed = js_trim(text);
    match kind {
        "json" => matches!(parse(trimmed), Ok(Json::Arr(_) | Json::Obj(_))),
        "path" => is_path(trimmed),
        "url" => is_url(trimmed),
        "email" => is_email(trimmed),
        "number" => is_number(trimmed),
        "timestamp" => matches!(trimmed.len(), 10 | 13) && trimmed.bytes().all(|b| b.is_ascii_digit()),
        _ => false,
    }
}

pub fn regex_matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern, false).and_then(|regex| regex.test(text)) == Ok(true)
}

pub fn input_matches(accepts: &Value, text: &str) -> bool {
    if !matches!(accepts.get("input").and_then(Value::as_str), Some("text" | "url")) {
        return false;
    }
    let length = text.chars().count() as u64;
    let least = accepts.get("minLength").and_then(Value::as_u64).unwrap_or(1);
    let most = accepts.get("maxLength").and_then(Value::as_u64);
    if length < least || most.is_some_and(|most| length > most) {
        return false;
    }
    match accepts.get("match") {
        None => true,
        Some(Value::String(kind)) => matches_kind(kind, text),
        Some(found) => found.get("regex").and_then(Value::as_str).is_some_and(|pattern| regex_matches(pattern, text)),
    }
}
