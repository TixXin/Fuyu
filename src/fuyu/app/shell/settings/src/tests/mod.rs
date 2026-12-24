mod page;
mod spec;

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use app_kernel::Allowed;
use fuyu_api::{Setting, SettingKind, Words};
use serde_json::{Value, json};

use crate::{Done, Entry, Store};

pub fn words(zh: &str, en: &str) -> Words {
    Words {
        zh: zh.into(),
        en: en.into(),
    }
}

pub fn setting(key: &str, kind: SettingKind, default: Value) -> Setting {
    Setting {
        key: key.into(),
        kind,
        title: words(&format!("中{key}"), key),
        default,
        help: None,
        options: Vec::new(),
        min: None,
        max: None,
        systems: Vec::new(),
        extra: BTreeMap::new(),
    }
}

pub fn entry(plugin: &str, settings: Vec<Setting>) -> Entry {
    let values = settings
        .iter()
        .map(|setting| (setting.key.clone(), setting.default.clone()))
        .collect();
    Entry {
        plugin: plugin.into(),
        title: words(&format!("中{plugin}"), plugin),
        settings,
        values,
        allowed: Allowed::default(),
        asks: Allowed::default(),
    }
}

pub fn sample() -> Vec<Entry> {
    let mut count = setting("count", SettingKind::Choice, json!(10));
    count.options = vec![json!(5), json!(10), json!(20)];
    vec![
        entry(
            "first",
            vec![setting("sound", SettingKind::Toggle, json!(true))],
        ),
        entry("second", vec![count]),
    ]
}

type Written = (String, String, Option<Value>);

#[derive(Default)]
pub struct Fake {
    pub entries: Mutex<Vec<Entry>>,
    pub written: Mutex<Vec<Written>>,
    pub granted: Mutex<Vec<(&'static str, String, Allowed)>>,
    pub refuses: Mutex<bool>,
}

impl Store for Fake {
    fn read(&self) -> Vec<Entry> {
        lock(&self.entries).clone()
    }

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        if *lock(&self.refuses) {
            return Err("disk full".into());
        }
        lock(&self.written).push((plugin.into(), key.into(), value));
        Ok(())
    }

    fn allow<'a>(&'a self, plugin: &'a str, more: Allowed) -> Done<'a> {
        self.grant("allow", plugin, more)
    }

    fn forbid<'a>(&'a self, plugin: &'a str, less: Allowed) -> Done<'a> {
        self.grant("forbid", plugin, less)
    }
}

impl Fake {
    fn grant(&self, what: &'static str, plugin: &str, how: Allowed) -> Done<'_> {
        let done = if *lock(&self.refuses) {
            Err("disk full".into())
        } else {
            lock(&self.granted).push((what, plugin.into(), how));
            Ok(())
        };
        Box::pin(std::future::ready(done))
    }
}

pub fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
