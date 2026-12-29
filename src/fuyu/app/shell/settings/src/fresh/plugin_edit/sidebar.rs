use std::{collections::BTreeMap, sync::Arc};

use app_kernel::PluginRecord;
use gpui::{Context, SharedString, Window};

use super::{
    Entry, Error, FreshSettings, Json, Owner, PluginEdits, PluginSnapshot, Setting, SettingKind,
    Source, State, Status, Ticket, Word, condition::Condition, is_table, options, ordinary, pages,
    spec, store,
};
use crate::fresh::known::Known;

#[derive(Clone)]
pub(in crate::fresh) struct Row {
    pub(in crate::fresh) id: SharedString,
    key: SharedString,
    read: u64,
    field: Setting,
    original: PluginSnapshot,
    session: PluginEdits,
}

#[derive(Clone, Copy)]
pub(in crate::fresh) enum Trouble {
    Skip(Word),
    Unconfirmed,
}

use Trouble::{Skip, Unconfirmed};

type Reply = Result<PluginSnapshot, Trouble>;

impl State {
    pub(in crate::fresh) fn sidebar_inputs(&self) -> (u64, BTreeMap<String, Word>) {
        let mut held = BTreeMap::new();
        for input in self.pending.values() {
            held.insert(input.input.target.plugin().to_owned(), Word::SavingSetting);
        }
        for plugin in self.failed.keys() {
            held.insert(plugin.clone(), Word::PluginEditDraft);
        }
        for key in self.typing.keys().chain(self.cells.keys()).chain(self.tables.keys()).chain(self.invalid.keys()) {
            if let Some((plugin, _)) = spec::parts(key) {
                held.insert(plugin.to_owned(), Word::PluginEditDraft);
            }
        }
        (self.read, held)
    }

    fn occupied(&self, plugin: &str) -> Option<Word> {
        let (_, held) = self.sidebar_inputs();
        held.get(plugin).copied().or_else(|| self.released.values()
            .any(|target| target.plugin() == plugin).then_some(Word::PluginEditDraft))
    }
}

fn setting<'a>(known: &'a Known, plugin: &str, name: &str) -> Result<(&'a Owner, &'a Entry, &'a Setting), Word> {
    let unknown = Word::SidebarUnknown;
    let owner = known.plugins.get(plugin).and_then(|owner| owner.as_ref().ok()).ok_or(unknown)?;
    let mut entries = known.facts.entries.iter().filter(|e| e.plugin == plugin);
    let entry = entries.next().ok_or(unknown)?;
    let mut fields = entry.settings.iter().filter(|field| field.key == name);
    let field = fields.next().ok_or(unknown)?;
    if plugin.is_empty() || name.is_empty() || name.contains(char::is_whitespace)
        || entries.next().is_some() || fields.next().is_some() || owner.confirmed.plugin() != plugin
        || owner.stopped.get().is_some() || entry.values.failed
    {
        return Err(unknown);
    }
    if !ordinary(field) || is_table(field) || field.extra.contains_key("item_fields")
        || matches!(field.kind, SettingKind::File | SettingKind::Folder)
        || field.default.is_null()
    {
        return Err(Word::SidebarOnPage);
    }
    if options::dynamic(field) && (!entry.ready(field) || entry.values.results.get(name) == Some(&false)) {
        return Err(Word::SidebarChoices);
    }
    if !entry.editable(field) || known.facts.card(plugin).is_some_and(|card| {
        matches!(card.status, Status::Off { .. } | Status::Updating)
    }) {
        return Err(Word::SidebarDisabled);
    }
    if owner.confirmed.values().get(name) != Some(entry.now(field)) {
        return Err(Word::SidebarChanged);
    }
    Ok((owner, entry, field))
}

fn installed(source: &dyn Source, snapshot: &PluginSnapshot, entry: Option<&Entry>) -> bool {
    if snapshot.is_demo() {
        return true;
    }
    let Some(PluginRecord::Installed(state)) = source.plugin_states()
        .and_then(|mut states| states.remove(snapshot.plugin())) else { return false };
    state.saved_on() && !state.update_pending && !state.paused && !state.runtime_blocked
        && !matches!(state.status, Some(Status::Updating | Status::Off { .. }))
        && snapshot.matches_state(&state)
        && entry.is_none_or(|entry| entry.values.read_owner.upgrade()
            .is_some_and(|manifest| state.matches_manifest(&manifest) == Some(true)))
}

