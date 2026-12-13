use tauri::AppHandle;

use crate::user_error::UserError;

pub(crate) use fuyu_kernel::system::settings_backup::write_new_file;

#[tauri::command]
pub fn save_settings_backup(file_name: String, content: String) -> Result<String, UserError> {
    fuyu_kernel::system::settings_backup::save_settings_backup(file_name, content)
}

#[tauri::command]
pub fn restart_island(app: AppHandle) {
    app.restart();
}
