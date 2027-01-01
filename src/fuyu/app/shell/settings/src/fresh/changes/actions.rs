mod origin;
mod save_first;

use std::{cell::OnceCell, collections::HashMap, rc::Rc};

use app_kernel::{Kernel, PluginState, Status, supports_runtime};
use app_kit::{
    Lang, button::Button,
    form::{Control, Field, FormSpec},
    input::{EditorFocus, editor_focus},
};
use fuyu_api::{BlockKind, Command, SettingKind, SettingsBlock};
use gpui::{AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window, div};

use origin::{Installations, Origin};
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
    Saving(save_first::Waiting),
    NotRun,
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
    editing: Option<save_first::Editing>,
    requests: HashMap<SharedString, Request>,
    ready: HashMap<SharedString, Entity<Origin>>,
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
        Installations::read(source, kernel)?.available(self)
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
        self.cancel_waits(|_| true);
        self.requests.retain(|key, request| {
            !matches!(request.state, State::Unavailable)
                && Action::declared(facts, key).as_ref() == Some(&request.action)
        });
    }
}

impl FreshSettings {
    pub(super) fn show_actions(&mut self, made: &mut FormSpec, lang: Lang, cx: &mut Context<Self>) {
        self.watch_action_inputs(made, cx);
        let states = OnceCell::new();
        self.check_waits(made, &states, cx);
        let mut previous = std::mem::take(&mut self.actions.ready);
        if pages::plugin_of(&self.at).is_none() { return; }
        let facts = &self.known.facts;
        let unavailable = || spec::text(lang, "暂时不能执行，请重新读取插件设置", "Action unavailable. Reload plugin settings.");
        for row in made.sections.iter_mut().flat_map(|section| &mut section.fields) {
            let Some((plugin, name)) = spec::parts(&row.key) else { continue };
            if name.starts_with("result ") && matches!(row.control, Control::Status { .. }) {
                if pages::plugin_of(&self.at) != Some(plugin) && let Some(card) = facts.card(plugin) {
                    let runtime = Word::runtime(card.runtime).text(lang);
                    row.title = match facts.told_apart(card, lang) {
                        Some(apart) => format!("{} · {runtime} · {apart}", row.title),
                        None => format!("{} · {runtime}", row.title),
                    }.into();
                }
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
                button(row, None, None, block, lang, cx.weak_entity());
                continue;
            };
            let state = self.actions.requests.get(&row.key).filter(|request| request.action == action).map(|request| &request.state);
            match state {
                Some(State::Saving(_)) => row.blocked = spec::text(lang, "等待设置保存", "Waiting for settings to save"),
                Some(State::NotRun) => row.help = save_first::not_run(lang),
                Some(State::Running) => row.blocked = spec::text(lang, "等待插件响应", "Waiting for a response"),
                Some(State::Responded) => row.help = spec::text(lang, "已响应", "Responded"),
                Some(State::Failed) => row.help = spec::text(lang, "未确认成功，请核对后再试", "Couldn’t confirm success. Check before retrying."),
                Some(State::Unavailable) => row.blocked = unavailable(),
                None => {}
            }
            let mut target = None;
            if row.blocked.is_empty() {
                let installed = states.get_or_init(|| {
                    Installations::read(self.source.as_ref(), self.plugin_form.kernel.as_deref()?)
                });
                if entry.values.running && !entry.values.failed
                    && let Some(installed) = installed
                    && let Some((origin, _)) = Origin::capture(self, &row.key, action, installed)
                {
                    let binding = previous.remove(&row.key).filter(|old| old.read(cx) == &origin)
                        .unwrap_or_else(|| cx.new(|_| origin));
                    target = Some(binding.downgrade());
                    self.actions.ready.insert(row.key.clone(), binding);
                } else {
                    row.blocked = unavailable();
                }
            }
            button(row, target, state, block, lang, cx.weak_entity());
        }
    }
}

