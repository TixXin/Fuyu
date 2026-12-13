use tauri::AppHandle;

pub use fuyu_kernel::system::app_usage::ProcessUsage;

#[tauri::command]
pub async fn get_app_usage(app: AppHandle) -> Vec<ProcessUsage> {
    tauri::async_runtime::spawn_blocking(move || fuyu_kernel::system::app_usage::read(&webview_processes(&app)))
        .await
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn webview_processes(app: &AppHandle) -> Vec<u32> {
    crate::macos::webview_processes::process_ids(app)
}

#[cfg(not(target_os = "macos"))]
fn webview_processes(_app: &AppHandle) -> Vec<u32> {
    Vec::new()
}
