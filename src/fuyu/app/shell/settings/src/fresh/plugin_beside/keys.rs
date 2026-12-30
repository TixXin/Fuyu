use std::collections::HashMap;

use app_kernel::{KeyError, KeyOutcome, KeySnapshot, Status, SwitchError, same_key};
use app_kit::{
    Lang, Theme, Tone,
    form::{Control, Field, Form, FormListening, FormReset, FormSpec, Value},
};
use gpui::{Context, Entity, EntityId, SharedString, Window};

use super::{Beside, FreshSettings, pages};
use crate::{CommandKey, Word, commands, fresh::topics::order::BesideStep, spec::said};

pub(super) const RELOAD: &str = "reload-command-keys";

#[derive(Default, PartialEq)]
pub(super) struct Shown {
    detail: Option<EntityId>,
    commands: HashMap<SharedString, CommandKey>,
}

struct Recording {
    form: EntityId,
    detail: EntityId,
    key: SharedString,
    original: Option<CommandKey>,
}

#[derive(Default)]
pub(super) struct State {
    shown: Shown,
    recording: Option<Recording>,
    round: u64,
}

impl Beside {
    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut Context<FreshSettings>) {
        self.form.update(cx, |form, cx| form.respec(FormSpec::default(), window, cx));
        *self = Self::new(window, cx);
    }

    pub(super) fn present(
        &mut self, spec: FormSpec, shown: Shown, window: &mut Window, cx: &mut Context<FreshSettings>,
    ) {
        if self.keys.shown.detail.is_some() && self.keys.shown != shown {
            self.clear(window, cx);
        }
        self.is_bare = spec.sections.is_empty();
        self.keys.shown = shown;
        let reset = self.keys.shown.commands.iter().filter_map(|(key, original)| {
            Some((key.clone(), original.snapshot().ok()?.override_key().is_some()))
        });
        self.form.update(cx, |form, cx| {
            form.respec(spec, window, cx);
            form.set_reset_keys(reset, cx);
        });
    }
}

fn blocked(reason: KeyError) -> Word {
    match reason {
        KeyError::Conflict => Word::KeysMoved,
        KeyError::Busy => Word::KeysBusy,
        KeyError::Invalid => Word::KeysInvalid,
        KeyError::Occupied { .. } => Word::KeysHeld,
        KeyError::SaveFailed => Word::KeysUnwritten,
        KeyError::Unavailable => Word::DetailKeySource,
    }
}

impl FreshSettings {
    fn detail_commands(&self, plugin: &str) -> Result<impl Iterator<Item = &CommandKey>, Word> {
        let known = &self.known;
        let mut cards = known.facts.cards.iter().filter(|card| card.plugin == plugin);
        let card = cards.next().ok_or(Word::DetailKeySource)?;
        if cards.next().is_some() {
            return Err(Word::DetailKeyRepeated);
        }
        if matches!(card.status, Status::Updating) {
            return Err(Word::KeysBusy);
        }
        if matches!(card.status, Status::Off { .. }) {
            return Err(Word::KeysPluginOff);
        }
        let installed = known.switch_for(card).map_err(|why| match why {
            SwitchError::Busy => Word::KeysBusy,
            SwitchError::Conflict | SwitchError::NotInstalled => Word::KeysMoved,
            _ => Word::DetailKeySource,
        })?;
        if !installed.saved_on() || installed.paused() {
            return Err(Word::KeysPluginOff);
        }
        if installed.runtime_blocked() || matches!(card.status, Status::Broken { .. } | Status::NotNeeded) {
            return Err(Word::KeysUnsure);
        }
        known.keys.for_plugin(installed).map_err(blocked)
    }

    pub(super) fn key_fields(&self, plugin: &str, lang: Lang) -> (Vec<Field>, Shown) {
        let mut shown = Shown { detail: Some(self.form.entity_id()), ..Shown::default() };
        let own = self.detail_commands(plugin);
        let mut reason = own.as_ref().err().copied();
        let rows: Vec<&CommandKey> = match own {
            Ok(rows) => rows.collect(),
            Err(_) => self.known.keys.rows().iter().filter(|one| one.row().plugin == plugin).collect(),
        };
        let listed = self.known.facts.commands.iter().filter(|row| row.plugin == plugin);
        let displayed: Vec<_> = if rows.iter().map(|one| one.row()).eq(listed.clone()) {
            rows.iter().map(|one| one.row().clone()).collect()
        } else {
            reason.get_or_insert(Word::KeysMoved);
            listed.cloned().collect()
        };
        let mut counts = HashMap::new();
        for row in &displayed {
            *counts.entry(&row.id).or_insert(0) += 1;
        }
        let sections = commands::sections(&displayed, lang);
        let mut fields = Vec::new();
        let mut reload = false;
        for (index, (row, mut field)) in displayed.iter().zip(sections.into_iter().flat_map(|s| s.fields)).enumerate() {
            let one = rows.get(index).copied().filter(|one| one.row() == row);
            if one.is_some_and(CommandKey::is_builtin) { continue; }
            let why = if counts[&row.id] > 1 {
                field.key = format!("duplicate-command/{index}").into();
                Some(Word::DetailKeyRepeated)
            } else if self.beside_writing(&field.key) {
                Some(Word::SavingSetting)
            } else if let Some(reason) = reason {
                Some(reason)
            } else {
                one.ok_or(KeyError::Unavailable).and_then(CommandKey::snapshot).err().map(blocked)
            };
            if let Some(why) = why {
                reload |= why != Word::SavingSetting;
                field.blocked = why.shared(lang);
                field.default = None;
            } else if let Some(one) = one {
                shown.commands.insert(field.key.clone(), one.clone());
            }
            fields.push(field);
        }
        if reload || (fields.is_empty() && matches!(reason, Some(Word::KeysPluginOff | Word::KeysBusy))) {
            let title = if fields.is_empty() { reason.unwrap_or(Word::KeysUnsure) } else { Word::TabShortcuts };
            fields.push(Field::new(RELOAD, title.shared(lang), Control::Button {
                label: Word::ReadAgain.shared(lang), tone: Tone::Plain, confirm: None,
            }));
        }
        (fields, shown)
    }

