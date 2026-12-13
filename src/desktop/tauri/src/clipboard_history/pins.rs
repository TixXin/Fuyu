pub(crate) use fuyu_kernel::clipboard_history::pins::{apply_order, assign_key, checked_key};
use super::{service, ClipboardHistoryItem, ClipboardHistoryService, ClipboardHistorySnapshot};

const MAX_ORDER_IDS: usize = 1_000;

#[tauri::command]
pub fn set_clipboard_pin_key(id: String, key: Option<String>) -> Result<ClipboardHistorySnapshot, String> {
    let key = match key {
        Some(key) => Some(checked_key(&key)?),
        None => None,
    };
    service()?.update_pins(|items| assign_key(items, &id, key))
}

#[tauri::command]
pub fn set_clipboard_pin_order(ids: Vec<String>) -> Result<ClipboardHistorySnapshot, String> {
    if ids.len() > MAX_ORDER_IDS {
        return Err(format!("Too many entries at once (at most {MAX_ORDER_IDS})."));
    }
    service()?.update_pins(|items| {
        apply_order(items, &ids);
        Ok(())
    })
}

impl ClipboardHistoryService {
    fn update_pins(&self, change: impl FnOnce(&mut [ClipboardHistoryItem]) -> Result<(), String>) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let state_ref = &mut *state;
        let before = super::favorites_sync::snapshot_pins(&state_ref.items);
        change(&mut state_ref.items)?;
        let sync_changed = crate::sync::clock::with(|clock, wall| {
            super::favorites_sync::on_pins_updated(&before, &mut state_ref.items, &mut state_ref.favorite_tombstones, clock, wall)
        });
        self.persist_locked(&state)?;
        let snapshot = Self::snapshot_locked(&state);
        drop(state);

        self.emit_changed();
        if sync_changed {
            crate::sync::notify_local_change();
        }
        Ok(snapshot)
    }
}
