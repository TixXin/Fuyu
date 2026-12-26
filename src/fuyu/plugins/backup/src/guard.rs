use serde_json::Value;

use crate::address::*;
use crate::scrub::{is_blank, key_words, looks_secret};
use crate::security::*;

pub(crate) fn bad_sec_words() -> [&'static str; 9] {
    [
        "insecure",
        "unsecure",
        "unencrypted",
        "selfsigned",
        "plaintext",
        "cleartext",
        concat!("un", "safe"),
        "unverified",
        "invalid",
    ]
}

pub(crate) fn doing_words() -> Vec<&'static str> {
    let mut out = Vec::with_capacity(23);
    out.extend(SKIPPING_WORDS);
    out.extend(REFUSING_WORDS);
    out.extend(["allow", "accept", "trust", "strict", "require", "validate", "validation", "unverified", "invalid"]);
    out.push(concat!("un", "safe"));
    out
}

pub(crate) fn compound_vocab() -> Vec<&'static str> {
    let mut v = Vec::with_capacity(80);
    v.extend(STRONG_WORDS);
    v.extend(CHECK_WORDS);
    v.extend(CERT_WORDS);
    v.extend(PEER_WORDS);
    v.extend(LINK_WORDS);
    v.extend(doing_words());
    v.extend(FILLER_WORDS);
    v.extend(PLAIN_WORDS);
    v.push("all");
    v
}

pub(crate) fn split_compound(word: &str, vocab: &[&str]) -> Option<Vec<String>> {
    if !word.is_ascii() || word.len() > 64 || vocab.contains(&word) {
        return None;
    }
    fn step(word: &str, pos: usize, vocab: &[&str], failed: &mut [bool], out: &mut Vec<String>) -> bool {
        if pos == word.len() {
            return out.len() >= 2;
        }
        if failed[pos] {
            return false;
        }
        let rest = &word[pos..];
        for token in vocab {
            if rest.starts_with(token) {
                out.push((*token).to_owned());
                if step(word, pos + token.len(), vocab, failed, out) {
                    return true;
                }
                out.pop();
            }
        }
        failed[pos] = true;
        false
    }
    let mut failed = vec![false; word.len() + 1];
    let mut out = Vec::new();
    step(word, 0, vocab, &mut failed, &mut out).then_some(out)
}

pub(crate) fn security_words(name: &str) -> Vec<String> {
    let vocab = compound_vocab();
    let base: Vec<String> =
        key_words(name).into_iter().flat_map(|w| split_compound(&w, &vocab).unwrap_or_else(|| vec![w])).collect();
    let mut out = Vec::with_capacity(base.len() + 2);
    for (idx, word) in base.iter().enumerate() {
        out.push(word.clone());
        if let Some(next) = base.get(idx + 1) {
            match (word.as_str(), next.as_str()) {
                ("self", "signed") => out.push("selfsigned".into()),
                ("web", "socket") => out.push("websocket".into()),
                ("plain", "text") => out.push("plaintext".into()),
                ("clear", "text") => out.push("cleartext".into()),
                ("check" | "match", "hostname") => out.push("verify".into()),
                _ => {}
            }
        }
    }
    out
}

