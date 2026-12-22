use serde_json::{Map, Value};

use super::rules::{clean_plugin, clean_settings, is_local_only_builtin_key, is_shortcut_map};
use crate::sync::categories::settings::scrub as scrub_secrets;
use fuyu_base::user_error::UserError;

pub const FORMAT: &str = "fuyu-profile";
pub const VERSION: u64 = 1;
pub const MAX_BYTES: usize = 1024 * 1024;
const MAX_LISTED: usize = 500;

pub struct Parts {
    pub exported_at: String,
    pub app: String,
    pub platform: String,
    pub plugins: Vec<Value>,
    pub builtins: Map<String, Value>,
    pub settings: Map<String, Value>,
    pub shortcuts: Option<Value>,
    pub machine_specific: Vec<String>,
}

pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn is_builtin_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

fn sorted(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let mut entries: Vec<(String, Value)> = fields.into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            Value::Object(entries.into_iter().map(|(key, value)| (key, sorted(value))).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn plugin_order(plugins: &mut Vec<Value>) {
    plugins.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    plugins.dedup_by(|a, b| a["id"] == b["id"]);
}

pub fn assemble(parts: Parts) -> Value {
    let Parts { exported_at, app, platform, mut plugins, builtins, settings, shortcuts, mut machine_specific } = parts;
    plugin_order(&mut plugins);
    machine_specific.sort();
    machine_specific.dedup();
    let mut profile = Map::new();
    profile.insert("format".into(), FORMAT.into());
    profile.insert("version".into(), VERSION.into());
    profile.insert("exportedAt".into(), exported_at.into());
    profile.insert("from".into(), serde_json::json!({ "app": app, "platform": platform }));
    profile.insert("plugins".into(), Value::Array(plugins));
    profile.insert("builtins".into(), Value::Object(builtins));
    profile.insert("settings".into(), Value::Object(settings));
    if let Some(shortcuts) = shortcuts {
        profile.insert("shortcuts".into(), serde_json::json!({ "plugins": shortcuts }));
    }
    profile.insert("machineSpecific".into(), machine_specific.into_iter().map(Value::String).collect());
    sorted(Value::Object(profile))
}

pub fn render(profile: &Value) -> Result<String, UserError> {
    serde_json::to_string_pretty(profile)
        .map(|text| format!("{text}\n"))
        .map_err(|error| UserError::new("internal", "Could not write the profile.").detail(error))
}

fn is_config_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

fn clean_builtin(id: &str, entry: &Value, left_out: &mut Vec<String>) -> Option<Value> {
    let fields = entry.as_object()?;
    let mut next = Map::new();
    next.insert("enabled".into(), Value::Bool(fields.get("enabled").and_then(Value::as_bool)?));
    if let Some(config) = fields.get("config").and_then(Value::as_object) {
        let mut kept = Map::new();
        for (key, value) in config {
            if !is_config_key(key) || !matches!(value, Value::Bool(_) | Value::Number(_) | Value::String(_)) {
                continue;
            }
            if is_local_only_builtin_key(id, key) {
                left_out.push(format!("builtins.{id}.{key}"));
                continue;
            }
            kept.insert(key.clone(), value.clone());
        }
        let mut config = Value::Object(kept);
        scrub_secrets(&mut config);
        if config.as_object().is_some_and(|config| !config.is_empty()) {
            next.insert("config".into(), config);
        }
    }
    Some(Value::Object(next))
}

pub fn builtin_entry(id: &str, enabled: bool, config: &Map<String, Value>, left_out: &mut Vec<String>) -> Option<Value> {
    clean_builtin(id, &serde_json::json!({ "enabled": enabled, "config": config }), left_out)
}

pub fn parse(text: &str) -> Result<Value, UserError> {
    if text.len() > MAX_BYTES {
        return Err(UserError::new("profile.tooLarge", "The profile is larger than 1 MB."));
    }
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| UserError::new("profile.notJson", "The profile is not valid JSON.").detail(error))?;
    let Value::Object(raw) = value else {
        return Err(UserError::new("profile.notProfile", "This file is not a Fuyu profile."));
    };
    if raw.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(UserError::new("profile.notProfile", "This file is not a Fuyu profile."));
    }
    let version = raw.get("version").and_then(Value::as_u64).filter(|version| *version > 0).ok_or_else(|| UserError::new("profile.notProfile", "This file is not a Fuyu profile."))?;
    if version > VERSION {
        return Err(UserError::new("profile.newerVersion", "This profile was made by a newer Fuyu. Update Fuyu first.").arg("version", version.to_string()));
    }
    let mut left_out: Vec<String> = raw
        .get("machineSpecific")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).take(MAX_LISTED).map(str::to_owned).collect())
        .unwrap_or_default();
    let plugins = raw.get("plugins").and_then(Value::as_array).map(|items| items.iter().take(MAX_LISTED).filter_map(|item| clean_plugin(item, &mut left_out)).collect()).unwrap_or_default();
    let builtins = raw
        .get("builtins")
        .and_then(Value::as_object)
        .map(|items| items.iter().filter(|(id, _)| is_builtin_id(id)).filter_map(|(id, entry)| clean_builtin(id, entry, &mut left_out).map(|entry| (id.clone(), entry))).collect())
        .unwrap_or_default();
    let settings = raw.get("settings").and_then(Value::as_object).cloned().map(|settings| clean_settings(settings, &mut left_out)).unwrap_or_default();
    let shortcuts = raw.get("shortcuts").and_then(|shortcuts| shortcuts.get("plugins")).filter(|map| is_shortcut_map(map)).cloned();
    let from = raw.get("from").and_then(Value::as_object);
    let text_of = |key: &str| from.and_then(|from| from.get(key)).and_then(Value::as_str).unwrap_or("").chars().take(64).collect::<String>();
    let mut profile = assemble(Parts {
        exported_at: raw.get("exportedAt").and_then(Value::as_str).unwrap_or("").chars().take(64).collect(),
        app: text_of("app"),
        platform: text_of("platform"),
        plugins,
        builtins,
        settings,
        shortcuts,
        machine_specific: left_out,
    });
    if let (Some(signature), Value::Object(fields)) = (raw.get("signature").filter(|signature| signature.is_object()), &mut profile) {
        fields.insert("signature".into(), signature.clone());
    }
    Ok(profile)
}
