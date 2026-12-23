use std::{collections::BTreeMap, path::{Path, PathBuf}};

use fuyu_kernel::{settings_file::newer_values::PutBack, system::update_backup::{
    self as backup, put_back_reminder, rollback, startup_reminder, store, AtStartup, BackupList, BackupSummary, Rollback, RollbackState,
}};
use serde::Deserialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{clipboard_history::settle_clipboard_history_for_backup, user_error::UserError};

const ROLLBACK_FAILED_EVENT: &str = "update-rollback-failed";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackRequest {
    to_version: String,
    local_storage: String,
}

fn internal(error: impl std::fmt::Display) -> UserError {
    UserError::new("internal", "Something went wrong inside the island.").detail(error)
}

fn home(app: &AppHandle) -> Result<PathBuf, UserError> {
    crate::home_dir::fuyu_home(app.path()).map_err(internal)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, UserError> + Send + 'static) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(internal)?
}

#[tauri::command]
pub async fn update_backup_create(
    app: AppHandle,
    to_version: String,
    local_storage: String,
    keep_id: Option<String>,
) -> Result<BackupSummary, UserError> {
    let home = home(&app)?;
    let from_version = app.package_info().version.to_string();
    blocking(move || {
        backup::create(&home, &from_version, &to_version, &local_storage, keep_id.as_deref(), settle_clipboard_history_for_backup)
    })
    .await
}

#[tauri::command]
pub async fn update_backup_list(app: AppHandle) -> Result<BackupList, UserError> {
    let home = home(&app)?;
    blocking(move || Ok(store::list(&home))).await
}

#[tauri::command]
pub async fn update_backup_restore(
    app: AppHandle,
    id: String,
    local_storage: Option<String>,
    rollback: Option<RollbackRequest>,
) -> Result<BTreeMap<String, String>, UserError> {
    let home = home(&app)?;
    let from_version = app.package_info().version.to_string();
    blocking(move || match rollback {
        Some(RollbackRequest { to_version, local_storage }) => {
            rollback::prepare(&home, &id, &Rollback { from_version, to_version }, &local_storage)
        }
        None => rollback::prepare_restore(&home, &id, &from_version, local_storage.as_deref()),
    })
    .await
}

#[tauri::command]
pub async fn update_backup_rollback_state(app: AppHandle) -> Result<RollbackState, UserError> {
    let home = home(&app)?;
    blocking(move || Ok(rollback::state(&home))).await
}

#[tauri::command]
pub async fn update_backup_page_not_put_back(app: AppHandle) -> Result<(), UserError> {
    let home = home(&app)?;
    blocking(move || {
        backup::page_not_put_back(&home);
        Ok(())
    })
    .await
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

pub(crate) fn apply_pending_restore(app: &AppHandle) -> AtStartup {
    match crate::home_dir::current() {
        Some(home) => {
            let outcome = backup::apply_pending_restore(home, &app.package_info().version.to_string());
            super::update_switched::settle_at_startup(app, home);
            outcome
        }
        None => AtStartup::Nothing,
    }
}

pub(crate) fn rollback_failed(app: &AppHandle, asking_window_closed: bool, to_version: &str) {
    if let Ok(home) = home(app) {
        rollback::give_up(&home);
        super::update_switched::install_failed(app, &home);
    }
    if let Err(error) = app.emit(ROLLBACK_FAILED_EVENT, ()) {
        eprintln!("could not tell the windows that going back failed: {error}");
    }
    if asking_window_closed {
        tell_outcome(&AtStartup::RollbackUnfinished(to_version.to_owned()));
    }
}

pub(crate) fn put_back_newer_values(app: &AppHandle) -> PutBack {
    let app_data = crate::home_dir::app_data_dir(&app.config().identifier).or_else(|| app.path().app_data_dir().ok());
    let folders = crate::home_dir::current().zip(app_data);
    folders.map(|(home, app_data)| backup::put_back_newer_values(home, &app_data)).unwrap_or_default()
}

pub(crate) fn tell_outcome(outcome: &AtStartup) {
    if let Some(reminder) = startup_reminder(outcome, crate::kernel::locale()) {
        crate::kernel::outlet::push(reminder);
    }
}

pub(crate) fn tell_put_back(done: &PutBack) {
    if let Some(reminder) = put_back_reminder(done, crate::kernel::locale()) {
        crate::kernel::outlet::push(reminder);
    }
}
