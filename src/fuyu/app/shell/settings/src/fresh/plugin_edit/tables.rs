use std::{mem, sync::Arc};

use app_kit::form::{Form, FormTyped, RecordEdit};
use gpui::{Context, Entity, SharedString, Window};

use super::{Error, FreshSettings, Given, Input, Json, Pending, State, Target, Word, pages, spec};
use crate::{
    fresh::{before::Before, topics::Stage},
    spec::table::{can_mend, declared, edited, is_table},
};

pub(super) struct Typing {
    pub(super) target: Target,
    pub(super) edit: RecordEdit,
}

pub(super) struct Held {
    target: Target,
    now: Json,
}

impl Held {
    fn into_input(self) -> Input {
        Input { target: self.target, value: Given::Table(self.now) }
    }
}

fn replaces(new: &RecordEdit, old: &RecordEdit) -> bool {
    match (new, old) {
        (RecordEdit::Reset, _) => true,
        (RecordEdit::Remove(id), RecordEdit::Cell { id: was, .. }) => id == was,
        (RecordEdit::Cell { id, column, .. }, RecordEdit::Cell { id: was, column: old, .. }) => id == was && column == old,
        _ => false,
    }
}

fn fits(target: &Target, table: &Json) -> bool {
    spec::same(table, &target.field.default) || target.field.accepts(table)
}

impl Target {
    fn saved(&self) -> Json {
        self.snapshot.values().get(&self.field.key).unwrap_or(&self.field.default).clone()
    }
}

impl State {
    fn table_now(&self, target: &Target) -> Json {
        let key = &target.row.key;
        if let Some(held) = self.tables.get(key) {
            return held.now.clone();
        }
        match self.pending.get(key) {
            Some(Pending { input: Input { value: Given::Table(now), .. }, .. }) => now.clone(),
            _ => target.saved(),
        }
    }

    fn hold(&mut self, target: Target, now: Json) {
        match self.tables.get_mut(&target.row.key) {
            Some(held) => held.now = now,
            None => drop(self.tables.insert(target.row.key.clone(), Held { target, now })),
        }
    }

    pub(super) fn fold_cell(&mut self, key: &SharedString) -> Option<String> {
        let Typing { target, edit } = self.cells.remove(key)?;
        let plugin = target.plugin().to_owned();
        let now = self.table_now(&target);
        if let Some(next) = edited(&target.field, &now, &edit).filter(|next| *next != now) {
            self.hold(target, next);
        }
        Some(plugin)
    }

    pub(super) fn fold_cells(&mut self) {
        for (_, Typing { target, edit }) in mem::take(&mut self.cells) {
            let now = self.table_now(&target);
            if let Some(next) = edited(&target.field, &now, &edit).filter(|next| *next != now) {
                self.hold(target, next);
            }
        }
    }

    pub(in crate::fresh) fn preview_tables(&self, entries: &[super::Entry]) -> std::collections::HashMap<SharedString, Json> {
        let mut drafts = std::collections::HashMap::new();
        for Typing { target, edit } in self.cells.values() {
            let key = &target.row.key;
            let now = drafts.get(key).cloned().unwrap_or_else(|| {
                entries.iter().find(|entry| entry.plugin == target.plugin())
                    .and_then(|entry| entry.values.drafts.get(&target.field.key))
                    .cloned()
                    .unwrap_or_else(|| self.table_now(target))
            });
            if let Some(next) = edited(&target.field, &now, edit) {
                drafts.insert(key.clone(), next);
            }
        }
        drafts
    }

