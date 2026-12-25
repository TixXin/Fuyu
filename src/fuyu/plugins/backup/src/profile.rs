use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::model::iso_utc;
use crate::scrub::{is_local_only_builtin_key, listed_keys, scrub_secrets, take_local};

pub use crate::profile_plan::{
    AddressChange, BuiltinChange, LocalBuiltinState, LocalEnv, LocalPluginState, PluginSwitch,
    ProfileBuiltin, ProfilePlan, ProfilePlugin, SetAgain, SettingChange, ShortcutChange,
    SkippedItems, plan_profile,
};

pub const FORMAT: &str = "fuyu-profile";
pub const VERSION: u64 = 1;
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_LISTED: usize = 500;
const MAX_PLUGIN_NAME_LEN: usize = 214;
const MAX_CONFIG_BYTES: usize = 16 * 1024;
const TOO_LARGE: &str = "tooLarge";
pub const ROSTER_KEY: &str = "fuyu-market-plugins";

pub const MACHINE_KEYS: [&str; 6] = [
    "fuyu-save-directory",
    "fuyu-desktop-widgets",
    "fuyu-qq-mail-settings",
    "fuyu-update-preferences",
    "fuyu-update-channel",
    ROSTER_KEY,
];

const MACHINE_FIELDS: [(&str, &[&str]); 3] = [
    (
        "fuyu-settings",
        &[
            "islandMonitor",
            "customFontId",
            "lyricsFolder",
            "topEdgeLayoutVersion",
            "agentHooksAutoInstall",
            "agentHooksAutoUpdate",
        ],
    ),
    ("fuyu-screenshot-settings", &["saveFolder", "version"]),
    ("fuyu-agent-push", &["server", "mutedHosts", "ccConnect"]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileProblem {
    TooLarge,
    NotJson,
    NotProfile,
    NewerVersion(u64),
}

pub fn is_builtin_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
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

pub fn is_plugin_id(id: &str) -> bool {
    let Some((scope, name)) = id.strip_prefix('@').and_then(|rest| rest.split_once('/')) else {
        return false;
    };
    id.len() <= MAX_PLUGIN_NAME_LEN && is_valid_package_part(scope) && is_valid_package_part(name)
}

pub fn is_version_range(text: &str) -> bool {
    let core = text.strip_prefix(['^', '~']).unwrap_or(text);
    let numeric = |part: &str| !part.is_empty() && part.len() <= 9 && part.chars().all(|ch| ch.is_ascii_digit());
    let mut parts = core.splitn(3, '.');
    let (Some(major), Some(minor), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let patch = rest.split(['-', '+']).next().unwrap_or(rest);
    numeric(major)
        && numeric(minor)
        && numeric(patch)
        && rest.len() <= 64
        && rest.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '+'))
}

pub fn caret(version: &str) -> Option<String> {
    let range = format!("^{}", version.trim());
    is_version_range(&range).then_some(range)
}

pub fn is_shortcut_map(value: &Value) -> bool {
    value.as_object().is_some_and(|plugins| {
        plugins.iter().all(|(id, commands)| {
            (is_plugin_id(id) || is_builtin_id(id))
                && commands.as_object().is_some_and(|cmds| cmds.values().all(|key| key.is_string() || key.is_null()))
        })
    })
}

fn sorted(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let mut entries: Vec<(String, Value)> = fields.into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            Value::Object(entries.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

fn machine_fields(key: &str) -> &'static [&'static str] {
    MACHINE_FIELDS.iter().find(|(name, _)| *name == key).map_or(&[], |(_, fields)| fields)
}

pub fn decode_setting(raw: &str) -> Value {
    match serde_json::from_str::<Value>(raw) {
        Ok(value @ (Value::Object(_) | Value::Array(_))) => value,
        _ => Value::String(raw.to_owned()),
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
        kept.insert(key.clone(), clean_setting(&key, value, left_out));
    }
    kept
}

fn syncable_roster_item(item: &Value) -> Value {
    let Some(raw) = item.as_object() else {
        return item.clone();
    };
    let manual = raw.get("source").and_then(Value::as_str) == Some("manual");
    let mut next = Map::new();
    if let Some(id) = raw.get("id") {
        next.insert("id".into(), id.clone());
    }
    next.insert("source".into(), Value::String(if manual { "manual" } else { "market" }.into()));
    next.insert("enabled".into(), Value::Bool(raw.get("enabled").and_then(Value::as_bool) != Some(false)));
    if manual {
        return Value::Object(next);
    }
    let mut too_large = raw.get("configOmitted").and_then(Value::as_str) == Some(TOO_LARGE);
    let mut left_out = Vec::new();
    if let Some(config) = raw.get("config").filter(|c| c.is_object()) {
        let mut config = config.clone();
        scrub_secrets(&mut config);
        left_out = take_local(&mut config);
        if config.to_string().len() > MAX_CONFIG_BYTES {
            too_large = true;
        } else if config.as_object().is_some_and(|fields| !fields.is_empty()) {
            too_large = false;
            next.insert("config".into(), config);
        }
    }
    if too_large {
        next.insert("configOmitted".into(), Value::String(TOO_LARGE.into()));
    }
    let left_out = listed_keys(raw.get("configLocal"), left_out);
    if !left_out.is_empty() {
        next.insert("configLocal".into(), Value::from(left_out));
    }
    Value::Object(next)
}

pub fn clean_plugin(item: &Value, left_out: &mut Vec<String>) -> Option<Value> {
    let id = item.get("id").and_then(Value::as_str)?;
    if !is_plugin_id(id) {
        return None;
    }
    let mut next = syncable_roster_item(item);
    left_out.extend(
        next.get("configLocal")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|key| format!("plugins.{id}.{key}")),
    );
    let fields = next.as_object_mut()?;
    if let Some(version) = item.get("version").and_then(Value::as_str).filter(|v| is_version_range(v)) {
        fields.insert("version".into(), Value::String(version.to_owned()));
    }
    if let Some(storage) = item.get("storage").filter(|s| s.is_object()) {
        let mut storage = storage.clone();
        scrub_secrets(&mut storage);
        fields.insert("storage".into(), storage);
    }
    Some(next)
}

fn is_config_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
}

