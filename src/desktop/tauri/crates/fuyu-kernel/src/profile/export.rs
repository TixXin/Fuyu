use std::path::Path;

use serde_json::{Map, Value};

use super::{
    format::{self, Parts},
    rules::{self, ROSTER_KEY},
};
use crate::builtins::{self, Kind, Table};
use fuyu_base::user_error::UserError;

const SETTINGS_FILE: &str = "settings.json";
const PLUGINS_DIR: &str = "plugins-v3";
const PLUGINS_FILE: &str = "plugins.yml";
const PACKAGES_DIR: &str = "packages";
const KEYBINDINGS_FILE: &str = "keybindings.json";

fn no_settings(home: &Path) -> UserError {
    UserError::new("profile.noSettings", format!("No settings were found in {}. Open Fuyu once, then export again.", home.display())).arg("path", home.display().to_string())
}

fn settings_keys(home: &Path) -> Result<Map<String, Value>, UserError> {
    let text = std::fs::read_to_string(home.join(SETTINGS_FILE)).map_err(|_| no_settings(home))?;
    let file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| no_settings(home))?;
    if file.get("app").and_then(Value::as_str) != Some("fuyu") {
        return Err(no_settings(home));
    }
    let keys = file.get("keys").and_then(Value::as_object).ok_or_else(|| no_settings(home))?;
    Ok(keys.iter().filter_map(|(key, value)| value.as_str().map(|raw| (key.clone(), rules::decode_setting(raw)))).collect())
}

fn installed_version(home: &Path, id: &str) -> Option<String> {
    let manifest = std::fs::read_to_string(home.join(PLUGINS_DIR).join(PACKAGES_DIR).join(id).join("package.json")).ok()?;
    let version = serde_json::from_str::<Value>(&manifest).ok()?.get("version")?.as_str()?.to_owned();
    rules::caret(&version)
}

fn plugins(home: &Path, roster: Option<&Value>, left_out: &mut Vec<String>) -> Vec<Value> {
    let Some(items) = roster.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let mut plugin = rules::clean_plugin(item, left_out)?;
            let id = plugin.get("id").and_then(Value::as_str)?.to_owned();
            if let (Some(version), Some(fields)) = (installed_version(home, &id), plugin.as_object_mut()) {
                if fields.get("source").and_then(Value::as_str) == Some("market") {
                    fields.insert("version".into(), Value::String(version));
                }
            }
            Some(plugin)
        })
        .collect()
}

fn builtin_switches(home: &Path, left_out: &mut Vec<String>) -> Map<String, Value> {
    let file = home.join(PLUGINS_DIR).join(PLUGINS_FILE);
    let catalog = builtins::catalog();
    let table = Table::new(catalog.clone(), builtins::read_disabled(&file)).with_config(builtins::read_config(&file));
    catalog
        .iter()
        .filter(|plugin| plugin.kind != Kind::Essential && format::is_builtin_id(&plugin.id))
        .filter_map(|plugin| format::builtin_entry(&plugin.id, table.enabled(&plugin.id), &table.config(&plugin.id), left_out).map(|entry| (plugin.id.clone(), entry)))
        .collect()
}

fn shortcuts(home: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(home.join(PLUGINS_DIR).join(KEYBINDINGS_FILE)).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    (rules::is_shortcut_map(&value) && value.as_object().is_some_and(|map| !map.is_empty())).then_some(value)
}

pub fn build(home: &Path, app_version: &str, exported_at: &str) -> Result<Value, UserError> {
    let mut keys = settings_keys(home)?;
    let roster = keys.remove(ROSTER_KEY);
    let mut machine_specific = Vec::new();
    let settings = rules::clean_settings(keys, &mut machine_specific);
    let builtins = builtin_switches(home, &mut machine_specific);
    let plugins = plugins(home, roster.as_ref(), &mut machine_specific);
    Ok(format::assemble(Parts {
        exported_at: exported_at.to_owned(),
        app: app_version.to_owned(),
        platform: format::platform().to_owned(),
        plugins,
        builtins,
        settings,
        shortcuts: shortcuts(home),
        machine_specific,
    }))
}

pub fn now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn file_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d-%H%M").to_string()
}