    fn matches_command(&self, original: &CommandKey) -> bool {
        let row = original.row();
        let mut matching = self.known.facts.commands.iter().filter(|one| one.plugin == row.plugin && one.id == row.id);
        matching.next() == Some(row) && matching.next().is_none()
            && self.detail_commands(&row.plugin).is_ok_and(|mut rows| rows.any(|one| one == original))
    }

    fn shown_command(&self, key: &SharedString) -> Option<&CommandKey> {
        let shown = &self.beside.keys.shown;
        let original = shown.commands.get(key)?;
        let row = original.row();
        (self.loaded && self.plugin_edit.has_read(self.reading.get())
            && shown.detail == Some(self.form.entity_id())
            && pages::plugin_of(&self.at) == Some(row.plugin.as_str())
            && !self.busy.contains_key(&row.plugin) && !self.beside_writing(key)
            && self.known.keys.current_for(original) == Ok(original)
            && self.matches_command(original)).then_some(original)
    }

    pub(super) fn beside_listening(
        &mut self, form: &Entity<Form>, event: &FormListening, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if form != &self.beside.form { return; }
        self.beside.keys.round += 1;
        if event.on {
            self.beside.keys.recording = Some(Recording {
                form: form.entity_id(), detail: self.form.entity_id(), key: event.key.clone(),
                original: self.shown_command(&event.key).cloned(),
            });
        } else {
            let round = self.beside.keys.round;
            let entity = form.entity_id();
            cx.defer_in(window, move |this, _, _| {
                if this.beside.form.entity_id() == entity && this.beside.keys.round == round {
                    this.beside.keys.recording = None;
                }
            });
        }
    }

    pub(super) fn beside_reset(
        &mut self, form: &Entity<Form>, event: &FormReset, window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.change_command(form, &event.key, None, window, cx);
    }

    pub(super) fn change_command(
        &mut self, form: &Entity<Form>, key: &SharedString, value: Option<&SharedString>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if form != &self.beside.form { return; }
        let recording = self.beside.keys.recording.take();
        let shown = self.shown_command(key);
        let original = match (value, recording) {
            (Some(_), Some(start)) if start.form == form.entity_id() && start.detail == self.form.entity_id()
                && start.key == *key && start.original.as_ref() == shown => start.original,
            (Some(text), None) if text.is_empty() => shown.cloned(),
            (None, _) => shown.cloned(),
            _ => None,
        };
        let lang = Theme::of(cx).lang;
        if let Some(original) = original
            && let Ok(before) = original.snapshot()
            && let Some(Value::Text(now)) = form.read(cx).value(key)
            && value.is_none_or(|text| *text == now)
        {
            let kept = value.map(ToString::to_string);
            if before.override_key() != kept.as_deref() {
                let title = said(&original.row().title, lang);
                let step = CommandStep { original: original.clone(), saved: None };
                self.begin_beside(key.clone(), title.clone(), BesideStep::Command(step), cx);
                self.write_command(original, kept, title, false, window, cx);
            }
        } else if pages::plugin_of(&self.at).is_some() && !self.beside_writing(key) {
            let why = if pages::plugin_of(&self.at).is_some_and(|id| self.busy.contains_key(id)) {
                Word::KeysBusy
            } else {
                Word::KeysMoved
            };
            self.say_problem(Word::NotSaved, why.text(lang), cx);
            self.reload(cx);
        }
        self.show_beside(window, cx);
    }
}

pub(in crate::fresh) struct CommandStep {
    original: CommandKey,
    saved: Option<KeySnapshot>,
}

impl CommandStep {
    pub(in crate::fresh) fn confirmed(&self) -> bool {
        self.saved.is_some()
    }

    pub(in crate::fresh) fn with_receipt(&self, saved: KeySnapshot) -> Self {
        Self { original: self.original.clone(), saved: Some(saved) }
    }