pub fn clean_builtin(id: &str, entry: &Value, left_out: &mut Vec<String>) -> Option<Value> {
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
        if config.as_object().is_some_and(|c| !c.is_empty()) {
            next.insert("config".into(), config);
        }
    }
    Some(Value::Object(next))
}

pub struct ProfileParts {
    pub exported_at: String,
    pub app: String,
    pub platform: String,
    pub plugins: Vec<Value>,
    pub builtins: Map<String, Value>,
    pub settings: Map<String, Value>,
    pub shortcuts: Option<Value>,
    pub machine_specific: Vec<String>,
}

pub fn assemble(parts: ProfileParts) -> Value {
    let ProfileParts {
        exported_at,
        app,
        platform,
        mut plugins,
        builtins,
        settings,
        shortcuts,
        mut machine_specific,
    } = parts;
    plugins.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    plugins.dedup_by(|a, b| a["id"] == b["id"]);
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

pub fn render_profile(profile: &Value) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    text.push('\n');
    if text.len() > MAX_BYTES {
        return Err(format!("profile exceeds {} bytes", MAX_BYTES));
    }
    Ok(text)
}

pub fn parse_profile(text: &str) -> Result<Value, ProfileProblem> {
    if text.len() > MAX_BYTES {
        return Err(ProfileProblem::TooLarge);
    }
    let cleaned = text.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(cleaned).map_err(|_| ProfileProblem::NotJson)?;
    let Value::Object(raw) = value else {
        return Err(ProfileProblem::NotProfile);
    };
    if raw.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(ProfileProblem::NotProfile);
    }
    let version = raw.get("version").and_then(Value::as_u64).filter(|v| *v > 0).ok_or(ProfileProblem::NotProfile)?;
    if version > VERSION {
        return Err(ProfileProblem::NewerVersion(version));
    }
    let mut left_out: Vec<String> = raw
        .get("machineSpecific")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).take(MAX_LISTED).map(str::to_owned).collect())
        .unwrap_or_default();
    let plugins = raw
        .get("plugins")
        .and_then(Value::as_array)
        .map(|items| items.iter().take(MAX_LISTED).filter_map(|item| clean_plugin(item, &mut left_out)).collect())
        .unwrap_or_default();
    let builtins = raw
        .get("builtins")
        .and_then(Value::as_object)
        .map(|items| {
            items
                .iter()
                .filter(|(id, _)| is_builtin_id(id))
                .filter_map(|(id, entry)| clean_builtin(id, entry, &mut left_out).map(|e| (id.clone(), e)))
                .collect()
        })
        .unwrap_or_default();
    let settings = raw
        .get("settings")
        .and_then(Value::as_object)
        .cloned()
        .map(|s| clean_settings(s, &mut left_out))
        .unwrap_or_default();
    let shortcuts = raw.get("shortcuts").and_then(|s| s.get("plugins")).filter(|m| is_shortcut_map(m)).cloned();
    let from = raw.get("from").and_then(Value::as_object);
    let take_str = |obj: Option<&Map<String, Value>>, key: &str| -> String {
        obj.and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(64)
            .collect()
    };
    let mut profile = assemble(ProfileParts {
        exported_at: take_str(Some(&raw), "exportedAt"),
        app: take_str(from, "app"),
        platform: take_str(from, "platform"),
        plugins,
        builtins,
        settings,
        shortcuts,
        machine_specific: left_out,
    });
    if let (Some(sig), Value::Object(fields)) = (raw.get("signature").filter(|s| s.is_object()), &mut profile) {
        fields.insert("signature".into(), sig.clone());
    }
    Ok(profile)
}

