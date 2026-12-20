use std::{path::PathBuf, thread, time::Duration};

use fuyu_kernel::plugin_kernel::node_import::require_trusted_import_window;
#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::package_open::split_all_opened_urls;
pub(crate) use fuyu_kernel::plugin_kernel::package_open::{
    find_all_in_args, PendingPluginPackage, PLUGIN_PACKAGE_OPEN_EVENT,
};
use fuyu_kernel::plugin_kernel::package_open::{
    enqueue_pending_paths, read_package_file, read_package_files, take_pending_path_for_window,
    take_pending_paths_for_window,
};
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::user_error::UserError;

const COLD_START_DELAY: Duration = Duration::from_millis(1500);
#[cfg(target_os = "macos")]
const COLD_START_WINDOW: Duration = Duration::from_secs(5);
#[cfg(target_os = "macos")]
static STARTED_AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

pub(crate) fn mark_started() {
    #[cfg(target_os = "macos")]
    {
        let _ = STARTED_AT.get_or_init(std::time::Instant::now);
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (packages, rest) = split_all_opened_urls(urls);
    if !packages.is_empty() {
        let cold_start = STARTED_AT.get().is_some_and(|at| at.elapsed() < COLD_START_WINDOW);
        open_many(app, packages, cold_start);
    }
    rest
}

pub(crate) fn open_many(app: &AppHandle, paths: Vec<PathBuf>, cold_start: bool) {
    if paths.is_empty() {
        return;
    }
    enqueue_pending_paths(paths);
    let app = app.clone();
    let spawned = thread::Builder::new().name("plugin-package-open".into()).spawn(move || {
        if cold_start {
            thread::sleep(COLD_START_DELAY);
        }
        if let Err(error) = crate::settings_window::open_section(&app, "pluginsV3") {
            eprintln!("could not open settings window for plugin package: {error}");
            return;
        }
        let _ = app.emit_to(crate::settings_window::WINDOW_LABEL, PLUGIN_PACKAGE_OPEN_EVENT, ());
    });
    if let Err(error) = spawned {
        eprintln!("could not open a plugin package: {error}");
    }
}

#[tauri::command]
pub(crate) async fn take_pending_plugin_package(
    window: WebviewWindow,
) -> Result<Option<PendingPluginPackage>, UserError> {
    let Some(path) = take_pending_path_for_window(window.label())? else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        read_package_file(&path).map_err(|reason| UserError::new("internal", reason))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
    .map(Some)
}

#[tauri::command]
pub(crate) async fn take_pending_plugin_packages(
    window: WebviewWindow,
) -> Result<Vec<PendingPluginPackage>, UserError> {
    let paths = take_pending_paths_for_window(window.label())?;
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        read_package_files(&paths).map_err(|reason| UserError::new("internal", reason))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub(crate) async fn read_plugin_package_files(
    window: WebviewWindow,
    paths: Vec<String>,
) -> Result<Vec<PendingPluginPackage>, UserError> {
    require_trusted_import_window(window.label())?;
    let trimmed: Vec<PathBuf> = paths
        .into_iter()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .collect();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        read_package_files(&trimmed).map_err(|reason| UserError::new("internal", reason))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}
