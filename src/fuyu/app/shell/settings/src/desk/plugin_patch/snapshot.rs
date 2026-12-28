use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::{Arc, Mutex, TryLockError, Weak},
};

use app_kernel::SettingsSnapshot;
use fuyu_api::{Manifest, Setting, SettingKind};
use serde_json::Value;

use super::{Busy, Conflict, PluginPatchError, ReadFailed, Unavailable};
use crate::{Entry, Source};

#[derive(Clone)]
pub struct PluginSnapshot(Arc<Origin>);

enum Origin {
    Installed {
        manifest: Arc<Manifest>,
        snapshot: SettingsSnapshot,
    },
    Demo {
        plugin: String,
        values: BTreeMap<String, Value>,
        written: BTreeSet<String>,
    },
}

impl fmt::Debug for PluginSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginSnapshot").finish_non_exhaustive()
    }
}

fn ordinary(field: &Setting) -> bool {
    !matches!(field.kind, SettingKind::Password | SettingKind::Unknown)
        && !field.extra.contains_key("secret_id")
        && field.details().is_ok_and(|details| details.item_fields.iter().all(ordinary))
}

impl PluginSnapshot {
    pub(super) fn installed(manifest: Arc<Manifest>, snapshot: SettingsSnapshot) -> Self {
        Self(Arc::new(Origin::Installed { manifest, snapshot }))
    }

    pub(in crate::desk) fn installed_parts(&self) -> Option<(&Arc<Manifest>, &SettingsSnapshot)> {
        match self.0.as_ref() {
            Origin::Installed { manifest, snapshot } => Some((manifest, snapshot)),
            Origin::Demo { .. } => None,
        }
    }

    pub fn demo(entry: &Entry, mut written: BTreeSet<String>) -> Result<Self, PluginPatchError> {
        if entry.values.failed {
            return Err(ReadFailed);
        }
        let values: BTreeMap<_, _> = entry.settings.iter().filter(|field| ordinary(field))
            .map(|field| (field.key.clone(), entry.now(field).clone()))
            .collect();
        written.retain(|key| values.contains_key(key));
        Ok(Self(Arc::new(Origin::Demo { plugin: entry.plugin.clone(), values, written })))
    }

    pub fn is_demo(&self) -> bool {
        matches!(self.0.as_ref(), Origin::Demo { .. })
    }

    pub(in crate::desk) fn installation(&self) -> Option<Weak<Manifest>> {
        self.installed_parts().map(|(manifest, _)| Arc::downgrade(manifest))
    }

    pub(in crate::desk) fn matches_installation(&self, original: &Weak<Manifest>) -> bool {
        self.installed_parts().is_some_and(|(manifest, snapshot)| {
            original.ptr_eq(&Arc::downgrade(manifest)) && snapshot.matches_manifest(manifest)
        })
    }

    pub(crate) fn matches_state(&self, state: &app_kernel::PluginState) -> bool {
        self.installed_parts().is_some_and(|(manifest, snapshot)| {
            state.matches_manifest(manifest) == Some(true) && snapshot.matches_manifest(manifest)
        })
    }

    pub(crate) fn same_owner(&self, other: &Self) -> bool {
        match (self.0.as_ref(), other.0.as_ref()) {
            (Origin::Installed { manifest: a, .. }, Origin::Installed { manifest: b, .. }) => Arc::ptr_eq(a, b),
            (Origin::Demo { plugin: a, .. }, Origin::Demo { plugin: b, .. }) => a == b,
            _ => false,
        }
    }

    pub fn plugin(&self) -> &str {
        match self.0.as_ref() {
            Origin::Installed { manifest, .. } => &manifest.id,
            Origin::Demo { plugin, .. } => plugin,
        }
    }

    pub fn values(&self) -> &BTreeMap<String, Value> {
        match self.0.as_ref() {
            Origin::Installed { snapshot, .. } => snapshot.values(),
            Origin::Demo { values, .. } => values,
        }
    }

    pub fn is_set(&self, key: &str) -> bool {
        match self.0.as_ref() {
            Origin::Installed { snapshot, .. } => snapshot.is_set(key),
            Origin::Demo { written, .. } => written.contains(key),
        }
    }

    pub fn edits(&self) -> PluginEdits {
        PluginEdits(Arc::new(Mutex::new(Session {
            latest: self.clone(),
            changed_at: BTreeMap::new(),
        })))
    }
}

