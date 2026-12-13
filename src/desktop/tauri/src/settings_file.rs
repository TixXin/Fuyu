mod merge;
mod original;
mod store;
mod switches;

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};
use tauri::{AppHandle, Manager};

use crate::{kernel::events::Target, sync::settings_meta};
pub(crate) use original::DIR as ORIGINAL_DIR;
pub(crate) use store::DAMAGED_FILE;
use store::{Commit, SavedSettings, SettingChange};
pub(crate) use switches::Switches;

pub(crate) const FILE_NAME: &str = "settings.json";
pub(crate) const MAX_BYTES: usize = 4 * 1024 * 1024;
const SYNC_APPLIED_EVENT: &str = "settings-sync-applied";
const LISTENING_WINDOWS: [&str; 4] =
    [crate::island::WINDOW_LABEL, crate::settings_window::WINDOW_LABEL, crate::translation::WINDOW_LABEL, crate::onboarding_window::WINDOW_LABEL];
const HOST_MIRROR_KEYS: [&str; 3] = ["fuyu-market-plugins", "fuyu-plugin-storage", "fuyu-actions"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostSettingValue {
    pub(crate) value: Option<String>,
}

type SyncedChange = (String, Option<Value>, Value);

fn home_dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::home_dir::fuyu_home(app.path()).map_err(|error| format!("Failed to resolve app data directory: {error}"))
}

