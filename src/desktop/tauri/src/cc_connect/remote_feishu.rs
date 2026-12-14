use fuyu_kernel::cc_connect::{join_error, remote_feishu as kernel};
pub(crate) use kernel::FeishuProgress;

use crate::user_error::UserError;

#[tauri::command]
pub async fn start_cc_connect_remote_feishu_setup(host: String, path: Option<String>, project: String, agent: String, work_dir: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || kernel::start_setup(host, path, project, agent, work_dir)).await.map_err(join_error)?
}

#[tauri::command]
pub async fn get_cc_connect_remote_feishu_setup() -> Result<FeishuProgress, UserError> {
    Ok(kernel::setup_progress())
}

#[tauri::command]
pub async fn cancel_cc_connect_remote_feishu_setup() -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(kernel::cancel_setup).await.map_err(join_error)?
}
