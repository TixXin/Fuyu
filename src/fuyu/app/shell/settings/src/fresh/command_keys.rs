use std::sync::Arc;

use app_kernel::{KeyError, Status};
use app_kit::{
    Lang, Theme,
    form::{Field, Form, FormListening},
};
use gpui::{Context, Entity, SharedString, Window};

use super::{FreshSettings, known::Known};
use crate::{CommandKey, Word, commands, spec::said};

pub(super) mod receipt;
#[cfg(test)]
mod tests;

struct Heard {
    key: SharedString,
    original: Option<CommandKey>,
    place: receipt::Place,
}

#[derive(Default)]
pub(super) struct State {
    heard: Option<Heard>,
    round: u64,
    pending: Option<u64>,
    reload: bool,
    saved: std::collections::VecDeque<receipt::Saved>,
}

impl Known {
    fn command_key(&self, key: &str) -> Option<&CommandKey> {
        let (plugin, command) = commands::parts(key)?;
        let mut matches = self.keys.rows().iter().filter(|one| one.row().plugin == plugin && one.row().id == command);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    fn why_no_keys(&self, plugin: &str, why: &KeyError, lang: Lang) -> SharedString {
        let word = match why {
            KeyError::Conflict => Word::KeysMoved,
            KeyError::Busy => Word::KeysBusy,
            KeyError::Invalid => Word::KeysInvalid,
            KeyError::SaveFailed => Word::KeysUnwritten,
            KeyError::Occupied { plugin, command } => {
                let holder = self.facts.commands.iter().find(|one| one.plugin.as_str() == plugin.as_ref() && one.id == *command);
                return holder.map_or_else(|| Word::KeysHeld.shared(lang), |one| format!("{}{}", Word::HeldBy.text(lang), said(&one.title, lang)).into());
            }
            KeyError::Unavailable => match self.facts.card(plugin).map(|card| &card.status) {
                Some(Status::Off { .. }) => Word::KeysPluginOff,
                _ => Word::KeysUnsure,
            },
        };
        word.shared(lang)
    }

    pub(super) fn command_blocked(&self, key: &str, lang: Lang) -> Option<SharedString> {
        let (plugin, _) = commands::parts(key)?;
        let why = match self.command_key(key) {
            Some(one) if one.is_builtin() => return None,
            Some(one) => one.snapshot().err()?,
            None => KeyError::Unavailable,
        };
        Some(self.why_no_keys(plugin, &why, lang))
    }

    pub(super) fn lock_keys<'a>(&self, fields: impl Iterator<Item = &'a mut Field>, lang: Lang) {
        for field in fields {
            let Some(blocked) = self.command_blocked(&field.key, lang) else { continue };
            field.blocked = blocked;
            field.default = None;
        }
    }
}

impl FreshSettings {
    pub(super) fn begin_command_listen(&mut self, key: &SharedString) {
        self.command_keys.round += 1;
        self.command_keys.heard = Some(Heard {
            key: key.clone(),
            original: self.known.command_key(key).cloned(),
            place: receipt::Place::capture(self),
        });
    }

    pub(super) fn end_command_listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let round = self.command_keys.round;
        cx.defer_in(window, move |this, _, cx| {
            if this.command_keys.round == round {
                this.command_keys.heard = None;
                if std::mem::take(&mut this.command_keys.reload) {
                    this.reload(cx);
                }
            }
        });
    }

    pub(super) fn keys_listening(&mut self, form: &Entity<Form>, event: &FormListening, window: &mut Window, cx: &mut Context<Self>) {
        if form != &self.form { return; }
        if event.on {
            self.begin_command_listen(&event.key);
        } else if self.command_keys.heard.as_ref().is_some_and(|heard| heard.key == event.key) {
            self.end_command_listen(window, cx);
        }
    }

    pub(super) fn set_keys(&mut self, key: &str, keys: String, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((plugin, command)) = commands::parts(key) else { return false };
        if self.restore_command_key(key, &keys, window, cx) { return false; }
        let recorded = self.command_keys.heard.is_some();
        let original = match &self.command_keys.heard {
            Some(start) if start.key == key && start.place.here(self, window) => {
                self.command_keys.heard.take().and_then(|start| start.original)
            }
            Some(_) => return false,
            None => self.known.command_key(key).cloned(),
        };
        let Some(original) = original else { return false };
        if original.is_builtin() {
            let Some(at) = self.known.facts.commands.iter().position(|one| one.plugin == plugin && one.id == command) else { return false };
            let row = &mut Arc::make_mut(&mut self.known.facts).commands[at];
            let kept = (keys != row.usual).then(|| keys.clone());
            row.key = keys;
            row.not_free = None;
            let (plugin, command) = (plugin.to_owned(), command.to_owned());
            self.tell(move |source| source.set_key(&plugin, &command, kept.as_deref()).map(|()| None), window, cx);
            self.reload(cx);
            return true;
        }
        if !super::pages::is_shortcut_area(&self.at)
            || !recorded && self.panels.panel == super::panels::Panel::Changed
        {
            return false;
        }
        let kept = (recorded || keys.is_empty() || keys != original.row().usual).then_some(keys);
        self.problem = None;
        self.command_keys.reload = false;
        self.submit_command_key(original, kept, |this, reply, _, cx| {
            this.command_saved(reply, None, cx);
        }, window, cx);
        false
    }

    pub(super) fn point_command(&mut self, plugin: &str, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.known.facts.commands.iter().any(|one| one.plugin == plugin && one.id == command) {
            let scroll = self.scroll.clone();
            self.beside.point(commands::key(plugin, command), scroll, cx);
        } else {
            self.visit(crate::Target::Field { page: crate::pages::SHORTCUTS, plugin: Some(plugin.to_owned()), key: command.to_owned() }, window, cx);
        }
    }
}
