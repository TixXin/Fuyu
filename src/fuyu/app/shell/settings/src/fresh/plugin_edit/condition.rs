use std::collections::{BTreeMap, BTreeSet};

use app_kernel::{PluginRecord, PluginState, Status};
use fuyu_api::{Setting, SettingKind, SettingsQuery, is_wanted};

use crate::option_load::{OptionLoad, Revision};
use super::{Entry, Error, Field, Given, Json, PluginSnapshot, SharedString, Source, Value, is_table, ordinary, spec};

#[cfg(test)]
mod tests;

pub(super) struct Condition {
    pub(super) field: Setting,
    parents: Vec<Setting>,
    running: bool,
    query: Option<SettingsQuery>,
    answered: u64,
    removal: Option<Box<Removal>>,
}

struct Removal {
    key: SharedString,
    selected: Json,
    overridden: bool,
    action: Value,
    clear: bool,
    package: Option<PluginState>,
    revision: Option<Revision>,
}

fn installed(source: &dyn Source, plugin: &str) -> Result<PluginState, Error> {
    let mut states = source.plugin_states().ok_or(Error::Unavailable)?;
    let Some(PluginRecord::Installed(state)) = states.remove(plugin) else { return Err(Error::Conflict) };
    if state.update_pending || matches!(state.status, Some(Status::Updating)) {
        return Err(Error::Busy);
    }
    Ok(state)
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
            query: entry.values.queried.get(&field.key).cloned(), answered, removal: None,
        })
    }

    pub(super) fn with_input(
        mut self, original: &PluginSnapshot, row: &Field, input: &Given,
        stored: &Result<Option<Json>, Error>, source: &dyn Source,
    ) -> Result<Self, Error> {
        let field = &self.field;
        let (Given::Plain(action @ Value::Many(_)), Ok(stored)) = (input, stored) else { return Ok(self) };
        if field.kind != SettingKind::Multi || !field.extra.contains_key("options_from")
            || row.default.as_ref() == Some(action) {
            return Ok(self);
        }
        let selected = original.values().get(&field.key).ok_or(Error::Conflict)?;
        let missing = selected.as_array().is_some_and(|items| items.iter().any(|item| {
            !field.options.iter().any(|option| option.get("value").unwrap_or(option) == item)
        }));
        if missing {
            self.removal = Some(Box::new(Removal {
                revision: None,
                key: row.key.clone(), selected: selected.clone(),
                overridden: original.is_set(&field.key), action: action.clone(), clear: stored.is_none(),
                package: if original.is_demo() { None } else { Some(installed(source, original.plugin())?) },
            }));
        }
        Ok(self)
    }

    pub(super) fn watch_removal(&mut self, options: &OptionLoad, entry: &Entry) -> Option<Revision> {
        let removal = self.removal.as_mut()?;
        let revision = options.watch_choices(entry, &self.field);
        removal.revision = Some(revision.clone());
        Some(revision)
    }

    pub(super) fn revision(&self) -> Option<Revision> {
        self.removal.as_ref()?.revision.clone()
    }

    pub(super) fn before_write<'a>(
        self, source: &'a dyn Source, value: Option<&Json>,
    ) -> impl FnOnce(&PluginSnapshot, &BTreeMap<String, u64>) -> Result<(), Error> + use<'a> {
        let proposed = self.removal.as_ref().and(value).cloned();
        move |expected, changed_at| self.check(expected, changed_at, source, proposed.as_ref())
    }

    fn check(
        self, expected: &PluginSnapshot, changed_at: &BTreeMap<String, u64>, source: &dyn Source, proposed: Option<&Json>,
    ) -> Result<(), Error> {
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
        if let Some(removal) = &self.removal {
            if spec::parts(&removal.key) != Some((expected.plugin(), key.as_str()))
                || changed_at.get(&key).is_some_and(|at| *at > self.answered)
                || expected.is_set(&key) != removal.overridden || entry.now(field) != &removal.selected {
                return Err(Error::Conflict);
            }
            let kept = spec::checked_value(&entry, field, &removal.action).ok_or(Error::Conflict)?;
            if removal.clear != proposed.is_none() || proposed.unwrap_or(&field.default) != &kept {
                return Err(Error::Conflict);
            }
        }
        if !entry.settings.iter().all(spec::shown) {
            for field in &mut entry.settings {
                if !spec::shown(field) {
                    field.extra.insert("hidden".into(), Json::Bool(true));
                }
            }
            if !is_wanted(&entry.settings, &key, &|s| entry.now(s).clone()) {
                return Err(Error::Conflict);
            }
        }
        if let Some(removal) = self.removal {
            if let Some(package) = removal.package {
                let current = installed(source, expected.plugin())?;
                if package.same_package(&current) != Some(true)
                    || removal.revision.as_ref().is_some_and(|revision| !revision.installed(expected.plugin(), &current)) {
                    return Err(Error::Conflict);
                }
            }
            if let Some(revision) = removal.revision && !revision.admit() {
                return Err(Error::Conflict);
            }
        }
        Ok(())
    }
}
