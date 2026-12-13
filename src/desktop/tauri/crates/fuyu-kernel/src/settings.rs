use std::{
    collections::BTreeMap,
    sync::{PoisonError, RwLock},
};

use serde_json::Value;

use crate::locale::Locale;

pub const SETTINGS_KEY: &str = "fuyu-settings";
pub const LOCALE_KEY: &str = "fuyu-locale";

pub trait SettingsReader: Send + Sync {
    fn text(&self, key: &str) -> Option<String>;

    fn locale(&self) -> Locale {
        self.text(LOCALE_KEY)
            .as_deref()
            .map(Locale::parse)
            .unwrap_or_default()
    }

    fn carry_over_incomplete_todos(&self) -> bool {
        self.text(SETTINGS_KEY)
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|value| value.get("carryOverIncompleteTodos").and_then(Value::as_bool))
            .unwrap_or(false)
    }
}

#[derive(Default)]
pub struct MemorySettings {
    values: RwLock<BTreeMap<String, String>>,
    locale_override: RwLock<Option<Locale>>,
}

impl MemorySettings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, key: impl Into<String>, value: impl Into<String>) {
        self.values
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.into(), value.into());
    }

    pub fn remove(&self, key: &str) {
        self.values
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
    }

    pub fn set_locale(&self, locale: Locale) {
        *self.locale_override.write().unwrap_or_else(PoisonError::into_inner) = Some(locale);
    }
}

impl SettingsReader for MemorySettings {
    fn text(&self, key: &str) -> Option<String> {
        self.values
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()
    }

    fn locale(&self) -> Locale {
        if let Some(locale) = *self.locale_override.read().unwrap_or_else(PoisonError::into_inner) {
            return locale;
        }
        self.text(LOCALE_KEY)
            .as_deref()
            .map(Locale::parse)
            .unwrap_or_default()
    }
}
