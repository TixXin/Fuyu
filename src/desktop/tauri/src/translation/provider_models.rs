use crate::user_error::UserError;

#[tauri::command]
pub async fn list_provider_models(provider: Option<String>, base_url: Option<String>) -> Result<Vec<String>, UserError> {
    fuyu_kernel::translation::provider_models::list_provider_models(super::hooks(), provider, base_url).await
}
