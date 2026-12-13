use tauri::{AppHandle, Manager};

#[allow(unused_imports)]
pub use fuyu_kernel::agent_status::reply_marker::{PromptFile, ReplyMarkerState};
pub(crate) use fuyu_kernel::agent_status::reply_marker::upgrade_installed;

#[tauri::command]
pub async fn get_reply_marker_state() -> Result<ReplyMarkerState, String> {
    tauri::async_runtime::spawn_blocking(fuyu_kernel::agent_status::reply_marker::read_state_now)
        .await
        .map_err(|error| format!("Failed to join the reply marker task: {error}"))?
}

#[tauri::command]
pub async fn set_reply_marker(app: AppHandle, enabled: bool) -> Result<ReplyMarkerState, String> {
    let app_dir = crate::home_dir::fuyu_home(app.path()).ok();
    tauri::async_runtime::spawn_blocking(move || {
        fuyu_kernel::agent_status::reply_marker::set_state_in(app_dir.as_deref(), enabled)
    })
    .await
    .map_err(|error| format!("Failed to join the reply marker task: {error}"))?
}
