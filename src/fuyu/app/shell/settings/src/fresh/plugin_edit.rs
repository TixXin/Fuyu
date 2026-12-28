mod condition;
mod fields;
mod options;
mod paths;
mod secrets;
mod tables;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, HashMap},
    mem,
    sync::{Arc, OnceLock},
};

use app_kernel::{SettingIssue, Status};
use app_kit::{Lang, form::{Field, Form, FormEvent, FormSpec, FormTyped, Value}};
use fuyu_api::{Setting, SettingKind};
use gpui::{AppContext, Context, Entity, EntityId, SharedString, Subscription, Window};
use serde_json::Value as Json;

use super::{FreshSettings, before::Before, pages};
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
            Given::Plain(value) => value,
            Given::Table(table) => return Ok((!spec::same(table, &self.field.default)).then(|| table.clone())),
        };
        if self.path() && matches!(input, Value::Text(s) if s.is_empty()) {
            return Ok(None);
        }
        let (_, _, value) = spec::change(&mut [entry.clone()], &self.row.key, input).ok_or_else(|| {
            if self.path() { Error::InvalidPath } else { Error::Invalid(SettingIssue::InvalidValue) }
        })?;
        Ok(value)
    }
}

#[derive(Clone)]
enum Given {
    Plain(Value),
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
    reason: Word,
    drafts: BTreeMap<SharedString, fields::Draft>,
    discard: bool,
}

struct Patch {
    session: PluginEdits,
    stopped: Arc<OnceLock<Error>>,
    plugin: String,
    serial: u64,
    condition: Result<condition::Condition, Error>,
    stored: Result<Option<Json>, Error>,
}

impl Patch {
    fn write(self, source: &dyn Source) -> Saved {
        if let Some(error) = self.stopped.get() {
            return Err(*error);
        }
        let result = self.stored.and_then(|value| {
            let condition = self.condition?;
            store::check_write_value(&condition.field, value.as_ref())?;
            let key = condition.field.key.clone();
            let check = condition.before_write(source, value.as_ref());
            self.session.patch_one(source, &self.plugin, &key, value, self.serial, check)
        });
        if let Err(error) = result {
            let _ = self.stopped.set(error);
        }
        result
    }
}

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
    listeners: Vec<Subscription>,
    fields: HashMap<SharedString, Field>,
    picker: Option<Word>,
    typing: BTreeMap<SharedString, Input>,
    cells: BTreeMap<SharedString, tables::Typing>,
    tables: BTreeMap<SharedString, tables::Held>,
    secrets: BTreeMap<SharedString, secrets::Kept>,
    lang: Lang,
    pending: BTreeMap<SharedString, Pending>,
    failed: BTreeMap<String, Failure>,
    returning: Option<u64>,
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
            cx.subscribe_in(form, window, FreshSettings::hear),
            cx.subscribe(form, FreshSettings::look_moved),
            cx.subscribe_in(form, window, FreshSettings::browse),
            cx.subscribe_in(form, window, FreshSettings::plugin_action),
            cx.subscribe_in(form, window, FreshSettings::note_typed),
        ]
    }

    fn retain_draft(&mut self, input: Input, reason: Word) {
        let failed = self.failed.entry(input.target.plugin().to_owned()).or_insert_with(|| Failure {
            reason, drafts: BTreeMap::new(), discard: false,
        });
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
        self.stop_tables(plugin, reason);
    }

    pub(super) fn reloaded(&mut self, request: u64) {
        self.fold_cells();
        self.read = request;
        self.page = None;
        self.failed.retain(|_, issue| !issue.discard);
        for (_, pending) in mem::take(&mut self.pending) {
            self.retain_draft(pending.input, Word::PluginEditRefresh);
        }
        for (_, input) in mem::take(&mut self.typing) {
            self.retain_draft(input, Word::PluginEditRefresh);
        }
    }
}

