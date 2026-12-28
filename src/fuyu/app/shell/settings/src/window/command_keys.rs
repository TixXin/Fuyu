use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};

use app_kernel::{KeyError, KeyOutcome};
use app_kit::{
    Lang,
    form::{Form, FormListening, FormReset, Value},
};
use gpui::{Context, Entity, EntityId, SharedString, Window, WindowId};

use super::SettingsWindow;
use crate::{CommandKey, CommandKeys, Word, commands, spec};

mod form;
pub(super) mod pages;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct State {
    rows: HashMap<SharedString, CommandKey>,
    reading: u64,
    mounted: Option<form::Mounted>,
    binding: Option<form::Binding>,
    resets: Cell<Vec<(SharedString, bool)>>,
    recording: Option<Recording>,
    started: u64,
    inactive: bool,
    pending: Option<Arc<Pending>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Origin {
    window: WindowId,
    form: EntityId,
    page: &'static str,
    reading: u64,
}

struct Recording {
    origin: Origin,
    key: SharedString,
    original: CommandKey,
    ended: bool,
}

struct Pending {
    origin: Origin,
    before: u64,
    original: CommandKey,
    proposed: Option<String>,
    result: OnceLock<Result<KeyOutcome, KeyError>>,
}

impl State {
    pub(super) fn sending(&self, changes: u64) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.before == changes)
    }

    pub(super) fn activation(&mut self, active: bool) {
        self.inactive = !active;
        self.cancel();
    }

    pub(super) fn cancel(&mut self) {
        self.recording = None;
    }
}

fn message(error: &KeyError, lang: Lang) -> SharedString {
    match error {
        KeyError::Conflict => spec::text(lang,
            "插件或快捷键已变，请核对后再改。", "The plugin or shortcut changed. Review it before editing again."),
        KeyError::Unavailable => spec::text(lang,
            "暂时无法确认这条命令。", "This command could not be verified."),
        KeyError::Busy => spec::text(lang,
            "插件正忙，请稍后再改。", "The plugin is busy. Try again later."),
        KeyError::Invalid => spec::text(lang,
            "这组快捷键无效，请换一组。", "This shortcut is invalid. Choose another one."),
        KeyError::Occupied { .. } => spec::text(lang,
            "这组快捷键已被其他命令占用。", "Another command is using this shortcut."),
        KeyError::SaveFailed => spec::text(lang,
            "快捷键写入失败，请核对当前设置。", "Could not write the shortcut. Check the current settings."),
    }
}

impl SettingsWindow {
    fn command_receipt(&mut self, keys: &CommandKeys) {
        let Some(pending) = self.command_keys.pending.take() else { return };
        if self.command_keys.binding.as_ref().is_none_or(|binding| binding.origin != pending.origin) {
            return;
        }
        match pending.result.get() {
            Some(Ok(KeyOutcome::Saved | KeyOutcome::Unchanged)) => {
                if !keys.current_for(&pending.original).and_then(CommandKey::snapshot)
                    .is_ok_and(|now| now.override_key() == pending.proposed.as_deref())
                {
                    self.problem = Some(message(&KeyError::Conflict, self.lang));
                }
            }
            Some(Err(error)) => self.say_problem(Word::NotSaved, &message(error, self.lang)),
            None => self.say_problem(Word::NotRead, &message(&KeyError::Unavailable, self.lang)),
        }
    }

    pub(super) fn receive_commands(&mut self, keys: CommandKeys, window: &mut Window, cx: &mut Context<Self>) {
        self.command_receipt(&keys);
        self.leave_commands(window, cx);
        let state = &mut self.command_keys;
        state.reading = self.reading;
        state.rows.clear();
        if !keys.available() { return; }
        let installed: HashSet<_> = self.facts.cards.iter().filter_map(|card| {
            let owner = self.switches.for_card(card).ok()?;
            keys.for_plugin(owner).ok().map(|_| card.plugin.as_str())
        }).collect();
        let mut shown = HashMap::new();
        for row in &self.facts.commands {
            shown.entry((&row.plugin, &row.id)).and_modify(|slot| *slot = None).or_insert(Some(row));
        }
        let mut seen = HashSet::new();
        for original in keys.rows() {
            let row = original.row();
            let key = commands::key(&row.plugin, &row.id);
            if !seen.insert(key.clone()) {
                state.rows.remove(&key);
                continue;
            }
            if !original.is_builtin() && (original.snapshot().is_err() || !installed.contains(row.plugin.as_str())) {
                continue;
            }
            if let Some(Some(displayed)) = shown.get(&(&row.plugin, &row.id))
                && displayed.key == row.key && displayed.usual == row.usual
            {
                state.rows.insert(key, original.clone());
            }
        }
    }

