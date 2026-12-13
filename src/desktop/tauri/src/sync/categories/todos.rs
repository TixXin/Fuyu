use serde_json::Value;

use super::Category;
use crate::sync::{config::SyncCategory, layout::Doc};

pub(crate) use fuyu_kernel::sync::categories::todos::{apply, to_doc};

pub(crate) struct Todos {
    device: String,
    loaded: Option<(u64, Value)>,
}

impl Todos {
    pub(crate) fn new(device: &str) -> Self {
        Self { device: device.into(), loaded: None }
    }
}

impl Category for Todos {
    fn kind(&self) -> SyncCategory {
        SyncCategory::Todos
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let Some((revision, data)) = crate::todos::for_sync() else { return Ok(None) };
        let data = serde_json::to_value(data).map_err(|error| error.to_string())?;
        let doc = to_doc(&data, &self.device);
        self.loaded = Some((revision, data));
        Ok(Some(doc))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let (revision, data) = self.loaded.as_ref().ok_or("The todos were not loaded.")?;
        let next = serde_json::from_value(apply(data, merged)).map_err(|error| format!("The merged todos are not valid: {error}"))?;
        crate::todos::replace_from_sync(*revision, next)
    }
}
