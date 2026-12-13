use fuyu_kernel::system_widgets::{
    commands::empty_top_memory_apps,
    memory_apps::{allowed_window_label, execute_trim},
};
pub(crate) use fuyu_kernel::system_widgets::memory_apps::{snapshot_top_apps, trim_background_apps, MemoryTrimResult, TopMemoryApp};
use tauri::WebviewWindow;

use crate::{platform::memory_processes, user_error::UserError};

#[tauri::command]
pub async fn get_top_memory_apps() -> serde_json::Value {
    tauri::async_runtime::spawn_blocking(|| crate::kernel::system_table::call("get_top_memory_apps"))
        .await
        .unwrap_or_else(|_| serde_json::to_value(empty_top_memory_apps()).unwrap_or_default())
}

#[tauri::command]
pub async fn trim_memory_apps(window: WebviewWindow, app_key: Option<String>) -> Result<MemoryTrimResult, UserError> {
    if !allowed_window_label(window.label()) {
        return Err(UserError::new("internal", "This window cannot trim background memory.").detail(format!("window={}", window.label())));
    }
    let self_pid = std::process::id();
    tauri::async_runtime::spawn_blocking(move || {
        let processes = memory_processes::list_processes();
        let protection = memory_processes::window_protection(self_pid);
        execute_trim(
            &processes,
            self_pid,
            &protection,
            app_key.as_deref(),
            memory_processes::trim_supported(),
            memory_processes::trim_process,
        )
    })
    .await
    .map_err(|error| UserError::new("systemWidgets.trimFailed", "Could not trim background memory.").detail(error))?
}
