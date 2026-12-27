use std::collections::{BTreeMap, BTreeSet};

use fuyu_api::{Setting, SettingKind, SettingsQuery, is_wanted};

use super::{Entry, Error, Json, PluginSnapshot, is_table, ordinary, spec};

#[cfg(test)]
mod tests;

pub(super) struct Condition {
    pub(super) field: Setting,
    parents: Vec<Setting>,
    running: bool,
    query: Option<SettingsQuery>,
    answered: u64,
}

impl Condition {
    pub(super) fn capture(entry: &Entry, field: &Setting, answered: u64) -> Result<Self, Error> {
        if entry.values.failed {
            return Err(Error::ReadFailed);
        }
        if !ordinary(field) || entry.settings.iter().find(|s| s.key == field.key) != Some(field) {
            return Err(Error::Conflict);
        }
        let mut parents = Vec::new();
        let mut seen = BTreeSet::new();
        let mut pending = field.dependencies();
        while let Some(key) = pending.pop() {
            if key == field.key || seen.contains(&key) { continue; }
            let parent = entry.settings.iter().find(|s| s.key == key).ok_or(Error::Conflict)?;
            if matches!(parent.kind, SettingKind::Unknown | SettingKind::Password)
                || parent.extra.contains_key("secret_id") {
                return Err(Error::ReadFailed);
            }
            seen.insert(key);
            pending.extend(parent.dependencies());
            parents.push(parent.clone());
        }
        Ok(Self {
            field: field.clone(), parents, running: entry.values.running,
            query: entry.values.queried.get(&field.key).cloned(), answered,
        })
    }

    pub(super) fn check(self, expected: &PluginSnapshot, changed_at: &BTreeMap<String, u64>) -> Result<(), Error> {
        let key = self.field.key.clone();
        let mut entry = Entry {
            plugin: expected.plugin().to_owned(),
            title: Default::default(),
            settings: self.parents,
            values: Default::default(),
        };
        entry.settings.push(self.field);
        entry.values.running = self.running;
        if let Some(query) = self.query {
            if query.values.keys().any(|name| changed_at.get(name).is_some_and(|at| *at > self.answered)) {
                return Err(Error::Conflict);
            }
            entry.values.queried.insert(key.clone(), query);
        }
        for field in &entry.settings {
            let value = expected.values().get(&field.key).ok_or(Error::Conflict)?;
            let replaced = field.key == key && is_table(field);
            if expected.is_set(&field.key) && !field.accepts(value) && !replaced {
                return Err(Error::ReadFailed);
            }
            entry.values.insert(field.key.clone(), value.clone());
        }
        let field = entry.settings.iter().find(|s| s.key == key).ok_or(Error::Conflict)?;
        if !entry.editable(field) {
            return Err(Error::Conflict);
        }
        if entry.settings.iter().all(spec::shown) {
            return Ok(());
        }
        for field in &mut entry.settings {
            if !spec::shown(field) {
                field.extra.insert("hidden".into(), Json::Bool(true));
            }
        }
        if !is_wanted(&entry.settings, &key, &|s| entry.now(s).clone()) {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}
