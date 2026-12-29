use std::{collections::HashMap, rc::Rc};

use app_kernel::{Kernel, PluginRecord, PluginState, Status, supports_runtime};
use app_kit::{
    Lang, button::Button,
    form::{Control, Field, Form, FormAction, FormSpec},
    input::{EditorFocus, editor_focus},
};
use fuyu_api::{BlockKind, Command, SettingKind, SettingsBlock};
use gpui::{Context, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div};

use super::{FreshSettings, Source, Word, pages, spec};
use crate::{Facts, fresh::try_update::TryUpdate, store::ReadOwner};

#[derive(Clone, PartialEq)]
struct Action {
    plugin: String,
    owner: ReadOwner,
    block: SettingsBlock,
    command: Command,
}

enum State {
    Running,
    Responded,
    Failed,
    Unavailable,
}

struct Request {
    action: Action,
    number: u64,
    state: State,
}

#[derive(Default)]
pub(in crate::fresh) struct Actions {
    next: u64,
    requests: HashMap<SharedString, Request>,
    ready: HashMap<SharedString, Action>,
}

fn unique<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

fn available(state: &PluginState) -> bool {
    state.saved_on() && !state.paused && !state.runtime_blocked && !state.update_pending
        && matches!(state.status, Some(Status::Running | Status::Starting | Status::Idle))
}

impl Action {
    fn declared(facts: &Facts, key: &str) -> Option<Self> {
        let (plugin, name) = spec::parts(key)?;
        let id = name.strip_prefix(spec::BLOCK)?;
        let entry = unique(facts.entries.iter().filter(|entry| entry.plugin == plugin))?;
        let card = unique(facts.cards.iter().filter(|card| card.plugin == plugin))?;
        let owner = &entry.values.read_owner;
        let manifest = owner.upgrade()?;
        if manifest.id != plugin || manifest.version != entry.values.version || manifest.version != card.version
            || manifest.runtime != card.runtime || !supports_runtime(card.runtime) {
            return None;
        }
        let block = unique(entry.values.blocks.iter().filter(|block| block.id == id))?;
        if block.kind != BlockKind::Action || block.command.is_empty()
            || unique(manifest.settings_blocks.iter().filter(|block| block.id == id))? != block {
            return None;
        }
        let command = unique(manifest.commands.iter().filter(|command| command.id == block.command))?;
        Some(Self {
            plugin: plugin.to_owned(), owner: owner.clone(), block: block.clone(), command: command.clone(),
        })
    }

    fn available_now(&self, source: &dyn Source, kernel: &Kernel) -> Option<bool> {
        let manifest = self.owner.upgrade()?;
        let PluginRecord::Installed(listed) = source.plugin_states()?.remove(&self.plugin)? else { return None };
        let PluginRecord::Installed(active) = kernel.plugin_states().remove(&self.plugin)? else { return None };
        if listed.same_package(&active) != Some(true) || active.matches_manifest(&manifest) != Some(true)
            || listed.since != active.since {
            return None;
        }
        Some(available(&listed) && available(&active))
    }

    fn watches_value(&self) -> bool {
        self.owner.upgrade().is_some_and(|manifest| manifest.settings.iter().any(|field| {
            field.key == self.block.result_from && !matches!(field.kind, SettingKind::Password | SettingKind::File | SettingKind::Folder)
                && !field.extra.contains_key("secret_id")
        }))
    }
}

impl Actions {
    pub(in crate::fresh) fn reloaded(&mut self, facts: &Facts) {
        self.ready.clear();
        self.requests.retain(|key, request| {
            !matches!(request.state, State::Unavailable)
                && Action::declared(facts, key).as_ref() == Some(&request.action)
        });
    }

