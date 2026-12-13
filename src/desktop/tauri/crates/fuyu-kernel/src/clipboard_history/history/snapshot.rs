use serde::{Deserialize, Serialize};

use super::super::{
    capture_pause::{self, CaptureStatus},
    current_unix_millis,
    deletion::Removed,
    snippets::ClipboardSnippet,
    store::{self, StorageNotice},
    ClipboardHistoryItem, ClipboardHistorySettings,
};
use crate::sync::Tombstone;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistorySnapshot {
    pub settings: ClipboardHistorySettings,
    pub items: Vec<ClipboardHistoryItem>,
    pub snippets: Vec<ClipboardSnippet>,
    #[serde(default)]
    pub capture: CaptureStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_notice: Option<StorageNotice>,
}

#[derive(Default)]
pub struct HistoryState {
    pub settings: ClipboardHistorySettings,
    pub items: Vec<ClipboardHistoryItem>,
    pub snippets: Vec<ClipboardSnippet>,
    pub snippet_tombstones: Vec<Tombstone>,
    pub favorite_tombstones: Vec<Tombstone>,
    pub last_capture_hash: Option<String>,
    pub recently_deleted: Removed,
    pub storage_notice: Option<StorageNotice>,
}

impl HistoryState {
    pub fn snapshot(&self) -> ClipboardHistorySnapshot {
        ClipboardHistorySnapshot {
            settings: self.settings.clone(),
            items: self.items.iter().map(store::item_with_protocol_thumbnail).collect(),
            snippets: self.snippets.clone(),
            capture: capture_pause::status(current_unix_millis()),
            storage_notice: self.storage_notice.clone(),
        }
    }
}
