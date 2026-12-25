use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::model::iso_utc;

pub const MAX_EXPORT_BYTES: usize = 2 * 1024 * 1024;
pub const APP_NAME: &str = "fuyu";
pub const APP_NAMES: [&str; 2] = ["fuyu", "fly-island"];
const OLD_KEY_PREFIX: &str = "focusd-island-";
const NEW_KEY_PREFIX: &str = "fuyu-";

pub const BACKUP_KEYS: [&str; 43] = [
    "fuyu-settings",
    "fuyu-setting-presets",
    "fuyu-locale",
    "fuyu-translation-settings",
    "fuyu-music-sources",
    "fuyu-qq-notifications-enabled",
    "fuyu-wechat-reminders-enabled",
    "fuyu-wechat-expose-ui",
    "fuyu-wechat-hide-taskbar-button",
    "fuyu-wechat-watch-contacts",
    "fuyu-wechat-watch-allow-mentions",
    "fuyu-qq-mail-settings",
    "fuyu-qq-mail-remote-images",
    "fuyu-collapsed-items",
    "fuyu-island-pages",
    "fuyu-side-docks",
    "fuyu-desktop-widgets",
    "fuyu-page-icons",
    "fuyu-custom-panels",
    "fuyu-collapsed-text",
    "fuyu-screenshot-annotation",
    "fuyu-screenshot-settings",
    "fuyu-save-directory",
    "fuyu-update-preferences",
    "fuyu-agent-sounds",
    "fuyu-agent-session-filters",
    "fuyu-plugin-notice-mutes",
    "fuyu-agent-approval",
    "fuyu-agent-push",
    "fuyu-official-reset-feed",
    "fuyu-lyrics-offsets",
    "fuyu-lyrics-source-offsets",
    "fuyu-tray-menu-layout",
    "fuyu-voice-input",
    "fuyu-todo-prefs",
    "fuyu-calendar-prefs",
    "fuyu-battery-prefs",
    "fuyu-clock-prefs",
    "fuyu-break-reminders",
    "fuyu-market-plugins",
    "fuyu-actions",
    "fuyu-plugin-storage",
    "fuyu-shell-integration",
];

