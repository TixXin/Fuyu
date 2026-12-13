use std::sync::{Mutex, PoisonError};

pub(super) use fuyu_kernel::clipboard_history::edit::{apply_edit, apply_undo, Edit, UNDO_WINDOW_MS};
pub(crate) use fuyu_kernel::clipboard_history::edit::text_hash;
use super::{current_unix_millis, service, ClipboardHistorySnapshot};

static LAST_EDIT: Mutex<Option<Edit>> = Mutex::new(None);

pub(super) fn remember(edit: Edit) {
    *LAST_EDIT.lock().unwrap_or_else(PoisonError::into_inner) = Some(edit);
}

#[tauri::command]
pub fn edit_clipboard_history_text(id: String, text: String) -> Result<ClipboardHistorySnapshot, String> {
    let service = service()?;
    let mut state = service.state.lock().map_err(|error| error.to_string())?;
    let state_ref = &mut *state;
    let (secrets, limit) = (state_ref.settings.secrets, state_ref.settings.privacy.max_text_bytes());
    let Some(edit) = apply_edit(&mut state_ref.items, &id, &text, secrets, limit, current_unix_millis())? else {
        return Ok(super::ClipboardHistoryService::snapshot_locked(&state));
    };
    let sync_changed = state_ref
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .is_some_and(|after| {
            crate::sync::clock::with(|clock, wall| {
                super::favorites_sync::on_item_edited(edit.before(), after, &mut state_ref.favorite_tombstones, clock, wall)
            })
        });
    service.persist_locked(&state)?;
    let snapshot = super::ClipboardHistoryService::snapshot_locked(&state);
    drop(state);
    remember(edit);
    service.emit_changed();
    if sync_changed {
        crate::sync::notify_local_change();
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn undo_clipboard_history_edit(id: String) -> Result<ClipboardHistorySnapshot, String> {
    let service = service()?;
    let mut last = LAST_EDIT.lock().unwrap_or_else(PoisonError::into_inner);
    let edit = last.as_ref().ok_or_else(|| "There is no edit to undo.".to_string())?;
    let mut state = service.state.lock().map_err(|error| error.to_string())?;
    let state_ref = &mut *state;
    let undone = apply_undo(&mut state_ref.items, &id, edit, current_unix_millis())?;
    let sync_changed = state_ref
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .is_some_and(|after| {
            crate::sync::clock::with(|clock, wall| {
                super::favorites_sync::on_item_edited(&undone, after, &mut state_ref.favorite_tombstones, clock, wall)
            })
        });
    *last = None;
    drop(last);
    service.persist_locked(&state)?;
    let snapshot = super::ClipboardHistoryService::snapshot_locked(&state);
    drop(state);
    service.emit_changed();
    if sync_changed {
        crate::sync::notify_local_change();
    }
    if let Some(image) = undone.image {
        super::edit_image::remove_if_unused(&image);
    }
    Ok(snapshot)
}
