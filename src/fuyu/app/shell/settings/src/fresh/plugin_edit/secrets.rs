use std::sync::Arc;

use app_kit::{Lang, Tone, form::{Control, Field}};
use fuyu_api::{Setting, SettingKind};
use gpui::{App, AppContext, Context, SharedString, Window};

use super::{FreshSettings, PluginSnapshot, State, Word, pages, spec};
use crate::{SecretError, fresh::{topics::Stage, try_update::TryUpdate}, writes::Write};

#[derive(Default)]
pub(super) struct Kept {
    pub(super) is: Option<bool>,
    wrong: Option<Word>,
    pub(super) saving: Option<u64>,
    asked: Option<u64>,
    asking: bool,
}

struct Place {
    page: SharedString,
    key: SharedString,
    title: SharedString,
    name: String,
    snapshot: PluginSnapshot,
}

pub(super) fn is_secret(field: &Setting) -> bool {
    field.kind == SettingKind::Password && field.secret_id().is_some()
}

fn why(error: SecretError, given: bool) -> Word {
    match error {
        SecretError::Changed => Word::SecretChanged,
        SecretError::Busy => Word::SecretBusy,
        SecretError::Unavailable => Word::SecretNowhere,
        _ if !given => Word::SecretNotCleared,
        SecretError::Locked => Word::SecretLocked,
        SecretError::Full => Word::SecretFull,
        SecretError::Failed => Word::SecretFailed,
    }
}

impl State {
    pub(super) fn keep_secrets_of(&mut self, plugin: Option<&str>) {
        self.secrets.retain(|key, _| spec::parts(key).map(|(owner, _)| owner) == plugin);
    }

    pub(super) fn show_secret(&self, row: &mut Field, lang: Lang) {
        let Control::Credential { kept, .. } = &mut row.control else { return };
        let Some(known) = self.secrets.get(&row.key) else {
            row.control = Control::Status { text: Word::ReadingSetting.shared(lang), tone: Tone::Dim };
            return;
        };
        if known.is.is_some() {
            *kept = known.is;
        } else if known.wrong.is_some() {
            row.control = Control::Button { label: Word::RetrySetting.shared(lang), tone: Tone::Plain, confirm: None };
        } else {
            row.control = Control::Status { text: Word::ReadingSetting.shared(lang), tone: Tone::Dim };
        }
        row.wrong = known.wrong.map(|word| word.shared(lang)).unwrap_or_default();
        if known.saving.is_some() {
            row.help = Word::SavingSetting.shared(lang);
            row.blocked = Word::SavingSetting.shared(lang);
        }
    }
}

impl FreshSettings {
    fn secret_place(&self, key: &SharedString) -> Option<Place> {
        let (plugin, name) = spec::parts(key)?;
        if !self.loaded || pages::plugin_of(&self.at) != Some(plugin) || !self.rows.contains(key)
            || self.plugin_edit.failed.contains_key(plugin)
        {
            return None;
        }
        let owner = self.known.plugins.get(plugin)?.as_ref().ok()?;
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let field = entry.settings.iter().find(|field| field.key == name).filter(|field| is_secret(field))?;
        Some(Place {
            page: self.at.clone(),
            key: key.clone(),
            title: spec::said(&field.title, self.plugin_edit.lang),
            name: name.to_owned(),
            snapshot: owner.confirmed.clone(),
        })
    }

    fn may_change(&self, key: &str) -> bool {
        spec::parts(key).is_some_and(|(plugin, name)| {
            self.known.facts.entries.iter().find(|entry| entry.plugin == plugin).is_some_and(|entry| {
                entry.settings.iter().any(|field| field.key == name && entry.editable(field))
            })
        })
    }

