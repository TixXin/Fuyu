use std::path::PathBuf;

pub(crate) use fuyu_kernel::plugin_kernel::node_import::NodeArchiveGuide;
use fuyu_kernel::plugin_kernel::node_import::{guide_from, map_import_error, require_trusted_import_window};
use plugin_base::{import_node_archive, official_download, DownloadError, ImportError};
use tauri::{AppHandle, WebviewWindow};

use crate::user_error::UserError;

#[tauri::command]
pub(crate) fn get_plugin_host_node_archive() -> Result<NodeArchiveGuide, UserError> {
    let download = official_download(None).map_err(|error| match error {
        DownloadError::Unsupported { os, arch } => map_import_error(ImportError::Unsupported { os, arch }),
        other => UserError::new("internal", "Could not read Node.js archive metadata.").detail(other),
    })?;
    Ok(guide_from(&download))
}

#[tauri::command]
pub(crate) async fn import_plugin_host_node(app: AppHandle, window: WebviewWindow, path: String) -> Result<bool, UserError> {
    require_trusted_import_window(window.label())?;
    let trimmed = path.trim().to_owned();
    if trimmed.is_empty() {
        return Err(UserError::new("pluginsV3.nodeImportBroken", "No archive path was provided."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::home_dir::fuyu_home(tauri::Manager::path(&app)).map_err(|error| {
            UserError::new("pluginsV3.nodeImportDisk", "Could not locate Fuyu's data folder.").arg("path", ".fuyu").detail(error)
        })?;
        let download = official_download(None).map_err(|error| match error {
            DownloadError::Unsupported { os, arch } => map_import_error(ImportError::Unsupported { os, arch }),
            other => UserError::new("internal", "Could not read Node.js archive metadata.").detail(other),
        })?;
        import_node_archive(&home, &PathBuf::from(&trimmed), &download).map_err(map_import_error)?;
        Ok(super::node_status::gate().retry())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}
