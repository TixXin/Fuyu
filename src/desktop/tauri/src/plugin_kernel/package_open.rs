use std::{path::PathBuf, thread, time::Duration};

use tauri::{AppHandle, Emitter};

pub(crate) use fuyu_kernel::plugin_kernel::package_open::{
    find_in_args, PendingPluginPackage, PLUGIN_PACKAGE_OPEN_EVENT,
};
use fuyu_kernel::plugin_kernel::package_open::{
    read_package_file, store_pending_path, take_pending_path,
};
#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::package_open::split_opened_urls;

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
    let (package, rest) = split_opened_urls(urls);
    if let Some(path) = package {
        let cold_start = STARTED_AT.get().is_some_and(|at| at.elapsed() < COLD_START_WINDOW);
        open(app, path, cold_start);
    }
    rest
}

pub(crate) fn open(app: &AppHandle, path: PathBuf, cold_start: bool) {
    store_pending_path(path);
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
pub(crate) async fn take_pending_plugin_package() -> Result<Option<PendingPluginPackage>, String> {
    let Some(path) = take_pending_path() else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || read_package_file(&path))
        .await
        .map_err(|error| error.to_string())?
        .map(Some)
}
