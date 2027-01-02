mod availability;
mod condition;
mod drafts;
mod fields;
mod options;
mod paths;
mod removal;
mod renewal;
mod reset;
mod secrets;
pub(super) mod sidebar;
pub(super) mod table_undo;
mod tables;
#[cfg(test)]
mod tests;
mod undo;

pub(super) use undo::topic_status;

use std::{collections::{BTreeMap, BTreeSet, HashMap}, mem, sync::{Arc, OnceLock}};

use app_kernel::{SettingIssue, Status};
use app_kit::{Lang, form::{Field, Form, FormEvent, FormSpec, FormTyped, Value}};
use fuyu_api::{Setting, SettingKind};
use gpui::{AppContext, Context, Entity, EntityId, SharedString, Subscription, Task, Window};
use serde_json::Value as Json;

use super::{FreshSettings, before::Before, pages, topics::Stage};
use crate::{
    Entry, Facts, PluginEdits, PluginPatchError as Error, PluginSnapshot, Source, Word,
    spec::{self, table::is_table}, store,
};

type Saved = Result<PluginSnapshot, Error>;

pub(super) struct Owner {
    confirmed: PluginSnapshot,
    session: PluginEdits,
    stopped: Arc<OnceLock<Error>>,
    unverified: OnceLock<Word>,
    issued: u64,
    answered: u64,
    writing: BTreeMap<u64, EntityId>,
    table_versions: BTreeMap<SharedString, u64>,
}

impl Owner {
    fn answer(&mut self, ticket: &Ticket) -> Option<EntityId> {
        if !self.session.same_session(&ticket.session) || ticket.serial <= self.answered || ticket.serial > self.issued {
            return None;
        }
        let form = self.writing.remove(&ticket.serial)?;
        self.answered = ticket.serial;
        Some(form)
    }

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
            unverified: OnceLock::new(),
            issued: 0,
            answered: 0,
            writing: BTreeMap::new(),
            table_versions: BTreeMap::new(),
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
    removal: Option<crate::option_load::Revision>,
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

pub(super) struct FieldStep {
    installation: store::ReadOwner,
    field: Setting,
    before: Option<Json>,
    after: Option<Json>,
}

impl FieldStep {
    pub(super) fn needs_options(&self) -> bool {
        options::dynamic(&self.field)
    }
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
    access: availability::Access,
    refresh_access: Option<availability::Refresh>,
    unverified_draft: bool,
    listeners: Vec<Subscription>,
    fields: HashMap<SharedString, Field>,
    picker: Option<Word>,
    picking: Option<Task<()>>,
    typing: BTreeMap<SharedString, Input>,
    submitted: BTreeSet<SharedString>,
    released: HashMap<SharedString, Target>,
    cells: BTreeMap<SharedString, tables::Typing>,
    tables: BTreeMap<SharedString, tables::Held>,
    secrets: BTreeMap<SharedString, secrets::Kept>,
    lang: Lang,
    pending: BTreeMap<SharedString, Pending>,
    reselect: BTreeMap<SharedString, u64>,
    failed: BTreeMap<String, Failure>,
    invalid: BTreeMap<SharedString, InvalidField>,
    revision: u64,
    review: drafts::Review,
    notice: Option<undo::Notice>,
}

impl State {
    pub(super) fn new(form: &Entity<Form>, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        Self {
            listeners: Self::listen(form, window, cx),
            refresh_access: Some(availability::Refresh::new(window, cx)),
            ..Self::default()
        }
    }