pub(crate) fn names_guard(words: &[String]) -> bool {
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    let doing = doing_words();
    if has(&STRONG_WORDS) {
        return true;
    }
    if has(&CERT_WORDS) {
        return has(&CHECK_WORDS) || has(&doing);
    }
    if has(&["identity"]) && has(&["check", "validate"]) {
        return true;
    }
    if has(&LINK_WORDS) && has(&["secure", "security"]) {
        return true;
    }
    has(&CHECK_WORDS)
        && (has(&PEER_WORDS)
            || words.iter().all(|w| {
                CHECK_WORDS.contains(&w.as_str()) || doing.contains(&w.as_str()) || FILLER_WORDS.contains(&w.as_str())
            }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SecSide {
    Guard,
    Reversed,
    Scheme,
}

pub(crate) fn sec_side(name: &str, inside: bool) -> Option<SecSide> {
    let words = security_words(name);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    let bad = bad_sec_words();
    let opens_trust_all = words.iter().any(|w| w == "trust")
        && words.iter().any(|w| w == "all")
        && words.iter().all(|w| {
            PEER_WORDS.contains(&w.as_str())
                || CERT_WORDS.contains(&w.as_str())
                || matches!(w.as_str(), "hosts" | "servers" | "trust" | "all")
        });
    let opens_plain = words.len() > 1
        && has(&PLAIN_WORDS)
        && words.iter().any(|w| !PLAIN_WORDS.contains(&w.as_str()))
        && words
            .iter()
            .all(|w| PLAIN_WORDS.contains(&w.as_str()) || matches!(w.as_str(), "use" | "force" | "allow" | "accept"));
    let lenient =
        opens_trust_all || opens_plain || (has(&LENIENT_WORDS) && (has(&CERT_WORDS) || has(&["unauthorized", "http"])));
    if !inside && !lenient && !names_guard(&words) {
        return has(&SCHEME_KEYS).then_some(SecSide::Scheme);
    }
    let bad_idx = words.iter().position(|w| bad.contains(&w.as_str())).unwrap_or(0);
    let refusing_count = words[..bad_idx].iter().filter(|w| REFUSING_WORDS.contains(&w.as_str())).count();
    if refusing_count % 2 == 1 && !has(&SKIPPING_WORDS) {
        return Some(SecSide::Guard);
    }
    let is_reversed = lenient || has(&bad) || has(&SKIPPING_WORDS) || has(&["disable", "no"]);
    Some(if is_reversed { SecSide::Reversed } else { SecSide::Guard })
}

pub(crate) fn bare_scheme(text: &str) -> String {
    let low = text.trim().to_ascii_lowercase();
    let stripped = low.strip_suffix("://").or_else(|| low.strip_suffix(':')).unwrap_or(&low);
    stripped.to_owned()
}

pub(crate) fn is_switch_key(key: &str) -> bool {
    matches!(key.to_ascii_lowercase().as_str(), "enable" | "enabled" | "on" | "active")
}

pub(crate) fn plain_sec_state(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if is_blank(value) {
        return None;
    }
    match value {
        Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_owned()),
        Value::Number(n) => Some(if n.as_i64() == Some(0) { "false" } else { "true" }.to_owned()),
        Value::String(s) => {
            let low = s.trim().to_ascii_lowercase();
            let scheme = bare_scheme(&low);
            if matches!(low.as_str(), "true" | "on" | "yes" | "1") || SECURE_SCHEMES.contains(&scheme.as_str()) {
                Some("true".to_owned())
            } else if matches!(
                low.as_str(),
                "false" | "off" | "no" | "none" | "0" | "disable" | "disabled" | "never" | "insecure"
            ) || PLAIN_SCHEMES.contains(&scheme.as_str())
            {
                Some("false".to_owned())
            } else {
                Some(low)
            }
        }
        Value::Object(map) => {
            if let Some((_, v)) = map.iter().find(|(k, _)| is_switch_key(k)) {
                return if v.is_object() { Some("true".to_owned()) } else { plain_sec_state(Some(v)) };
            }
            Some("true".to_owned())
        }
        Value::Array(items) => Some(if items.iter().any(Value::is_object) {
            "true".to_owned()
        } else {
            Value::Array(items.clone()).to_string()
        }),
        Value::Null => None,
    }
}

pub(crate) fn is_weaker_value(name: &str, next: Option<&Value>, current: Option<&Value>, inside: bool) -> bool {
    let Some(side) = sec_side(name, inside) else {
        let before_sec =
            current.and_then(Value::as_str).is_some_and(|s| SECURE_SCHEMES.contains(&bare_scheme(s).as_str()));
        let after_plain =
            next.and_then(Value::as_str).is_some_and(|s| PLAIN_SCHEMES.contains(&bare_scheme(s).as_str()));
        return before_sec && after_plain;
    };
    let read = |val: Option<&Value>| -> Option<String> {
        let state = plain_sec_state(val)?;
        if side == SecSide::Reversed {
            match state.as_str() {
                "true" => Some("false".to_owned()),
                "false" => Some("true".to_owned()),
                _ => Some(state),
            }
        } else {
            Some(state)
        }
    };
    let after = read(next);
    let before = read(current);
    after != before
        && after.as_deref() != Some("true")
        && before.as_deref() != Some("false")
        && (side != SecSide::Scheme || before.as_deref() == Some("true") || after.as_deref() == Some("false"))
}

pub(crate) fn mentions_security(value: Option<&Value>) -> bool {
    let Some(val) = value else {
        return false;
    };
    match val {
        Value::Array(items) => items.iter().any(|i| mentions_security(Some(i))),
        Value::Object(map) => {
            map.iter().any(|(k, v)| mentions_security(Some(v)) || (!looks_secret(k) && sec_side(k, false).is_some()))
        }
        Value::String(s) => SECURE_SCHEMES.contains(&bare_scheme(s).as_str()),
        _ => false,
    }
}

pub(crate) fn shown_sec_val(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => shown(s),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => plain_sec_val_obj(other),
    }
}

pub(crate) fn plain_sec_val_obj(value: &Value) -> String {
    plain_sec_state(Some(value)).unwrap_or_default()
}
