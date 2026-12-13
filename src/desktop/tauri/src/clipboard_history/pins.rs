pub(crate) use fuyu_kernel::clipboard_history::pins::checked_key;
use super::{history, ClipboardHistorySnapshot};

#[tauri::command]
pub fn set_clipboard_pin_key(id: String, key: Option<String>) -> Result<ClipboardHistorySnapshot, String> {
    history()?.set_pin_key(&id, key)
}

#[tauri::command]
pub fn set_clipboard_pin_order(ids: Vec<String>) -> Result<ClipboardHistorySnapshot, String> {
    history()?.set_pin_order(&ids)
}
