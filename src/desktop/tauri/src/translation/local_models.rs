use fuyu_kernel::translation::local_models::LocalServer;

use crate::user_error::UserError;

#[tauri::command]
pub async fn detect_local_models() -> Result<Vec<LocalServer>, UserError> {
    fuyu_kernel::translation::local_models::detect_local_models().await
}