    fn command_origin(&self, form: &Entity<Form>, window: &Window) -> Option<Origin> {
        let origin = self.command_keys.binding.as_ref()?.origin;
        (self.loaded && self.owns_form(form, window) && self.query.is_empty()
            && self.command_keys.pending.is_none() && !self.command_keys.inactive
            && origin.window == window.window_handle().window_id() && origin.form == form.entity_id()
            && origin.page == self.page && origin.reading == self.reading).then_some(origin)
    }

    fn listening(
        &mut self, form: &Entity<Form>, event: &FormListening, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(origin) = self.command_origin(form, window) else {
            if self.owns_form(form, window) { self.command_keys.cancel(); }
            return;
        };
        let state = &mut self.command_keys;
        if event.on {
            state.cancel();
            let Some(original) = state.rows.get(&event.key) else { return };
            if !matches!(form.read(cx).value(&event.key), Some(Value::Text(value)) if value.as_ref() == original.row().key.as_str()) {
                return;
            }
            state.started += 1;
            state.recording = Some(Recording {
                origin, key: event.key.clone(), original: original.clone(), ended: false,
            });
        } else if let Some(recording) = &mut state.recording
            && recording.origin == origin && recording.key == event.key
        {
            recording.ended = true;
            let started = state.started;
            cx.defer_in(window, move |this, _, _| {
                if this.command_keys.started == started {
                    this.command_keys.cancel();
                }
            });
        }
    }

    pub(super) fn set_keys(&mut self, key: &str, keys: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(origin) = self.command_origin(&self.form, window) else { return };
        if !matches!(self.form.read(cx).value(key), Some(Value::Text(value)) if value == *keys) {
            return;
        }
        let original = match &self.command_keys.recording {
            Some(recording) if recording.origin == origin && recording.key.as_ref() == key && recording.ended => {
                recording.original.clone()
            }
            Some(_) => return,
            None => {
                let Some(row) = self.command_keys.rows.get(key) else { return };
                if !row.is_builtin() && (!keys.is_empty() || row.row().key.is_empty()) {
                    return;
                }
                row.clone()
            }
        };
        self.command_keys.cancel();
        if original.is_builtin() {
            let row = original.row();
            let Some(known) = self.facts.commands.iter_mut().find(|known| {
                known.plugin == row.plugin && known.id == row.id
            }) else { return };
            known.key = keys.to_string();
            known.not_free = None;
            let (plugin, command) = (row.plugin.clone(), row.id.clone());
            let kept = (keys.as_ref() != row.usual.as_str()).then(|| keys.to_string());
            self.send(window, cx, move |source| source.set_key(&plugin, &command, kept.as_deref()));
            self.reload(window, cx);
        } else {
            self.save_command(original, Some(keys.to_string()), window, cx);
        }
    }

    fn reset_command(
        &mut self, form: &Entity<Form>, event: &FormReset, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if self.command_origin(form, window).is_none() { return; }
        let Some(original) = self.command_keys.rows.get(&event.key) else { return };
        if !original.snapshot().is_ok_and(|before| before.override_key().is_some())
            || !matches!(form.read(cx).value(&event.key), Some(Value::Text(value)) if value.as_ref() == original.row().usual.as_str())
        {
            return;
        }
        self.save_command(original.clone(), None, window, cx);
    }

    fn save_command(
        &mut self, original: CommandKey, proposed: Option<String>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(origin) = self.command_origin(&self.form, window) else { return };
        let lang = self.lang;
        let pending = Arc::new(Pending {
            origin, before: self.changes, original, proposed, result: OnceLock::new(),
        });
        self.command_keys.pending = Some(pending.clone());
        self.send(window, cx, move |source| {
            let original = &pending.original;
            let reply = source.set_command_key(original, pending.proposed.as_deref());
            let _ = pending.result.set(reply.clone());
            reply.map(|_| ()).map_err(|why| message(&why, lang).to_string())
        });
        self.reload(window, cx);
    }
}
