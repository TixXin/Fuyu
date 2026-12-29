mod condition;
mod drafts;
mod fields;
mod options;
mod paths;
mod reset;
mod secrets;
pub(super) mod sidebar;
mod tables;
#[cfg(test)]
mod tests;
mod undo;

pub(super) use undo::topic_status;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    mem,
    sync::{Arc, OnceLock},
};

use app_kernel::{SettingIssue, Status};
use app_kit::{Lang, form::{Field, Form, FormEvent, FormSpec, FormTyped, Value}};
use fuyu_api::{Setting, SettingKind};
use gpui::{AppContext, Context, Entity, EntityId, SharedString, Subscription, Window};
use serde_json::Value as Json;

use super::{FreshSettings, known::Known, pages, topics::Stage};
use crate::{
    Entry, Facts, PluginEdits, PluginPatchError as Error, PluginSnapshot, Source, Word,
    spec::{self, table::is_table}, store,
};

type Saved = Result<PluginSnapshot, Error>;

pub(super) struct Owner {
    confirmed: PluginSnapshot,
    session: PluginEdits,
    stopped: Arc<OnceLock<Error>>,
    issued: u64,
    answered: u64,
    writing: BTreeMap<u64, EntityId>,
}

impl Owner {
    pub(super) fn open(facts: &Facts, id: &str, snapshot: PluginSnapshot) -> Result<Self, Error> {
        if facts.card(id).is_some_and(|card| matches!(card.status, Status::Updating)) {
            return Err(Error::Busy);
        }
        let mut entries = facts.entries.iter().filter(|entry| entry.plugin == id);
        let entry = entries.next().ok_or(Error::Unavailable)?;
        if entry.values.failed {
            return Err(Error::ReadFailed);
        }
        if id != snapshot.plugin() || entries.next().is_some()
            || entry.settings.iter().any(|field| {
                snapshot.values().get(&field.key).is_some_and(|value| value != entry.now(field))
            })
        {
            return Err(Error::Conflict);
        }
        for field in entry.settings.iter().filter(|field| ordinary(field) && !is_table(field)) {
            if snapshot.is_set(&field.key)
                && !snapshot.values().get(&field.key).is_some_and(|value| field.accepts(value)) {
                return Err(Error::ReadFailed);
            }
        }
        Ok(Self {
            session: snapshot.edits(),
            confirmed: snapshot,
            stopped: Arc::default(),
            issued: 0,
            answered: 0,
            writing: BTreeMap::new(),
        })
    }
}

#[derive(Clone)]
struct Target {
    source: drafts::Origin,
    page: SharedString,
    form: EntityId,
    read: u64,
    row: Field,
    field: Setting,
    snapshot: PluginSnapshot,
    session: PluginEdits,
    issued: u64,
}

impl Target {
    fn plugin(&self) -> &str {
        self.snapshot.plugin()
    }

    fn path(&self) -> bool {
        matches!(self.field.kind, SettingKind::File | SettingKind::Folder)
    }

    fn stored(&self, entry: &Entry, input: &Given) -> Result<Option<Json>, Error> {
        let input = match input {
            Given::Reset => return Ok(None),
            Given::Plain(value) => value,
            Given::Table(table) => return Ok((!spec::same(table, &self.field.default)).then(|| table.clone())),
        };
        if self.path() && matches!(input, Value::Text(s) if s.is_empty()) {
            return Ok(None);
        }
        if options::dynamic(&self.field) && self.row.default.as_ref() == Some(input) {
            return Err(Error::Invalid(SettingIssue::InvalidValue));
        }
        let value = spec::checked_value(entry, &self.field, input).ok_or_else(|| {
            if self.path() { Error::InvalidPath } else { Error::Invalid(SettingIssue::InvalidValue) }
        })?;
        Ok(Some(value))
    }
}

#[derive(Clone)]
enum Given {
    Plain(Value),
    Reset,
    Table(Json),
}

impl From<Value> for Given {
    fn from(value: Value) -> Self {
        Self::Plain(value)
    }
}

struct Input {
    target: Target,
    value: Given,
}

struct Pending {
    serial: u64,
    input: Input,
    stored: Result<Option<Json>, Error>,
}

