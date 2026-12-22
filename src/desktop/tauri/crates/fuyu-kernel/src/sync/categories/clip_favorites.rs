use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};

use super::{Category, Opened};
use crate::{
    clipboard_history::{
        edit::text_hash, favorites_sync::to_sync_doc, history::HistoryCore, pins::checked_key, secrets::looks_like_secret,
    },
    sync::{config::SyncCategory, layout::Doc, Hlc, Tombstone},
};

pub fn tidy(doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
    doc.entries.retain(|hash, entry| {
        entry
            .value
            .get("text")
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty() && !looks_like_secret(text) && text_hash(text) == *hash)
    });

    let mut winners: BTreeMap<String, (Hlc, String)> = BTreeMap::new();
    let mut losers: Vec<String> = Vec::new();
    let mut invalid_keys: Vec<String> = Vec::new();

    for (hash, entry) in &doc.entries {
        let Some(raw_key) = entry.value.get("pinKey").and_then(Value::as_str) else {
            continue;
        };
        let Ok(key) = checked_key(raw_key) else {
            invalid_keys.push(hash.clone());
            continue;
        };
        match winners.get(&key) {
            Some((kept_at, kept_hash)) if (kept_at, kept_hash.as_str()) >= (&entry.updated_at, hash.as_str()) => {
                losers.push(hash.clone());
            }
            _ => {
                if let Some((_, previous_hash)) = winners.insert(key, (entry.updated_at.clone(), hash.clone())) {
                    losers.push(previous_hash);
                }
            }
        }
    }

    for hash in invalid_keys {
        if let Some(entry) = doc.entries.get_mut(&hash) {
            if let Some(object) = entry.value.as_object_mut() {
                object.remove("pinKey");
            }
        }
    }

    for hash in losers {
        if let Some(entry) = doc.entries.get_mut(&hash) {
            if let Some(object) = entry.value.as_object_mut() {
                object.remove("pinKey");
            }
            entry.updated_at = tick();
        }
    }
}

type LoadedFavorites = (Vec<(String, bool, Option<Hlc>)>, Vec<Tombstone>);

pub struct ClipFavorites {
    history: Opened<Arc<HistoryCore>>,
    device: String,
    loaded: Option<LoadedFavorites>,
}

impl ClipFavorites {
    pub fn new(history: Opened<Arc<HistoryCore>>, device: &str) -> Self {
        Self { history, device: device.into(), loaded: None }
    }
}

impl Category for ClipFavorites {
    fn kind(&self) -> SyncCategory {
        SyncCategory::ClipFavorites
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let Ok(history) = (self.history)() else { return Ok(None) };
        let (items, tombstones) = history.favorites_for_sync()?;
        history.flush()?;
        let doc = to_sync_doc(&items, &tombstones, &self.device);
        let hashes = items
            .iter()
            .map(|item| (item.id().to_string(), item.is_favorite(), item.sync_updated_at().cloned()))
            .collect();
        self.loaded = Some((hashes, tombstones));
        Ok(Some(doc))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let (expected_hashes, expected_tombstones) = self.loaded.as_ref().ok_or("The clipboard favorites were not loaded.")?;
        let history = (self.history)()?;
        history.replace_favorites_from_sync(expected_hashes, expected_tombstones, merged)?;
        history.flush()
    }

    fn tidy(&self, doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
        tidy(doc, tick);
    }
}
