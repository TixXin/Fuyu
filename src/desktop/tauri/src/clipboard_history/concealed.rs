use fuyu_kernel::clipboard_history::concealed;

pub(crate) fn write_concealed_text(text: &str) -> Result<(), String> {
    concealed::remember(text, super::current_unix_millis());
    super::clipboard_io::retry_clipboard_write("set concealed clipboard text", || super::system::write_concealed_text(text))
}

#[tauri::command]
pub async fn copy_concealed_text(text: String) -> Result<(), String> {
    if text.trim().is_empty() {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || write_concealed_text(&text))
        .await
        .map_err(|error| format!("Could not finish copying text: {error}"))?
}
