use std::{collections::BTreeMap, future::Future, pin::Pin};

use app_kernel::{Allowed, Kernel, Status};
use fuyu_api::{Setting, Words};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub plugin: String,
    pub title: Words,
    pub settings: Vec<Setting>,
    pub values: BTreeMap<String, Value>,
    pub allowed: Allowed,
    pub asks: Allowed,
}

pub type Done<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

pub trait Store: Send + Sync + 'static {
    fn read(&self) -> Vec<Entry>;

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String>;

    fn allow<'a>(&'a self, plugin: &'a str, more: Allowed) -> Done<'a>;

    fn forbid<'a>(&'a self, plugin: &'a str, less: Allowed) -> Done<'a>;
}

impl Store for Kernel {
    fn read(&self) -> Vec<Entry> {
        self.plugins()
            .into_iter()
            .filter(|plugin| !matches!(plugin.status, Status::Off { .. }))
            .filter_map(|plugin| {
                let manifest = plugin.manifest?;
                let values = self.settings(&plugin.id).ok();
                let settings = match &values {
                    Some(_) => manifest.settings.clone(),
                    None => Vec::new(),
                };
                let quiet = plugin.allowed.is_nothing() && plugin.asks.is_nothing();
                if settings.is_empty() && quiet {
                    return None;
                }
                Some(Entry {
                    plugin: plugin.id.to_string(),
                    title: manifest.title.clone(),
                    settings,
                    values: values.unwrap_or_default(),
                    allowed: plugin.allowed,
                    asks: plugin.asks,
                })
            })
            .collect()
    }

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        self.set(plugin, key, value)
    }

    fn allow<'a>(&'a self, plugin: &'a str, more: Allowed) -> Done<'a> {
        Box::pin(Kernel::allow(self, plugin, more))
    }

    fn forbid<'a>(&'a self, plugin: &'a str, less: Allowed) -> Done<'a> {
        Box::pin(Kernel::forbid(self, plugin, less))
    }
}
