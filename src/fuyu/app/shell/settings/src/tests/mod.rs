mod activate;
mod deputy;
mod desk;
mod desktop;
pub(crate) mod installed;
mod inventory;
mod island;
mod keys;
mod language;
mod live;
mod look;
mod mac;
mod menu;
mod navigation;
mod permissions;
mod proxy;
pub(crate) mod screen;
pub(crate) mod shop;
pub(crate) mod source;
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
    Words::new(zh.into(), en.into())
}

pub fn setting(key: &str, kind: SettingKind, default: Value) -> Setting {
    Setting::new(key.into(), kind, words(&format!("中{key}"), key))
        .with_default(default)
        .with_help(None)
        .with_options(Vec::new())
        .with_min(None)
        .with_max(None)
        .with_systems(Vec::new())
        .with_extra(BTreeMap::new())
}

pub fn hosts() -> Setting {
    let with = |mut field: Setting, key: &str, value: Value| {
        field.extra.insert(key.into(), value);
        field
    };
    let mut port = setting("port", SettingKind::Number, json!(1));
    (port.min, port.max) = (Some(1.0), Some(9.0));
    let columns = json!([
        setting("id", SettingKind::Text, json!("")),
        with(setting("name", SettingKind::Text, json!("")), "validate", json!("non-empty")),
        with(setting("site", SettingKind::Text, json!("https://example.com")), "validate", json!("url")),
        port,
    ]);
    let mut table = setting("hosts", SettingKind::List, json!([{"id": "a", "name": "one"}]));
    table.max = Some(3.0);
    for (key, value) in [("item_fields", columns), ("id_key", json!("id")), ("unique_by", json!("name")), ("sortable", json!(true)), ("min_items", json!(1))] {
        table = with(table, key, value);
    }
    table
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
