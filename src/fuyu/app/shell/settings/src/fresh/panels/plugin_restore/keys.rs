use std::{collections::HashMap, sync::Arc};

use app_kernel::{KeyError, KeyOutcome, Status};
use app_kit::{Lang, form::Value, side_nav::NavSection};
use gpui::{Context, SharedString, Window};

use super::{Batch, FreshSettings, Issue, Known, Report, Trouble, Word, pages};
use crate::{CommandKey, commands, island_keys};

#[cfg(test)]
mod tests;

pub(super) fn handles(id: &str) -> bool {
    pages::page_of(id) == pages::PLUGIN_KEYS
}

fn reason(why: KeyError) -> Word {
    match why {
        KeyError::Conflict => Word::KeysMoved,
        KeyError::Unavailable => Word::KeysUnsure,
        KeyError::Busy => Word::KeysBusy,
        KeyError::SaveFailed => Word::KeysUnwritten,
        KeyError::Occupied { .. } => Word::KeysHeld,
        KeyError::Invalid => Word::KeysInvalid,
    }
}

fn unique<'a>(known: &'a Known, id: &str) -> Result<&'a CommandKey, Word> {
    let unknown = Word::SidebarUnknown;
    let key = pages::field_of(id).ok_or(unknown)?;
    let (owner, command) = commands::parts(key).ok_or(unknown)?;
    if pages::page_of(id) != pages::PLUGIN_KEYS || owner == island_keys::OWNER
        || owner.is_empty() || command.is_empty() || commands::key(owner, command) != key
    {
        return Err(unknown);
    }
    let mut cards = known.facts.cards.iter().filter(|card| card.plugin == owner);
    let card = cards.next().ok_or(unknown)?;
    if cards.next().is_some() {
        return Err(unknown);
    }
    match card.status {
        Status::Off { .. } => return Err(Word::KeysPluginOff),
        Status::Updating => return Err(Word::KeysBusy),
        Status::Broken { .. } | Status::NotNeeded => return Err(Word::KeysUnsure),
        _ => {}
    }
    let mut matches = known.keys.rows().iter().filter(|one| one.row().plugin == owner && one.row().id == command);
    let one = matches.next().ok_or(unknown)?;
    let mut shown = known.facts.commands.iter().filter(|row| row.plugin == owner && row.id == command);
    if matches.next().is_some() || shown.next() != Some(one.row()) || shown.next().is_some() || one.is_builtin() {
        return Err(unknown);
    }
    let snapshot = one.snapshot().map_err(reason)?;
    let installed = known.switch_for(card).map_err(|_| Word::KeysUnsure)?;
    if snapshot.plugin() != owner || snapshot.command().id != command || snapshot.runtime() != card.runtime
        || known.keys.for_plugin(installed).is_err()
    {
        return Err(Word::KeysMoved);
    }
    Ok(one)
}

#[derive(Default)]
pub(super) struct Rows(HashMap<SharedString, Result<Request, Word>>);

impl Rows {
    pub(super) fn rebuild(
        &mut self, groups: &mut [NavSection], index: &pages::Index, known: &Known, lang: Lang,
    ) {
        self.0.clear();
        for item in groups.iter_mut().flat_map(|group| &mut group.items).filter(|item| handles(&item.id)) {
            let id = &item.id;
            if let Some((owner, _)) = pages::field_of(id).and_then(commands::parts) {
                let kind = known.facts.card(owner).map(|card| Word::runtime(card.runtime).text(lang));
                item.label = match kind {
                    Some(kind) => format!("{} · {kind} · {owner}", item.label),
                    None => format!("{} · {owner}", item.label),
                }.into();
            }
            self.0.entry(id.clone()).and_modify(|row| *row = Err(Word::SidebarUnknown))
                .or_insert_with(|| Request::capture(id, known, index));
        }
    }

    pub(super) fn get(&self, id: &str) -> Result<&Request, Word> {
        self.0.get(id).ok_or(Word::SidebarUnknown)?.as_ref().map_err(|why| *why)
    }
}

#[derive(Clone)]
pub(super) struct Request {
    id: SharedString,
    expected: CommandKey,
    kept: Option<String>,
}

impl Request {
    fn capture(id: &SharedString, known: &Known, index: &pages::Index) -> Result<Self, Word> {
        let expected = unique(known, id)?;
        let snapshot = expected.snapshot().map_err(reason)?;
        let values = index.usual(id);
        let [(key, [Value::Text(usual), Value::Text(now)])] = values.as_slice() else {
            return Err(Word::SidebarUnknown);
        };
        if pages::field_of(id) != Some(key.as_ref()) || snapshot.override_key().is_none()
            || snapshot.key().unwrap_or_default() != now.as_ref()
            || snapshot.default_key().unwrap_or_default() != usual.as_ref() || usual == now
        {
            return Err(Word::KeysMoved);
        }
        Ok(Self { id: id.clone(), expected: expected.clone(), kept: None })
    }

    fn current(&self, known: &Known) -> Result<(), Word> {
        let now = unique(known, &self.id)?.snapshot().map_err(reason)?;
        if self.expected.snapshot() != Ok(now) {
            return Err(Word::KeysMoved);
        }
        Ok(())
    }