fn is_settings_file(text: &str) -> bool {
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

pub(crate) fn keys_of(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(text).ok()? {
        Value::Object(mut file) => match file.remove("keys")? {
            Value::Object(keys) => Some(keys),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn off_the_main_thread<T: Send + 'static>(run: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(run).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_settings_file(app: AppHandle) -> Result<Option<String>, String> {
    let path = home_dir(&app)?.join(FILE_NAME);
    off_the_main_thread(move || {
        let _writing = lock();
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("Could not read {}: {error}", path.display())),
        }
    })
    .await
}

#[tauri::command]
pub async fn keep_original_settings(app: AppHandle, local_storage: String) -> Result<(), String> {
    let home = home_dir(&app)?;
    off_the_main_thread(move || {
        let _writing = lock();
        original::keep_page(&home, &local_storage)
    })
    .await
}

#[tauri::command]
pub async fn save_settings_changes(app: AppHandle, changes: Vec<SettingChange>, complete: bool) -> Result<SavedSettings, String> {
    let home = home_dir(&app)?;
    off_the_main_thread(move || commit(&home, &changes, complete)).await
}

fn commit(home: &Path, changes: &[SettingChange], complete: bool) -> Result<SavedSettings, String> {
    let writing = lock();
    let Commit { saved, written } = store::commit(home, changes, complete, crate::plugin_kernel::builtins::switches_for_settings().as_ref())?;
    let Some(text) = written else { return Ok(saved) };
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    Ok(saved)
}

pub(crate) fn switches_changed(app: &AppHandle) {
    if let Err(error) = home_dir(app).and_then(|home| commit(&home, &[], false)) {
        eprintln!("could not save the built-in plugin switches in {FILE_NAME}: {error}");
    }
}

fn unreadable() -> String {
    format!("{FILE_NAME} is missing or damaged; the page has not made it again yet.")
}

pub(crate) fn read_key_in(home: &Path, key: &str) -> Result<Option<String>, String> {
    let _writing = lock();
    let keys = store::current_keys(home)?.ok_or_else(unreadable)?;
    Ok(keys.get(key).and_then(Value::as_str).map(str::to_owned))
}

pub(crate) fn write_key_in(home: &Path, app: Option<&AppHandle>, key: &str, before: Option<String>, after: Option<String>) -> Result<Option<String>, String> {
    let writing = lock();
    let previous = store::current_keys(home)?.ok_or_else(unreadable)?.get(key).cloned();
    let changes = [SettingChange { key: key.to_owned(), before, after }];
    let Commit { saved, written } = store::commit(home, &changes, false, crate::plugin_kernel::builtins::switches_for_settings().as_ref())?;
    let committed = saved.keys.as_ref().and_then(|keys| keys.get(key).cloned());
    let Some(text) = written else { return Ok(committed) };
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    if let (Some(app), Some(value)) = (app, committed.as_ref()) {
        tell_a_window(app, &[(key.to_owned(), previous, Value::String(value.clone()))]);
    }
    Ok(committed)
}

pub(crate) fn patch_json_key(app: &AppHandle, key: &str, patch: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    let home = home_dir(app)?;
    let writing = lock();
    let Some(existing_keys) = store::current_keys(&home)? else {
        return Ok(());
    };
    let before = existing_keys.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut object = before
        .as_deref()
        .and_then(|raw| serde_json::from_str::<Map<String, Value>>(raw).ok())
        .unwrap_or_default();
    let original_object = object.clone();
    patch(&mut object);
    if object == original_object {
        return Ok(());
    }
    let after = Value::Object(object).to_string();
    let previous = before.clone().map(Value::String);
    let changes = [SettingChange { key: key.to_owned(), before, after: Some(after.clone()) }];
    let Commit { saved, written } = store::commit(&home, &changes, false, crate::plugin_kernel::builtins::switches_for_settings().as_ref())?;
    let committed = saved.keys.as_ref().and_then(|keys| keys.get(key).cloned());
    let Some(text) = written else { return Ok(()) };
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    if let Some(value) = committed {
        tell_a_window(app, &[(key.to_owned(), previous, Value::String(value))]);
    }
    Ok(())
}

fn require_mirror_key(key: &str) -> Result<&str, ServeError> {
    if HOST_MIRROR_KEYS.contains(&key) {
        Ok(key)
    } else {
        Err(ServeError::new("forbidden", "This setting key is not writable from the plugin host."))
    }
}

#[host_service("settings.readKey")]
fn host_read_key(key: String) -> Result<HostSettingValue, ServeError> {
    let key = require_mirror_key(&key)?;
    let home = crate::home_dir::current().ok_or_else(|| ServeError::new("failed", "The data folder is not known yet."))?;
    let value = read_key_in(home, key).map_err(|message| ServeError::new("failed", message))?;
    Ok(HostSettingValue { value })
}

#[host_service("settings.writeKey")]
fn host_write_key(key: String, before: Option<String>, after: Option<String>) -> Result<HostSettingValue, ServeError> {
    let key = require_mirror_key(&key)?;
    let home = crate::home_dir::current().ok_or_else(|| ServeError::new("failed", "The data folder is not known yet."))?;
    let value = write_key_in(home, crate::kernel::shell::app_handle(), key, before, after)
        .map_err(|message| ServeError::new("failed", message))?;
    Ok(HostSettingValue { value })
}

pub(crate) type SyncedSettings = (Map<String, Value>, settings_meta::SettingsMeta);

pub(crate) fn load_for_sync(app: &AppHandle) -> Result<Option<SyncedSettings>, String> {
    let home = home_dir(app)?;
    let _writing = lock();
    let Some(keys) = store::current_keys(&home)? else { return Ok(None) };
    Ok(Some((keys, settings_meta::load(&home.join(settings_meta::FILE_NAME)))))
}

fn changed_keys(before: &Map<String, Value>, after: &Map<String, Value>) -> Vec<SyncedChange> {
    after.iter().filter(|(key, value)| before.get(*key) != Some(*value)).map(|(key, value)| (key.clone(), before.get(key).cloned(), value.clone())).collect()
}

pub(crate) fn store_from_sync(app: &AppHandle, expected: &Map<String, Value>, keys: Map<String, Value>, meta: &settings_meta::SettingsMeta) -> Result<(), String> {
    let home = home_dir(app)?;
    let changes = changed_keys(expected, &keys);
    let switched = Switches::read_from(&keys).changed_since(&Switches::read_from(expected));
    let writing = lock();
    let text = store::store(&home, expected, keys, meta)?;
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    if changes.is_empty() {
        return Ok(());
    }
    switched.apply();
    crate::kernel::announce(change);
    tell_a_window(app, &changes);
    Ok(())
}

fn tell_a_window(app: &AppHandle, changes: &[SyncedChange]) {
    let Some(window) = LISTENING_WINDOWS.into_iter().find(|label| app.get_webview_window(label).is_some()) else { return };
    let applied: Map<String, Value> = changes.iter().map(|(key, _, after)| (key.clone(), after.clone())).collect();
    let previous: Map<String, Value> = changes.iter().filter_map(|(key, before, _)| Some((key.clone(), before.clone()?))).collect();
    crate::webview_memory::wake(app, window);
    crate::kernel::send(Target::Window(window), SYNC_APPLIED_EVENT, serde_json::json!({ "keys": applied, "previous": previous }));
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::settings_file::read_settings_file,
            crate::settings_file::keep_original_settings,
            crate::settings_file::save_settings_changes,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