    fn listen(form: &Entity<Form>, window: &mut Window, cx: &mut Context<FreshSettings>) -> Vec<Subscription> {
        vec![
            cx.subscribe(form, FreshSettings::plugin_activity),
            cx.subscribe(form, FreshSettings::plugin_draft),
            cx.subscribe(form, FreshSettings::plugin_drag),
            cx.subscribe_in(form, window, FreshSettings::hear),
            cx.subscribe(form, FreshSettings::look_slide),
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
        self.submitted.retain(|key| self.typing.contains_key(key));
        self.clear_invalid(plugin);
        self.stop_tables(plugin, reason);
    }

    fn clear_invalid(&mut self, plugin: &str) {
        self.invalid.retain(|key, _| spec::parts(key).is_none_or(|(owner, _)| owner != plugin));
    }
}

impl FreshSettings {
    pub(super) fn bind_plugin_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != pages::PLUGIN_LIST {
            self.plugin_edit.review.leave();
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
        self.plugin_edit.access = availability::Access::default();
        self.plugin_edit.unverified_draft = false;
        self.plugin_edit.picker = None;
        self.plugin_edit.fields.clear();
        self.plugin_edit.reselect.clear();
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
        if owner.unverified.get().is_some() || owner.confirmed.plugin() != plugin || !ordinary(field) || !entry.editable(field)
            || owner.confirmed.values().get(name) != Some(entry.now(field)) {
            return None;
        }
        if !is_table(field) && (state.read == 0 || owner.stopped.get().is_some()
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
        self.plugin_edit.has_read(self.reading.get())
            && target.form == self.form.entity_id() && target.read == self.plugin_edit.read
            && target.page == self.at && self.plugin_row(&target.row.key).is_some_and(|(owner, _, field)| {
                field == &target.field && owner.session.same_session(&target.session)
                    && owner.confirmed.same_owner(&target.snapshot)
            })
            && (is_table(&target.field) || target.installed(self))
    }

    pub(super) fn plugin_typed(&mut self, event: &FormTyped, cx: &mut Context<Self>) {
        self.watch_sidebar_input(cx);
        self.plugin_edit.released.remove(&event.key);
        let Some(value) = &event.value else {
            if !self.plugin_edit.submitted.contains(&event.key)
                && let Some(input) = self.plugin_edit.typing.remove(&event.key)
            {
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
        self.plugin_edit.submitted.remove(&event.key);
        if let Some(input) = self.plugin_edit.typing.get_mut(&event.key) {
            input.value = value.clone().into();
        } else if let Some(target) = self.plugin_target(&event.key)
            && !options::dynamic(&target.field) && !is_table(&target.field) {
            self.plugin_edit.typing.insert(event.key.clone(), Input { target, value: value.clone().into() });
        }
    }

    pub(super) fn plugin_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Change { key, value } => {
                if self.plugin_edit.repeating_removal(key, value, self.form.entity_id()) {
                    self.fill(window, cx);
                    return;
                }
                self.edit_plain(key, Given::Plain(value.clone()), window, cx);
            }
            FormEvent::Press(key) => {
                if !self.ask_secret_again(key, window, cx) {
                    self.discard_plugin(key, window, cx);
                }
            }
        }
    }

    fn prepare_plugin(&mut self, input: Input, deferred: bool, allow_unread: bool) -> Option<(Ticket, Patch)> {
        let target = &input.target;
        let valid = self.current_target(target)
            || (deferred && self.valid_deferred_target(target, allow_unread));
        if !valid {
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
        let unchanged = match self.plugin_edit.pending.get(&key).filter(|pending| !pending.expired()) {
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
        let mut patch = Patch {
            session: target.session.clone(), stopped: owner.stopped.clone(), plugin, serial,
            condition: condition::Condition::capture(entry, &target.field, owner.answered).and_then(|condition| {
                condition.with_input(&target.snapshot, &target.row, &input.value, &stored, self.source.as_ref())
            }),
            stored: stored.clone(),
        };
        let removal = patch.condition.as_mut().ok().and_then(|condition| {
            condition.watch_removal(&self.plugin_form.options, entry)
        });
        self.plugin_edit.reselect.remove(&key);
        self.plugin_edit.pending.insert(key, Pending { serial, input, stored, removal });
        Some((ticket, patch))
    }

    fn submit_plugin(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        self.submit_plugin_with(input, false, window, cx);
    }

    fn submit_plugin_with(&mut self, input: Input, deferred: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.plugin_edit.picker = None;
        let table = matches!(input.value, Given::Table(_));
        let on_page = input.target.page == self.at;
        let title = input.target.row.title.clone();
        if let Some((ticket, patch)) = self.prepare_plugin(input, deferred, false) {
            if table {
                self.begin_table(&ticket, title, cx);
            } else if on_page {
                if !self.beside.is_bare() {
                    self.remember_as(ticket.key.clone(), title.clone(), Some(Before::Field(None)), Stage::Saving(ticket.serial), cx);
                }
                self.begin_plugin_notice(&ticket, title, cx);
            }
            self.start_option_write(&ticket);
            self.save(move |source| patch.apply_edit(source), move |this, result, window, cx| {
                match result {
                    Some(saved) => this.plugin_reply(ticket, saved, false, window, cx),
                    None => {
                        this.action_receipt(&ticket.plugin, ticket.serial, false, window, cx);
                        this.field_answer(ticket.serial, false, None, false, cx);
                        this.expired_removal(ticket, window, cx);
                    }
                }
            }, window, cx);
        } else if !table && on_page && self.plugin_edit.pending.is_empty() {
            self.dismiss_plugin_notice(cx);
        }
        self.fill(window, cx);
        cx.notify();
    }

    fn plugin_reply(
        &mut self, ticket: Ticket, saved: Result<undo::Receipt, Error>, reverting: bool,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if self.plugin_edit.read != ticket.read { return; }
        let Some(Ok(owner)) = self.known.plugins.get_mut(&ticket.plugin) else { return };
        let Some(form) = owner.answer(&ticket) else { return };
        let Ticket { serial, plugin, key, .. } = ticket;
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
                || !undo::installed(self.source.as_ref(), snapshot, Some(entry))
                || receipt.table && !table_undo::single_change(&owner.confirmed, snapshot, name)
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
                let previous = mem::replace(&mut owner.confirmed, receipt.snapshot);
                let latest = owner.issued == serial;
                let pending = &mut self.plugin_edit.pending;
                let answered = pending.get(&key).is_some_and(|p| p.serial == serial);
                if answered {
                    pending.remove(&key);
                }
                if receipt.table {
                    self.table_answer(&key, serial, &previous, reverting, cx);
                } else {
                    let ordered = self.pending_detail(serial);
                    let step = receipt.undo.as_ref().filter(|_| ordered).and_then(|change| {
                        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
                        let (_, name) = spec::parts(&key)?;
                        let field = entry.settings.iter().find(|field| field.key == name)?;
                        Some(Arc::new(FieldStep {
                            installation: entry.values.read_owner.clone(), field: field.clone(),
                            before: change.before.clone(), after: change.after.clone(),
                        }))
                    });
                    if latest && (answered || reverting) && (!ordered || !reverting) {
                        self.finish_plugin_notice(serial, receipt.changed, receipt.undo, reverting, cx);
                    }
                    if ordered {
                        if reverting && latest { self.plugin_edit.notice = None; }
                        self.field_answer(serial, receipt.changed, step, reverting, cx);
                    }
                }
                self.panels.look_again(cx);
            }
            Err(error) if reverting && error != Error::Unavailable
                && (owner.issued == serial || matches!(error, Error::SaveFailed | Error::Busy))
                && self.plugin_edit.pending.get(&key).is_some_and(|p| matches!(p.input.value, Given::Table(_))) => {
                if self.plugin_edit.pending.get(&key).is_some_and(|p| p.serial == serial) {
                    self.plugin_edit.pending.remove(&key);
                }
                self.table_failed(&key, serial, error, cx);
            }
            Err(error) => {
                let _ = owner.stopped.set(error);
                self.field_answer(serial, false, None, reverting, cx);
                self.plugin_edit.stop(&plugin, error);
                self.forget_unsaved(&plugin);
                self.failed_plugin_notice(&plugin, serial, reverting, error, cx);
            }
        }
        self.finish_plugin_write(&plugin, form, success, window, cx);
        self.action_receipt(&plugin, serial, success, window, cx);
    }

    fn finish_plugin_write(
        &mut self, plugin: &str, form: EntityId, success: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.panels.sync_plugin_inputs(&self.plugin_edit);
        if self.form.entity_id() == form {
            self.plugin_form.options.written(success, cx);
        }
        if pages::plugin_of(&self.at) == Some(plugin) {
            self.fill(window, cx);
        }
        cx.notify();
    }

    pub(super) fn action_input(&self, key: &SharedString, value: &Value) -> bool {
        self.plugin_edit.typing.get(key).is_some_and(|input| {
            matches!(&input.value, Given::Plain(typed) if typed == value)
                && self.current_target(&input.target)
        })
    }

    pub(super) fn action_snapshot(&self, plugin: &str) -> Option<&PluginSnapshot> {
        Some(&self.known.plugins.get(plugin)?.as_ref().ok()?.confirmed)
    }

    pub(super) fn action_progress(&self, plugin: &str, cx: &Context<Self>) -> Option<(u64, bool)> {
        let state = &self.plugin_edit;
        let owner = self.known.plugins.get(plugin)?.as_ref().ok()?;
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let belongs = |key: &SharedString| spec::parts(key).is_some_and(|(id, _)| id == plugin);
        if !state.has_read(self.reading.get()) || self.flushing.is_some() || self.asking_quit
            || owner.confirmed.plugin() != plugin || owner.stopped.get().is_some()
            || owner.unverified.get().is_some() || state.failed.contains_key(plugin)
            || entry.settings.iter().any(|field| is_table(field) && !field.accepts(entry.now(field))
                && !state.pending.contains_key(&spec::key(plugin, &field.key)))
            || state.invalid.keys().any(belongs) || state.tables.keys().any(belongs)
            || state.cells.values().any(|cell| cell.target.plugin() == plugin)
            || state.typing.keys().any(belongs) || state.released.keys().any(belongs)
            || state.reselect.iter().any(|(key, read)| belongs(key) && *read == state.read)
            || state.pending.values().any(|item| item.input.target.plugin() == plugin
                && (item.expired() || item.changed() || item.stored.is_err()
                    || !owner.writing.contains_key(&item.serial)))
            || state.secrets.iter().any(|(key, kept)| belongs(key) && kept.saving.is_some())
            || state.fields.keys().any(|key| belongs(key) && self.form.read(cx).holding_slide(key))
        {
            return None;
        }
        Some((owner.issued, owner.writing.is_empty() && owner.answered == owner.issued))
    }

    pub(super) fn current_field_notice(&self) -> bool {
        self.plugin_edit.notice.as_ref().is_some_and(|notice| notice.here(self))
    }

    pub(super) fn field_ready(&self, key: &SharedString, step: &FieldStep) -> bool {
        if !self.plugin_edit.has_read(self.reading.get()) { return false; }
        let Some((owner, _, field)) = self.plugin_row(key) else { return false };
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == owner.confirmed.plugin()) else { return false };
        let state = &self.plugin_edit;
        field == &step.field && !step.needs_options() && step.installation == entry.values.read_owner
            && owner.writing.is_empty() && owner.issued == owner.answered
            && state.pending.is_empty() && state.typing.is_empty() && state.released.is_empty()
            && state.cells.is_empty() && state.picker.is_none() && !state.invalid.contains_key(key)
            && !state.tables.keys().any(|key| spec::parts(key).is_some_and(|(id, _)| id == entry.plugin))
            && owner.confirmed.is_set(&field.key) == step.after.is_some()
            && owner.confirmed.values().get(&field.key) == Some(step.after.as_ref().unwrap_or(&field.default))
            && undo::installed(self.source.as_ref(), &owner.confirmed, Some(entry))
    }

