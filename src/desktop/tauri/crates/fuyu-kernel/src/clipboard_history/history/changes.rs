use std::sync::{atomic::Ordering, PoisonError};

use plugin_base::ServeError;

use super::super::{
    current_unix_millis,
    deletion::{put_back, take_items},
    edit::{apply_edit, apply_undo},
    edit_image::{apply_image_edit, editable, image_hash, remove_unused},
    favorites_sync, note_tags,
    pins::{apply_order, assign_key, checked_key},
    settings::WindowSettings,
    ClipboardHistoryImage, ClipboardHistoryItem, ClipboardHistorySettings,
};
use super::{ClipboardHistorySnapshot, HistoryCore, UNDO_DELETE_WINDOW};
use crate::sync::clock;

const MAX_ORDER_IDS: usize = 1_000;

pub struct ImageReplaced {
    pub snapshot: ClipboardHistorySnapshot,
    pub ocr_path: Option<String>,
    pub old_image: Option<ClipboardHistoryImage>,
}

impl HistoryCore {
    pub fn apply_settings(&self, settings: ClipboardHistorySettings) -> Result<(ClipboardHistorySnapshot, WindowSettings, WindowSettings), String> {
        let mut state = self.lock()?;
        let windows_before = state.settings.windows;
        state.settings = settings.normalized();
        self.enforce_limit_locked(&mut state);
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        let windows_after = state.settings.windows;
        Ok((snapshot, windows_before, windows_after))
    }

