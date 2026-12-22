use serde_json::{Map, Value};

use crate::sync::categories::{plugin_roster::syncable as roster_item, settings::scrub as scrub_secrets};

pub const ROSTER_KEY: &str = "fuyu-market-plugins";

pub const MACHINE_KEYS: [&str; 5] = ["fuyu-save-directory", "fuyu-desktop-widgets", "fuyu-qq-mail-settings", "fuyu-update-preferences", ROSTER_KEY];
const MAX_PLUGIN_NAME_LENGTH: usize = 214;

const MACHINE_FIELDS: [(&str, &[&str]); 3] = [
    (
        "fuyu-settings",
        &["islandMonitor", "customFontId", "lyricsFolder", "topEdgeLayoutVersion", "agentHooksAutoInstall", "agentHooksAutoUpdate"],
    ),
    ("fuyu-screenshot-settings", &["saveFolder", "version"]),
    ("fuyu-agent-push", &["server", "mutedHosts", "ccConnect"]),
];

const LOCAL_ONLY_BUILTIN_KEYS: [(&str, &[&str]); 4] = [
    ("cc-connect", &["path", "run"]),
    ("claude-usage", &["proxy", "askAnthropic"]),
    ("local-api", &["allowWrite", "allowNotify", "allowActivities", "toolsOff"]),
    ("ssh-tunnel", &["localProxy", "customPort"]),
];

const LOCAL_ONLY_WORDS: [&str; 18] = [
    "path", "paths", "command", "cmd", "exe", "executable", "program", "binary", "args", "script", "proxy", "url", "endpoint", "host", "server", "port", "dir", "folder",
];

fn key_words(key: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for ch in key.chars() {
        if matches!(ch, '_' | '-') || (ch.is_ascii_uppercase() && !current.is_empty()) {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            if matches!(ch, '_' | '-') {
                continue;
            }
        }
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

pub fn is_local_only_builtin_key(id: &str, key: &str) -> bool {
    LOCAL_ONLY_BUILTIN_KEYS.iter().any(|(plugin, keys)| *plugin == id && keys.contains(&key)) || key_words(key).iter().any(|word| LOCAL_ONLY_WORDS.contains(&word.as_str()))
}

fn machine_fields(key: &str) -> &'static [&'static str] {
    MACHINE_FIELDS.iter().find(|(name, _)| *name == key).map_or(&[], |(_, fields)| fields)
}

pub fn decode_setting(raw: &str) -> Value {
    match serde_json::from_str::<Value>(raw) {
        Ok(value @ (Value::Object(_) | Value::Array(_))) => value,
        _ => Value::String(raw.to_string()),
    }
}

fn clean_setting(key: &str, mut value: Value, left_out: &mut Vec<String>) -> Value {
    if let Value::Object(fields) = &mut value {
        for field in machine_fields(key) {
            if fields.remove(*field).is_some() {
                left_out.push(format!("{key}.{field}"));
            }
        }
    }
    scrub_secrets(&mut value);
    value
}

pub fn clean_settings(settings: Map<String, Value>, left_out: &mut Vec<String>) -> Map<String, Value> {
    let mut kept = Map::new();
    for (key, value) in settings {
        if !key.starts_with("fuyu-") {
            continue;
        }
        if MACHINE_KEYS.contains(&key.as_str()) {
            if key != ROSTER_KEY {
                left_out.push(key);
            }
            continue;
        }
        if matches!(value, Value::Null | Value::Bool(_) | Value::Number(_)) {
            continue;
        }
        let cleaned = clean_setting(&key, value, left_out);
        kept.insert(key, cleaned);
    }
    kept
}

fn is_valid_package_part(part: &str) -> bool {
    let mut chars = part.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    if part == "." || part == ".." || part.contains("..") {
        return false;
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '.' | '_' | '~' | '-'))
}

fn package_name(raw_scope: &str, name: &str) -> Option<String> {
    let scope = raw_scope.strip_prefix('@').unwrap_or(raw_scope);
    if !is_valid_package_part(scope) || !is_valid_package_part(name) {
        return None;
    }
    let normalized = format!("@{scope}/{name}");
    (normalized.len() <= MAX_PLUGIN_NAME_LENGTH).then_some(normalized)
}

pub fn is_plugin_id(id: &str) -> bool {
    id.strip_prefix('@')
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(scope, name)| package_name(scope, name))
        .is_some_and(|normalized| normalized == id)
}

pub fn clean_plugin(item: &Value) -> Option<Value> {
    let id = item.get("id").and_then(Value::as_str)?;
    if !is_plugin_id(id) {
        return None;
    }
    let mut next = roster_item(item);
    let fields = next.as_object_mut()?;
    if let Some(version) = item.get("version").and_then(Value::as_str).filter(|version| is_version_range(version)) {
        fields.insert("version".into(), Value::String(version.to_string()));
    }
    if let Some(storage) = item.get("storage").filter(|storage| storage.is_object()) {
        let mut storage = storage.clone();
        scrub_secrets(&mut storage);
        fields.insert("storage".into(), storage);
    }
    Some(next)
}

pub fn is_version_range(text: &str) -> bool {
    let core = text.strip_prefix(['^', '~']).unwrap_or(text);
    let numeric = |part: &str| !part.is_empty() && part.len() <= 9 && part.chars().all(|ch| ch.is_ascii_digit());
    let mut parts = core.splitn(3, '.');
    let (Some(major), Some(minor), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let patch = rest.split(['-', '+']).next().unwrap_or(rest);
    numeric(major) && numeric(minor) && numeric(patch) && rest.len() <= 64 && rest.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+'))
}

pub fn caret(version: &str) -> Option<String> {
    let range = format!("^{}", version.trim());
    is_version_range(&range).then_some(range)
}

pub fn is_shortcut_map(value: &Value) -> bool {
    value.as_object().is_some_and(|plugins| {
        plugins.iter().all(|(id, commands)| {
            (is_plugin_id(id) || super::format::is_builtin_id(id)) && commands.as_object().is_some_and(|commands| commands.values().all(|key| key.is_string() || key.is_null()))
        })
    })
}
