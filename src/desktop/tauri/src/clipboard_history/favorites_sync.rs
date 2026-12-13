use fuyu_kernel::clipboard_history::history::SyncFavorites;
pub(crate) use fuyu_kernel::clipboard_history::favorites_sync::to_sync_doc;
#[cfg(test)]
pub(crate) use fuyu_kernel::clipboard_history::favorites_sync::apply_sync_doc;
use crate::sync::{layout::Doc, Hlc, Tombstone};

pub(crate) fn favorites_for_sync() -> Result<Option<SyncFavorites>, String> {
    let Ok(core) = super::history() else { return Ok(None) };
    core.favorites_for_sync().map(Some)
}

pub(crate) fn replace_favorites_from_sync(
    expected_hashes: &[(String, bool, Option<Hlc>)],
    expected_tombstones: &[Tombstone],
    merged: &Doc,
) -> Result<(), String> {
    super::history()?.replace_favorites_from_sync(expected_hashes, expected_tombstones, merged)
}