    pub(super) fn show(&mut self, made: &mut FormSpec, facts: &Facts, form: &Entity<Form>, lang: Lang) {
        self.ready.clear();
        let unavailable = || spec::text(lang, "暂时不能执行，请重新读取插件设置", "Action unavailable. Reload plugin settings.");
        for row in made.sections.iter_mut().flat_map(|section| &mut section.fields) {
            let Some((plugin, name)) = spec::parts(&row.key) else { continue };
            if name.starts_with("result ") && matches!(row.control, Control::Status { .. }) {
                row.title = spec::text(lang, "当前值", "Current value");
                continue;
            }
            let Some(id) = name.strip_prefix(spec::BLOCK) else { continue };
            if !matches!(row.control, Control::Run { .. }) { continue; }
            let Some(entry) = facts.entries.iter().find(|entry| entry.plugin == plugin) else { continue };
            let Some(block) = entry.values.blocks.iter().find(|block| block.id == id && block.kind == BlockKind::Action) else { continue };
            if entry.values.results.contains_key(id) {
                row.help = block.help.as_ref().map(|help| spec::said(help, lang)).unwrap_or_default();
            }
            let Some(action) = Action::declared(facts, &row.key) else {
                if row.blocked.is_empty() { row.blocked = unavailable(); }
                button(row, form, None, block, lang);
                continue;
            };
            let state = self.requests.get(&row.key).filter(|request| request.action == action).map(|request| &request.state);
            match state {
                Some(State::Running) => row.blocked = spec::text(lang, "等待插件响应", "Waiting for a response"),
                Some(State::Responded) => row.help = spec::text(lang, "已响应", "Responded"),
                Some(State::Failed) => row.help = spec::text(lang, "未确认成功，请核对后再试", "Couldn’t confirm success. Check before retrying."),
                Some(State::Unavailable) => row.blocked = unavailable(),
                None => {}
            }
            if row.blocked.is_empty() && entry.values.running && !entry.values.failed {
                self.ready.insert(row.key.clone(), action);
            }
            button(row, form, state, block, lang);
        }
    }
}

fn button(row: &mut Field, form: &Entity<Form>, state: Option<&State>, block: &SettingsBlock, lang: Lang) {
    let Control::Run { label, tone, confirm } = row.control.clone() else { return };
    let label = if matches!(state, Some(State::Running)) {
        block.busy_text.as_ref().map(|text| spec::said(text, lang)).unwrap_or_else(|| spec::text(lang, "执行中", "Running"))
    } else { label };
    let off = !row.blocked.is_empty();
    let (key, title, form) = (row.key.clone(), row.title.clone(), form.downgrade());
    row.beside = true;
    row.control = Control::Custom(Rc::new(move |_, _| {
        let mut run = Button::new(("run", form.entity_id()), label.clone()).tone(tone).disabled(off)
            .name(format!("{label} · {title}"));
        if let Some(words) = &confirm {
            run = run.confirm(words.clone()).confirm_name(format!("{words} · {title}"));
        }
        let (key, form) = (key.clone(), form.clone());
        div().w_full().flex().justify_end().child(run.on_press(move |_, cx| {
            let _ = form.update(cx, |_, cx| cx.emit(FormAction::Run { key: key.clone() }));
        })).into_any_element()
    }));
}

impl FreshSettings {
    pub(super) fn run_block(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || pages::plugin_of(&self.at).is_none() || self.rows.iter().filter(|row| *row == key).count() != 1 {
            return;
        }
        let Some(action) = self.actions.ready.get(key).cloned() else { return };
        let lang = app_kit::Theme::of(cx).lang;
        let Some(kernel) = self.plugin_form.kernel.clone() else {
            self.say_problem(Word::NotDone, Word::PluginsNotRunning.text(lang), cx);
            return;
        };
        if self.actions.requests.get(key).is_some_and(|request| request.action == action && matches!(request.state, State::Running)) {
            return;
        }
        if Action::declared(&self.known.facts, key).as_ref() != Some(&action) {
            self.fill(window, cx);
            return;
        }
        self.actions.next += 1;
        let (number, key) = (self.actions.next, key.clone());
        self.actions.requests.insert(key.clone(), Request { action: action.clone(), number, state: State::Running });
        self.fill(window, cx);
        let source = self.source.clone();
        cx.spawn_in(window, async move |this, cx| {
            let sent = action.available_now(source.as_ref(), &kernel) == Some(true);
            let ok = sent && kernel.command(&action.plugin, &action.command.id, None).await.is_ok();
            this.try_update_in(cx, |this, window, cx| {
                let Some(request) = this.actions.requests.get_mut(&key) else { return };
                if request.number != number || request.action != action { return; }
                let active = this.plugin_form.kernel.as_ref()
                    .and_then(|kernel| action.available_now(this.source.as_ref(), kernel));
                request.state = match (sent, active) {
                    (false, _) | (_, None) => State::Unavailable,
                    (true, Some(true)) if ok => State::Responded,
                    (true, Some(_)) => State::Failed,
                };
                if !this.rows.contains(&key) { return; }
                if matches!(request.state, State::Responded) && action.watches_value()
                    && editor_focus(window, cx) == EditorFocus::Floor {
                    this.reload(cx);
                }
                this.fill(window, cx);
            });
        }).detach();
    }
}
