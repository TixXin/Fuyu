mod deputy;
mod desk;
mod desktop;
mod inventory;
mod island;
mod keys;
mod language;
mod look;
mod mac;
mod menu;
mod navigation;
mod permissions;
mod place;
mod proxy;
mod shop;
mod source;
mod spec;
mod startup;
mod tray;
mod trouble;
mod window;
mod wings;

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{Setting, SettingKind, Words};
use serde_json::{Value, json};

use crate::Entry;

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

pub fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn hanging() -> Entry {
    let mut volume = setting("volume", SettingKind::Text, json!("60"));
    let asks = json!({ "key": "sound", "is": true });
    volume.extra.insert("show_if".into(), asks);
    let sound = setting("sound", SettingKind::Toggle, json!(true));
    let note = setting("note", SettingKind::Text, json!(""));
    entry("first", vec![sound, volume, note])
}
