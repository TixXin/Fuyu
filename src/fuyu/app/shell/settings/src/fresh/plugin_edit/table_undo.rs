mod rows;

use std::sync::Arc;

use app_kit::input::{EditorFocus, editor_focus};
use gpui::{App, Context, EntityId, SharedString, Window};

use super::{
    Entry, Error, FreshSettings, Given, Input, Json, Pending, PluginSnapshot, Setting, Source, Stage,
    Target, Ticket, Word, condition::Condition, is_table, ordinary, spec, store, undo,
};
use crate::fresh::{before::Before, undo::MOST};
use rows::Saved;

#[derive(Clone)]
pub(in crate::fresh) struct TableUndo {
    pub(in crate::fresh) serial: u64,
    pub(in crate::fresh) read: u64,
    form: EntityId,
    installation: store::ReadOwner,
    field: Setting,
    drafts: Vec<Json>,
    saved: Option<Saved>,
}

impl TableUndo {
    pub(in crate::fresh) fn local_only(&self) -> bool {
        self.saved.is_none()
    }

    pub(in crate::fresh) fn clear_drafts(&mut self) {
        self.drafts.clear();
    }

    fn matches(&self, read: u64, form: EntityId, key: &SharedString, entry: &Entry) -> bool {
        self.read == read && self.form == form
            && self.installation == entry.values.read_owner
            && spec::key(&entry.plugin, &self.field.key) == *key
            && entry.settings.iter().filter(|field| field.key == self.field.key).eq([&self.field])
    }
}

pub(super) fn single_change(previous: &PluginSnapshot, saved: &PluginSnapshot, key: &str) -> bool {
    previous.values().len() == saved.values().len()
        && previous.values().iter().all(|(name, old)| name == key
            || saved.values().get(name) == Some(old) && saved.is_set(name) == previous.is_set(name))
}

