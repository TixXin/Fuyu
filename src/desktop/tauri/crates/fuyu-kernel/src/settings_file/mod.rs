mod engine_plugins;
pub mod merge;
pub mod newer_values;
pub mod original;
mod plugin_engines;
mod put_back;
pub mod store;
pub mod switches;
mod tuck_choices;

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::Serialize;
use serde_json::{Map, Value};

pub use original::DIR as ORIGINAL_DIR;
pub use store::{Commit, SavedSettings, SettingChange, DAMAGED_FILE};
pub use switches::Switches;

use crate::sync::settings_meta;

pub const FILE_NAME: &str = "settings.json";
pub const MAX_BYTES: usize = crate::settings::MAX_SETTINGS_FILE_BYTES;
pub const SYNC_APPLIED_EVENT: &str = "settings-sync-applied";
pub const HOST_MIRROR_KEYS: [&str; 3] = [
    crate::settings::MARKET_PLUGINS_KEY,
    crate::settings::PLUGIN_STORAGE_KEY,
    crate::settings::ACTIONS_KEY,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostSettingValue {
    pub value: Option<String>,
}

pub type SyncedChange = (String, Option<Value>, Value);
pub type SyncedSettings = (Map<String, Value>, settings_meta::SettingsMeta);

#[derive(Debug)]
pub struct KeyWrite {
    pub committed: Option<String>,
    pub previous: Option<Value>,
    pub written: Option<String>,
}

pub fn is_settings_file(text: &str) -> bool {
    if text.len() > MAX_BYTES {
        return false;
    }
    let Ok(Value::Object(file)) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    file.get("app").and_then(Value::as_str) == Some("fuyu")
        && file.get("version").and_then(Value::as_u64) == Some(1)
        && file
            .get("keys")
            .and_then(Value::as_object)
            .is_some_and(|keys| keys.iter().all(|(key, value)| key.starts_with("fuyu-") && value.is_string()))
}

pub fn keys_of(text: &str) -> Option<Map<String, Value>> {
    crate::settings::keys_of_settings_file(text)
}

pub fn lock() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn read_file_in(home: &Path) -> Result<Option<String>, String> {
    let path = home.join(FILE_NAME);
    let _writing = lock();
    match std::fs::read(&path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Could not read {}: {error}", path.display())),
    }
}

pub fn keep_original_in(home: &Path, local_storage: &str) -> Result<(), String> {
    let _writing = lock();
    original::keep_page(home, local_storage)
}

pub fn unreadable() -> String {
    format!("{FILE_NAME} is missing or damaged; the page has not made it again yet.")
}

pub fn read_key_in(home: &Path, key: &str) -> Result<Option<String>, String> {
    let _writing = lock();
    let keys = store::current_keys(home)?.ok_or_else(unreadable)?;
    Ok(keys.get(key).and_then(Value::as_str).map(str::to_owned))
}

pub fn write_key_unlocked(
    home: &Path,
    key: &str,
    before: Option<String>,
    after: Option<String>,
    switches: Option<&Switches>,
) -> Result<KeyWrite, String> {
    let previous = store::current_keys(home)?.ok_or_else(unreadable)?.get(key).cloned();
    let changes = [SettingChange { key: key.to_owned(), before, after, ..SettingChange::default() }];
    let Commit { saved, written } = store::commit(home, &changes, false, switches)?;
    let committed = saved.keys.as_ref().and_then(|keys| keys.get(key).cloned());
    Ok(KeyWrite { committed, previous, written })
}

pub fn patch_json_key_unlocked(
    home: &Path,
    key: &str,
    switches: Option<&Switches>,
    patch: impl FnOnce(&mut Map<String, Value>),
) -> Result<Option<KeyWrite>, String> {
    let Some(existing_keys) = store::current_keys(home)? else {
        return Ok(None);
    };
    let before = existing_keys.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut object = before
        .as_deref()
        .and_then(|raw| serde_json::from_str::<Map<String, Value>>(raw).ok())
        .unwrap_or_default();
    let original_object = object.clone();
    patch(&mut object);
    if object == original_object {
        return Ok(None);
    }
    let after = Value::Object(object).to_string();
    let previous = before.clone().map(Value::String);
    let changes = [SettingChange { key: key.to_owned(), before, after: Some(after), ..SettingChange::default() }];
    let Commit { saved, written } = store::commit(home, &changes, false, switches)?;
    let committed = saved.keys.as_ref().and_then(|keys| keys.get(key).cloned());
    Ok(Some(KeyWrite { committed, previous, written }))
}

pub fn require_mirror_key(key: &str) -> Result<&str, &'static str> {
    if HOST_MIRROR_KEYS.contains(&key) {
        Ok(key)
    } else {
        Err("This setting key is not writable from the plugin host.")
    }
}

pub fn changed_keys(before: &Map<String, Value>, after: &Map<String, Value>) -> Vec<SyncedChange> {
    after
        .iter()
        .filter(|(key, value)| before.get(*key) != Some(*value))
        .map(|(key, value)| (key.clone(), before.get(key).cloned(), value.clone()))
        .collect()
}

pub fn load_for_sync_in(home: &Path) -> Result<Option<SyncedSettings>, String> {
    let _writing = lock();
    let Some(keys) = store::current_keys(home)? else { return Ok(None) };
    Ok(Some((keys, settings_meta::load(&home.join(settings_meta::FILE_NAME))?)))
}

pub fn switches_for_settings() -> Option<Switches> {
    crate::builtins::global()
        .snapshot_switches()
        .map(|(plugins, messages)| Switches { plugins, messages })
}

#[cfg(test)]
mod tests;
