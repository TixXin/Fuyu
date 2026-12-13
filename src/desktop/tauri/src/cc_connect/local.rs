pub(crate) use fuyu_kernel::cc_connect::local::CcConnectStatus;
use fuyu_kernel::cc_connect::{self as kernel, feishu, join_error};

use crate::user_error::UserError;

#[tauri::command]
pub async fn get_cc_connect_status(path: Option<String>) -> Result<CcConnectStatus, UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::local::status(path)).await.map_err(join_error)?
}

#[tauri::command]
pub async fn send_cc_connect_message(path: Option<String>, project: String, session_key: String, text: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::local::send_message(path, project, session_key, text))
        .await
        .map_err(join_error)?
}

#[tauri::command]
pub async fn install_cc_connect() -> Result<String, UserError> {
    kernel::local::install_cc_connect().await
}

#[tauri::command]
pub async fn add_cc_connect_project(
    path: Option<String>,
    project: String,
    agent: String,
    work_dir: String,
    platform: String,
    token: String,
    allow_from: String,
) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::local::add_project(path, project, agent, work_dir, platform, token, allow_from))
        .await
        .map_err(join_error)?
}

#[tauri::command]
pub async fn get_cc_connect_feishu_setup() -> Result<feishu::FeishuProgress, UserError> {
    tauri::async_runtime::spawn_blocking(feishu::progress).await.map_err(join_error)
}

#[tauri::command]
pub async fn cancel_cc_connect_feishu_setup() -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(feishu::cancel).await.map_err(join_error)
}
