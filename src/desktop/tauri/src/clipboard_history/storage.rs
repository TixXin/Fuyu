use super::ClipboardHistorySnapshot;

#[tauri::command]
pub fn dismiss_clipboard_storage_notice() -> Result<ClipboardHistorySnapshot, String> {
    super::history()?.dismiss_storage_notice()
}

pub(crate) fn settle_for_backup() {
    if !super::is_loaded() {
        return;
    }
    if let Ok(core) = super::history() {
        if let Err(error) = core.checkpoint() {
            eprintln!("clipboard history: could not settle the database before the backup: {error}");
        }
    }
}
