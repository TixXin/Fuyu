mod merge;
mod original;
mod store;
mod switches;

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