    pub(super) fn undo_field(&mut self, key: SharedString, step: Arc<FieldStep>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.field_ready(&key, &step) { return false; }
        let Some((id, _)) = spec::parts(&key) else { return false };
        let Some(Ok(owner)) = self.known.plugins.get_mut(id) else { return false };
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == id) else { return false };
        let Ok(condition) = condition::Condition::capture(entry, &step.field, owner.answered) else { return false };
        self.changes += 1;
        let serial = self.changes;
        owner.issued = serial;
        let expected = owner.confirmed.clone();
        let ticket = Ticket { read: self.plugin_edit.read, serial, session: owner.session.clone(), plugin: id.to_owned(), key };
        let request = ticket.clone();
        self.start_option_write(&ticket);
        self.save(move |source| {
            let key = &step.field.key;
            let value = step.before.clone();
            store::check_write_value(&step.field, value.as_ref())?;
            let check = condition.before_write(source, value.as_ref());
            let snapshot = request.session.patch_one(source, &request.plugin, key, value, serial, |latest, changes| {
                if !std::ptr::eq(latest.values(), expected.values()) || !undo::installed(source, latest, None) {
                    return Err(Error::Conflict);
                }
                check(latest, changes)
            })?;
            if snapshot.is_set(key) != step.before.is_some()
                || snapshot.values().get(key) != Some(step.before.as_ref().unwrap_or(&step.field.default))
                || !table_undo::single_change(&expected, &snapshot, key) || !undo::installed(source, &snapshot, None) {
                return Err(Error::Conflict);
            }
            Ok(undo::Receipt { snapshot, table: false, changed: true, undo: None })
        }, move |this, result, window, cx| this.plugin_reply(ticket, result, true, window, cx), window, cx);
        true
    }

