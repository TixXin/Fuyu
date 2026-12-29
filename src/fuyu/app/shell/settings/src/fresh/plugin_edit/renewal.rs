use std::{collections::{BTreeMap, BTreeSet}, mem};

use app_kernel::Status;
use fuyu_api::Setting;

use super::{Owner, State, options};
use crate::{Entry, PluginSnapshot, Word, fresh::{known::Known, pages}, spec};

impl State {
    pub(in crate::fresh) fn reloaded(&mut self, request: u64, old: &Known, now: &Known) {
        self.read = request;
        let discarded: BTreeSet<String> = self.failed.iter()
            .filter(|(_, issue)| issue.discard)
            .map(|(plugin, _)| plugin.clone())
            .collect();
        self.failed.retain(|_, issue| !issue.discard);
        let mut stale = BTreeSet::new();
        for (_, pending) in mem::take(&mut self.pending) {
            stale.insert(pending.input.target.plugin().to_owned());
            self.retain_draft(pending.input, Word::PluginEditRefresh);
        }
        let mut kept_typing = BTreeMap::new();
        for (key, mut input) in mem::take(&mut self.typing) {
            let plugin = input.target.plugin().to_owned();
            if !stale.contains(&plugin) && !self.failed.contains_key(&plugin) && !discarded.contains(&plugin)
                && let Some((owner, entry)) = renewable(&plugin, &input.target.snapshot, old, now)
                && let Some(field) = entry.settings.iter().find(|field| field.key == input.target.field.key)
                && field_unchanged(&input.target.field, field)
                && entry.editable(field)
            {
                input.target.read = request;
                input.target.session = owner.session.clone();
                input.target.snapshot = owner.confirmed.clone();
                input.target.issued = owner.issued;
                kept_typing.insert(key, input);
            } else {
                stale.insert(plugin);
                self.retain_draft(input, Word::PluginEditChanged);
            }
        }
        self.typing = kept_typing;
        self.released.retain(|_, target| {
            let plugin = target.plugin();
            if stale.contains(plugin) || self.failed.contains_key(plugin) || discarded.contains(plugin) {
                return false;
            }
            let Some((owner, entry)) = renewable(plugin, &target.snapshot, old, now) else { return false };
            let Some(field) = entry.settings.iter().find(|field| field.key == target.field.key) else { return false };
            if !field_unchanged(&target.field, field) || !entry.editable(field) {
                return false;
            }
            target.read = request;
            target.session = owner.session.clone();
            target.snapshot = owner.confirmed.clone();
            target.issued = owner.issued;
            true
        });
        let mut fold_keys = Vec::new();
        for (key, typing) in &mut self.cells {
            let plugin = typing.target.plugin();
            if !stale.contains(plugin) && !self.failed.contains_key(plugin) && !discarded.contains(plugin)
                && let Some((owner, entry)) = renewable(plugin, &typing.target.snapshot, old, now)
                && let Some(field) = entry.settings.iter().find(|field| field.key == typing.target.field.key)
                && field_unchanged(&typing.target.field, field)
                && entry.editable(field)
            {
                typing.target.read = request;
                typing.target.session = owner.session.clone();
                typing.target.snapshot = owner.confirmed.clone();
                typing.target.issued = owner.issued;
            } else {
                fold_keys.push(key.clone());
            }
        }
        for key in fold_keys {
            if let Some(plugin) = self.fold_cell(&key) {
                stale.insert(plugin);
            }
        }
        self.invalid.retain(|key, _| {
            let Some((plugin, _)) = spec::parts(key) else { return false };
            !stale.contains(plugin) && !self.failed.contains_key(plugin) && !discarded.contains(plugin)
                && old.plugins.get(plugin).and_then(|res| res.as_ref().ok())
                    .is_some_and(|prev| renewable(plugin, &prev.confirmed, old, now).is_some())
        });
        let keep_page = self.page.as_deref().and_then(pages::plugin_of).and_then(|plugin| {
            if stale.contains(plugin) || self.failed.contains_key(plugin) || discarded.contains(plugin) {
                return None;
            }
            let origin = self.origin.as_ref().filter(|origin| origin.plugin() == plugin)?;
            let (owner, _) = renewable(plugin, origin, old, now)?;
            Some(owner.confirmed.clone())
        });
        if let Some(origin) = keep_page {
            self.origin = Some(origin);
        } else {
            self.page = None;
        }
    }
}

fn same_snapshot(a: &PluginSnapshot, b: &PluginSnapshot) -> bool {
    a.same_owner(b)
        && a.values() == b.values()
        && a.values().keys().all(|k| a.is_set(k) == b.is_set(k))
}

fn field_unchanged(old: &Setting, now: &Setting) -> bool {
    if options::dynamic(old) {
        old.key == now.key && old.kind == now.kind && old.default == now.default
            && old.extra.get("options_from") == now.extra.get("options_from")
            && old.extra.get("depends_on") == now.extra.get("depends_on")
    } else {
        old == now
    }
}

fn renewable<'a>(plugin: &str, snapshot: &PluginSnapshot, old: &Known, now: &'a Known) -> Option<(&'a Owner, &'a Entry)> {
    let Ok(prev) = old.plugins.get(plugin)? else { return None };
    if prev.stopped.get().is_some() { return None; }
    let Ok(owner) = now.plugins.get(plugin)? else { return None };
    if owner.stopped.get().is_some() || !same_snapshot(snapshot, &owner.confirmed) { return None; }
    if now.facts.card(plugin).is_some_and(|card| matches!(card.status, Status::Updating)) { return None; }
    let entry = now.facts.entries.iter().find(|entry| entry.plugin == plugin && !entry.values.failed)?;
    Some((owner, entry))
}
