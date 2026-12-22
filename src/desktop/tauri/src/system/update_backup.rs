use std::{collections::BTreeMap, path::{Path, PathBuf}};

use fuyu_kernel::system::update_backup::{self as backup, store, BackupList, BackupSummary};
use tauri::AppHandle;

use crate::{clipboard_history::settle_clipboard_history_for_backup, user_error::UserError};

fn internal(error: impl std::fmt::Display) -> UserError {
    UserError::new("internal", "Something went wrong inside the island.").detail(error)
}

fn home(app: &AppHandle) -> Result<PathBuf, UserError> {
    crate::home_dir::fuyu_home(tauri::Manager::path(app)).map_err(internal)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, UserError> + Send + 'static) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(internal)?
}

#[tauri::command]
pub async fn update_backup_create(app: AppHandle, to_version: String, local_storage: String) -> Result<BackupSummary, UserError> {
    let home = home(&app)?;
    let from_version = app.package_info().version.to_string();
    blocking(move || backup::create(&home, &from_version, &to_version, &local_storage, settle_clipboard_history_for_backup)).await
}

#[tauri::command]
pub async fn update_backup_list(app: AppHandle) -> Result<BackupList, UserError> {
    let home = home(&app)?;
    blocking(move || Ok(store::list(&home))).await
}

#[tauri::command]
pub async fn update_backup_restore(app: AppHandle, id: String) -> Result<BTreeMap<String, String>, UserError> {
    let home = home(&app)?;
    blocking(move || store::prepare_restore(&home, &id)).await
}

#[tauri::command]
pub async fn update_backup_cancel_restore(app: AppHandle) -> Result<(), UserError> {
    let home = home(&app)?;
    blocking(move || store::cancel_restore(&home)).await
}

pub(crate) fn create_from_settings_file(app: &AppHandle, to_version: &str) -> Result<BackupSummary, UserError> {
    let from_version = app.package_info().version.to_string();
    backup::create_from_settings_file(&home(app)?, &from_version, to_version, settle_clipboard_history_for_backup)
}

pub(crate) fn create_before_sync(home: &Path, app_version: &str) -> Result<(), String> {
    backup::create_before_sync(home, app_version, settle_clipboard_history_for_backup)
}

pub(crate) fn apply_pending_restore() {
    if let Some(home) = crate::home_dir::current() {
        backup::apply_pending_restore(home);
    }
}