pub fn build_profile_from_sources(
    settings_raw: &BTreeMap<String, String>,
    installed_plugins: &[(String, bool)],
    shortcuts_map: &BTreeMap<String, BTreeMap<String, Option<String>>>,
    app_version: &str,
    platform: &str,
    utc_ms: u64,
) -> Value {
    let mut decoded: Map<String, Value> = settings_raw.iter().map(|(k, v)| (k.clone(), decode_setting(v))).collect();
    let roster = decoded.remove(ROSTER_KEY);
    let mut left_out = Vec::new();
    let settings = clean_settings(decoded, &mut left_out);
    let mut plugins: Vec<Value> = roster
        .as_ref()
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(|item| clean_plugin(item, &mut left_out)).collect())
        .unwrap_or_default();
    let seen: BTreeSet<String> = plugins.iter().filter_map(|p| p["id"].as_str().map(str::to_owned)).collect();
    for (id, enabled) in installed_plugins {
        if is_plugin_id(id) && !seen.contains(id) {
            plugins.push(serde_json::json!({ "id": id, "source": "market", "enabled": enabled }));
        }
    }
    let shortcuts = if shortcuts_map.is_empty() {
        None
    } else {
        let mut outer = Map::new();
        for (plugin, cmds) in shortcuts_map {
            if !(is_plugin_id(plugin) || is_builtin_id(plugin)) || cmds.is_empty() {
                continue;
            }
            let inner: Map<String, Value> = cmds
                .iter()
                .map(|(cmd, key)| (cmd.clone(), key.as_ref().map_or(Value::Null, |k| Value::String(k.clone()))))
                .collect();
            outer.insert(plugin.clone(), Value::Object(inner));
        }
        (!outer.is_empty()).then_some(Value::Object(outer))
    };
    assemble(ProfileParts {
        exported_at: iso_utc(utc_ms),
        app: app_version.to_owned(),
        platform: platform.to_owned(),
        plugins,
        builtins: Map::new(),
        settings,
        shortcuts,
        machine_specific: left_out,
    })
}
