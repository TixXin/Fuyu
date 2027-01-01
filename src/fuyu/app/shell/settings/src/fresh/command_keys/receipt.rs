use app_kernel::{KeyError, KeyOutcome};
use app_kit::form::Value;
use gpui::{Context, EntityId, SharedString, Window, WindowId};

use super::{CommandKey, FreshSettings, Theme, Word, commands, said};
use crate::fresh::{before::Before, topics::Stage, undo::MOST};

#[cfg(test)]
mod tests;

type Answer = Result<(KeyOutcome, Option<CommandKey>), KeyError>;

pub(in crate::fresh) struct CommandReply {
    pub(in crate::fresh) serial: u64,
    pub(in crate::fresh) original: CommandKey,
    pub(in crate::fresh) result: Answer,
    pub(in crate::fresh) current: bool,
}

#[derive(PartialEq)]
pub(super) struct Place {
    page: SharedString,
    window: WindowId,
    form: EntityId,
    read: u64,
    stamp: u64,
}

impl Place {
    pub(super) fn capture(view: &FreshSettings) -> Self {
        Self {
            page: view.at.clone(),
            window: view.window.window_id(),
            form: view.form.entity_id(),
            read: view.reading.get(),
            stamp: view.known.stamp,
        }
    }

    pub(super) fn here(&self, view: &FreshSettings, window: &Window) -> bool {
        self.window == window.window_handle().window_id() && *self == Self::capture(view)
    }
}

struct Ticket {
    place: Place,
    round: u64,
    undo: u64,
    serial: u64,
    original: CommandKey,
}

impl Ticket {
    fn current(&self, view: &FreshSettings, window: &Window) -> bool {
        self.serial == view.changes && self.round == view.command_keys.round && view.command_keys.heard.is_none()
            && self.undo == view.undo_stamp && self.place.here(view, window)
    }

    fn answer(self, mut result: Answer, view: &FreshSettings, window: &Window) -> CommandReply {
        let current = self.current(view, window);
        if let Ok((KeyOutcome::Saved, Some(saved))) = &result
            && (!current || view.known.keys.current_for(&self.original).and_then(CommandKey::snapshot) != saved.snapshot())
        {
            result = Ok((KeyOutcome::Saved, None));
        }
        CommandReply { serial: self.serial, original: self.original, result, current }
    }
}

impl FreshSettings {
    fn check_command(&self, original: &CommandKey, window: &Window) -> Result<(), KeyError> {
        let before = original.snapshot()?;
        if self.window.window_id() != window.window_handle().window_id() || !self.loaded {
            return Err(KeyError::Unavailable);
        }
        if !self.plugin_edit.has_read(self.reading.get()) || self.busy.contains_key(before.plugin()) {
            return Err(KeyError::Busy);
        }
        let current = self.known.keys.current_for(original)?;
        if current.snapshot()? != before {
            return Err(KeyError::Conflict);
        }
        Ok(())
    }

    pub(in crate::fresh) fn submit_command_key(
        &mut self, original: CommandKey, kept: Option<String>,
        receive: impl FnOnce(&mut Self, CommandReply, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let ready = self.check_command(&original, window);
        self.changes += 1;
        self.command_keys.pending = Some(self.changes);
        let mut ticket = Ticket {
            place: Place::capture(self), round: self.command_keys.round, undo: self.undo_stamp,
            serial: self.changes, original: original.clone(),
        };
        self.save(move |source| {
            ready?;
            let key = kept.as_deref();
            let (outcome, receipt) = source.set_command_key_with_receipt(&original, key)?;
            Ok((outcome, original.receipt(outcome, key, receipt)))
        }, move |this, result, window, cx| {
            let pending = this.command_keys.pending.take_if(|serial| *serial == ticket.serial);
            if pending.is_some() && this.command_keys.heard.is_some() {
                this.command_keys.reload = true;
            } else if pending.is_some() && ticket.place.read == this.reading.get() {
                let read = this.read(cx);
                ticket.place.read = this.reading.get();
                ticket.place.stamp += 1;
                cx.spawn_in(window, async move |this, cx| {
                    read.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        let answer = ticket.answer(result, this, window);
                        receive(this, answer, window, cx);
                    });
                }).detach();
                return;
            }
            let answer = ticket.answer(result, this, window);
            receive(this, answer, window, cx);
        }, window, cx);
    }
}

const UNDO: &str = "\0command-receipt/";

pub(super) struct Saved {
    serial: u64,
    before: CommandKey,
    after: CommandKey,
}

impl FreshSettings {
    pub(super) fn restore_command_key(
        &mut self, key: &str, value: &str, window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let Some(token) = value.strip_prefix(UNDO) else { return false };
        let Some(serial) = token.parse::<u64>().ok() else { return true };
        let saved = &mut self.command_keys.saved;
        let Some(index) = saved.iter().position(|entry| {
            let row = entry.after.row();
            serial == entry.serial && commands::parts(key) == Some((row.plugin.as_str(), row.id.as_str()))
        }) else { return true };
        let Some(entry) = saved.remove(index) else { return true };
        let Ok(before) = entry.before.snapshot() else { return true };
        let kept = before.override_key().map(str::to_owned);
        let lang = Theme::of(cx).lang;
        let title = said(&entry.before.row().title, lang);
        self.say_note(title.clone(), Word::SavingSetting, cx);
        self.submit_command_key(entry.after, kept, move |this, reply, _, cx| {
            if this.changes == reply.serial && this.problem.as_ref().is_some_and(|note| {
                note.is_note && note.what == title && note.why == Word::SavingSetting.text(lang)
            }) {
                this.problem = None;
                cx.notify();
            }
            this.command_saved(reply, Some(entry.before), cx);
        }, window, cx);
        true
    }

    pub(super) fn command_saved(
        &mut self, reply: CommandReply, undo: Option<CommandKey>, cx: &mut Context<Self>,
    ) {
        let CommandReply { serial, original, current, result } = reply;
        if !current || self.problem.is_some() { return; }
        let lang = Theme::of(cx).lang;
        let row = original.row();
        let title = said(&row.title, lang);
        match result {
            Ok((KeyOutcome::Saved, Some(after))) => {
                let saved = &mut self.command_keys.saved;
                let key = commands::key(&row.plugin, &row.id);
                if let Some(before) = undo {
                    if let Some(prior) = saved.iter_mut().rev().find(|entry| entry.after.snapshot() == before.snapshot()) {
                        prior.after = after;
                    }
                    self.remember_as(key, title, Some(Before::Field(None)), Stage::Saving(serial), cx);
                    self.detail_answer(serial, true, true, cx);
                } else {
                    let token = Value::Text(format!("{UNDO}{serial}").into());
                    if saved.len() > MOST { saved.pop_front(); }
                    saved.push_back(Saved { serial, before: original, after });
                    self.remember(key, title, Some(Before::Value(token)), cx);
                }
            }
            Ok((KeyOutcome::Saved, None)) => {
                let saved = format!("{} · {}", title, Word::SavedSetting.text(lang));
                self.say_note(saved.into(), Word::NoticeReloadFirst, cx);
            }
            Ok((KeyOutcome::Unchanged, _)) => {}
            Err(why) => {
                let what = if undo.is_some() { Word::UndoFailed } else { Word::NotSaved };
                let why = self.known.why_no_keys(&row.plugin, &why, lang);
                self.say_problem_of(&title, what, &why, cx);
            }
        }
    }
}