impl FreshSettings {
    fn table_step(&self, target: &Target, serial: u64) -> Option<TableUndo> {
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == target.plugin())?;
        if !rows::allowed(&target.field) || !undo::installed(self.source.as_ref(), &target.snapshot, Some(entry)) {
            return None;
        }
        Some(TableUndo {
            serial, read: target.read, form: target.form,
            installation: entry.values.read_owner.clone(), field: target.field.clone(),
            drafts: Vec::new(), saved: None,
        })
    }

    fn remember_table(
        &mut self, key: SharedString, title: SharedString, mut step: Option<TableUndo>,
        draft: Option<&Json>, stage: Stage, cx: &mut Context<Self>,
    ) {
        let previous = self.take_table_draft(&key);
        if let Some(step) = &mut step {
            if let Some(previous) = previous
                && previous.read == step.read && previous.form == step.form
                && previous.installation == step.installation && previous.field == step.field {
                step.drafts = Arc::unwrap_or_clone(previous).drafts;
            }
            if let Some(draft) = draft {
                if step.drafts.len() >= MOST {
                    step.drafts.remove(0);
                }
                step.drafts.push(spec::table::declared(&step.field, draft.clone()));
            }
        }
        self.remember_as(key, title, step.map(|step| Before::Table(Arc::new(step))), stage, cx);
    }

    pub(super) fn note_table_draft(&mut self, target: &Target, now: &Json, cx: &mut Context<Self>) {
        let step = self.table_step(target, self.changes);
        self.remember_table(target.row.key.clone(), target.row.title.clone(), step, Some(now), Stage::Waiting, cx);
    }

    pub(super) fn begin_table(&mut self, ticket: &Ticket, title: SharedString, cx: &mut Context<Self>) {
        let step = self.plugin_edit.pending.get(&ticket.key)
            .and_then(|p| self.table_step(&p.input.target, ticket.serial));
        self.remember_table(ticket.key.clone(), title, step, None, Stage::Saving(ticket.serial), cx);
    }

    pub(super) fn table_answer(
        &mut self, key: &SharedString, serial: u64, previous: &PluginSnapshot, reverting: bool, cx: &mut Context<Self>,
    ) {
        let plugin = previous.plugin();
        let Some(Ok(owner)) = self.known.plugins.get_mut(plugin) else { return };
        let current = owner.confirmed.clone();
        let previous_version = owner.table_versions.insert(key.clone(), serial);
        let mut restored_version = None;
        let facts = self.known.facts.clone();
        let Some(entry) = facts.entries.iter().find(|entry| entry.plugin == plugin) else { return };
        let read = self.plugin_edit.read;
        let form = self.form.entity_id();
        self.update_table_note(key, serial, reverting, |step| {
            if !step.matches(read, form, key, entry) || (!reverting && step.serial != serial) {
                return Stage::TableBlocked(Word::TableUndoChanged);
            }
            if reverting {
                let Some(saved) = &step.saved else { return Stage::TableBlocked(Word::TableUndoChanged) };
                if Some(step.serial) != previous_version || !saved.restored(&step.field, previous, &current) {
                    return Stage::TableBlocked(Word::TableUndoChanged);
                }
                restored_version = saved.previous_version;
                return Stage::Saved;
            }
            match Saved::capture(&step.field, previous, &current, previous_version) {
                Ok(saved) => {
                    Arc::make_mut(step).saved = Some(saved);
                    Stage::Saved
                }
                Err(why) => Stage::TableBlocked(why),
            }
        });
        if let Some(version) = restored_version && let Some(Ok(owner)) = self.known.plugins.get_mut(plugin) {
            owner.table_versions.insert(key.clone(), version);
        }
        cx.notify();
    }

    pub(super) fn table_failed(&mut self, key: &SharedString, serial: u64, error: Error, cx: &mut Context<Self>) {
        let retry = matches!(error, Error::Busy | Error::SaveFailed);
        self.update_table_note(key, serial, true, |_| {
            if retry { Stage::Missed } else { Stage::TableBlocked(Word::TableUndoChanged) }
        });
        if !retry {
            self.reload(cx);
        }
    }

    pub(in crate::fresh) fn table_modal(&self, cx: &App) -> bool {
        self.sides.read(cx).is_drawer_open() || self.options || self.asking_quit || app_kit::has_open_popup(cx)
    }

    pub(in crate::fresh) fn table_ready(&self, key: &SharedString, step: &TableUndo, stage: Stage) -> bool {
        let state = &self.plugin_edit;
        let waiting = stage == Stage::Waiting;
        let writing = !waiting || step.saved.is_some() && step.drafts.len() == 1;
        if !matches!(stage, Stage::Saved | Stage::Waiting | Stage::Missed)
            || self.reading.get() != state.read || self.problem.is_some()
            || !state.cells.is_empty() || !state.typing.is_empty() || !state.released.is_empty()
            || !state.pending.is_empty() || state.picker.is_some()
            || state.secrets.values().any(|secret| secret.saving.is_some()) {
            return false;
        }
        let Some((owner, row, field)) = self.plugin_row(key) else { return false };
        let plugin = owner.confirmed.plugin();
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else { return false };
        if field != &step.field || row.key != *key || self.rows.iter().filter(|k| *k == key).count() != 1
            || field.key.is_empty() || field.key.contains(|c: char| c.is_control() || c.is_whitespace())
            || !step.matches(state.read, self.form.entity_id(), key, entry) || owner.stopped.get().is_some()
            || owner.issued != owner.answered || !owner.writing.is_empty()
            || state.invalid.keys().any(|k| spec::parts(k).is_some_and(|(id, _)| id == plugin))
            || !undo::installed(self.source.as_ref(), &owner.confirmed, Some(entry))
            || writing && state.tables.keys().any(|k| (!waiting || k != key)
                && spec::parts(k).is_some_and(|(id, _)| id == plugin)) {
            return false;
        }
        if waiting && !state.table_draft(key).is_some_and(|draft| {
            step.drafts.last().is_some_and(|last| last == draft || *last == spec::table::declared(field, draft.clone()))
        }) {
            return false;
        }
        match &step.saved {
            Some(saved) => owner.table_versions.get(key) == Some(&step.serial)
                && owner.confirmed.is_set(&field.key) == saved.overridden
                && owner.confirmed.values().get(&field.key) == Some(entry.now(field)),
            None => waiting,
        }
    }

    pub(in crate::fresh) fn undo_table(
        &mut self, key: &SharedString, mut step: Arc<TableUndo>, stage: Stage,
        window: &mut Window, cx: &mut Context<Self>,
    ) -> Option<(Option<Arc<TableUndo>>, Stage)> {
        if self.table_modal(cx) || !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control) {
            return None;
        }
        let target = self.plugin_target(key)?;
        if stage == Stage::Waiting {
            Arc::make_mut(&mut step).drafts.pop();
        }
        if let Some(draft) = step.drafts.last() {
            self.plugin_edit.hold(target, draft.clone());
            return Some((Some(step), Stage::Waiting));
        }
        let Some(saved) = &step.saved else {
            self.plugin_edit.tables.remove(key);
            return Some((None, Stage::Saved));
        };
        let plugin = target.plugin().to_owned();
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let owner = self.known.plugins.get_mut(&plugin)?.as_mut().ok()?;
        let condition = Condition::capture(entry, &target.field, owner.answered).ok()?;
        let serial = self.changes + 1;
        let ticket = Ticket { read: target.read, serial, session: target.session.clone(), plugin, key: key.clone() };
        let stored = saved.before.clone();
        let value = Given::Table(stored.as_ref().unwrap_or(&target.field.default).clone());
        let expected = target.snapshot.clone();
        self.changes = serial;
        owner.issued = serial;
        self.plugin_edit.tables.remove(key);
        self.plugin_edit.pending.insert(key.clone(), Pending {
            serial, input: Input { target, value }, stored: Ok(stored), removal: None,
        });
        self.start_option_write(&ticket);
        let request = ticket.clone();
        let saved = saved.clone();
        self.save(move |source| {
            restore(source, request, condition, expected, &saved)
        }, move |this, result, window, cx| {
            this.plugin_reply(ticket, result, true, window, cx);
        }, window, cx);
        Some((Some(step), Stage::Saving(serial)))
    }
}

fn restore(
    source: &dyn Source, ticket: Ticket, condition: Condition, expected: PluginSnapshot, saved: &Saved,
) -> Result<undo::Receipt, Error> {
    let field = condition.field.clone();
    let key = &field.key;
    let value = saved.before.clone();
    store::check_write_value(&field, value.as_ref())?;
    let check = condition.before_write(source, value.as_ref());
    let snapshot = ticket.session.patch_one(source, &ticket.plugin, key, value, ticket.serial, |latest, changes| {
        if !std::ptr::eq(latest.values(), expected.values()) || latest.is_set(key) != saved.overridden
            || !undo::installed(source, latest, None) {
            return Err(Error::Conflict);
        }
        check(latest, changes)
    })?;
    if !saved.restored(&field, &expected, &snapshot) || !single_change(&expected, &snapshot, key)
        || !undo::installed(source, &snapshot, None) {
        return Err(Error::Conflict);
    }
    Ok(undo::Receipt { snapshot, table: true, changed: true, undo: None })
}
