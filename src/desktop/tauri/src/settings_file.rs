use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use plugin_base::{host_service, ServeError};
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager};

static WINDOW_SYNCED: AtomicBool = AtomicBool::new(false);

pub(crate) fn mark_window_synced() {
    WINDOW_SYNCED.store(true, Ordering::Release);
}

pub(crate) fn is_window_synced() -> bool {
    WINDOW_SYNCED.load(Ordering::Acquire)
}

pub use fuyu_kernel::settings_file::{SavedSettings, SettingChange};
#[allow(unused_imports)]
pub(crate) use fuyu_kernel::settings_file::{
    changed_keys, keep_original_in, load_for_sync_in, lock, patch_json_key_unlocked, read_file_in,
    read_key_in, require_mirror_key, store, switches_for_settings, write_key_unlocked, Commit, HostSettingValue,
    KeyWrite, Switches, SyncedChange, SyncedSettings, FILE_NAME, MAX_BYTES, SYNC_APPLIED_EVENT,
};

use crate::{kernel::events::Target, sync::settings_meta};

const LISTENING_WINDOWS: [&str; 4] = [
    crate::island::WINDOW_LABEL,
    crate::settings_window::WINDOW_LABEL,
    crate::translation::WINDOW_LABEL,
    crate::onboarding_window::WINDOW_LABEL,
];

fn home_dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::home_dir::fuyu_home(app.path()).map_err(|error| format!("Failed to resolve app data directory: {error}"))
}

async fn off_the_main_thread<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(run)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_settings_file(app: AppHandle) -> Result<Option<String>, String> {
    if crate::todos::try_kernel().is_some() {
        return off_the_main_thread(move || {
            let value = crate::todos::call_command("read_settings_file", serde_json::json!({}))
                .map_err(|error| error.message)?;
            serde_json::from_value(value).map_err(|error| error.to_string())
        })
        .await;
    }
    let home = home_dir(&app)?;
    off_the_main_thread(move || read_file_in(&home)).await
}

#[tauri::command]
pub async fn keep_original_settings(app: AppHandle, local_storage: String) -> Result<(), String> {
    if crate::todos::try_kernel().is_some() {
        return off_the_main_thread(move || {
            crate::todos::call_command(
                "keep_original_settings",
                serde_json::json!({ "localStorage": local_storage }),
            )
            .map(|_| ())
            .map_err(|error| error.message)
        })
        .await;
    }
    let home = home_dir(&app)?;
    off_the_main_thread(move || keep_original_in(&home, &local_storage)).await
}

#[tauri::command]
pub async fn save_settings_changes(
    app: AppHandle,
    changes: Vec<SettingChange>,
    complete: bool,
) -> Result<SavedSettings, String> {
    mark_window_synced();
    if crate::todos::try_kernel().is_some() {
        return off_the_main_thread(move || {
            let value = crate::todos::call_command(
                "save_settings_changes",
                serde_json::json!({ "changes": changes, "complete": complete }),
            )
            .map_err(|error| error.message)?;
            serde_json::from_value(value).map_err(|error| error.to_string())
        })
        .await;
    }
    let home = home_dir(&app)?;
    off_the_main_thread(move || commit(&home, &changes, complete)).await
}

fn commit(home: &Path, changes: &[SettingChange], complete: bool) -> Result<SavedSettings, String> {
    let writing = lock();
    let Commit { saved, written } =
        store::commit(home, changes, complete, switches_for_settings().as_ref())?;
    let Some(text) = written else { return Ok(saved) };
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    Ok(saved)
}

pub(crate) fn switches_changed(app: &AppHandle) {
    let result = match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().save_settings_changes(&[], false).map(|_| ()),
        None => home_dir(app).and_then(|home| commit(&home, &[], false)).map(|_| ()),
    };
    if let Err(error) = result {
        eprintln!("could not save the built-in plugin switches in {FILE_NAME}: {error}");
    }
}