struct Failure {
    source: drafts::Origin,
    revision: u64,
    reason: Word,
    drafts: BTreeMap<SharedString, fields::Draft>,
    discard: bool,
}

struct InvalidField {
    error: Error,
    value: Value,
}

struct Patch {
    session: PluginEdits,
    stopped: Arc<OnceLock<Error>>,
    plugin: String,
    serial: u64,
    condition: Result<condition::Condition, Error>,
    stored: Result<Option<Json>, Error>,
}

#[derive(Clone)]
struct Ticket {
    read: u64,
    serial: u64,
    session: PluginEdits,
    plugin: String,
    key: SharedString,
}

#[derive(Default)]
pub(super) struct State {
    read: u64,
    page: Option<SharedString>,
    origin: Option<PluginSnapshot>,
    listeners: Vec<Subscription>,
    fields: HashMap<SharedString, Field>,
    picker: Option<Word>,
    typing: BTreeMap<SharedString, Input>,
    released: HashMap<SharedString, Target>,
    cells: BTreeMap<SharedString, tables::Typing>,
    tables: BTreeMap<SharedString, tables::Held>,
    secrets: BTreeMap<SharedString, secrets::Kept>,
    lang: Lang,
    pending: BTreeMap<SharedString, Pending>,
    failed: BTreeMap<String, Failure>,
    invalid: BTreeMap<SharedString, InvalidField>,
    revision: u64,
    reviewing: Option<u64>,
    notice: Option<undo::Notice>,
}

impl State {
    pub(super) fn new(form: &Entity<Form>, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        Self {
            listeners: Self::listen(form, window, cx),
            ..Self::default()
        }
    }

    fn listen(form: &Entity<Form>, window: &mut Window, cx: &mut Context<FreshSettings>) -> Vec<Subscription> {
        vec![
            cx.subscribe(form, FreshSettings::plugin_activity),
            cx.subscribe(form, FreshSettings::plugin_draft),
            cx.subscribe(form, FreshSettings::plugin_drag),
            cx.subscribe_in(form, window, FreshSettings::hear),
            cx.subscribe(form, FreshSettings::look_moved),
            cx.subscribe(form, FreshSettings::look_canceled),
            cx.subscribe_in(form, window, FreshSettings::browse),
            cx.subscribe_in(form, window, FreshSettings::plugin_action),
            cx.subscribe_in(form, window, FreshSettings::note_typed),
        ]
    }

    pub(super) fn has_read(&self, request: u64) -> bool {
        self.read == request
    }

    pub(super) fn has_table_draft(&self, key: &str) -> bool {
        self.tables.contains_key(key)
    }

    fn retain_draft(&mut self, input: Input, reason: Word) {
        self.revision += 1;
        let failed = self.failed.entry(input.target.plugin().to_owned()).or_insert_with(|| Failure {
            source: input.target.source.clone(), revision: self.revision,
            reason, drafts: BTreeMap::new(), discard: false,
        });
        failed.revision = self.revision;
        failed.discard = false;
        failed.drafts.insert(input.target.row.key.clone(), input.into());
    }

    fn stop(&mut self, plugin: &str, reason: Error) {
        let reason = fields::message(reason);
        self.fold_cells();
        for (_, pending) in self.pending.extract_if(.., |_, p| p.input.target.plugin() == plugin).collect::<Vec<_>>() {
            self.retain_draft(pending.input, reason);
        }
        for (_, input) in self.typing.extract_if(.., |_, i| i.target.plugin() == plugin).collect::<Vec<_>>() {
            self.retain_draft(input, reason);
        }
        self.clear_invalid(plugin);
        self.stop_tables(plugin, reason);
    }

    fn clear_invalid(&mut self, plugin: &str) {
        self.invalid.retain(|key, _| spec::parts(key).is_none_or(|(owner, _)| owner != plugin));
    }

