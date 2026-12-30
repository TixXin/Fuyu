use std::{borrow::Cow, sync::{Arc, Weak}};

use app_kernel::Status;
use fuyu_api::{Manifest, PluginRuntime, Setting, is_wanted};
use serde_json::Value;

use super::{
    PluginLocation, SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveSnapshot, SaveTarget,
    SaveWindow, target::ordinary,
};
use crate::{Entry, Facts, PluginPatchError as Error, PluginSnapshot, spec};

#[derive(Debug)]
pub(super) enum Installation {
    Installed { manifest: Weak<Manifest>, index: usize },
    Demo,
}

impl Installation {
    fn capture(location: &PluginLocation, field: &Setting, original: &PluginSnapshot) -> Option<Self> {
        if location.plugin()? != original.plugin() || !original.values().contains_key(&field.key) {
            return None;
        }
        if original.is_demo() {
            return Some(Self::Demo);
        }
        let manifest = original.installation()?;
        let owner = manifest.upgrade()?;
        let (index, declared) = ordinary(&owner.settings, &field.key)?;
        if owner.runtime != location.runtime() || declared.kind != field.kind {
            return None;
        }
        Some(Self::Installed { manifest, index })
    }

    fn matches(&self, snapshot: &PluginSnapshot, check: impl FnOnce(&Setting) -> bool) -> bool {
        let Self::Installed { manifest, index } = self else { return false };
        snapshot.matches_installation(manifest) && manifest.upgrade().is_some_and(|owner| {
            owner.settings.get(*index).is_some_and(check)
        })
    }

    fn confirms(&self, saved: &PluginSnapshot, proposed: Option<&Value>) -> bool {
        self.matches(saved, |field| match proposed {
            Some(value) => saved.is_set(&field.key) && saved.values().get(&field.key) == Some(value),
            None => !saved.is_set(&field.key) && saved.values().get(&field.key) == Some(&field.default),
        })
    }
}

fn visible(entry: &Entry, field: &Setting, current: &PluginSnapshot) -> bool {
    if !spec::shown(field) || !field.condition_problems(&entry.settings).is_empty() {
        return false;
    }
    let mut settings = Cow::Borrowed(entry.settings.as_slice());
    for (index, parent) in entry.settings.iter().enumerate() {
        if !parent.systems.is_empty() && !spec::shown(parent) {
            settings.to_mut()[index].extra.insert("hidden".into(), Value::Bool(true));
        }
    }
    is_wanted(&settings, &field.key, &|s| current.values().get(&s.key).cloned().unwrap_or_default())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginCompletion {
    Saved,
    NotSent,
    NotWritten,
    NeedsCheck,
    Unknown,
}

impl PluginCompletion {
    fn outcome(self) -> SaveOutcome {
        match self {
            Self::Saved => SaveOutcome::Saved,
            Self::NotSent | Self::NotWritten => SaveOutcome::NotWritten,
            Self::NeedsCheck => SaveOutcome::NeedsCheck,
            Self::Unknown => SaveOutcome::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSaveRecord {
    pub location: PluginLocation,
    pub completion: Option<PluginCompletion>,
}

impl SaveId {
    pub fn plugin_completion(&self) -> Option<PluginCompletion> {
        self.0.completion.get()?.plugin
    }
}

impl SaveIssue {
    pub fn plugin(&self) -> Option<PluginSaveRecord> {
        self.id.0.plugin.as_ref()?;
        let SaveTarget::PluginSetting(location) = &self.target else { return None };
        let completion = self.outcome.and_then(|_| self.id.plugin_completion());
        Some(PluginSaveRecord { location: location.clone(), completion })
    }
}

impl SaveIssues {
    pub fn plugin_shown(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> Option<PluginSaveRecord> {
        let state = self.0.lock_shown(shown)?;
        state.view.snapshot.entries.iter().find(|entry| &entry.id == id)?.plugin()
    }

    pub fn plugin_field_shown(
        &self,
        shown: &Arc<SaveSnapshot>,
        id: &SaveId,
        facts: &Facts,
        current: &PluginSnapshot,
    ) -> Option<PluginLocation> {
        let record = self.plugin_shown(shown, id)?;
        record.completion?;
        let plugin = record.location.plugin()?;
        let key = record.location.field()?;
        let mut cards = facts.cards.iter().filter(|card| card.plugin == plugin);
        let card = cards.next()?;
        let mut entries = facts.entries.iter().filter(|entry| entry.plugin == plugin);
        let entry = entries.next()?;
        if cards.next().is_some() || entries.next().is_some() || !card.settings
            || matches!(card.status, Status::Updating) || card.runtime != record.location.runtime()
            || entry.values.failed || current.plugin() != plugin || !current.values().contains_key(key)
        {
            return None;
        }
        let (_, field) = ordinary(&entry.settings, key)?;
        if !id.0.plugin.as_ref()?.matches(current, |declared| declared.key == key && declared.kind == field.kind)
            || !visible(entry, field, current)
        {
            return None;
        }
        Some(record.location)
    }
}

impl SaveWindow {
    pub fn begin_plugin(
        &self,
        entry: &Entry,
        key: &str,
        runtime: PluginRuntime,
        original: &PluginSnapshot,
    ) -> Option<PluginRequest> {
        let (location, field) = PluginLocation::setting(entry, key, runtime)?;
        let installation = Installation::capture(&location, field, original)?;
        let target = SaveTarget::PluginSetting(location);
        let request = self.register(self.issues.0.lock(), target, None, Some(installation), None);
        Some(PluginRequest(request))
    }
}

#[must_use]
pub struct PluginRequest(SaveRequest);

impl PluginRequest {
    pub fn id(&self) -> SaveId {
        self.0.id()
    }

    pub fn not_sent(self) {
        self.complete(PluginCompletion::NotSent);
    }

    pub fn finish(self, result: &Result<PluginSnapshot, Error>, proposed: Option<&Value>) {
        let completion = match result {
            Ok(saved) if self.0.id.0.plugin.as_ref().is_some_and(|origin| origin.confirms(saved, proposed)) => {
                PluginCompletion::Saved
            }
            Ok(_) | Err(Error::Conflict) => PluginCompletion::NeedsCheck,
            Err(Error::SaveFailed | Error::Unavailable) => PluginCompletion::Unknown,
            Err(Error::NotInstalled | Error::Busy | Error::Invalid(_) | Error::InvalidPath
                | Error::ReadFailed | Error::TooLarge) => PluginCompletion::NotWritten,
        };
        self.complete(completion);
    }

    fn complete(mut self, completion: PluginCompletion) {
        self.0.settle(completion.outcome(), None, Some(completion));
    }
}
