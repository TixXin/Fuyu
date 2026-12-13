pub(crate) use fuyu_kernel::clipboard_history::favorites_sync::*;
use crate::sync::{clock, layout::Doc, Hlc, Tombstone};
use super::ClipboardHistoryItem;

pub(crate) type SyncFavorites = (Vec<ClipboardHistoryItem>, Vec<Tombstone>);

pub(crate) fn favorites_for_sync() -> Result<Option<SyncFavorites>, String> {
    let Ok(service) = super::service() else { return Ok(None) };
    let state = service.state.lock().map_err(|error| error.to_string())?;
    Ok(Some((state.items.clone(), state.favorite_tombstones.clone())))
}

pub(crate) fn replace_favorites_from_sync(
    expected_hashes: &[(String, bool, Option<Hlc>)],
    expected_tombstones: &[Tombstone],
    merged: &Doc,
) -> Result<(), String> {
    let service = super::service()?;
    let mut state = service.state.lock().map_err(|error| error.to_string())?;
    let current_hashes: Vec<(String, bool, Option<Hlc>)> = state
        .items
        .iter()
        .map(|item| (item.id.clone(), item.favorite, item.updated_at.clone()))
        .collect();
    if current_hashes != expected_hashes || state.favorite_tombstones != expected_tombstones {
        return Err("The clipboard favorites changed while syncing; trying again later.".into());
    }
    let limit = state.settings.privacy.max_text_bytes();
    let (next_items, next_tombstones) = apply_sync_doc(&state.items, merged, limit);
    clock::observe(all_stamps(&next_items, &next_tombstones));
    state.items = next_items;
    state.favorite_tombstones = next_tombstones;
    service.enforce_limit_locked(&mut state);
    service.persist_locked(&state)?;
    drop(state);
    service.emit_changed();
    Ok(())
}

