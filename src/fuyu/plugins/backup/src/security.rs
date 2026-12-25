use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::scrub::{holds_local, holds_secret, is_blank, is_local, key_words, looks_secret, scrub_secrets, take_local};

const MAX_SHOWN: usize = 160;
const MAX_WORD_LEN: usize = 300;
const MAX_HOST_TEXT: usize = 4000;

const ADDRESS_WORDS: [&str; 14] = [
    "url", "urls", "uri", "uris", "endpoint", "endpoints", "host", "hosts", "hostname", "server", "servers",
    "homeserver", "proxy", "port",
];
const HOST_WORDS: [&str; 13] = [
    "address", "addr", "domain", "origin", "gateway", "relay", "api", "base", "site", "ip", "smtp", "imap", "instance",
];
const NOT_HOST_WORDS: [&str; 18] = [
    "timeout", "version", "size", "count", "limit", "interval", "delay", "retry", "retries", "currency", "language",
    "locale", "color", "font", "format", "width", "height", "rate",
];
const IDENTITY_KEYS: [&str; 9] = ["id", "name", "key", "label", "title", "account", "user", "username", "alias"];
const FILE_ENDINGS: [&str; 76] = [
    "txt", "json", "yaml", "yml", "toml", "ini", "cfg", "conf", "log", "csv", "tsv", "xml", "html", "htm", "css",
    "scss", "js", "mjs", "cjs", "ts", "tsx", "jsx", "vue", "rb", "go", "java", "kt", "swift", "lua", "sql", "cpp",
    "cs", "php", "bat", "cmd", "exe", "dll", "dmg", "pkg", "msi", "gz", "tar", "rar", "png", "jpg", "jpeg", "gif",
    "webp", "svg", "ico", "bmp", "heic", "tiff", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub", "wav",
    "ogg", "opus", "flac", "aac", "caf", "aiff", "mkv", "avi", "webm", "ttf", "otf", "woff", "db", "sqlite",
];

