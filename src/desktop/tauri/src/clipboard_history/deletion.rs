use fuyu_kernel::clipboard_history::deletion::checked;

use super::{history, ClipboardHistorySnapshot};

#[tauri::command]
pub fn delete_clipboard_history_items(ids: Vec<String>) -> Result<ClipboardHistorySnapshot, String> {
    history()?.delete_items(&checked(ids)?)
}

#[tauri::command]
pub fn restore_clipboard_history_items(ids: Vec<String>) -> Result<ClipboardHistorySnapshot, String> {
    history()?.restore_items(&checked(ids)?)
}
