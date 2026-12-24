use std::collections::BTreeMap;

use app_kernel::{Kernel, Status};
use fuyu_api::{Setting, Words};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub plugin: String,
    pub title: Words,
    pub settings: Vec<Setting>,
    pub values: BTreeMap<String, Value>,
}

pub trait Store: Send + Sync + 'static {
    fn read(&self) -> Vec<Entry>;

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String>;
}

impl Store for Kernel {
    fn read(&self) -> Vec<Entry> {
        self.plugins()
            .into_iter()
            .filter(|plugin| !matches!(plugin.status, Status::Off { .. }))
            .filter_map(|plugin| {
                let manifest = plugin.manifest?;
                if manifest.settings.is_empty() {
                    return None;
                }
                let values = self.settings(&plugin.id).ok()?;
                Some(Entry {
                    plugin: plugin.id.to_string(),
                    title: manifest.title.clone(),
                    settings: manifest.settings.clone(),
                    values,
                })
            })
            .collect()
    }

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        self.set(plugin, key, value)
    }
}