impl Row {
    pub(in crate::fresh) fn capture(
        known: &Known, index: &pages::Index, id: &SharedString, read: u64,
    ) -> Result<Self, Word> {
        let key = pages::field_of(id).ok_or(Word::SidebarUnknown)?;
        let (plugin, name) = spec::parts(key).ok_or(Word::SidebarUnknown)?;
        if pages::plugin_of(pages::page_of(id)) != Some(plugin) || spec::key(plugin, name) != key {
            return Err(Word::SidebarUnknown);
        }
        let (owner, entry, field) = setting(known, plugin, name)?;
        let original = &owner.confirmed;
        if !original.is_demo() && entry.values.read_owner.upgrade().is_none() {
            return Err(Word::SidebarUnknown);
        }
        if !index.can_restore(id) {
            return Err(Word::SidebarOnPage);
        }
        if !original.is_set(name) || entry.now(field) == &field.default {
            return Err(Word::SidebarChanged);
        }
        if options::dynamic(field) {
            let choices = index.usual(id);
            let [(row, [_, selected])] = choices.as_slice() else { return Err(Word::SidebarChoices) };
            let mut probe = entry.clone();
            probe.values.insert(name.to_owned(), field.default.clone());
            if row != key || !spec::change(std::slice::from_mut(&mut probe), key, selected)
                .is_some_and(|(owner, field, kept)| owner == plugin && field == name
                    && kept.as_ref() == original.values().get(name))
            {
                return Err(Word::SidebarChoices);
            }
        }
        Ok(Self {
            id: id.clone(), key: key.to_owned().into(), read, field: field.clone(),
            original: original.clone(), session: owner.session.clone(),
        })
    }

    pub(in crate::fresh) fn plugin(&self) -> &str {
        self.original.plugin()
    }

    pub(in crate::fresh) fn current(&self, known: &Known, read: u64, expected: &PluginSnapshot) -> bool {
        self.read == read && self.original.same_owner(expected)
            && known.plugins.get(self.plugin()).and_then(|owner| owner.as_ref().ok()).is_some_and(|owner| {
                self.session.same_session(&owner.session) && std::ptr::eq(expected.values(), owner.confirmed.values())
            })
    }

    fn prepare(&self, view: &FreshSettings, expected: &PluginSnapshot, undo: bool) -> Result<Condition, Word> {
        let plugin = self.plugin();
        let state = &view.plugin_edit;
        let key = &self.field.key;
        if !view.loaded || self.read != view.reading.get() || !self.current(&view.known, state.read, expected)
            || pages::plugin_of(pages::page_of(&self.id)) != Some(plugin)
            || pages::field_of(&self.id) != Some(self.key.as_ref())
            || spec::parts(&self.key) != Some((plugin, key.as_str()))
        {
            return Err(Word::SidebarChanged);
        }
        if let Some(why) = state.occupied(plugin) { return Err(why); }
        let (owner, entry, field) = setting(&view.known, plugin, key)?;
        if owner.issued != owner.answered || !owner.writing.is_empty() {
            return Err(Word::SavingSetting);
        }
        if field != &self.field || !installed(view.source.as_ref(), expected, Some(entry)) {
            return Err(Word::SidebarChanged);
        }
        if options::dynamic(field) && !view.choice_available(entry, field) {
            return Err(Word::SidebarChoices);
        }
        if undo {
            if expected.is_set(key) || expected.values().get(key) != Some(&field.default) {
                return Err(Word::SidebarChanged);
            }
        } else if expected.is_set(key) != self.original.is_set(key)
            || expected.values().get(key) != self.original.values().get(key)
        {
            return Err(Word::SidebarChanged);
        }
        Condition::capture(entry, field, owner.answered).map_err(|_| Word::SidebarDisabled)
    }

    fn value(&self, undo: bool) -> Option<Json> {
        let name = &self.field.key;
        if undo && self.original.is_set(name) {
            self.original.values().get(name).cloned()
        } else {
            None
        }
    }
}

struct Write {
    expected: PluginSnapshot,
    condition: Condition,
    session: PluginEdits,
    serial: u64,
    value: Option<Json>,
}

