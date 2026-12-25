use serde_json::{Map, Value};

pub const MAX_LISTED_LOCAL: usize = 32;
const MAX_KEY_NAME_CHARS: usize = 128;

pub use crate::security::{
    AddressMove, ConfigMergePlan, address_moves, has_percent_encoding, plan_plugin_config, reads_like_host, weakened_in,
};

pub const SECRET_WORDS: [&str; 13] = [
    "password",
    "passwd",
    "token",
    "secret",
    "authcode",
    "apikey",
    "credential",
    "cookie",
    "authorization",
    "bearer",
    "webhook",
    "privatekey",
    "accesskey",
];

const LOCAL_WORDS: [&str; 27] = [
    "path",
    "paths",
    "pathname",
    "dir",
    "dirs",
    "directory",
    "directories",
    "folder",
    "folders",
    "cwd",
    "command",
    "commands",
    "cmd",
    "commandline",
    "cmdline",
    "exe",
    "exec",
    "executable",
    "executables",
    "program",
    "binary",
    "binaries",
    "args",
    "argv",
    "arguments",
    "script",
    "scripts",
];
const LOCAL_ENDINGS: [&str; 5] = ["path", "paths", "dir", "folder", "exe"];
const LOCAL_ROOTS: [&str; 13] = [
    "~/",
    "/Users/",
    "/home/",
    "/Applications/",
    "/Volumes/",
    "/Library/",
    "/opt/",
    "/usr/",
    "/bin/",
    "/tmp/",
    "/private/",
    "/var/",
    "/etc/",
];

const BUILTIN_LOCAL_KEYS: [(&str, &[&str]); 4] = [
    ("cc-connect", &["path", "run"]),
    ("claude-usage", &["proxy", "askAnthropic", "workbuddyBalance"]),
    ("local-api", &["allowWrite", "allowNotify", "allowActivities", "toolsOff", "toolsOn"]),
    ("ssh-tunnel", &["localProxy", "customPort"]),
];

const BUILTIN_LOCAL_WORDS: [&str; 18] = [
    "path",
    "paths",
    "command",
    "cmd",
    "exe",
    "executable",
    "program",
    "binary",
    "args",
    "script",
    "proxy",
    "url",
    "endpoint",
    "host",
    "server",
    "port",
    "dir",
    "folder",
];

pub fn key_words(key: &str) -> Vec<String> {
    let chars: Vec<char> = key.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (at, ch) in chars.iter().enumerate() {
        let separator = !ch.is_alphanumeric();
        let previous_upper = at > 0 && chars[at - 1].is_ascii_uppercase();
        let next_lower = chars.get(at + 1).is_some_and(char::is_ascii_lowercase);
        let starts_word = ch.is_ascii_uppercase() && (!previous_upper || next_lower);
        if (separator || starts_word) && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        if !separator {
            current.push(ch.to_ascii_lowercase());
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

pub fn looks_secret(field: &str) -> bool {
    let mut plain = Vec::with_capacity(field.len());
    for byte in field.bytes() {
        if byte != b'-' && byte != b'_' {
            plain.push(byte.to_ascii_lowercase());
        }
    }
    SECRET_WORDS.iter().any(|word| plain.windows(word.len()).any(|win| win == word.as_bytes()))
}

pub fn scrub_secrets(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.retain(|field, _| !looks_secret(field));
            object.values_mut().for_each(scrub_secrets);
        }
        Value::Array(items) => items.iter_mut().for_each(scrub_secrets),
        _ => {}
    }
}

pub fn without_secrets(value: &Value) -> Value {
    let mut copy = value.clone();
    scrub_secrets(&mut copy);
    copy
}

pub fn shared_only(value: &Value) -> Value {
    let mut cleaned = without_secrets(value);
    if cleaned.is_object() {
        let _ = take_local(&mut cleaned);
    } else {
        let mut wrapped = serde_json::json!({ "v": cleaned });
        let _ = take_local(&mut wrapped);
        cleaned = wrapped.get("v").cloned().unwrap_or(Value::Null);
    }
    cleaned
}

pub fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

pub fn is_local_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive =
        bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/');
    drive
        || text.starts_with("\\\\")
        || text.get(..7).is_some_and(|head| head.eq_ignore_ascii_case("file://"))
        || LOCAL_ROOTS.iter().any(|root| text.starts_with(root))
}

fn names_local(key: &str) -> bool {
    let words = key_words(key);
    words
        .iter()
        .any(|word| LOCAL_WORDS.contains(&word.as_str()) || LOCAL_ENDINGS.iter().any(|ending| word.ends_with(ending)))
        || words.last().is_some_and(|word| word == "file" || word == "files")
}

fn object_has_local(fields: &Map<String, Value>) -> bool {
    fields.iter().any(|(key, inner)| is_local(key, inner) || inner.as_object().is_some_and(object_has_local))
}

pub fn holds_local(value: &Value) -> bool {
    match value {
        Value::String(text) => is_local_path(text),
        Value::Array(items) => {
            items.iter().any(|item| holds_local(item) || item.as_object().is_some_and(object_has_local))
        }
        _ => false,
    }
}

pub fn has_keepable(value: &Value) -> bool {
    holds_secret(value) || holds_local(value) || value.as_object().is_some_and(object_has_local)
}

pub fn is_local(key: &str, value: &Value) -> bool {
    !matches!(value, Value::Bool(_) | Value::Number(_)) && (names_local(key) || holds_local(value))
}

pub fn is_local_only_builtin_key(id: &str, key: &str) -> bool {
    BUILTIN_LOCAL_KEYS.iter().any(|(plugin, keys)| *plugin == id && keys.contains(&key))
        || key_words(key).iter().any(|word| BUILTIN_LOCAL_WORDS.contains(&word.as_str()))
}

fn take_from(fields: &mut Map<String, Value>, prefix: &str, declared: &[String], taken: &mut Vec<String>) {
    fields.retain(|key, value| {
        let name = format!("{prefix}{key}");
        let is_declared = prefix.is_empty() && declared.iter().any(|d| d == key);
        if is_local(key, value) || is_declared {
            if !is_blank(value) {
                taken.push(name);
            }
            return false;
        }
        if let Value::Object(inner) = value {
            let had_fields = !inner.is_empty();
            take_from(inner, &format!("{name}."), declared, taken);
            return !(had_fields && inner.is_empty());
        }
        true
    });
}

pub fn take_local(config: &mut Value) -> Vec<String> {
    take_local_with(config, &[])
}

pub fn take_local_with(config: &mut Value, declared: &[String]) -> Vec<String> {
    let mut taken = Vec::new();
    if let Value::Object(fields) = config {
        take_from(fields, "", declared, &mut taken);
    }
    taken
}

pub fn listed_keys(raw: Option<&Value>, taken: Vec<String>) -> Vec<String> {
    let stated = raw.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned);
    let mut names: Vec<String> =
        stated.chain(taken).filter(|name| !name.is_empty() && name.chars().count() <= MAX_KEY_NAME_CHARS).collect();
    names.sort();
    names.dedup();
    names.truncate(MAX_LISTED_LOCAL);
    names
}

pub fn holds_secret(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(holds_secret),
        Value::Object(map) => map.iter().any(|(k, v)| (looks_secret(k) && !is_blank(v)) || holds_secret(v)),
        _ => false,
    }
}
