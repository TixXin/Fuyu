use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates};
use fuyu_api::conditions_hold;
use gpui::{EntityId, SharedString};

use super::{Action, FreshSettings, ReadOwner, Source, available, pages, unique};

pub(super) struct Installations {
    listed: PluginStates,
    active: PluginStates,
}

impl Installations {
    pub(super) fn read(source: &dyn Source, kernel: &Kernel) -> Option<Self> {
        Some(Self { listed: source.plugin_states()?, active: kernel.plugin_states() })
    }

    fn installed(&self, plugin: &str, owner: &ReadOwner) -> Option<(&PluginState, &PluginState)> {
        let manifest = owner.upgrade()?;
        let PluginRecord::Installed(listed) = self.listed.get(plugin)? else { return None };
        let PluginRecord::Installed(active) = self.active.get(plugin)? else { return None };
        if listed.same_package(active) != Some(true) || active.matches_manifest(&manifest) != Some(true)
            || listed.since != active.since {
            return None;
        }
        Some((listed, active))
    }

    pub(super) fn available(&self, action: &Action) -> Option<bool> {
        let (listed, active) = self.installed(&action.plugin, &action.owner)?;
        Some(available(listed) && available(active))
    }
}

#[derive(PartialEq)]
pub(super) struct Origin {
    pub(super) key: SharedString,
    pub(super) action: Action,
    form: EntityId,
    page: SharedString,
    host: ReadOwner,
    since: u64,
}

impl Origin {
    pub(super) fn capture<'a>(
        view: &FreshSettings, key: &SharedString, action: Action, states: &'a Installations,
    ) -> Option<(Self, &'a PluginState)> {
        let page = pages::plugin_of(&view.at)?;
        let entries = &view.known.facts.entries;
        let host = unique(entries.iter().filter(|entry| entry.plugin == page))?;
        if !view.loaded || host.values.failed { return None; }
        states.installed(page, &host.values.read_owner)?;
        let (listed, active) = states.installed(&action.plugin, &action.owner)?;
        if !available(listed) || !available(active) { return None; }
        Some((Self {
            key: key.clone(),
            action,
            form: view.form.entity_id(),
            page: view.at.clone(),
            host: host.values.read_owner.clone(),
            since: active.since,
        }, active))
    }

    pub(super) fn checked<'a>(&self, view: &FreshSettings, states: &'a Installations) -> Option<&'a PluginState> {
        if view.rows.iter().filter(|row| **row == self.key).count() != 1 { return None; }
        let facts = &view.known.facts;
        let action = Action::declared(facts, &self.key)?;
        let entry = facts.entries.iter().find(|entry| entry.plugin == action.plugin)?;
        if !entry.values.running || entry.values.failed || entry.values.busy.contains_key(&action.block.id)
            || !conditions_hold(&entry.settings, &action.block.show_if().ok()?, &|field| entry.now(field).clone())
        {
            return None;
        }
        let (now, expected) = Self::capture(view, &self.key, action, states)?;
        (now == *self).then_some(expected)
    }
}

#[cfg(test)]
mod tests;