impl Write {
    fn send(self, source: &dyn Source) -> Reply {
        let Self { expected, condition, session, serial, value } = self;
        let field = &condition.field;
        let key = field.key.clone();
        let target = value.as_ref().unwrap_or(&field.default).clone();
        let written = value.is_some();
        if expected.is_set(&key) == written && expected.values().get(&key) == Some(&target) {
            return Err(Skip(Word::SidebarChanged));
        }
        store::check_write_value(field, value.as_ref()).map_err(|_| Skip(Word::SidebarDisabled))?;
        let check = condition.before_write(source, value.as_ref());
        let saved = session.patch_one(source, expected.plugin(), &key, value, serial, |latest, changes| {
            if !std::ptr::eq(latest.values(), expected.values()) || !installed(source, latest, None) {
                return Err(Error::Conflict);
            }
            check(latest, changes)
        }).map_err(|error| match error {
            Error::Conflict | Error::NotInstalled => Skip(Word::SidebarChanged),
            Error::Busy => Skip(Word::PluginEditBusy),
            Error::Invalid(_) | Error::InvalidPath => Skip(Word::SidebarDisabled),
            _ => Unconfirmed,
        })?;
        if !installed(source, &saved, None) || !expected.same_owner(&saved)
            || saved.is_set(&key) != written || saved.values().get(&key) != Some(&target)
            || saved.values().len() != expected.values().len()
            || expected.values().iter().any(|(name, before)| name != &key
                && (saved.values().get(name) != Some(before) || saved.is_set(name) != expected.is_set(name)))
        {
            return Err(Unconfirmed);
        }
        Ok(saved)
    }
}

impl FreshSettings {
    pub(super) fn watch_sidebar_input(&self, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = this.update(cx, |view, cx| {
                if view.panels.sync_plugin_inputs(&view.plugin_edit) { cx.notify(); }
            });
        });
    }

    pub(in crate::fresh) fn check_sidebar(&self, row: &Row, latest: Option<&PluginSnapshot>, undo: bool) -> Result<(), Word> {
        row.prepare(self, latest.unwrap_or(&row.original), undo).map(|_| ())
    }

    pub(in crate::fresh) fn save_sidebar(
        &mut self, row: &Row, latest: Option<&PluginSnapshot>, undo: bool,
        reply: impl FnOnce(&mut Self, Reply, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window, cx: &mut Context<Self>,
    ) -> Result<(), Word> {
        let expected = latest.unwrap_or(&row.original);
        let condition = row.prepare(self, expected, undo)?;
        let plugin = row.plugin().to_owned();
        let owner = self.known.plugins.get_mut(&plugin).and_then(|owner| owner.as_mut().ok())
            .ok_or(Word::SidebarUnknown)?;
        self.changes += 1;
        let serial = self.changes;
        owner.issued = serial;
        let ticket = Ticket {
            read: row.read, serial, session: row.session.clone(), plugin, key: row.key.clone(),
        };
        let work = Write {
            expected: expected.clone(), condition, serial, session: row.session.clone(), value: row.value(undo),
        };
        self.start_option_write(&ticket);
        self.save(move |source| work.send(source), move |this, result, window, cx| {
            let result = this.sidebar_reply(ticket, result, window, cx);
            reply(this, result, window, cx);
        }, window, cx);
        Ok(())
    }

    fn sidebar_reply(&mut self, ticket: Ticket, result: Reply, window: &mut Window, cx: &mut Context<Self>) -> Reply {
        let Ticket { read, serial, session, plugin, key } = ticket;
        let owner = self.known.plugins.get_mut(&plugin).and_then(|owner| owner.as_mut().ok()).ok_or(Unconfirmed)?;
        if !session.same_session(&owner.session) || serial <= owner.answered || serial > owner.issued {
            return Err(Unconfirmed);
        }
        let form = owner.writing.remove(&serial).ok_or(Unconfirmed)?;
        owner.answered = serial;
        let result = result.and_then(|saved| {
            if self.plugin_edit.read != read || self.reading.get() != read
                || !owner.confirmed.same_owner(&saved) || !installed(self.source.as_ref(), &saved, None) {
                return Err(Unconfirmed);
            }
            let (_, name) = spec::parts(&key).ok_or(Unconfirmed)?;
            let entry = Arc::make_mut(&mut self.known.facts).entries.iter_mut().find(|e| e.plugin == plugin).ok_or(Unconfirmed)?;
            entry.set_current(name, saved.values().get(name).ok_or(Unconfirmed)?.clone());
            owner.confirmed = saved.clone();
            Ok(saved)
        });
        if form == self.form.entity_id() {
            self.plugin_form.options.written(result.is_ok(), cx);
        }
        if result.is_ok() {
            if pages::plugin_of(&self.at) == Some(&plugin) {
                self.fill(window, cx);
            }
            self.panels.look_again(&self.known, cx);
        }
        result
    }
}