    pub(super) fn check_saved(&self, known: &Known, report: &mut Report) -> bool {
        if let Err(why) = self.current(known) {
            report.expire_key(self.id.clone(), why);
            return false;
        }
        true
    }

    pub(super) fn ready(&self, view: &FreshSettings, batch: &Batch, window: &Window) -> Result<(), Word> {
        if !view.loaded || view.window != window.window_handle() || view.asking_quit
            || view.reading.get() != batch.read || !view.plugin_edit.has_read(batch.read)
            || batch.report.undo != self.kept.is_some()
            || !batch.report.undo && !view.panels.listed(&self.id)
        {
            return Err(Word::SidebarChanged);
        }
        if view.busy.contains_key(&self.expected.row().plugin) {
            return Err(Word::KeysBusy);
        }
        self.current(&view.known)
    }

    fn send(self, source: &dyn crate::Source) -> Answer {
        let key = self.kept.as_deref();
        let result = source.set_command_key_with_receipt(&self.expected, key)
            .map(|(outcome, supplied)| (outcome, self.expected.receipt(outcome, key, supplied)));
        Answer { request: self, result }
    }
}

struct Answer {
    request: Request,
    result: Result<(KeyOutcome, Option<CommandKey>), KeyError>,
}

impl Report {
    fn expire_key(&mut self, id: SharedString, reason: Word) {
        self.expired += 1;
        self.issues.push(Issue { id, label: None, status: Word::RestoreExpired, reason });
    }

    fn uncertain_key(&mut self, id: SharedString, reason: Word) {
        self.unconfirmed += 1;
        self.issues.push(Issue { id, label: None, status: Word::RestoreUnconfirmed, reason });
    }
}

impl Batch {
    fn key_missed(&mut self, request: Request, why: Word) {
        if self.report.undo {
            if !matches!(why, Word::KeysBusy | Word::KeysUnwritten | Word::KeysHeld) {
                self.report.expire_key(request.id, why);
                return;
            }
            self.report.miss(request.id.clone(), Trouble::Skip(why));
            self.saved.keys.push(request);
        } else {
            self.report.miss(request.id, Trouble::Skip(why));
        }
    }

    fn receive_keys(&mut self, answers: Vec<Answer>, known: &Known, current: bool) {
        for Answer { request, result } in answers {
            match result {
                Ok((KeyOutcome::Saved, Some(after))) => {
                    let id = request.id;
                    if !current {
                        self.report.uncertain_key(id, Word::NoticeAfterWrite);
                        continue;
                    }
                    if !unique(known, &id).is_ok_and(|row| row.snapshot() == after.snapshot()) {
                        self.report.uncertain_key(id, Word::LookResetAfter);
                        continue;
                    }
                    if !self.report.undo {
                        let kept = request.expected.snapshot().ok().and_then(|snap| snap.override_key());
                        let Some(key) = kept else {
                            self.report.uncertain_key(id, Word::NoticeUnverified);
                            continue;
                        };
                        self.saved.keys.push(Request { id, expected: after, kept: Some(key.to_owned()) });
                    }
                    self.report.done += 1;
                }
                Ok((KeyOutcome::Saved, None)) => self.report.uncertain_key(request.id, Word::NoticeAfterWrite),
                Ok((KeyOutcome::Unchanged, _)) => self.key_missed(request, Word::NoticeUnchanged),
                Err(why) => self.key_missed(request, reason(why)),
            }
        }
    }
}

impl FreshSettings {
    pub(super) fn send_sidebar_keys(
        &mut self, mut batch: Batch, window: &mut Window, cx: &mut Context<Self>,
    ) {
        for request in std::mem::take(&mut batch.queue.keys) {
            match request.ready(self, &batch, window) {
                Ok(()) => batch.queue.keys.push(request),
                Err(why) => batch.key_missed(request, why),
            }
        }
        if batch.queue.keys.is_empty() {
            self.finish_restore(batch, window, cx);
            return;
        }
        let requests = batch.queue.keys.clone();
        let active = Arc::downgrade(&batch.active);
        let operation = self.panels.restore.operation;
        self.panels.restore.run = Some(batch);
        self.changes += 1;
        let serial = self.changes;
        self.save(move |source| {
            let mut answers = Vec::new();
            for request in requests {
                active.upgrade()?;
                answers.push(request.send(source));
            }
            let (fresh, _, keys) = source.fresh_facts_with_commands();
            Some((answers, fresh.facts.commands, keys))
        }, move |view, reply, window, cx| {
            if operation != view.panels.restore.operation {
                if serial == view.changes && !view.panels.list.busy() { view.reload(cx); }
                return;
            }
            let Some((answers, commands, keys)) = reply else { return };
            let Some(mut batch) = view.panels.restore.run.take() else { return };
            let current = serial == view.changes && view.plugin_edit.has_read(batch.read);
            if current {
                Arc::make_mut(&mut view.known.facts).commands = commands;
                view.known.keys = keys;
                if pages::is_shortcut_area(&view.at) || pages::plugin_of(&view.at).is_some() {
                    view.fill(window, cx);
                }
                view.panels.look_again(cx);
            }
            batch.receive_keys(answers, &view.known, current);
            view.finish_restore(batch, window, cx);
        }, window, cx);
    }
}
