use crate::sync::Tombstone;

pub(crate) fn snippets_for_sync() -> Result<Option<crate::sync::SyncRecords>, String> {
    let Ok(core) = super::history() else { return Ok(None) };
    core.snippets_for_sync().map(Some)
}

pub(crate) fn replace_snippets_from_sync(
    expected: (&[serde_json::Value], &[Tombstone]),
    snippets: Vec<serde_json::Value>,
    tombstones: Vec<Tombstone>,
) -> Result<(), String> {
    super::history()?.replace_snippets_from_sync(expected, snippets, tombstones)
}
