use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

pub(super) use fuyu_kernel::clipboard_history::deletion::Removed;
use fuyu_kernel::clipboard_history::deletion::{checked, put_back, take_items};
use super::{service, ClipboardHistoryService, ClipboardHistorySnapshot};

const UNDO_WINDOW: Duration = Duration::from_secs(10);

static DELETE_GENERATION: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub fn delete_clipboard_history_items(ids: Vec<String>) -> Result<ClipboardHistorySnapshot, String> {
    service()?.delete_items(&checked(ids)?)
}

#[tauri::command]
pub fn restore_clipboard_history_items(ids: Vec<String>) -> Result<ClipboardHistorySnapshot, String> {
    service()?.restore_items(&checked(ids)?)
}

impl ClipboardHistoryService {
    pub(super) fn delete_items(&self, ids: &[String]) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        let state_ref = &mut *state;
        let removed = take_items(&mut state_ref.items, ids);
        let mut sync_changed = false;
        if !removed.is_empty() {
            sync_changed = crate::sync::clock::with(|clock, wall| {
                super::favorites_sync::on_items_removed(&removed, &state_ref.items, &mut state_ref.favorite_tombstones, clock, wall)
            });
            for (earlier, _) in std::mem::replace(&mut state_ref.recently_deleted, removed) {
                self.remove_item_files(&earlier);
            }
            self.persist_locked(&state)?;
            let generation = DELETE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
            std::thread::spawn(move || {
                std::thread::sleep(UNDO_WINDOW);
                if let Ok(service) = super::service() {
                    service.forget_deleted(generation);
                }
            });
        }
        let snapshot = Self::snapshot_locked(&state);
        drop(state);

        self.emit_changed();
        if sync_changed {
            crate::sync::notify_local_change();
        }
        Ok(snapshot)
    }

    pub(super) fn restore_items(&self, ids: &[String]) -> Result<ClipboardHistorySnapshot, String> {
        let mut guard = self.state.lock().map_err(|error| error.to_string())?;
        let state = &mut *guard;
        let mut sync_changed = false;
        if put_back(&mut state.items, &mut state.recently_deleted, ids) {
            sync_changed = crate::sync::clock::with(|clock, wall| {
                super::favorites_sync::on_items_restored(&mut state.items, ids, &mut state.favorite_tombstones, clock, wall)
            });
            self.persist_locked(state)?;
        }
        let snapshot = Self::snapshot_locked(state);
        drop(guard);

        self.emit_changed();
        if sync_changed {
            crate::sync::notify_local_change();
        }
        Ok(snapshot)
    }

    fn forget_deleted(&self, generation: u64) {
        if DELETE_GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        let Ok(mut state) = self.state.lock() else { return };
        for (item, _) in std::mem::take(&mut state.recently_deleted) {
            self.remove_item_files(&item);
        }
    }
}
