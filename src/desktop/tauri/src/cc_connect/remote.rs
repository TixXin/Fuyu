use fuyu_kernel::cc_connect::{self as kernel, join_error, remote_install::RemoteInstall, remote::RemoteStatus};

use crate::user_error::UserError;

#[tauri::command]
pub async fn get_cc_connect_remote_status(host: String, path: Option<String>) -> Result<RemoteStatus, UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::remote::status(&host, path.as_deref())).await.map_err(join_error)?
}

#[tauri::command]
pub async fn send_cc_connect_remote_message(host: String, path: Option<String>, project: String, session_key: String, text: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::remote::send_message(&host, path.as_deref(), &project, &session_key, &text))
        .await
        .map_err(join_error)?
}

#[tauri::command]
pub async fn install_cc_connect_remote(host: String, path: Option<String>) -> Result<RemoteInstall, UserError> {
    kernel::remote::install_remote(host, path).await
}

#[tauri::command]
pub async fn add_cc_connect_remote_project(
    host: String,
    project: String,
    agent: String,
    work_dir: String,
    platform: String,
    token: String,
    allow_from: String,
) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::remote::add_project(&host, &project, &agent, &work_dir, &platform, &token, &allow_from))
        .await
        .map_err(join_error)?
}

#[tauri::command]
pub async fn restart_cc_connect_remote(host: String, path: Option<String>) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::remote::restart(&host, path.as_deref())).await.map_err(join_error)?
}
