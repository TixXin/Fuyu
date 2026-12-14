use arboard::Clipboard;
#[cfg(target_os = "macos")]
use arboard::SetExtApple;
#[cfg(windows)]
use arboard::SetExtWindows;
use fuyu_kernel::local_api::{self, LocalApiInfo};

#[tauri::command]
pub fn get_local_api_info() -> Result<LocalApiInfo, String> {
    local_api::info()
}

#[tauri::command]
pub async fn reset_local_api_token() -> Result<LocalApiInfo, String> {
    local_api::reset_token()
}

#[tauri::command]
pub async fn copy_local_api_token() -> Result<(), String> {
    let token = local_api::token_to_copy()?;
    let mut clipboard = Clipboard::new().map_err(|error| format!("Could not open the clipboard: {error}"))?;
    let set = clipboard.set();
    #[cfg(windows)]
    let set = set.exclude_from_monitoring();
    #[cfg(target_os = "macos")]
    let set = set.exclude_from_history();
    set.text(token).map_err(|error| format!("Could not write the clipboard: {error}"))
}