pub const SETTINGS_SWITCH_PLUGINS: [(&str, &str); 10] = [
    ("todoEnabled", "todos"),
    ("translationEnabled", "translation"),
    ("calendarEnabled", "calendar"),
    ("shelfEnabled", "file-shelf"),
    ("screenshotEnabled", "screenshot"),
    ("musicEnabled", "music"),
    ("agentStatusEnabled", "agents"),
    ("deviceAlerts", "device-events"),
    ("levelPopup", "system-levels"),
    ("deviceUseIndicator", "device-use"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuiltinSwitchSnapshot {
    pub enabled: BTreeMap<String, bool>,
    pub config: BTreeMap<String, BTreeMap<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoredSwitches {
    pub plugins: Vec<(String, bool)>,
    pub configs: Vec<(String, String, bool)>,
    pub migrated: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsBackup {
    pub app: String,
    pub version: u32,
    pub exported_at: String,
    pub keys: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupProblem {
    TooLarge,
    NotJson,
    NotBackup,
    NewerVersion,
    Empty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedSettingsBackup {
    pub exported_at: String,
    pub legacy_format: bool,
    pub keys: BTreeMap<String, String>,
    pub switches: RestoredSwitches,
}

pub fn is_backup_key(key: &str) -> bool {
    BACKUP_KEYS.contains(&key)
}

pub fn is_switch_bearing_key(key: &str) -> bool {
    matches!(
        key,
        "fuyu-settings" | "fuyu-voice-input" | "fuyu-qq-notifications-enabled" | "fuyu-wechat-reminders-enabled"
    )
}

pub fn renamed_key(key: &str) -> Option<String> {
    key.strip_prefix(OLD_KEY_PREFIX).map(|rest| format!("{NEW_KEY_PREFIX}{rest}"))
}

fn parse_json_object(text: Option<&str>) -> Option<Map<String, Value>> {
    let raw = text?;
    match serde_json::from_str::<Value>(raw).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

pub fn with_switch_snapshot(
    keys: &BTreeMap<String, String>,
    snapshot: Option<&BuiltinSwitchSnapshot>,
) -> BTreeMap<String, String> {
    let Some(snapshot) = snapshot else {
        return keys.clone();
    };
    let mut next = keys.clone();
    let has_stored_keys = !keys.is_empty();
    let existing_settings = parse_json_object(next.get("fuyu-settings").map(String::as_str));
    let mut settings = existing_settings.clone().unwrap_or_default();
    let mut settings_changed = false;
    let mut non_default_switch = false;
    for (field, id) in SETTINGS_SWITCH_PLUGINS {
        let Some(&on) = snapshot.enabled.get(id) else {
            continue;
        };
        let default_on = id != "screenshot";
        if on != default_on {
            non_default_switch = true;
        }
        if settings.get(field).and_then(Value::as_bool) != Some(on) {
            settings.insert(field.to_owned(), Value::Bool(on));
            settings_changed = true;
        }
    }
    if let Some(mail) = snapshot.config.get("messages").and_then(|m| m.get("mail")).and_then(Value::as_bool) {
        if !mail {
            non_default_switch = true;
        }
        if settings.get("mailEnabled").and_then(Value::as_bool) != Some(mail) {
            settings.insert("mailEnabled".to_owned(), Value::Bool(mail));
            settings_changed = true;
        }
    }
    let write_settings = (existing_settings.is_some() && settings_changed)
        || (existing_settings.is_none() && (non_default_switch || (has_stored_keys && settings_changed)));
    if write_settings && let Ok(text) = serde_json::to_string(&settings) {
        next.insert("fuyu-settings".to_owned(), text);
    }
    if let Some(qq) = snapshot.config.get("messages").and_then(|m| m.get("qq")).and_then(Value::as_bool)
        && (has_stored_keys || !qq || next.contains_key("fuyu-qq-notifications-enabled"))
    {
        next.insert("fuyu-qq-notifications-enabled".to_owned(), qq.to_string());
    }
    if let Some(wechat) = snapshot.config.get("messages").and_then(|m| m.get("wechat")).and_then(Value::as_bool)
        && (has_stored_keys || !wechat || next.contains_key("fuyu-wechat-reminders-enabled"))
    {
        next.insert("fuyu-wechat-reminders-enabled".to_owned(), wechat.to_string());
    }
    if let Some(&voice_on) = snapshot.enabled.get("voice-input") {
        if let Some(mut voice) = parse_json_object(next.get("fuyu-voice-input").map(String::as_str)) {
            if voice.get("enabled").and_then(Value::as_bool) != Some(voice_on) {
                voice.insert("enabled".to_owned(), Value::Bool(voice_on));
                if let Ok(text) = serde_json::to_string(&voice) {
                    next.insert("fuyu-voice-input".to_owned(), text);
                }
            }
        } else if voice_on || has_stored_keys {
            let voice = serde_json::json!({ "enabled": voice_on, "shortcut": "Ctrl+Shift+Space" });
            next.insert("fuyu-voice-input".to_owned(), voice.to_string());
        }
    }
    next
}

pub fn switches_from_backup(keys: &BTreeMap<String, String>) -> RestoredSwitches {
    let mut restored = RestoredSwitches::default();
    if let Some(settings) = parse_json_object(keys.get("fuyu-settings").map(String::as_str)) {
        for (field, id) in SETTINGS_SWITCH_PLUGINS {
            if let Some(on) = settings.get(field).and_then(Value::as_bool) {
                restored.plugins.push((id.to_owned(), on));
                restored.migrated.push(field.to_owned());
            }
        }
        if let Some(mail) = settings.get("mailEnabled").and_then(Value::as_bool) {
            restored.configs.push(("messages".to_owned(), "mail".to_owned(), mail));
        }
    }
    if let Some(qq) = keys.get("fuyu-qq-notifications-enabled") {
        restored.configs.push(("messages".to_owned(), "qq".to_owned(), qq != "false"));
    }
    if let Some(wechat) = keys.get("fuyu-wechat-reminders-enabled") {
        restored.configs.push(("messages".to_owned(), "wechat".to_owned(), wechat != "false"));
    }
    if let Some(voice) = parse_json_object(keys.get("fuyu-voice-input").map(String::as_str))
        && let Some(on) = voice.get("enabled").and_then(Value::as_bool)
    {
        restored.plugins.push(("voice-input".to_owned(), on));
        restored.migrated.push("fuyu-voice-input".to_owned());
    }
    restored
}

pub fn build_backup(
    source: &BTreeMap<String, String>,
    utc_ms: u64,
    snapshot: Option<&BuiltinSwitchSnapshot>,
) -> SettingsBackup {
    let mut keys = BTreeMap::new();
    for key in BACKUP_KEYS {
        if let Some(value) = source.get(key) {
            keys.insert(key.to_owned(), value.clone());
        }
    }
    SettingsBackup {
        app: APP_NAME.to_owned(),
        version: 1,
        exported_at: iso_utc(utc_ms),
        keys: with_switch_snapshot(&keys, snapshot),
    }
}

pub fn render_backup(backup: &SettingsBackup) -> Result<String, &'static str> {
    let val = json!({
        "app": backup.app,
        "version": backup.version,
        "exportedAt": backup.exported_at,
        "keys": backup.keys,
    });
    let text = serde_json::to_string_pretty(&val).map_err(|_| "serialize-failed")?;
    if text.len() > MAX_EXPORT_BYTES {
        return Err("settings-too-large");
    }
    Ok(text)
}

pub fn parse_backup(text: &str) -> Result<ParsedSettingsBackup, BackupProblem> {
    let cleaned = text.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(cleaned).map_err(|_| BackupProblem::NotJson)?;
    let Value::Object(raw) = value else {
        return Err(BackupProblem::NotBackup);
    };
    let app = raw.get("app").and_then(Value::as_str).ok_or(BackupProblem::NotBackup)?;
    if !APP_NAMES.contains(&app) {
        return Err(BackupProblem::NotBackup);
    }
    let raw_keys = raw.get("keys").and_then(Value::as_object).ok_or(BackupProblem::NotBackup)?;
    let version = raw.get("version").and_then(Value::as_f64);
    match version {
        Some(v) if v <= 1.0 => {}
        _ => return Err(BackupProblem::NewerVersion),
    }
    let mut legacy_format = app != APP_NAME;
    let mut keys = BTreeMap::new();
    for (stored, val) in raw_keys {
        let Some(str_val) = val.as_str() else {
            continue;
        };
        let mapped = renamed_key(stored);
        let canonical = mapped.as_deref().unwrap_or(stored.as_str());
        if !is_backup_key(canonical) {
            continue;
        }
        let was_renamed = mapped.is_some();
        if was_renamed {
            legacy_format = true;
            if keys.contains_key(canonical) {
                continue;
            }
        }
        keys.insert(canonical.to_owned(), str_val.to_owned());
    }
    if keys.is_empty() {
        return Err(BackupProblem::Empty);
    }
    let exported_at = raw.get("exportedAt").and_then(Value::as_str).unwrap_or("").to_owned();
    let switches = switches_from_backup(&keys);
    Ok(ParsedSettingsBackup { exported_at, legacy_format, keys, switches })
}