    pub fn toggle_favorite(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let state_ref = &mut *state;
        let item = state_ref
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "Clipboard history item was not found.".to_string())?;
        item.favorite = !item.favorite;
        let sync_changed = clock::with(|clock, wall| favorites_sync::on_favorite_toggled(item, &mut state_ref.favorite_tombstones, clock, wall));
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub fn set_note(&self, id: &str, note: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let item = state
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "Clipboard history item was not found.".to_string())?;
        let (old_note, old_tags) = (item.note.clone(), item.tags.clone());
        let (note, tags) = note_tags::split_note_tags(note);
        item.note = note;
        item.tags = tags;
        let sync_changed = clock::with(|clock, wall| favorites_sync::on_note_changed(item, &old_note, &old_tags, clock, wall));
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub fn clear(&self) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let (kept, cleared): (Vec<_>, Vec<_>) = std::mem::take(&mut state.items).into_iter().partition(|item| item.favorite);
        state.items = kept;
        state.remove_unused_files(&cleared);
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);
        self.flush()?;
        if let Err(error) = self.checkpoint() {
            eprintln!("clipboard history: could not fold cleared entries out of the log: {error}");
        }

        self.emit_changed();
        Ok(snapshot)
    }

    pub fn delete_items(&self, ids: &[String]) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let state_ref = &mut *state;
        let removed = take_items(&mut state_ref.items, ids);
        let mut sync_changed = false;
        if !removed.is_empty() {
            sync_changed = clock::with(|clock, wall| favorites_sync::on_items_removed(&removed, &state_ref.items, &mut state_ref.favorite_tombstones, clock, wall));
            let earlier = std::mem::replace(&mut state_ref.recently_deleted, removed);
            state_ref.remove_unused_files(earlier.iter().map(|(item, _)| item));
            self.persist_locked(&state)?;
            let generation = self.delete_generation.fetch_add(1, Ordering::SeqCst) + 1;
            let me = self.me.clone();
            std::thread::spawn(move || {
                std::thread::sleep(UNDO_DELETE_WINDOW);
                if let Some(core) = me.upgrade() {
                    core.forget_deleted(generation);
                }
            });
        }
        let snapshot = state.snapshot();
        drop(state);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub fn restore_items(&self, ids: &[String]) -> Result<ClipboardHistorySnapshot, String> {
        let mut guard = self.lock()?;
        let state = &mut *guard;
        let mut sync_changed = false;
        if put_back(&mut state.items, &mut state.recently_deleted, ids) {
            sync_changed = clock::with(|clock, wall| favorites_sync::on_items_restored(&mut state.items, ids, &mut state.favorite_tombstones, clock, wall));
            self.persist_locked(state)?;
        }
        let snapshot = state.snapshot();
        drop(guard);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub(super) fn forget_deleted(&self, generation: u64) {
        if self.delete_generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let Ok(mut state) = self.lock() else { return };
        let forgotten = std::mem::take(&mut state.recently_deleted);
        state.remove_unused_files(forgotten.iter().map(|(item, _)| item));
    }

    pub fn edit_text(&self, id: &str, text: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let state_ref = &mut *state;
        let (secrets, limit) = (state_ref.settings.secrets, state_ref.settings.privacy.max_text_bytes());
        let Some(edit) = apply_edit(&mut state_ref.items, id, text, secrets, limit, current_unix_millis())? else {
            return Ok(state.snapshot());
        };
        let sync_changed = state_ref
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .is_some_and(|after| clock::with(|clock, wall| favorites_sync::on_item_edited(edit.before(), after, &mut state_ref.favorite_tombstones, clock, wall)));
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);
        *self.last_edit.lock().unwrap_or_else(PoisonError::into_inner) = Some(edit);
        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub fn undo_edit(&self, id: &str) -> Result<ClipboardHistorySnapshot, String> {
        let mut last = self.last_edit.lock().unwrap_or_else(PoisonError::into_inner);
        let edit = last.as_ref().ok_or_else(|| "There is no edit to undo.".to_string())?;
        let mut state = self.lock()?;
        let state_ref = &mut *state;
        let undone = apply_undo(&mut state_ref.items, id, edit, current_unix_millis())?;
        let sync_changed = state_ref
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .is_some_and(|after| clock::with(|clock, wall| favorites_sync::on_item_edited(&undone, after, &mut state_ref.favorite_tombstones, clock, wall)));
        *last = None;
        drop(last);
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);
        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        if let Some(image) = undone.image {
            self.remove_image_if_unused(&image);
        }
        Ok(snapshot)
    }

    pub fn set_pin_key(&self, id: &str, key: Option<String>) -> Result<ClipboardHistorySnapshot, String> {
        let key = match key {
            Some(key) => Some(checked_key(&key)?),
            None => None,
        };
        self.update_pins(|items| assign_key(items, id, key))
    }

    pub fn set_pin_order(&self, ids: &[String]) -> Result<ClipboardHistorySnapshot, String> {
        if ids.len() > MAX_ORDER_IDS {
            return Err(format!("Too many entries at once (at most {MAX_ORDER_IDS})."));
        }
        self.update_pins(|items| {
            apply_order(items, ids);
            Ok(())
        })
    }

    fn update_pins(&self, change: impl FnOnce(&mut [ClipboardHistoryItem]) -> Result<(), String>) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        let state_ref = &mut *state;
        let before = favorites_sync::snapshot_pins(&state_ref.items);
        change(&mut state_ref.items)?;
        let sync_changed = clock::with(|clock, wall| favorites_sync::on_pins_updated(&before, &mut state_ref.items, &mut state_ref.favorite_tombstones, clock, wall));
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        drop(state);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(snapshot)
    }

    pub fn remove_image_if_unused(&self, image: &ClipboardHistoryImage) {
        let Ok(state) = self.lock() else { return };
        remove_unused(&state.items, image);
    }

    pub fn replace_image(&self, id: &str, width: usize, height: usize, rgba: Vec<u8>) -> Result<ImageReplaced, String> {
        let hash = image_hash(width, height, &rgba);
        {
            let state = self.lock()?;
            let item = state.items.iter().find(|item| item.id == id).ok_or_else(|| "That clipboard entry is gone.".to_string())?;
            editable(item)?;
            if item.hash == hash {
                return Ok(ImageReplaced { snapshot: state.snapshot(), ocr_path: None, old_image: None });
            }
        }
        let image = self.persist_image(&hash, width, height, rgba)?;
        let mut state = self.lock()?;
        let edit = match apply_image_edit(&mut state.items, id, image.clone(), hash, current_unix_millis()) {
            Ok(Some(edit)) => edit,
            Ok(None) => return Ok(ImageReplaced { snapshot: state.snapshot(), ocr_path: None, old_image: None }),
            Err(error) => {
                remove_unused(&state.items, &image);
                return Err(error);
            }
        };
        self.persist_locked(&state)?;
        let snapshot = state.snapshot();
        let ocr = state.settings.ocr;
        drop(state);
        let old_image = edit.before().image.clone();
        *self.last_edit.lock().unwrap_or_else(PoisonError::into_inner) = Some(edit);
        self.emit_changed();
        Ok(ImageReplaced { snapshot, ocr_path: ocr.then_some(image.original_path), old_image })
    }

    pub fn set_favorite_for_plugin(&self, id: &str, favorite: bool) -> Result<(), ServeError> {
        let mut state = self.lock().map_err(|error| ServeError::new("failed", error))?;
        let state_ref = &mut *state;
        let item = state_ref
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| ServeError::new("not-found", "That clipboard entry is gone."))?;
        if item.masked || item.private {
            return Err(ServeError::new("masked", "That clipboard entry is marked sensitive."));
        }
        if item.favorite == favorite {
            return Ok(());
        }
        item.favorite = favorite;
        let sync_changed = clock::with(|clock, wall| favorites_sync::on_favorite_toggled(item, &mut state_ref.favorite_tombstones, clock, wall));
        self.persist_locked(&state).map_err(|error| ServeError::new("failed", error))?;
        drop(state);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(())
    }

    pub fn remove_for_plugin(&self, id: &str) -> Result<(), ServeError> {
        let mut state = self.lock().map_err(|error| ServeError::new("failed", error))?;
        let state_ref = &mut *state;
        let target = state_ref
            .items
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| ServeError::new("not-found", "That clipboard entry is gone."))?;
        if target.masked || target.private {
            return Err(ServeError::new("masked", "That clipboard entry is marked sensitive."));
        }
        if target.favorite {
            return Err(ServeError::new("favorite", "Unfavorite that clipboard entry before removing it."));
        }
        let ids = [id.to_string()];
        let removed = take_items(&mut state_ref.items, &ids);
        let mut sync_changed = false;
        if !removed.is_empty() {
            sync_changed = clock::with(|clock, wall| favorites_sync::on_items_removed(&removed, &state_ref.items, &mut state_ref.favorite_tombstones, clock, wall));
            let earlier = std::mem::replace(&mut state_ref.recently_deleted, removed);
            state_ref.remove_unused_files(earlier.iter().map(|(item, _)| item));
            self.persist_locked(&state).map_err(|error| ServeError::new("failed", error))?;
            let generation = self.delete_generation.fetch_add(1, Ordering::SeqCst) + 1;
            let me = self.me.clone();
            std::thread::spawn(move || {
                std::thread::sleep(UNDO_DELETE_WINDOW);
                if let Some(core) = me.upgrade() {
                    core.forget_deleted(generation);
                }
            });
        }
        drop(state);

        self.emit_changed();
        if sync_changed {
            self.sync_changed();
        }
        Ok(())
    }

    pub fn dismiss_storage_notice(&self) -> Result<ClipboardHistorySnapshot, String> {
        let mut state = self.lock()?;
        if state.storage_notice.take().is_some() {
            self.persist_locked(&state)?;
        }
        let snapshot = state.snapshot();
        drop(state);
        self.emit_changed();
        Ok(snapshot)
    }
}
