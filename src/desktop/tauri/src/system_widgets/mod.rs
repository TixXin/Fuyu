pub(crate) mod memory_apps;

use fuyu_kernel::system_widgets::{apps, launch};
pub use fuyu_kernel::system_widgets::{read_stats, SystemStats};

use crate::user_error::UserError;

#[tauri::command]
pub async fn get_system_stats() -> serde_json::Value {
    crate::kernel::system_table::call("get_system_stats")
}

pub(crate) fn launch_quick_target(target: &str) -> Result<(), String> {
    if !launch::is_target(target) {
        return Err(format!("Unknown quick launch item: {target}"));
    }
    launch::launch(target)
}

pub(crate) fn launch_app_by_path(path: &str) -> Result<(), String> {
    if !apps::is_app(path) {
        return Err(format!("Not a launchable application: {path}"));
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn launch_quick_app(target: String) -> Result<(), UserError> {
    if !launch::is_target(&target) {
        return Err(UserError::new("quickLaunch.target", "Unknown quick launch item.").arg("target", target));
    }
    launch::launch(&target).map_err(|error| UserError::new("quickLaunch.failed", "Could not open the program.").detail(error))
}

#[tauri::command]
pub async fn quick_app_info(path: String) -> Result<apps::QuickAppInfo, UserError> {
    apps::info(&path).ok_or_else(|| UserError::new("quickLaunch.notApp", "This isn't an app that can be opened.").arg("path", path))
}

#[tauri::command]
pub async fn launch_quick_app_path(path: String) -> Result<(), UserError> {
    if !apps::is_app(&path) {
        return Err(UserError::new("quickLaunch.notApp", "This isn't an app that can be opened.").arg("path", path));
    }
    tauri_plugin_opener::open_path(&path, None::<&str>)
        .map_err(|error| UserError::new("quickLaunch.failed", "Could not open the program.").detail(error.to_string()))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::system_widgets::get_system_stats,
            crate::system_widgets::launch_quick_app,
            crate::system_widgets::quick_app_info,
            crate::system_widgets::launch_quick_app_path,
            crate::system_widgets::memory_apps::get_top_memory_apps,
            crate::system_widgets::memory_apps::trim_memory_apps,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