    pub(super) fn stop_tables(&mut self, plugin: &str, reason: Word) {
        for (_, held) in self.tables.extract_if(.., |_, held| held.target.plugin() == plugin).collect::<Vec<_>>() {
            self.retain_draft(held.into_input(), reason);
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn check_tables(&mut self) {
        if !self.loaded {
            return;
        }
        let read = self.plugin_edit.read;
        let mut lost = Vec::new();
        for (key, held) in &mut self.plugin_edit.tables {
            let target = &mut held.target;
            if target.read == read {
                continue;
            }
            match self.known.plugins.get(target.plugin()) {
                Some(Ok(owner)) => {
                    let name = &target.field.key;
                    let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == target.plugin());
                    let field = entry.and_then(|entry| entry.settings.iter().find(|field| field.key == *name));
                    if owner.confirmed.same_owner(&target.snapshot) && field == Some(&target.field)
                        && owner.confirmed.values().get(name) == target.snapshot.values().get(name)
                    {
                        target.read = read;
                        target.session = owner.session.clone();
                        target.snapshot = owner.confirmed.clone();
                    } else {
                        lost.push((key.clone(), Word::PluginEditChanged));
                    }
                }
                Some(Err(Error::NotInstalled)) | None => lost.push((key.clone(), Word::PluginEditRemoved)),
                Some(Err(_)) => {}
            }
        }
        for (key, reason) in lost {
            if let Some(held) = self.plugin_edit.tables.remove(&key) {
                self.plugin_edit.retain_draft(held.into_input(), reason);
            }
        }
    }

    pub(in crate::fresh) fn show_tables(&mut self) {
        let Some(plugin) = pages::plugin_of(&self.at) else { return };
        let Some(entry) = Arc::make_mut(&mut self.known.facts).entries.iter_mut().find(|entry| entry.plugin == plugin) else { return };
        let state = &self.plugin_edit;
        entry.values.drafts.clear();
        for field in entry.settings.iter().filter(|field| is_table(field)) {
            let key = spec::key(plugin, &field.key);
            let draft = match (state.tables.get(&key), state.pending.get(&key)) {
                (Some(held), _) => Some(held.now.clone()),
                (None, Some(Pending { input: Input { value: Given::Table(now), .. }, .. })) => Some(now.clone()),
                _ => entry.values.get(&field.key).filter(|value| !field.accepts(value) && can_mend(field, value)).cloned(),
            };
            if let Some(draft) = draft {
                entry.values.drafts.insert(field.key.clone(), draft);
            }
        }
    }

    pub(in crate::fresh) fn tend_tables(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here: Vec<_> = self.plugin_edit.tables.iter().filter(|(_, held)| held.target.page == self.at)
            .map(|(key, held)| (key.clone(), held.now.clone(), fits(&held.target, &held.now))).collect();
        for (key, now, ready) in here {
            let Some(target) = self.plugin_target(&key) else { continue };
            let (from, title) = (target.saved(), target.row.title.clone());
            let stage = if ready { self.set_table(target, now.clone(), window, cx) } else { Stage::Waiting };
            if ready || !self.has_topic_note() {
                self.remember_as(key, title, Some(Before::Table { from, to: now }), stage, cx);
            }
        }
    }

    fn set_table(&mut self, target: Target, next: Json, window: &mut Window, cx: &mut Context<Self>) -> Stage {
        self.problem = None;
        if !fits(&target, &next) {
            self.plugin_edit.hold(target, next);
            return Stage::Waiting;
        }
        self.plugin_edit.tables.remove(&target.row.key);
        let before = self.changes;
        self.submit_plugin(Input { target, value: Given::Table(next) }, window, cx);
        if self.changes == before { Stage::Saved } else { Stage::Saving(self.changes) }
    }

    pub(super) fn change_table(&mut self, key: &SharedString, edit: &RecordEdit, window: &mut Window, cx: &mut Context<Self>) {
        self.plugin_edit.cells.retain(|_, typing| typing.target.row.key != *key || !replaces(edit, &typing.edit));
        let changed = self.plugin_target(key).filter(|target| is_table(&target.field)).and_then(|target| {
            let now = self.plugin_edit.table_now(&target);
            let next = declared(&target.field, edited(&target.field, &now, edit)?);
            (next != now).then_some((target, now, next))
        });
        let Some((target, from, to)) = changed else {
            self.fill(window, cx);
            return;
        };
        let title = target.row.title.clone();
        let stage = self.set_table(target, to.clone(), window, cx);
        self.remember_as(key.clone(), title, Some(Before::Table { from, to }), stage, cx);
        self.fill(window, cx);
    }

    pub(in crate::fresh) fn return_table(&mut self, key: &str, from: Json, to: &Json, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.plugin_target(&key.to_owned().into()).filter(|target| is_table(&target.field)) else { return false };
        if self.plugin_edit.table_now(&target) != *to {
            return false;
        }
        let from = declared(&target.field, from);
        if self.set_table(target, from, window, cx) == Stage::Waiting {
            cx.defer_in(window, Self::fill);
        }
        true
    }

    pub(in crate::fresh) fn table_typed(&mut self, form: &Entity<Form>, event: &FormTyped, cx: &Context<Self>) -> bool {
        let Some(value) = &event.value else {
            return self.plugin_edit.cells.remove(&event.key).is_some();
        };
        let Some((key, edit)) = form.read(cx).cell_edit(&event.key, value) else { return false };
        if let Some(typing) = self.plugin_edit.cells.get_mut(&event.key) {
            typing.edit = edit;
        } else if let Some(target) = self.plugin_target(&key) {
            self.plugin_edit.cells.insert(event.key.clone(), Typing { target, edit });
        }
        true
    }

    pub(super) fn send_cells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, Typing { target, edit }) in mem::take(&mut self.plugin_edit.cells) {
            self.change_table(&target.row.key, &edit, window, cx);
        }
    }

    pub(super) fn finished_tables(&mut self) -> Vec<Input> {
        self.plugin_edit.fold_cells();
        let ready: Vec<_> = self.plugin_edit.tables.iter().filter(|(_, held)| fits(&held.target, &held.now))
            .map(|(key, held)| (key.clone(), held.now.clone())).collect();
        ready.into_iter().filter_map(|(key, now)| {
            let target = self.plugin_target(&key)?;
            let now = declared(&target.field, now);
            Some(Input { target, value: Given::Table(now) })
        }).collect()
    }
}