struct Session {
    latest: PluginSnapshot,
    changed_at: BTreeMap<String, u64>,
}

#[derive(Clone)]
pub struct PluginEdits(Arc<Mutex<Session>>);

impl PluginEdits {
    pub fn same_session(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn patch(
        &self,
        source: &dyn Source,
        plugin: &str,
        values: BTreeMap<String, Value>,
        clear: BTreeSet<String>,
    ) -> Result<PluginSnapshot, PluginPatchError> {
        self.advance(plugin, |expected| source.patch_plugin(plugin, expected, values, clear))
    }

    pub(crate) fn patch_one(
        &self,
        source: &dyn Source,
        plugin: &str,
        key: &str,
        value: Option<Value>,
        serial: u64,
        check: impl FnOnce(&PluginSnapshot, &BTreeMap<String, u64>) -> Result<(), PluginPatchError>,
    ) -> Result<PluginSnapshot, PluginPatchError> {
        self.with_latest(plugin, Some((key, serial)), |expected, changed_at| {
            check(expected, changed_at)?;
            let (values, clear) = match value {
                Some(value) => ([(key.to_owned(), value)].into(), BTreeSet::new()),
                None => (BTreeMap::new(), [key.to_owned()].into()),
            };
            source.patch_plugin(plugin, expected, values, clear)
        })
    }

    fn advance(
        &self,
        plugin: &str,
        write: impl FnOnce(&PluginSnapshot) -> Result<PluginSnapshot, PluginPatchError>,
    ) -> Result<PluginSnapshot, PluginPatchError> {
        self.with_latest(plugin, None, |expected, _| write(expected))
    }

    fn with_latest(
        &self,
        plugin: &str,
        edit: Option<(&str, u64)>,
        write: impl FnOnce(&PluginSnapshot, &BTreeMap<String, u64>) -> Result<PluginSnapshot, PluginPatchError>,
    ) -> Result<PluginSnapshot, PluginPatchError> {
        let mut session = self.0.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => Busy,
            TryLockError::Poisoned(_) => Unavailable,
        })?;
        if session.latest.plugin() != plugin {
            return Err(Conflict);
        }
        let saved = write(&session.latest, &session.changed_at)?;
        if !session.latest.same_owner(&saved) {
            return Err(Conflict);
        }
        if let Some((key, serial)) = edit
            && session.latest.values().get(key) != saved.values().get(key)
        {
            session.changed_at.insert(key.to_owned(), serial);
        }
        session.latest = saved.clone();
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use fuyu_api::SettingKind;
    use serde_json::json;

    use super::{Busy, Conflict, PluginPatchError::SaveFailed, PluginSnapshot};
    use crate::tests::{entry, setting};

    #[test]
    fn queued_edits_follow_successful_receipts_only_in_their_own_window() {
        let id = "@one/same";
        let owner = entry(id, vec![setting("size", SettingKind::Number, json!(2))]);
        let initial = PluginSnapshot::demo(&owner, Default::default()).unwrap();
        let first = initial.edits();
        let queued = first.clone();
        let other = initial.edits();
        assert!(first.same_session(&queued));
        assert!(!first.same_session(&other));
        let explicit = first.advance(id, |expected| {
            assert!(!expected.is_set("size"));
            assert_eq!(queued.advance(id, |_| unreachable!()).unwrap_err(), Busy);
            PluginSnapshot::demo(&owner, ["size".into()].into())
        }).unwrap();
        assert_eq!(initial.values(), explicit.values());
        assert!(!initial.is_set("size"));
        assert!(explicit.is_set("size"));
        assert_eq!(first.advance(id, |_| Err(SaveFailed)).unwrap_err(), SaveFailed);
        let mut wrong = owner.clone();
        wrong.plugin = "@two/same".into();
        let refused = queued.advance(id, |_| PluginSnapshot::demo(&wrong, Default::default()));
        assert_eq!(refused.unwrap_err(), Conflict);
        assert_eq!(other.advance(id, |expected| {
            assert!(!expected.is_set("size"));
            Err(Conflict)
        }).unwrap_err(), Conflict);
        let cleared = queued.advance(id, |expected| {
            assert!(expected.is_set("size"));
            PluginSnapshot::demo(&owner, Default::default())
        }).unwrap();
        assert_eq!(explicit.values(), cleared.values());
        assert!(!cleared.is_set("size"));
    }
}