impl FreshSettings {
    pub(super) fn bind_plugin_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = pages::plugin_of(&self.at).map(|_| self.at.clone());
        if page == self.plugin_edit.page {
            return;
        }
        self.plugin_edit.keep_secrets_of(pages::plugin_of(&self.at));
        self.plugin_edit.page = page;
        self.plugin_edit.picker = None;
        self.plugin_edit.fields.clear();
        self.form = cx.new(|cx| Form::new(FormSpec::default(), cx).sounding(crate::window::hits::sounds_like));
        self.plugin_edit.listeners = State::listen(&self.form, window, cx);
    }

    fn plugin_target(&self, key: &SharedString) -> Option<Target> {
        let state = &self.plugin_edit;
        if !self.loaded || state.page.as_ref() != Some(&self.at) {
            return None;
        }
        let row = state.fields.get(key)?;
        let (plugin, name) = spec::parts(key)?;
        if state.failed.contains_key(plugin) {
            return None;
        }
        let owner = self.known.plugins.get(plugin)?.as_ref().ok()?;
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let field = entry.settings.iter().find(|field| field.key == name)?;
        if !entry.editable(field) || !ordinary(field) || !owner.confirmed.values().contains_key(name) {
            return None;
        }
        if options::dynamic(field) && !self.choice_available(entry, field) {
            return None;
        }
        Some(Target {
            page: self.at.clone(),
            form: self.form.entity_id(),
            read: state.read,
            row: row.clone(),
            field: field.clone(),
            snapshot: owner.confirmed.clone(),
            session: owner.session.clone(),
            issued: owner.issued,
        })
    }

    fn current_target(&self, target: &Target) -> bool {
        target.form == self.form.entity_id() && target.read == self.plugin_edit.read
            && target.page == self.at && self.plugin_edit.fields.contains_key(&target.row.key)
            && !self.plugin_edit.failed.contains_key(target.plugin())
            && self.known.plugins.get(target.plugin()).and_then(|r| r.as_ref().ok())
                .is_some_and(|owner| owner.session.same_session(&target.session))
    }

    pub(super) fn plugin_typed(&mut self, event: &FormTyped) {
        let typing = &mut self.plugin_edit.typing;
        let Some(value) = &event.value else {
            typing.remove(&event.key);
            return;
        };
        if let Some(input) = typing.get_mut(&event.key) {
            input.value = value.clone().into();
        } else if let Some(target) = self.plugin_target(&event.key)
            && !options::dynamic(&target.field) {
            self.plugin_edit.typing.insert(event.key.clone(), Input { target, value: value.clone().into() });
        }
    }

    pub(super) fn plugin_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Change { key, value } => {
                let target = self.plugin_edit.typing.remove(key).map(|input| input.target)
                    .or_else(|| self.plugin_target(key));
                if let Some(target) = target {
                    self.problem = None;
                    self.submit_plugin(Input { target, value: value.clone().into() }, window, cx);
                } else {
                    self.fill(window, cx);
                    cx.notify();
                }
            }
            FormEvent::Press(key) => {
                if !self.ask_secret_again(key, window, cx) {
                    self.discard_plugin(key, window, cx);
                }
            }
        }
    }

    pub(super) fn return_plugin(&mut self, key: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.plugin_target(&key.to_owned().into()) else { return false };
        let dynamic = options::dynamic(&target.field);
        let before = self.changes;
        self.submit_plugin(Input { target, value: value.into() }, window, cx);
        self.plugin_edit.returning = (self.changes != before).then_some(self.changes);
        !dynamic || self.changes != before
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
        if options::dynamic(&target.field)
            && (stored.is_err() || !self.choice_available(entry, &target.field)) {
            return None;
        }
        let owner = self.known.plugins.get_mut(&plugin)?.as_mut().ok()?;
        let name = &target.field.key;
        let unchanged = match self.plugin_edit.pending.get(&key) {
            Some(previous) => previous.stored == stored && stored.is_ok(),
            None => match &stored {
                Ok(Some(value)) => owner.confirmed.is_set(name) && owner.confirmed.values().get(name) == Some(value),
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
        if let Some((ticket, patch)) = self.prepare_plugin(input) {
            self.start_option_write(&ticket);
            self.save(move |source| patch.write(source), move |this, result, window, cx| {
                this.plugin_reply(ticket, result, window, cx);
            }, window, cx);
        }
        self.fill(window, cx);
        cx.notify();
    }

    fn plugin_reply(&mut self, ticket: Ticket, saved: Saved, window: &mut Window, cx: &mut Context<Self>) {
        let Ticket { read, serial, session, plugin, key } = ticket;
        let Some(Ok(owner)) = self.known.plugins.get_mut(&plugin) else { return };
        if self.plugin_edit.read != read || !owner.session.same_session(&session)
            || serial <= owner.answered || serial > owner.issued {
            return;
        }
        let Some(form) = owner.writing.remove(&serial) else { return };
        owner.answered = serial;
        let saved = saved.and_then(|snapshot| {
            let (_, name) = spec::parts(&key).ok_or(Error::Conflict)?;
            let entry = self.known.facts.entries.iter_mut().find(|entry| entry.plugin == plugin)
                .ok_or(Error::Unavailable)?;
            if !snapshot.values().contains_key(name) || !entry.settings.iter().any(|field| field.key == name) {
                return Err(Error::Conflict);
            }
            for (name, value) in snapshot.values() {
                if entry.values.get(name) != Some(value) {
                    entry.set_current(name, value.clone());
                }
            }
            Ok(snapshot)
        });
        let success = saved.is_ok();
        match saved {
            Ok(snapshot) => {
                owner.confirmed = snapshot;
                self.saved_up_to(&plugin, serial);
                if self.plugin_edit.pending.get(&key).is_some_and(|pending| pending.serial == serial)
                    && let Some(Pending { input: Input { target, value: Given::Plain(value) }, .. }) = self.plugin_edit.pending.remove(&key)
                    && self.plugin_edit.returning != Some(serial) && target.page == self.at
                {
                    let from = target.row.control.value();
                    if from.as_ref() != Some(&value) {
                        self.remember(key, target.row.title.clone(), from.map(Before::Value), cx);
                    }
                }
                self.panels.look_again(&self.known, cx);
            }
            Err(error) => {
                let _ = owner.stopped.set(error);
                self.plugin_edit.stop(&plugin, error);
                self.forget_unsaved(&plugin);
            }
        }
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

fn ordinary(field: &Setting) -> bool {
    !matches!(field.kind, SettingKind::Password | SettingKind::Unknown)
        && !field.extra.contains_key("secret_id")
}
