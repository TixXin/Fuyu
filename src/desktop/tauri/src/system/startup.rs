use fuyu_kernel::system::startup;
pub(crate) use fuyu_kernel::system::startup::{migrate_legacy_value, repair_in_background};

use crate::user_error::UserError;

#[tauri::command]
pub async fn get_launch_at_startup() -> Result<bool, UserError> {
    startup::enabled()
}

#[tauri::command]
pub async fn set_launch_at_startup(enabled: bool) -> Result<(), UserError> {
    startup::set_enabled(enabled)
}