const STRONG_WORDS: [&str; 14] = [
    "starttls", "tls", "ssl", "https", "insecure", "unsecure", "unencrypted", "selfsigned", "plaintext", "cleartext",
    "encryption", "encrypted", "encrypt", "unauthorized",
];
const CHECK_WORDS: [&str; 4] = ["secure", "security", "verification", "verify"];
const CERT_WORDS: [&str; 4] = ["certificates", "certificate", "certs", "cert"];
const PEER_WORDS: [&str; 14] = [
    "hostname", "host", "peer", "server", "connection", "smtp", "imap", "pop3", "mqtt", "ftp", "ldap", "proxy",
    "websocket", "identity",
];
const LINK_WORDS: [&str; 2] = ["mail", "api"];
const REFUSING_WORDS: [&str; 8] = ["reject", "block", "deny", "disallow", "no", "disable", "verify", "check"];
const SKIPPING_WORDS: [&str; 5] = ["skip", "ignore", "bypass", "disabled", "without"];
const PLAIN_WORDS: [&str; 2] = ["http", "plain"];
const LENIENT_WORDS: [&str; 3] = ["allow", "accept", "trust"];
const FILLER_WORDS: [&str; 8] = ["use", "enabled", "enable", "force", "is", "mode", "errors", "error"];
const SCHEME_KEYS: [&str; 3] = ["protocol", "scheme", "transport"];
const SECURE_SCHEMES: [&str; 12] = [
    "https", "wss", "smtps", "imaps", "pop3s", "ftps", "sftp", "mqtts", "ldaps", "tls", "ssl", "https:",
];
const PLAIN_SCHEMES: [&str; 11] = [
    "http", "ws", "smtp", "imap", "pop3", "ftp", "mqtt", "ldap", "tcp", "plain", "plaintext",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressMove {
    pub key: String,
    pub value: String,
    pub current: Option<String>,
    pub weaker: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigMergePlan {
    pub values: Map<String, Value>,
    pub held: Vec<String>,
    pub kept: Vec<String>,
    pub addresses: Vec<AddressMove>,
}

fn bad_sec_words() -> [&'static str; 9] {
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

fn doing_words() -> Vec<&'static str> {
    let mut out = Vec::with_capacity(23);
    out.extend(SKIPPING_WORDS);
    out.extend(REFUSING_WORDS);
    out.extend(["allow", "accept", "trust", "strict", "require", "validate", "validation", "unverified", "invalid"]);
    out.push(concat!("un", "safe"));
    out
}

pub fn has_percent_encoding(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at + 2 < bytes.len() {
        if bytes[at] == b'%' && bytes[at + 1].is_ascii_hexdigit() && bytes[at + 2].is_ascii_hexdigit() {
            return true;
        }
        at += 1;
    }
    false
}

fn has_scheme_prefix(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return false;
    };
    !rest.is_empty()
        && !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn is_ipv4(host: &str) -> bool {
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4 && parts.iter().all(|part| !part.is_empty() && part.parse::<u8>().is_ok())
}

fn is_ipv6(text: &str) -> bool {
    let inner = text.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(text);
    let inner = inner.split('%').next().unwrap_or(inner);
    inner.contains(':')
        && inner.bytes().any(|b| b.is_ascii_hexdigit())
        && inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        && (inner.contains("::") || inner.split(':').count() == 8)
}

fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let Some(last) = labels.last() else {
        return false;
    };
    if last.len() < 2 || last.len() > 24 {
        return false;
    }
    let lower = last.to_ascii_lowercase();
    if FILE_ENDINGS.contains(&lower.as_str()) {
        return false;
    }
    let last_ok = lower.starts_with("xn--") || lower == "i2p" || last.chars().all(|c| c.is_alphabetic());
    last_ok
        && labels
            .iter()
            .all(|label| !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'))
}

fn is_plain_host(text: &str) -> bool {
    let clean = text.trim_start_matches(['/', '\\']).trim_start_matches("*.");
    if clean.is_empty() || clean.len() > MAX_WORD_LEN {
        return false;
    }
    if is_ipv6(clean) {
        return true;
    }
    let before_path = clean.split(['/', '?', '#']).next().unwrap_or(clean);
    let (host, port) = if before_path.starts_with('[') {
        match before_path.split_once("]:") {
            Some((h, p)) => (&h[1..], Some(p)),
            None => (before_path.trim_matches(['[', ']']), None),
        }
    } else {
        match before_path.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (h, Some(p)),
            _ => (before_path, None),
        }
    };
    if let Some(p) = port
        && p.parse::<u16>().is_err()
    {
        return false;
    }
    let host = host.trim_end_matches('.');
    host.eq_ignore_ascii_case("localhost") || is_ipv4(host) || is_ipv6(host) || is_domain(host)
}

pub fn reads_like_host(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.len() > MAX_HOST_TEXT || has_percent_encoding(text) || text.contains('\t') || has_scheme_prefix(text) {
        return true;
    }
    let cleaned = text.replace(['\u{3002}', '\u{ff0e}', '\u{ff61}'], ".").replace(['"', '\'', '<', '>', '`'], "");
    cleaned.split([',', ';', '|', '(', ')', '\n', '\u{ff0c}', '\u{ff1b}', '\u{3001}', '\u{ff08}', '\u{ff09}']).any(|part| {
        part.split_whitespace().any(|w| {
            w.len() > MAX_WORD_LEN
                || has_scheme_prefix(w)
                || is_plain_host(w)
                || w.rsplit_once('@').is_some_and(|(_, after)| is_plain_host(after))
        })
    })
}

fn names_address(key: &str) -> bool {
    key_words(key)
        .iter()
        .any(|word| ADDRESS_WORDS.contains(&word.as_str()) || word.ends_with("url") || word.ends_with("uri"))
}

fn names_host_key(key: &str) -> bool {
    let words = key_words(key);
    let last_bad = words.last().is_some_and(|w| NOT_HOST_WORDS.contains(&w.as_str()));
    !last_bad && words.iter().any(|w| HOST_WORDS.contains(&w.as_str()))
}

fn is_address_value(name: &str, text: &str, beside_key: bool) -> bool {
    if names_address(name) || has_scheme_prefix(text) {
        return true;
    }
    if names_host_key(name) {
        return beside_key || is_plain_host(text);
    }
    beside_key && reads_like_host(text)
}

fn shown(text: &str) -> String {
    let count = text.chars().count();
    if count <= MAX_SHOWN {
        return text.to_owned();
    }
    let head: String = text.chars().take(MAX_SHOWN - 40).collect();
    let tail: String = text.chars().skip(count - 40).collect();
    format!("{head}\u{2026}{tail}")
}

fn security_words(name: &str) -> Vec<String> {
    let base = key_words(name);
    let mut out = Vec::new();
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

fn names_guard(words: &[String]) -> bool {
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
            || words.iter().all(|w| CHECK_WORDS.contains(&w.as_str()) || doing.contains(&w.as_str()) || FILLER_WORDS.contains(&w.as_str())))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SecSide {
    Guard,
    Reversed,
    Scheme,
}

fn sec_side(name: &str, inside: bool) -> Option<SecSide> {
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
        && words.iter().all(|w| PLAIN_WORDS.contains(&w.as_str()) || matches!(w.as_str(), "use" | "force" | "allow" | "accept"));
    let lenient = opens_trust_all || opens_plain || (has(&LENIENT_WORDS) && (has(&CERT_WORDS) || has(&["unauthorized", "http"])));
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

fn bare_scheme(text: &str) -> String {
    text.trim().to_ascii_lowercase().trim_end_matches('/').trim_end_matches(':').to_owned()
}

fn plain_sec_state(value: Option<&Value>) -> Option<String> {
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
            } else if matches!(low.as_str(), "false" | "off" | "no" | "none" | "0" | "disable" | "disabled" | "never" | "insecure")
                || PLAIN_SCHEMES.contains(&scheme.as_str())
            {
                Some("false".to_owned())
            } else {
                Some(low)
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if matches!(k.to_ascii_lowercase().as_str(), "enable" | "enabled" | "on" | "active") {
                    return plain_sec_state(Some(v));
                }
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

fn is_weaker_value(name: &str, next: Option<&Value>, current: Option<&Value>, inside: bool) -> bool {
    let Some(side) = sec_side(name, inside) else {
        let before_sec = current.and_then(Value::as_str).is_some_and(|s| SECURE_SCHEMES.contains(&bare_scheme(s).as_str()));
        let after_plain = next.and_then(Value::as_str).is_some_and(|s| PLAIN_SCHEMES.contains(&bare_scheme(s).as_str()));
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

fn shown_sec_val(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => shown(s),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => plain_sec_state(Some(other)).unwrap_or_default(),
    }
}

pub fn weakened_in(next: &Map<String, Value>, current: &Map<String, Value>) -> Vec<(String, AddressMove)> {
    fn walk_obj(
        after: &Map<String, Value>,
        before: &Map<String, Value>,
        prefix: &str,
        root_field: &str,
        inside: bool,
        out: &mut Vec<(String, AddressMove)>,
    ) {
        let mut keys: BTreeSet<&str> = BTreeSet::new();
        keys.extend(after.keys().map(String::as_str));
        keys.extend(before.keys().map(String::as_str));
        for key in keys {
            if looks_secret(key) {
                continue;
            }
            if inside && matches!(key.to_ascii_lowercase().as_str(), "enable" | "enabled" | "on" | "active") {
                continue;
            }
            let path = if prefix.is_empty() { key.to_owned() } else { format!("{prefix}.{key}") };
            let root = if root_field.is_empty() { key } else { root_field };
            let a = after.get(key);
            let b = before.get(key);
            if is_weaker_value(key, a, b, inside) {
                let current_val = b.filter(|v| !is_blank(v)).map(|v| shown_sec_val(Some(v)));
                out.push((
                    root.to_owned(),
                    AddressMove { key: path.clone(), value: shown_sec_val(a), current: current_val, weaker: true },
                ));
            }
            let next_inside = inside || matches!(sec_side(key, false), Some(SecSide::Guard | SecSide::Reversed));
            if let Some(Value::Object(ao)) = a {
                let empty = Map::new();
                let bo = b.and_then(Value::as_object).unwrap_or(&empty);
                walk_obj(ao, bo, &path, root, next_inside, out);
            }
        }
    }
    let mut out = Vec::new();
    walk_obj(next, current, "", "", false, &mut out);
    out
}

fn collect_addresses(value: &Value, name: &str, path: &str, beside_key: bool, out: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if looks_secret(k) {
                    continue;
                }
                let next_path = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                if beside_key && !path.is_empty() && reads_like_host(k) {
                    out.insert(format!("{path}:{k}"), k.clone());
                }
                collect_addresses(v, k, &next_path, beside_key, out);
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                collect_addresses(item, name, &format!("{path}[{idx}]"), beside_key, out);
            }
        }
        Value::String(text) if !text.is_empty() => {
            if is_address_value(name, text, beside_key) {
                out.insert(path.to_owned(), text.clone());
            }
        }
        Value::Number(num) => {
            let text = num.to_string();
            if is_address_value(name, &text, beside_key && names_host_key(name)) {
                out.insert(path.to_owned(), text);
            }
        }
        _ => {}
    }
}

fn identity_of(item: &Value) -> BTreeMap<String, Value> {
    let Some(map) = item.as_object() else {
        return BTreeMap::new();
    };
    IDENTITY_KEYS
        .iter()
        .filter_map(|key| map.get(*key).filter(|v| !is_blank(v)).map(|v| ((*key).to_owned(), v.clone())))
        .collect()
}

fn identities_match(a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>) -> bool {
    let mut shared = 0usize;
    for (k, av) in a {
        if let Some(bv) = b.get(k) {
            if av != bv {
                return false;
            }
            shared += 1;
        }
    }
    shared > 0
}

fn merge_value(wanted: &Value, current: Option<&Value>, path: &str, kept: &mut BTreeSet<String>) -> Value {
    let Some(current) = current else {
        return wanted.clone();
    };
    if matches!(current, Value::Array(_) if holds_secret(current) || holds_local(current)) {
        if let (Value::Array(want_items), Value::Array(cur_items)) = (wanted, current)
            && !holds_local(current)
        {
            let mut pairs: BTreeMap<usize, &Value> = BTreeMap::new();
            let mut all_paired = true;
            for cur in cur_items {
                if !holds_secret(cur) {
                    continue;
                }
                let cur_id = identity_of(cur);
                let mut cur_addr = BTreeMap::new();
                collect_addresses(cur, "", "", false, &mut cur_addr);
                let matches: Vec<usize> = want_items
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| {
                        let wid = identity_of(w);
                        let mut waddr = BTreeMap::new();
                        collect_addresses(w, "", "", false, &mut waddr);
                        identities_match(&wid, &cur_id) || (!cur_addr.is_empty() && cur_addr == waddr)
                    })
                    .map(|(i, _)| i)
                    .collect();
                if matches.len() == 1 && !pairs.contains_key(&matches[0]) {
                    pairs.insert(matches[0], cur);
                } else {
                    all_paired = false;
                    break;
                }
            }
            if all_paired {
                return Value::Array(
                    want_items
                        .iter()
                        .enumerate()
                        .map(|(i, item)| match pairs.get(&i) {
                            Some(cur) => merge_value(item, Some(cur), path, kept),
                            None => item.clone(),
                        })
                        .collect(),
                );
            }
        }
        kept.insert(path.to_owned());
        return current.clone();
    }
    match (wanted, current) {
        (Value::Object(wmap), Value::Object(cmap)) => {
            let mut next = Map::new();
            for (k, wv) in wmap {
                let cv = cmap.get(k);
                if looks_secret(k) {
                    if let Some(c) = cv.filter(|v| !is_blank(v)) {
                        next.insert(k.clone(), c.clone());
                    }
                } else if let Some(c) = cv.filter(|v| !is_blank(v) && is_local(k, v)) {
                    next.insert(k.clone(), c.clone());
                } else {
                    next.insert(k.clone(), merge_value(wv, cv, &format!("{path}.{k}"), kept));
                }
            }
            for (k, cv) in cmap {
                if !next.contains_key(k) && !is_blank(cv) && (looks_secret(k) || is_local(k, cv) || holds_secret(cv)) {
                    next.insert(k.clone(), cv.clone());
                }
            }
            Value::Object(next)
        }
        _ => wanted.clone(),
    }
}

pub fn plan_plugin_config(
    wanted: &Map<String, Value>,
    current: &Map<String, Value>,
    has_secrets: bool,
    move_addresses: bool,
) -> ConfigMergePlan {
    let mut cleaned_val = Value::Object(wanted.clone());
    scrub_secrets(&mut cleaned_val);
    let _local = take_local(&mut cleaned_val);
    let Value::Object(incoming) = cleaned_val else {
        return ConfigMergePlan::default();
    };
    let mut values = Map::new();
    let mut kept = BTreeSet::new();
    for (k, v) in &incoming {
        if let Some(cur) = current.get(k)
            && !is_blank(cur)
            && is_local(k, cur)
        {
            continue;
        }
        values.insert(k.clone(), merge_value(v, current.get(k), k, &mut kept));
    }
    let protect = has_secrets || holds_secret(&Value::Object(current.clone()));
    let mut addresses = Vec::new();
    let mut held_set = BTreeSet::new();
    let mut covered_keys = BTreeSet::new();
    if protect {
        for (root, mv) in weakened_in(&values, current) {
            covered_keys.insert(mv.key.clone());
            if !move_addresses {
                held_set.insert(root);
            }
            addresses.push(mv);
        }
    }
    let mut before_addrs = BTreeMap::new();
    let mut after_addrs = BTreeMap::new();
    for (k, v) in &values {
        if let Some(cur) = current.get(k) {
            collect_addresses(cur, k, k, protect, &mut before_addrs);
        }
        collect_addresses(v, k, k, protect, &mut after_addrs);
    }
    for (path, after_val) in &after_addrs {
        if covered_keys.contains(path) {
            continue;
        }
        let before_val = before_addrs.get(path);
        if before_val != Some(after_val) {
            let root = path.split(['.', '[', ':']).next().unwrap_or(path).to_owned();
            if protect && !move_addresses {
                held_set.insert(root);
            }
            addresses.push(AddressMove {
                key: path.clone(),
                value: shown(after_val),
                current: before_val.map(|s| shown(s)),
                weaker: false,
            });
        }
    }
    for (path, before_val) in &before_addrs {
        if !after_addrs.contains_key(path) && !covered_keys.contains(path) {
            let root = path.split(['.', '[', ':']).next().unwrap_or(path).to_owned();
            if protect && !move_addresses {
                held_set.insert(root);
            }
            addresses.push(AddressMove {
                key: path.clone(),
                value: String::new(),
                current: Some(shown(before_val)),
                weaker: false,
            });
        }
    }
    for field in &held_set {
        values.remove(field);
    }
    ConfigMergePlan {
        values,
        held: held_set.into_iter().collect(),
        kept: kept.into_iter().collect(),
        addresses,
    }
}