pub(crate) fn write_key_in(
    home: &Path,
    app: Option<&AppHandle>,
    key: &str,
    before: Option<String>,
    after: Option<String>,
) -> Result<Option<String>, String> {
    let writing = lock();
    let KeyWrite { committed, previous, written } =
        write_key_unlocked(home, key, before, after, switches_for_settings().as_ref())?;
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

pub(crate) fn patch_json_key(
    app: &AppHandle,
    key: &str,
    patch: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), String> {
    patch_json_key_in(&home_dir(app)?, Some(app), key, patch)
}

pub(crate) fn patch_json_key_in(
    home: &Path,
    app: Option<&AppHandle>,
    key: &str,
    patch: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), String> {
    let writing = lock();
    let Some(KeyWrite { committed, previous, written }) =
        patch_json_key_unlocked(home, key, switches_for_settings().as_ref(), patch)?
    else {
        return Ok(());
    };
    let Some(text) = written else { return Ok(()) };
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    crate::sync::notify_local_change();
    crate::kernel::announce(change);
    if let (Some(app), Some(value)) = (app, committed) {
        tell_a_window(app, &[(key.to_owned(), previous, Value::String(value))]);
    }
    Ok(())
}

#[host_service("settings.readKey")]
fn host_read_key(key: String) -> Result<HostSettingValue, ServeError> {
    if let Some(kernel) = crate::todos::try_kernel() {
        return kernel
            .foundation()
            .read_mirror_key(&key)
            .map_err(|error| ServeError::new(error.code, error.message));
    }
    let key = require_mirror_key(&key).map_err(|message| ServeError::new("forbidden", message))?;
    let home = crate::home_dir::current().ok_or_else(|| ServeError::new("failed", "The data folder is not known yet."))?;
    let value = read_key_in(home, key).map_err(|message| ServeError::new("failed", message))?;
    Ok(HostSettingValue { value })
}

#[host_service("settings.writeKey")]
fn host_write_key(key: String, before: Option<String>, after: Option<String>) -> Result<HostSettingValue, ServeError> {
    if let Some(kernel) = crate::todos::try_kernel() {
        return kernel
            .foundation()
            .write_mirror_key(&key, before, after)
            .map_err(|error| ServeError::new(error.code, error.message));
    }
    let key = require_mirror_key(&key).map_err(|message| ServeError::new("forbidden", message))?;
    let home = crate::home_dir::current().ok_or_else(|| ServeError::new("failed", "The data folder is not known yet."))?;
    let value = write_key_in(home, crate::kernel::shell::app_handle(), key, before, after)
        .map_err(|message| ServeError::new("failed", message))?;
    Ok(HostSettingValue { value })
}

pub(crate) fn load_for_sync(app: &AppHandle) -> Result<Option<SyncedSettings>, String> {
    let home = home_dir(app)?;
    load_for_sync_in(&home)
}

pub(crate) fn store_from_sync(
    app: &AppHandle,
    expected: &Map<String, Value>,
    keys: Map<String, Value>,
    meta: &settings_meta::SettingsMeta,
) -> Result<(), String> {
    let home = home_dir(app)?;
    let changes = changed_keys(expected, &keys);
    let removed: Vec<String> = expected.keys().filter(|key| !keys.contains_key(*key)).cloned().collect();
    let switched = Switches::read_from(&keys).changed_since(&Switches::read_from(expected));
    let writing = lock();
    let text = store::store(&home, expected, keys, meta)?;
    let change = crate::kernel::settings_saved(&text);
    drop(writing);
    if changes.is_empty() && removed.is_empty() {
        return Ok(());
    }
    switched.apply();
    crate::kernel::announce(change);
    tell_settings_applied(app, &changes, &removed);
    Ok(())
}

pub(crate) fn tell_a_window(app: &AppHandle, changes: &[SyncedChange]) {
    tell_settings_applied(app, changes, &[]);
}

fn tell_settings_applied(app: &AppHandle, changes: &[SyncedChange], removed: &[String]) {
    let applied: Map<String, Value> = changes.iter().map(|(key, _, after)| (key.clone(), after.clone())).collect();
    let previous: Map<String, Value> =
        changes.iter().filter_map(|(key, before, _)| Some((key.clone(), before.clone()?))).collect();
    let payload = serde_json::json!({ "keys": applied, "previous": previous, "removed": removed });
    if let Some(window) = LISTENING_WINDOWS.into_iter().find(|label| app.get_webview_window(label).is_some()) {
        crate::webview_memory::wake(app, window);
        crate::kernel::send(Target::Window(window), SYNC_APPLIED_EVENT, payload);
        return;
    }
    let fallback = app
        .webview_windows()
        .keys()
        .find(|label| crate::desktop_widgets::geometry::is_desktop_widgets_label(label))
        .cloned();
    if let Some(label) = fallback {
        crate::webview_memory::wake(app, &label);
        let _ = app.emit_to(&label, SYNC_APPLIED_EVENT, payload);
    }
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
