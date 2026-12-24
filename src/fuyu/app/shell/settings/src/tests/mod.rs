mod deputy;
mod island;
mod look;
mod page;
mod place;
mod source;
mod spec;
mod window;

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{Setting, SettingKind, Words};
use serde_json::{Value, json};

use crate::{Deputy, Entry, Hook, Store};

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
    pub refuses: Mutex<bool>,
    pub deputy: Mutex<Deputy>,
    pub hooks: Mutex<Vec<Hook>>,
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

    fn deputy(&self) -> Deputy {
        lock(&self.deputy).clone()
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        if *lock(&self.refuses) {
            return Err("disk full".into());
        }
        lock(&self.deputy).chosen = plugin.map(str::to_owned);
        Ok(())
    }

    fn hooks(&self) -> Vec<Hook> {
        lock(&self.hooks).clone()
    }

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> {
        if *lock(&self.refuses) {
            return Err("disk full".into());
        }
        for hook in lock(&self.hooks)
            .iter_mut()
            .filter(|hook| hook.agent == agent)
        {
            hook.taker = Some(plugin.to_owned());
        }
        Ok(())
    }
}

pub fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
