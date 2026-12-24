use std::collections::BTreeMap;

use app_kernel::{Kernel, Status};
use fuyu_api::{Setting, Words};
use serde_json::Value;

use crate::Deputy;

const ANSWERS_THROUGH: &str = "relay/v1";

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

    fn deputy(&self) -> Deputy;

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String>;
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

    fn deputy(&self) -> Deputy {
        Deputy {
            chosen: Kernel::deputy(self).map(|id| id.to_string()),
            able: self
                .plugins()
                .into_iter()
                .filter(|plugin| !matches!(plugin.status, Status::Off { .. }))
                .filter_map(|plugin| {
                    let manifest = plugin.manifest?;
                    manifest
                        .uses
                        .iter()
                        .any(|used| used == ANSWERS_THROUGH)
                        .then(|| (plugin.id.to_string(), manifest.title.clone()))
                })
                .collect(),
        }
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        Kernel::choose_deputy(self, plugin)
    }
}