    pub(super) fn flush_plugin_submitted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.plugin_edit.has_read(self.reading.get()) {
            return;
        }
        let keys: Vec<_> = mem::take(&mut self.plugin_edit.submitted).into_iter().collect();
        for key in keys {
            if let Some(input) = self.plugin_edit.typing.remove(&key) {
                self.submit_plugin_with(input, true, window, cx);
            }
        }
    }

    pub(super) fn send_plugin_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.plugin_edit.has_read(self.reading.get()) {
            self.plugin_edit.submitted.extend(self.plugin_edit.typing.keys().cloned());
            self.panels.sync_plugin_inputs(&self.plugin_edit);
        } else {
            self.plugin_edit.submitted.clear();
            for (_, input) in mem::take(&mut self.plugin_edit.typing) {
                self.submit_plugin(input, window, cx);
            }
        }
        self.send_cells(window, cx);
        self.send_secrets(window, cx);
    }

    pub(super) fn finish_plugin_edits(&mut self) {
        self.plugin_edit.submitted.clear();
        let typed = mem::take(&mut self.plugin_edit.typing).into_values().map(|input| (input, true));
        let tables = self.finished_tables().into_iter().map(|input| (input, false));
        let inputs: Vec<_> = typed.chain(tables).collect();
        for (input, deferred) in inputs {
            if let Some((_, patch)) = self.prepare_plugin(input, deferred, deferred) {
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
