use super::Category;
use crate::sync::{config::SyncCategory, layout::Doc, settings_meta, Hlc};

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::sync::categories::settings::{
    apply, drop_closed, pinned, put_back_since, to_doc, Local, Part,
};

pub(crate) struct Settings {
    app: tauri::AppHandle,
    part: Part,
    device: String,
    groups: Vec<String>,
    loaded: Option<Local>,
}

impl Settings {
    pub(crate) fn new(app: tauri::AppHandle, part: Part, device: &str, groups: &[String]) -> Self {
        Self { app, part, device: device.into(), groups: groups.to_vec(), loaded: None }
    }
}

impl Category for Settings {
    fn kind(&self) -> SyncCategory {
        match self.part {
            Part::Settings => SyncCategory::Settings,
            Part::Presets => SyncCategory::Presets,
        }
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let Some((keys, meta)) = crate::settings_file::load_for_sync(&self.app)? else { return Ok(None) };
        let local = Local { keys, meta };
        let doc = to_doc(settings_meta::whitelist(), &local, self.part, &self.device, &self.groups);
        self.loaded = Some(local);
        Ok(Some(doc))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let local = self.loaded.as_ref().ok_or("The settings were not loaded.")?;
        let next = apply(settings_meta::whitelist(), local, merged, self.part, &self.groups);
        if next == *local {
            return Ok(());
        }
        crate::settings_file::store_from_sync(&self.app, &local.keys, next.keys, &next.meta)
    }

    fn pinned(&self, id: &str) -> bool {
        pinned(settings_meta::whitelist(), id)
    }

    fn put_back_since(&self) -> std::collections::BTreeMap<String, Hlc> {
        self.loaded.as_ref().map(|local| put_back_since(&local.meta, self.part)).unwrap_or_default()
    }

    fn tidy(&self, doc: &mut Doc, _tick: &mut dyn FnMut() -> Hlc) {
        drop_closed(settings_meta::whitelist(), doc, &self.groups);
    }
}