    pub(in crate::fresh) fn tend_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.plugin_edit.read;
        let asks: Vec<_> = self.rows.iter().filter(|key| {
            self.plugin_edit.secrets.get(*key).is_none_or(|kept| kept.asked != Some(read) && !kept.asking)
        }).filter_map(|key| self.secret_place(key)).collect();
        if asks.is_empty() {
            return;
        }
        for place in asks {
            self.ask_secret(place, window, cx);
        }
        self.fill(window, cx);
    }

    pub(super) fn ask_secret_again(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(place) = self.secret_place(key) else { return false };
        self.ask_secret(place, window, cx);
        self.fill(window, cx);
        true
    }

    fn ask_secret(&mut self, place: Place, window: &Window, cx: &mut Context<Self>) {
        let read = self.plugin_edit.read;
        let kept = self.plugin_edit.secrets.entry(place.key.clone()).or_default();
        kept.asked = Some(read);
        kept.asking = true;
        if kept.is.is_none() {
            kept.wrong = None;
        }
        let source = Arc::clone(&self.source);
        cx.spawn_in(window, async move |this, cx| {
            let Place { key, name, snapshot, .. } = place;
            let answer = cx.background_spawn(async move { source.is_secret_kept(&snapshot, &name) }).await;
            this.try_update_in(cx, |this, window, cx| {
                let Some(kept) = this.plugin_edit.secrets.get_mut(&key).filter(|kept| kept.asked == Some(read)) else { return };
                kept.asking = false;
                if kept.saving.is_some() {
                    return;
                }
                match answer {
                    Ok(is) => kept.is = Some(is),
                    Err(_) if kept.is.is_none() => kept.wrong = Some(Word::SecretUnread),
                    Err(_) => {}
                }
                this.fill(window, cx);
            });
        }).detach();
    }

    pub(super) fn change_secret(&mut self, key: &SharedString, given: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.secret_place(key).filter(|_| self.may_change(key)) else {
            self.fill(window, cx);
            return;
        };
        if self.plugin_edit.secrets.get(key).is_some_and(|kept| kept.saving.is_some()) {
            self.fill(window, cx);
            return;
        }
        self.problem = None;
        self.changes += 1;
        let serial = self.changes;
        let kept = self.plugin_edit.secrets.entry(key.clone()).or_default();
        kept.saving = Some(serial);
        kept.wrong = None;
        let (snapshot, name, secret) = (place.snapshot.clone(), place.name.clone(), given.clone());
        self.save(move |source| source.keep_secret(&snapshot, &name, secret.as_deref()), move |this, result, window, cx| {
            this.secret_reply(place, serial, given, result, window, cx);
        }, window, cx);
        self.fill(window, cx);
        cx.notify();
    }

    fn secret_reply(
        &mut self, place: Place, serial: u64, given: Option<SharedString>, result: Result<(), SecretError>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Place { page, key, title, .. } = place;
        let is_here = page == self.at;
        let kept = self.plugin_edit.secrets.get_mut(&key).filter(|_| is_here);
        match result {
            Ok(()) => {
                if let Some(kept) = kept {
                    kept.is = Some(given.is_some());
                    kept.saving.take_if(|last| *last == serial);
                }
                if is_here {
                    let stage = if given.is_some() { Stage::Saved } else { Stage::Cleared };
                    self.remember_as(key, title, None, stage, cx);
                    self.fill(window, cx);
                }
            }
            Err(error) => {
                let word = why(error, given.is_some());
                let Some(kept) = kept else {
                    self.say_problem_of(&title, if given.is_some() { Word::NotSaved } else { Word::NotDone }, word.text(self.plugin_edit.lang), cx);
                    return;
                };
                if kept.saving.take_if(|last| *last == serial).is_some() {
                    kept.wrong = Some(word);
                }
                self.fill(window, cx);
                if let Some(secret) = given {
                    self.form.update(cx, |form, cx| form.give_back(&key, &secret, window, cx));
                }
                if error == SecretError::Changed {
                    self.reload(cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn send_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (key, secret) in self.form.read(cx).secrets_held(cx) {
            if !self.plugin_edit.secrets.get(&key).is_some_and(|kept| kept.is == Some(false) && kept.saving.is_none()) {
                continue;
            }
            self.change_secret(&key, Some(secret), window, cx);
        }
    }

    pub(in crate::fresh) fn finish_secrets(&mut self, cx: &App) {
        for (key, secret) in self.form.read(cx).secrets_held(cx) {
            if !self.plugin_edit.secrets.get(&key).is_some_and(|kept| kept.is == Some(false) && kept.saving.is_none()) {
                continue;
            }
            let Some(Place { name, snapshot, .. }) = self.secret_place(&key).filter(|_| self.may_change(&key)) else { continue };
            self.changes += 1;
            let serial = self.changes;
            if let Some(kept) = self.plugin_edit.secrets.get_mut(&key) {
                kept.saving = Some(serial);
            }
            let write: Write = Box::new(move |source| {
                source.keep_secret(&snapshot, &name, Some(&secret)).map(|()| None).map_err(|_| "a secret was not saved".to_owned())
            });
            self.writes.push(write);
        }
    }
}