    pub(in crate::fresh) fn leads_to(&self, next: &Self) -> bool {
        self.saved.as_ref().is_some_and(|saved| next.original.snapshot() == Ok(saved))
    }

    pub(in crate::fresh) fn stale(&self, keys: &crate::CommandKeys) -> bool {
        self.saved.as_ref().is_some_and(|saved| keys.current_for(&self.original).and_then(CommandKey::snapshot) != Ok(saved))
    }

    pub(in crate::fresh) fn current(&self, view: &FreshSettings, plugin: &str, key: &str) -> bool {
        let row = self.original.row();
        row.plugin == plugin && commands::parts(key) == Some((plugin, row.id.as_str()))
            && self.confirmed() && !self.stale(&view.known.keys)
            && view.shown_command(&commands::key(plugin, &row.id)).is_some()
    }
}

struct Request {
    serial: u64,
    original: CommandKey,
    kept: Option<String>,
    title: SharedString,
    reverting: bool,
}

type Reply = Result<(KeyOutcome, Option<KeySnapshot>), KeyError>;

impl FreshSettings {
    pub(in crate::fresh) fn undo_command(
        &mut self, step: &CommandStep, title: SharedString, window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let (Ok(before), Some(saved)) = (step.original.snapshot(), step.saved.as_ref()) else { return false };
        let Ok(current) = self.known.keys.current_for(&step.original) else { return false };
        if current.snapshot() != Ok(saved) { return false; }
        self.changes += 1;
        self.write_command(current.clone(), before.override_key().map(str::to_owned), title, true, window, cx);
        true
    }

    fn write_command(
        &mut self, original: CommandKey, kept: Option<String>, title: SharedString,
        reverting: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let request = Request {
            serial: self.changes, original: original.clone(), kept: kept.clone(), title, reverting,
        };
        self.save(move |source| {
            if let Some(desk) = source.review_desk() {
                let kernel = desk.plugin_kernel().ok_or(KeyError::Unavailable)?;
                kernel.set_key_if_with_receipt(original.snapshot()?, kept.as_deref())
            } else {
                source.set_command_key(&original, kept.as_deref()).map(|result| (result, None))
            }
        }, move |this, result, window, cx| {
            this.panels.look_again(cx);
            let read = this.read(cx);
            cx.spawn_in(window, async move |this, cx| {
                read.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.command_answer(request, result, window, cx);
                });
            }).detach();
        }, window, cx);
    }

    fn command_answer(&mut self, request: Request, result: Reply, window: &mut Window, cx: &mut Context<Self>) {
        let Request { serial, original, kept, title, reverting } = request;
        if !self.pending_detail(serial) { return; }
        let lang = Theme::of(cx).lang;
        let latest = self.latest_command(serial);
        let current = self.known.keys.current_for(&original);
        let same = current.as_ref().is_ok_and(|now| self.matches_command(now));
        match result {
            Ok((KeyOutcome::Saved, receipt)) => {
                let verified = same && current.is_ok_and(|now| now.snapshot().is_ok_and(|snapshot| {
                    snapshot.override_key() == kept.as_deref() && receipt.as_ref().is_none_or(|written| written == snapshot)
                }));
                if verified && let Some(receipt) = receipt {
                    self.command_receipt(serial, receipt, reverting);
                }
                self.detail_answer(serial, verified, verified && reverting, cx);
                if !verified && latest {
                    self.say_note(format!("{} · {}", title, Word::SavedSetting.text(lang)).into(), Word::KeysMoved, cx);
                }
            }
            Ok((KeyOutcome::Unchanged, _)) => self.detail_answer(serial, false, false, cx),
            Err(why) => {
                self.detail_answer(serial, false, reverting && current == Ok(&original), cx);
                if latest {
                    let what = if reverting { Word::UndoFailed } else { Word::NotSaved };
                    let why = self.command_failure(&original, kept.as_deref(), why, lang);
                    self.say_problem_of(&title, what, &why, cx);
                }
            }
        }
        self.show_beside(window, cx);
    }

    fn command_failure(&self, original: &CommandKey, kept: Option<&str>, why: KeyError, lang: Lang) -> SharedString {
        if let KeyError::Occupied { plugin, command } = &why {
            let key = kept.or_else(|| original.snapshot().ok()?.default_key()).and_then(same_key);
            let mut holders = self.known.keys.rows().iter().map(CommandKey::row).filter(|row| {
                row.plugin == plugin.as_ref() && row.id == *command && key.is_some() && same_key(&row.key) == key
            });
            let name = match (holders.next(), holders.next()) {
                (Some(row), None) => said(&row.title, lang),
                _ => command.clone().into(),
            };
            return format!("{}{name} · {plugin}", Word::HeldBy.text(lang)).into();
        }
        if why == KeyError::Unavailable && let Err(reason) = self.detail_commands(&original.row().plugin) {
            return reason.shared(lang);
        }
        blocked(why).shared(lang)
    }
}
