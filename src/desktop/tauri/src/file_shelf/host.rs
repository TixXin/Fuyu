use plugin_base::{host_service, ServeError};
use serde::Serialize;

use crate::user_error::UserError;
use super::{add_paths, drag_paths_for_host, notify_island, service, FileShelfSnapshot, MAX_PATHS};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FileShelfDragResult {
    dropped: bool,
}

#[host_service("fileShelf.list")]
fn list_for_host() -> Result<FileShelfSnapshot, UserError> {
    service()?.update(|items| items)
}

#[host_service("fileShelf.add")]
fn add_for_host(paths: Vec<String>) -> Result<FileShelfSnapshot, ServeError> {
    if !(1..=MAX_PATHS).contains(&paths.len()) {
        return Err(ServeError::bad_params("fileShelf.add", format!("paths must hold 1-{MAX_PATHS} paths")));
    }
    let snapshot = add_paths(&paths).map_err(|error| ServeError::new("failed", error.to_string()))?;
    notify_island();
    Ok(snapshot)
}

#[host_service("fileShelf.drag")]
async fn drag_for_host(paths: Vec<String>) -> Result<FileShelfDragResult, ServeError> {
    if !(1..=MAX_PATHS).contains(&paths.len()) {
        return Err(ServeError::bad_params("fileShelf.drag", format!("paths must hold 1-{MAX_PATHS} paths")));
    }
    let dropped = drag_paths_for_host(paths).await.map_err(|error| ServeError::new("failed", error))?;
    Ok(FileShelfDragResult { dropped })
}
