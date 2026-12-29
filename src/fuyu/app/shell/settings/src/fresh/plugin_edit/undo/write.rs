use std::sync::Arc;

use app_kernel::{Kernel, PluginRecord, Status};
use fuyu_api::{Manifest, Setting, SettingKind as Kind, SettingsQuery};

use super::super::{Entry, Error, Json, Patch, PluginSnapshot, Saved, Source, is_table, options, store};

pub(in crate::fresh::plugin_edit) struct Receipt {
    pub snapshot: PluginSnapshot,
    pub table: bool,
    pub changed: bool,
    pub undo: Option<Change>,
}

pub(in crate::fresh::plugin_edit) struct Change {
    pub before: Option<Json>,
    pub after: Option<Json>,
}

impl Receipt {
    pub(in crate::fresh::plugin_edit) fn follows(&self, previous: &PluginSnapshot, field: &Setting) -> bool {
        self.undo.as_ref().is_none_or(|change| matches(previous, field, change.before.as_ref())
            && matches(&self.snapshot, field, change.after.as_ref()))
    }
}

pub(in crate::fresh::plugin_edit) struct Check {
    pub expected: PluginSnapshot,
    pub choices: Option<(Arc<Kernel>, Arc<Manifest>, SettingsQuery)>,
}

pub(in crate::fresh::plugin_edit) fn installed(source: &dyn Source, snapshot: &PluginSnapshot, entry: Option<&Entry>) -> bool {
    if snapshot.is_demo() {
        return true;
    }
    let Some(PluginRecord::Installed(state)) = source.plugin_states()
        .and_then(|mut states| states.remove(snapshot.plugin())) else { return false };
    !state.update_pending && !matches!(state.status, Some(Status::Updating)) && snapshot.matches_state(&state)
        && entry.is_none_or(|entry| entry.values.read_owner.upgrade()
            .is_some_and(|manifest| state.matches_manifest(&manifest) == Some(true)))
}

pub(super) fn matches(snapshot: &PluginSnapshot, field: &Setting, value: Option<&Json>) -> bool {
    snapshot.is_set(&field.key) == value.is_some()
        && snapshot.values().get(&field.key) == Some(value.unwrap_or(&field.default))
}

fn eligible(field: &Setting) -> bool {
    matches!(field.kind, Kind::Toggle | Kind::Number | Kind::Slider | Kind::Choice | Kind::Select
        | Kind::Multi | Kind::Color | Kind::Time | Kind::Date | Kind::Weekday | Kind::Hotkey)
        && !field.extra.contains_key("item_fields")
        && !field.extra.contains_key("secret_id")
        && !field.extra.contains_key("private")
        && field.details().is_ok_and(|details| details.sync == "yes" && details.command.is_empty())
}

fn offered(kind: Kind, items: &[Json], value: &Json) -> bool {
    let contains = |v: &Json| items.iter().any(|item| item.get("value").unwrap_or(item) == v);
    if kind == Kind::Multi {
        value.as_array().is_some_and(|many| many.iter().all(contains))
    } else {
        contains(value)
    }
}

pub(super) fn available(field: &Setting, value: Option<&Json>) -> bool {
    eligible(field) && value.is_none_or(|v| field.accepts(v)
        && (!options::dynamic(field) || offered(field.kind, &field.options, v)))
}

impl Check {
    fn verify(&self, field: &Setting, value: Option<&Json>) -> Result<(), Error> {
        if !available(field, value) || matches(&self.expected, field, value) {
            return Err(Error::Conflict);
        }
        if options::dynamic(field) {
            let (kernel, manifest, query) = self.choices.as_ref().ok_or(Error::Conflict)?;
            let plugin = self.expected.plugin();
            let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(plugin)
                else { return Err(Error::Conflict) };
            if state.update_pending || !self.expected.matches_state(&state)
                || state.matches_manifest(manifest) != Some(true) || query.key != field.key
                || query.values.iter().any(|(key, v)| self.expected.values().get(key) != Some(v)) {
                return Err(Error::Conflict);
            }
            let current = self.expected.values().get(&field.key).ok_or(Error::Conflict)?;
            let request = kernel.settings_options_for(Arc::clone(manifest), query.clone());
            let answer = futures::executor::block_on(request).map_err(|_| Error::Conflict)?;
            if answer.key != field.key
                || self.expected.is_set(&field.key) && !offered(field.kind, &answer.items, current)
                || value.is_some_and(|v| !offered(field.kind, &answer.items, v)) {
                return Err(Error::Conflict);
            }
        }
        Ok(())
    }
}

impl Patch {
    pub(in crate::fresh::plugin_edit) fn write(self, source: &dyn Source) -> Saved {
        self.apply(source, None).map(|receipt| receipt.snapshot)
    }

    pub(in crate::fresh::plugin_edit) fn apply(self, source: &dyn Source, undo: Option<Check>) -> Result<Receipt, Error> {
        if let Some(error) = self.stopped.get() {
            return Err(*error);
        }
        let result = (|| {
            let value = self.stored?;
            let condition = self.condition?;
            let field = &condition.field;
            store::check_write_value(field, value.as_ref())?;
            if let Some(check) = &undo {
                check.verify(field, value.as_ref())?;
            }
            let key = field.key.clone();
            if is_table(field) {
                let check = condition.before_write(source, value.as_ref());
                let snapshot = self.session.patch_one(source, &self.plugin, &key, value, self.serial, check)?;
                return Ok(Receipt { snapshot, table: true, changed: true, undo: None });
            }
            let keep = (undo.is_none() && eligible(field)).then(|| field.clone());
            let proposed = value.as_ref().unwrap_or(&field.default).clone();
            let written = value.is_some();
            let check = condition.before_write(source, value.as_ref());
            let mut original = None;
            let snapshot = self.session.patch_one(source, &self.plugin, &key, value, self.serial, |latest, changed| {
                if !latest.values().contains_key(&key) || !installed(source, latest, None)
                    || undo.as_ref().is_some_and(|guard| !std::ptr::eq(latest.values(), guard.expected.values())) {
                    return Err(Error::Conflict);
                }
                check(latest, changed)?;
                original = Some(latest.clone());
                Ok(())
            })?;
            let original = original.ok_or(Error::Conflict)?;
            if !original.same_owner(&snapshot) || !installed(source, &snapshot, None)
                || snapshot.is_set(&key) != written || snapshot.values().get(&key) != Some(&proposed)
                || snapshot.values().len() != original.values().len()
                || original.values().iter().any(|(name, old)| name != &key
                    && (snapshot.values().get(name) != Some(old) || snapshot.is_set(name) != original.is_set(name))) {
                return Err(Error::Conflict);
            }
            let old = original.values().get(&key).ok_or(Error::Conflict)?;
            let changed = old != &proposed || original.is_set(&key) != written;
            let undo = keep.filter(|field| changed && (if original.is_set(&key) {
                available(field, Some(old))
            } else {
                old == &field.default
            })).map(|_| Change {
                before: original.is_set(&key).then(|| old.clone()),
                after: written.then_some(proposed),
            });
            Ok(Receipt { snapshot, table: false, changed, undo })
        })();
        if let Err(error) = result {
            let _ = self.stopped.set(error);
        }
        result
    }
}
