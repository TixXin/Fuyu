use std::sync::Arc;

use app_kernel::{KeyError, Status};
use app_kit::{
    Lang, Theme,
    form::{Field, Form, FormListening},
};
use gpui::{Context, Entity, SharedString, Window};

use super::{FreshSettings, known::Known};
use crate::{CommandKey, Word, commands, spec::said};

#[cfg(test)]
mod tests;

struct Heard {
    key: SharedString,
    original: CommandKey,
}

#[derive(Default)]
pub(super) struct State {
    heard: Option<Heard>,
    round: u64,
}

impl Known {
    fn command_key(&self, key: &str) -> Option<&CommandKey> {
        let (plugin, command) = commands::parts(key)?;
        self.keys.rows().iter().find(|one| one.row().plugin == plugin && one.row().id == command)
    }

    fn guarded(&self, key: &str) -> Option<&CommandKey> {
        self.command_key(key).filter(|one| self.keys.available() && !one.is_builtin())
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
        let Err(why) = self.guarded(key).map(CommandKey::snapshot)? else { return None };
        let plugin = commands::parts(key).map_or("", |(plugin, _)| plugin);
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
        let state = &mut self.command_keys;
        state.round += 1;
        state.heard = self.known.guarded(key).cloned().map(|original| Heard { key: key.clone(), original });
    }

    pub(super) fn end_command_listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.command_keys;
        state.round += 1;
        let round = state.round;
        cx.defer_in(window, move |this, _, _| {
            if this.command_keys.round == round {
                this.command_keys.heard = None;
            }
        });
    }

    pub(super) fn keys_listening(&mut self, _: &Entity<Form>, event: &FormListening, window: &mut Window, cx: &mut Context<Self>) {
        if event.on {
            self.begin_command_listen(&event.key);
        } else {
            self.end_command_listen(window, cx);
        }
    }

    pub(super) fn set_keys(&mut self, key: &str, keys: String, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((plugin, command)) = commands::parts(key) else { return false };
        let lang = Theme::of(cx).lang;
        let heard = self.command_keys.heard.take().filter(|heard| heard.key == key).map(|heard| heard.original);
        let original = heard.or_else(|| self.known.guarded(key).cloned());
        let Some(at) = self.known.facts.commands.iter().position(|one| one.plugin == plugin && one.id == command) else { return false };
        let title = said(&self.known.facts.commands[at].title, lang);
        if let Some(Err(why)) = original.as_ref().map(CommandKey::snapshot) {
            let why = self.known.why_no_keys(plugin, &why, lang);
            self.say_problem_of(&title, Word::NotSaved, &why, cx);
            self.fill(window, cx);
            return false;
        }
        let row = &mut Arc::make_mut(&mut self.known.facts).commands[at];
        let kept = (keys != row.usual).then(|| keys.clone());
        row.key = keys;
        row.not_free = None;
        let Some(original) = original else {
            let (plugin, command) = (plugin.to_owned(), command.to_owned());
            self.tell(move |source| source.set_key(&plugin, &command, kept.as_deref()).map(|()| None), window, cx);
            self.reload(cx);
            return true;
        };
        self.changes += 1;
        self.problem = None;
        let key = SharedString::from(key.to_owned());
        self.save(move |source| source.set_command_key(&original, kept.as_deref()), move |this, done, _, cx| {
            if let Err(why) = done {
                this.forget_change(&key);
                let plugin = commands::parts(&key).map_or("", |(plugin, _)| plugin);
                let why = this.known.why_no_keys(plugin, &why, lang);
                this.say_problem_of(&title, Word::NotSaved, &why, cx);
            }
            this.reload(cx);
        }, window, cx);
        self.fill(window, cx);
        self.panels.look_again(&self.known, cx);
        true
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