    pub(super) fn reloaded(&mut self, request: u64, old: &Known, now: &Known) {
        self.read = request;
        let mut stale = BTreeSet::new();
        for (_, pending) in mem::take(&mut self.pending) {
            stale.insert(pending.input.target.plugin().to_owned());
            self.retain_draft(pending.input, Word::PluginEditRefresh);
        }
        let mut kept_typing = BTreeMap::new();
        for (key, mut input) in mem::take(&mut self.typing) {
            let plugin = input.target.plugin().to_owned();
            if !stale.contains(&plugin) && !self.failed.contains_key(&plugin)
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
            if stale.contains(plugin) || self.failed.contains_key(plugin) {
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
            if !stale.contains(plugin) && !self.failed.contains_key(plugin)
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
            !stale.contains(plugin) && !self.failed.contains_key(plugin)
                && old.plugins.get(plugin).and_then(|res| res.as_ref().ok())
                    .is_some_and(|prev| renewable(plugin, &prev.confirmed, old, now).is_some())
        });
        let keep_page = self.page.as_deref().and_then(pages::plugin_of).and_then(|plugin| {
            if stale.contains(plugin) || self.failed.contains_key(plugin) {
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
        self.failed.retain(|_, issue| !issue.discard);
    }
}

impl FreshSettings {
    pub(super) fn bind_plugin_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::PLUGIN_LIST {
            self.plugin_edit.reviewing = None;
        }
        self.panels.sync_plugin_inputs(&self.plugin_edit);
        if self.plugin_edit.notice.as_ref().is_some_and(|notice| !notice.here(self)) {
            self.dismiss_plugin_notice(cx);
        }
        let plugin = pages::plugin_of(&self.at);
        let page = plugin.map(|_| self.at.clone());
        if page == self.plugin_edit.page {
            return;
        }
        self.plugin_edit.keep_secrets_of(plugin);
        let origin = plugin.and_then(|id| self.known.plugins.get(id)?.as_ref().ok())
            .map(|owner| owner.confirmed.clone());
        if let Some(previous) = &self.plugin_edit.origin
            && plugin == Some(previous.plugin())
            && origin.as_ref().is_none_or(|now| !now.same_owner(previous))
        {
            self.forget_topic();
        }
        self.plugin_edit.origin = origin;
        self.plugin_edit.page = page;
        self.plugin_edit.picker = None;
        self.plugin_edit.fields.clear();
        self.plugin_edit.released.clear();
        self.form = cx.new(|cx| Form::new(FormSpec::default(), cx).sounding(crate::search::text::sounds_like));
        self.plugin_edit.listeners = State::listen(&self.form, window, cx);
    }

    fn plugin_row(&self, key: &SharedString) -> Option<(&Owner, &Field, &Setting)> {
        let state = &self.plugin_edit;
        if !self.loaded || state.page.as_ref() != Some(&self.at) || !self.rows.contains(key) {
            return None;
        }
        let row = state.fields.get(key)?;
        let (plugin, name) = spec::parts(key)?;
        if pages::plugin_of(&self.at) != Some(plugin) || state.failed.contains_key(plugin) {
            return None;
        }
        let owner = self.known.plugins.get(plugin)?.as_ref().ok()?;
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let mut fields = entry.settings.iter().filter(|field| field.key == name);
        let field = fields.next()?;
        if !is_table(field) && (fields.next().is_some() || name.is_empty()
            || name.contains(|c: char| c.is_control() || c.is_whitespace())
            || self.rows.iter().filter(|k| *k == key).count() != 1) {
            return None;
        }
        if owner.confirmed.plugin() != plugin || !ordinary(field) || !entry.editable(field)
            || owner.confirmed.values().get(name) != Some(entry.now(field)) {
            return None;
        }
        if !is_table(field) && (state.read != self.reading.get() || owner.stopped.get().is_some()
            || !state.origin.as_ref().is_some_and(|origin| origin.same_owner(&owner.confirmed))) {
            return None;
        }
        if options::dynamic(field) && !self.choice_available(entry, field) {
            return None;
        }
        Some((owner, row, field))
    }

    fn plugin_target(&self, key: &SharedString) -> Option<Target> {
        let (owner, row, field) = self.plugin_row(key)?;
        Some(Target {
            source: drafts::Origin::capture(&self.known.facts, &owner.confirmed)?,
            page: self.at.clone(),
            form: self.form.entity_id(),
            read: self.plugin_edit.read,
            row: row.clone(),
            field: field.clone(),
            snapshot: owner.confirmed.clone(),
            session: owner.session.clone(),
            issued: owner.issued,
        })
    }

    fn current_target(&self, target: &Target) -> bool {
        target.form == self.form.entity_id() && target.read == self.plugin_edit.read
            && target.page == self.at && self.plugin_row(&target.row.key).is_some_and(|(owner, _, field)| {
                field == &target.field && owner.session.same_session(&target.session)
                    && owner.confirmed.same_owner(&target.snapshot)
            })
            && (is_table(&target.field) || target.installed(self.source.as_ref()))
    }

    pub(super) fn plugin_typed(&mut self, event: &FormTyped, cx: &mut Context<Self>) {
        self.watch_sidebar_input(cx);
        self.plugin_edit.released.remove(&event.key);
        let typing = &mut self.plugin_edit.typing;
        let Some(value) = &event.value else {
            if let Some(input) = typing.remove(&event.key) {
                let key = event.key.clone();
                let form = input.target.form;
                self.plugin_edit.released.insert(key.clone(), input.target);
                let this = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |this, _| {
                        if this.form.entity_id() == form {
                            this.plugin_edit.released.remove(&key);
                        }
                    });
                });
            }
            return;
        };
        if let Some(input) = typing.get_mut(&event.key) {
            input.value = value.clone().into();
        } else if let Some(target) = self.plugin_target(&event.key)
            && !options::dynamic(&target.field) && !is_table(&target.field) {
            self.plugin_edit.typing.insert(event.key.clone(), Input { target, value: value.clone().into() });
        }
    }

    pub(super) fn plugin_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Change { key, value } => {
                self.edit_plain(key, Given::Plain(value.clone()), window, cx);
            }
            FormEvent::Press(key) => {
                if !self.ask_secret_again(key, window, cx) {
                    self.discard_plugin(key, window, cx);
                }
            }
        }
    }

    fn prepare_plugin(&mut self, input: Input) -> Option<(Ticket, Patch)> {
        let target = &input.target;
        if !self.current_target(target) {
            self.plugin_edit.retain_draft(input, Word::PluginEditRefresh);
            return None;
        }
        let plugin = target.plugin().to_owned();
        let key = target.row.key.clone();
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let stored = target.stored(entry, &input.value);
        if let Err(error @ (Error::Invalid(_) | Error::InvalidPath)) = stored {
            if options::dynamic(&target.field) {
                return None;
            }
            if let Given::Plain(value) = input.value {
                self.plugin_edit.invalid.insert(key.clone(), InvalidField { error, value });
            }
            self.plugin_edit.pending.remove(&key);
            return None;
        }
        self.plugin_edit.invalid.remove(&key);
        let owner = self.known.plugins.get_mut(&plugin)?.as_mut().ok()?;
        let name = &target.field.key;
        let unchanged = match self.plugin_edit.pending.get(&key) {
            Some(previous) => previous.stored == stored && stored.is_ok(),
            None => match &stored {
                Ok(Some(value)) => owner.confirmed.values().get(name).is_some_and(|now| spec::same(now, value)),
                Ok(None) => !owner.confirmed.is_set(name),
                Err(_) => false,
            },
        };
        if unchanged { return None; }
        self.changes += 1;
        let serial = self.changes;
        owner.issued = serial;
        let ticket = Ticket {
            read: target.read, serial, session: target.session.clone(), plugin: plugin.clone(), key: key.clone(),
        };
        let patch = Patch {
            session: target.session.clone(), stopped: owner.stopped.clone(), plugin, serial,
            condition: condition::Condition::capture(entry, &target.field, owner.answered).and_then(|condition| {
                condition.with_input(&target.snapshot, &target.row, &input.value, &stored, self.source.as_ref())
            }),
            stored: stored.clone(),
        };
        self.plugin_edit.pending.insert(key, Pending { serial, input, stored });
        Some((ticket, patch))
    }

    fn submit_plugin(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        self.plugin_edit.picker = None;
        let table = matches!(input.value, Given::Table(_));
        let title = input.target.row.title.clone();
        if let Some((ticket, patch)) = self.prepare_plugin(input) {
            if !table {
                self.begin_plugin_notice(&ticket, title, cx);
            }
            self.start_option_write(&ticket);
            self.save(move |source| patch.apply(source, None), move |this, result, window, cx| {
                this.plugin_reply(ticket, result, false, window, cx);
            }, window, cx);
        } else if !table && self.plugin_edit.pending.is_empty() {
            self.dismiss_plugin_notice(cx);
        }
        self.fill(window, cx);
        cx.notify();
    }

    fn plugin_reply(
        &mut self, ticket: Ticket, saved: Result<undo::Receipt, Error>, reverting: bool,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Ticket { read, serial, session, plugin, key } = ticket;
        let Some(Ok(owner)) = self.known.plugins.get_mut(&plugin) else { return };
        if self.plugin_edit.read != read || !owner.session.same_session(&session)
            || serial <= owner.answered || serial > owner.issued {
            return;
        }
        let Some(form) = owner.writing.remove(&serial) else { return };
        owner.answered = serial;
        let saved = saved.and_then(|receipt| {
            let snapshot = &receipt.snapshot;
            let (id, name) = spec::parts(&key).ok_or(Error::Conflict)?;
            if id != plugin || !owner.confirmed.same_owner(snapshot) {
                return Err(Error::Conflict);
            }
            let entry = Arc::make_mut(&mut self.known.facts).entries.iter_mut().find(|entry| entry.plugin == plugin)
                .ok_or(Error::Unavailable)?;
            let field = entry.settings.iter().find(|field| field.key == name).ok_or(Error::Conflict)?;
            if !snapshot.values().contains_key(name) || receipt.table != is_table(field)
                || !receipt.table && !undo::installed(self.source.as_ref(), snapshot, Some(entry))
                || !receipt.follows(&owner.confirmed, field) {
                return Err(Error::Conflict);
            }
            for (name, value) in snapshot.values() {
                if entry.values.get(name) != Some(value) {
                    entry.set_current(name, value.clone());
                }
            }
            Ok(receipt)
        });
        let success = saved.is_ok();
        match saved {
            Ok(receipt) => {
                owner.confirmed = receipt.snapshot;
                let latest = owner.issued == serial;
                let pending = &mut self.plugin_edit.pending;
                let answered = pending.get(&key).is_some_and(|p| p.serial == serial);
                if answered {
                    pending.remove(&key);
                }
                if receipt.table {
                    self.saved_up_to(&plugin, serial);
                } else if latest && (answered || reverting) {
                    self.finish_plugin_notice(serial, receipt.changed, receipt.undo, reverting, cx);
                }
                self.panels.look_again(cx);
            }
            Err(error) => {
                let _ = owner.stopped.set(error);
                self.plugin_edit.stop(&plugin, error);
                self.forget_unsaved(&plugin);
                self.failed_plugin_notice(&plugin, serial, reverting, error, cx);
            }
        }
        self.panels.sync_plugin_inputs(&self.plugin_edit);
        if self.form.entity_id() == form {
            self.plugin_form.options.written(success, cx);
        }
        if pages::plugin_of(&self.at) == Some(&plugin) {
            self.fill(window, cx);
        }
        cx.notify();
    }

    pub(super) fn send_plugin_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, input) in mem::take(&mut self.plugin_edit.typing) {
            self.submit_plugin(input, window, cx);
        }
        self.send_cells(window, cx);
        self.send_secrets(window, cx);
    }

    pub(super) fn finish_plugin_edits(&mut self) {
        let typed = mem::take(&mut self.plugin_edit.typing).into_values();
        let inputs: Vec<_> = typed.chain(self.finished_tables()).collect();
        for input in inputs {
            if let Some((_, patch)) = self.prepare_plugin(input) {
                self.writes.push(Box::new(move |source| {
                    patch.write(source).map(|_| None).map_err(|_| "plugin settings not saved".to_owned())
                }));
            }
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

fn ordinary(field: &Setting) -> bool {
    !matches!(field.kind, SettingKind::Password | SettingKind::Unknown)
        && !field.extra.contains_key("secret_id")
}
