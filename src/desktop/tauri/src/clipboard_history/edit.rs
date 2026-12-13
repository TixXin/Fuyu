pub(crate) use fuyu_kernel::clipboard_history::edit::text_hash;
pub(super) use fuyu_kernel::clipboard_history::edit::UNDO_WINDOW_MS;
use super::{history, ClipboardHistorySnapshot};

#[tauri::command]
pub fn edit_clipboard_history_text(id: String, text: String) -> Result<ClipboardHistorySnapshot, String> {
    history()?.edit_text(&id, &text)
}

#[tauri::command]
pub fn undo_clipboard_history_edit(id: String) -> Result<ClipboardHistorySnapshot, String> {
    history()?.undo_edit(&id)
}
