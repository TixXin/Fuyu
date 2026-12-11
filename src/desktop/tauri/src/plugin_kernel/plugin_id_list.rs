use std::{collections::BTreeMap, fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::system_control_grants::valid_plugin_id;

const VERSION: u32 = 1;

#[derive(Debug, Default, Deserialize, Serialize)]
struct StoredFile {
    version: u32,
    plugins: BTreeMap<String, i64>,
}

pub(crate) struct PluginIdList {
    path: PathBuf,
    plugins: BTreeMap<String, i64>,
}

impl PluginIdList {
    pub(crate) fn load(path: PathBuf) -> Self {
        let plugins = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoredFile>(&raw).ok())
            .filter(|stored| stored.version == VERSION)
            .map(|stored| stored.plugins.into_iter().filter(|(id, _)| valid_plugin_id(id)).collect())
            .unwrap_or_default();
        Self { path, plugins }
    }

    pub(crate) fn contains(&self, plugin_id: &str) -> bool {
        self.plugins.contains_key(plugin_id)
    }

    pub(crate) fn ids(&self) -> Vec<String> {
        self.plugins.keys().cloned().collect()
    }

    pub(crate) fn set(&mut self, plugin_id: &str, present: bool, now_ms: i64) -> Result<bool, String> {
        let plugin_id = plugin_id.trim();
        if !valid_plugin_id(plugin_id) {
            return Err("Invalid plugin id.".to_owned());
        }
        let changed = if present {
            self.plugins.insert(plugin_id.to_owned(), now_ms).is_none()
        } else {
            self.plugins.remove(plugin_id).is_some()
        };
        if changed {
            self.save()?;
        }
        Ok(changed)
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
        }
        let body = serde_json::to_vec_pretty(&StoredFile { version: VERSION, plugins: self.plugins.clone() })
            .map_err(|error| format!("Could not encode {}: {error}", self.path.display()))?;
        crate::fs_write::replace_file(&self.path, &body).map_err(|error| format!("Could not write {}: {error}", self.path.display()))
    }
}
