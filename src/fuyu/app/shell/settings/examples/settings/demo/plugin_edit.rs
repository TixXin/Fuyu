use std::{
    collections::{BTreeMap, BTreeSet},
    ptr,
    sync::{Mutex, PoisonError},
};

use app_kernel::SettingIssue;
use app_shell_settings::{Entry, FreshFacts, PluginPatchError as Error, PluginSnapshot, Source};
use serde_json::Value;

use super::Demo;

#[derive(Default)]
pub(super) struct Sample(Mutex<BTreeMap<String, PluginSnapshot>>);

fn snapshot(entry: &Entry, set: &BTreeMap<String, Value>) -> Result<PluginSnapshot, Error> {
    let written = entry.settings.iter().filter(|field| {
        match set.get(&format!("{} {}", entry.plugin, field.key)) {
            Some(value) => !value.is_null(),
            None => entry.values.get(&field.key).is_some_and(|value| value != &field.default),
        }
    }).map(|field| field.key.clone()).collect();
    PluginSnapshot::demo(entry, written)
}

fn same_values(a: &PluginSnapshot, b: &PluginSnapshot) -> bool {
    a.values() == b.values() && a.values().keys().all(|key| a.is_set(key) == b.is_set(key))
}

impl Sample {
    pub(super) fn read(&self, demo: &Demo) -> FreshFacts {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let facts = demo.facts();
        let set = demo.set.lock().unwrap_or_else(PoisonError::into_inner);
        let mut snapshots = BTreeMap::new();
        for entry in &facts.entries {
            let saved = snapshot(entry, &set).map(|current| {
                held.remove(&entry.plugin).filter(|last| same_values(last, &current)).unwrap_or(current)
            });
            snapshots.insert(entry.plugin.clone(), saved);
        }
        *held = snapshots.iter().filter_map(|(id, result)| {
            Some((id.clone(), result.as_ref().ok()?.clone()))
        }).collect();
        FreshFacts { facts, snapshots }
    }

    pub(super) fn patch(
        &self, demo: &Demo, plugin: &str, expected: &PluginSnapshot,
        values: BTreeMap<String, Value>, clear: BTreeSet<String>,
    ) -> Result<PluginSnapshot, Error> {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let last = held.get(plugin).ok_or(Error::NotInstalled)?;
        if !expected.is_demo() || expected.plugin() != plugin || !ptr::eq(last.values(), expected.values()) {
            return Err(Error::Conflict);
        }
        let mut entry = demo.entries().into_iter().find(|entry| entry.plugin == plugin).ok_or(Error::NotInstalled)?;
        let mut set = demo.set.lock().unwrap_or_else(PoisonError::into_inner);
        if !same_values(expected, &snapshot(&entry, &set)?) {
            return Err(Error::Conflict);
        }
        if values.values().any(|value| value.to_string().contains("clash")) {
            return Err(Error::Conflict);
        }
        for key in values.keys().chain(&clear) {
            let field = entry.settings.iter().find(|field| &field.key == key).ok_or(Error::Unavailable)?;
            if !expected.values().contains_key(key) {
                return Err(Error::Invalid(SettingIssue::Protected));
            }
            if values.get(key).is_some_and(|value| !field.accepts(value) || clear.contains(key)) {
                return Err(Error::Invalid(SettingIssue::InvalidValue));
            }
            entry.values.insert(key.clone(), values.get(key).unwrap_or(&field.default).clone());
        }
        for (key, value) in values.into_iter().chain(clear.into_iter().map(|key| (key, Value::Null))) {
            set.insert(format!("{plugin} {key}"), value);
        }
        let saved = snapshot(&entry, &set)?;
        held.insert(plugin.to_owned(), saved.clone());
        Ok(saved)
    }
}
