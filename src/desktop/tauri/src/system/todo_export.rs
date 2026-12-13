pub(crate) use fuyu_kernel::system::todo_export::{default_directory_for, legacy_default_directory};
pub use fuyu_kernel::system::todo_export::SaveTodoMarkdownResult;

#[tauri::command]
pub fn save_todo_markdown(
    directory: String,
    date: String,
    content: String,
) -> Result<SaveTodoMarkdownResult, String> {
    fuyu_kernel::system::todo_export::save_todo_markdown(directory, date, content)
}

#[tauri::command]
pub fn get_default_todo_save_directory(app: tauri::AppHandle) -> Result<String, String> {
    use tauri::Manager;
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let app_data = app.path().app_data_dir().map_err(|error| error.to_string())?;
    let directory = default_directory_for(&home, &app_data)?;
    Ok(directory.to_string_lossy().to_string())
}

#[tauri::command]
pub fn get_legacy_todo_save_directory() -> Result<String, String> {
    Ok(legacy_default_directory()?.to_string_lossy().to_string())
}
