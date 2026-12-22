use std::sync::Arc;

use serde_json::Value;

use super::{records_doc, records_from, tombstone_list, Category, Opened};
use crate::{
    clipboard_history::history::HistoryCore,
    sync::{config::SyncCategory, layout::Doc, SyncRecords, Tombstone},
};

pub fn to_doc(snippets: &[Value], tombstones: &[Tombstone], device: &str) -> Doc {
    records_doc(snippets, tombstones, device)
}

pub fn apply(local: &[Value], merged: &Doc) -> (Vec<Value>, Vec<Tombstone>) {
    (records_from(merged, local), tombstone_list(&merged.tombstones))
}

pub struct Snippets {
    history: Opened<Arc<HistoryCore>>,
    device: String,
    loaded: Option<SyncRecords>,
}

impl Snippets {
    pub fn new(history: Opened<Arc<HistoryCore>>, device: &str) -> Self {
        Self { history, device: device.into(), loaded: None }
    }
}

impl Category for Snippets {
    fn kind(&self) -> SyncCategory {
        SyncCategory::Snippets
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let Ok(history) = (self.history)() else { return Ok(None) };
        let (snippets, tombstones) = history.snippets_for_sync()?;
        history.flush()?;
        let doc = to_doc(&snippets, &tombstones, &self.device);
        self.loaded = Some((snippets, tombstones));
        Ok(Some(doc))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let (snippets, tombstones) = self.loaded.as_ref().ok_or("The snippets were not loaded.")?;
        let (next, next_tombstones) = apply(snippets, merged);
        let history = (self.history)()?;
        history.replace_snippets_from_sync((snippets, tombstones), next, next_tombstones)?;
        history.flush()
    }
}
