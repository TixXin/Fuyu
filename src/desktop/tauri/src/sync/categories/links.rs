use super::Category;
use crate::sync::{config::SyncCategory, layout::Doc, Hlc};

pub(crate) use fuyu_kernel::sync::categories::links::{apply, tidy_with, to_doc};

pub(crate) fn tidy(doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
    tidy_with(doc, tick, crate::clipboard_history::link_key_between);
}

pub(crate) struct Links {
    app: tauri::AppHandle,
    device: String,
    loaded: Option<crate::sync::SyncRecords>,
}

impl Links {
    pub(crate) fn new(app: tauri::AppHandle, device: &str) -> Self {
        Self { app, device: device.into(), loaded: None }
    }
}

impl Category for Links {
    fn kind(&self) -> SyncCategory {
        SyncCategory::Links
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let (links, tombstones) = crate::clipboard_history::links_for_sync(&self.app)?;
        let doc = to_doc(&links, &tombstones, &self.device);
        self.loaded = Some((links, tombstones));
        Ok(Some(doc))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let (links, tombstones) = self.loaded.as_ref().ok_or("The bookmarks were not loaded.")?;
        let (next, next_tombstones) = apply(links, merged);
        crate::clipboard_history::replace_links_from_sync(&self.app, (links, tombstones), next, next_tombstones)
    }

    fn tidy(&self, doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
        tidy(doc, tick);
    }
}
