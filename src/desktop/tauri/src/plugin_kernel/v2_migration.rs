use tauri::{AppHandle, Emitter};

use crate::user_error::UserError;

pub(crate) use fuyu_kernel::plugin_kernel::v2_migration::{dismiss, migrate_and_scan, V2MigrationSnapshot, CHANGED_EVENT};

#[tauri::command]
pub(crate) async fn get_v2_plugin_migration(app: AppHandle) -> V2MigrationSnapshot {
    let Ok(home) = crate::home_dir::fuyu_home(tauri::Manager::path(&app)) else {
        return V2MigrationSnapshot::default();
    };
    tauri::async_runtime::spawn_blocking(move || migrate_and_scan(&home))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn dismiss_v2_plugin_migration(app: AppHandle, target: String) -> Result<V2MigrationSnapshot, UserError> {
    let home = crate::home_dir::fuyu_home(tauri::Manager::path(&app))
        .map_err(|detail| UserError::new("pluginsV3.migrationSave", "Could not locate the Fuyu data folder.").detail(detail.to_string()))?;
    let snapshot = tauri::async_runtime::spawn_blocking(move || dismiss(&home, &target))
        .await
        .map_err(|detail| UserError::new("pluginsV3.migrationSave", "Could not save the plugin migration state.").detail(detail.to_string()))??;
    let _ = app.emit(CHANGED_EVENT, &snapshot);
    Ok(snapshot)
}