fn button(
    row: &mut Field, target: Option<WeakEntity<Origin>>, state: Option<&State>, block: &SettingsBlock,
    lang: Lang, view: WeakEntity<FreshSettings>,
) {
    let Control::Run { label, tone, confirm } = row.control.clone() else { return };
    let label = if matches!(state, Some(State::Running)) {
        block.busy_text.as_ref().map(|text| spec::said(text, lang)).unwrap_or_else(|| spec::text(lang, "执行中", "Running"))
    } else { label };
    let title = row.title.clone();
    let name = if matches!(state, Some(State::Saving(_) | State::Running)) {
        format!("{label} · {title} · {}", row.blocked)
    } else {
        format!("{label} · {title}")
    };
    let id = target.as_ref().map_or_else(|| gpui::ElementId::from(format!("run-off-{}", row.key)),
        |origin| ("run", origin.entity_id()).into());
    row.beside = true;
    row.control = Control::Custom(Rc::new(move |_, _| {
        let mut run = Button::new(id.clone(), label.clone()).tone(tone).disabled(target.is_none())
            .name(name.clone());
        if let Some(words) = &confirm {
            run = run.confirm(words.clone()).confirm_name(format!("{words} · {title}"));
        }
        if let Some(origin) = target.clone() {
            let view = view.clone();
            run = run.on_press(move |window, cx| {
                let Some(origin) = origin.upgrade() else { return };
                let view = view.clone();
                window.defer(cx, move |window, cx| {
                    view.try_update(cx, |this, cx| this.run_block(&origin, window, cx));
                });
            });
        }
        let view = view.clone();
        div().w_full().flex().justify_end()
            .capture_any_mouse_down(move |_, window, cx| {
                if editor_focus(window, cx) == EditorFocus::Composing {
                    window.prevent_default();
                    cx.stop_propagation();
                    view.try_update(cx, |this, cx| this.action_incomplete(cx));
                }
            })
            .child(run).into_any_element()
    }));
}

impl FreshSettings {
    fn run_block(&mut self, target: &Entity<Origin>, window: &mut Window, cx: &mut Context<Self>) {
        let origin = target.read(cx);
        let key = &origin.key;
        if self.window != window.window_handle() || self.actions.ready.get(key) != Some(target) {
            return;
        }
        if self.actions.requests.get(key).is_some_and(|request| request.action == origin.action
            && matches!(request.state, State::Running | State::Saving(_))) {
            return;
        }
        if self.save_before_action(target, window, cx) {
            self.dispatch_action(target, window, cx);
        }
    }

    fn dispatch_action(&mut self, target: &Entity<Origin>, window: &mut Window, cx: &mut Context<Self>) {
        let origin = target.read(cx);
        let key = &origin.key;
        let action = &origin.action;
        let Some((serial, true)) = self.action_progress(&action.plugin, cx) else {
            self.action_incomplete(cx);
            self.fill(window, cx);
            return;
        };
        let read = self.reading.get();
        let target = target.clone();
        let action = action.clone();
        self.actions.next += 1;
        let (number, key) = (self.actions.next, key.clone());
        self.actions.requests.insert(key.clone(), Request { action: action.clone(), number, state: State::Running });
        self.fill(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let dispatch = this.try_update_in(cx, |this, window, cx| {
                let request = this.actions.requests.get(&key)?;
                if request.number != number || request.action != action || this.window != window.window_handle()
                    || this.reading.get() != read || this.actions.unchecked(&action.plugin)
                    || this.action_progress(&action.plugin, cx) != Some((serial, true))
                    || window.has_active_prompt() || editor_focus(window, cx) == EditorFocus::Composing {
                    return None;
                }
                let kernel = this.plugin_form.kernel.as_deref()?;
                let states = Installations::read(this.source.as_ref(), kernel)?;
                let expected = target.read(cx).checked(this, &states)?;
                if !this.action_snapshot(&action.plugin)?.matches_state(expected) { return None; }
                Some(kernel.settings_action_for(&action.plugin, expected, &action.block, &action.command))
            }).flatten();
            let sent = dispatch.is_some();
            let ok = match dispatch {
                Some(dispatch) => dispatch.await.is_ok(),
                None => false,
            };
            this.try_update_in(cx, |this, window, cx| {
                let Some(request) = this.actions.requests.get_mut(&key) else { return };
                if request.number != number || request.action != action { return; }
                let active = this.plugin_form.kernel.as_ref()
                    .and_then(|kernel| action.available_now(this.source.as_ref(), kernel));
                request.state = match (sent, active) {
                    (false, _) => State::NotRun,
                    (true, None) => State::Unavailable,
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
