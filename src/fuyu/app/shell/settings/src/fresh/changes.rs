use std::{collections::HashMap, sync::Arc};

use app_kernel::{Kernel, supports_runtime};
use app_kit::form::{Form, FormAction, FormEvent, FormSpec, FormTyped, Value};
use fuyu_api::{BlockKind, SettingKind};
use futures::{FutureExt, future::Shared};
use gpui::{App, AppContext, Context, Entity, SharedString, Subscription, Task, Window};

use super::{FreshSettings, SIZES, home, notices, pages};
use crate::{
    Source, Word, option_load::{OptionForm, OptionLoad}, pages as old, spec,
    view_mount::{ViewForm, ViewMount}, writes::Write,
};

pub(super) struct PluginForm {
    mount: ViewMount,
    pub(super) options: OptionLoad,
    pub(super) kernel: Option<Arc<Kernel>>,
    typed: HashMap<SharedString, Value>,
    table_drafts: HashMap<SharedString, serde_json::Value>,
    _run: Subscription,
    _reset: Subscription,
    _listening: Subscription,
}

impl PluginForm {
    pub(super) fn new(
        form: &Entity<Form>, kernel: Option<Arc<Kernel>>, window: &mut Window, cx: &mut Context<FreshSettings>,
    ) -> Self {
        let mount = ViewMount::subscribe(form, window, cx, |this, _| {
            pages::plugin_of(&this.at)?;
            Some(ViewForm::new(&this.form, &this.known.facts.entries, &this.plugin_form.typed)
                .with_tables(&this.plugin_form.table_drafts))
        });
        let options = OptionLoad::subscribe(form, window, cx, |this, _| {
            let plugin = pages::plugin_of(&this.at).filter(|_| this.loaded)?;
            let installed = this.option_problem(plugin).is_none();
            Some(OptionForm::new(&this.form, &mut Arc::make_mut(&mut this.known.facts).entries, plugin)?.installed(installed))
        }, FreshSettings::fill);
        if let Some(kernel) = &kernel {
            options.connect_kernel(Arc::clone(kernel), cx);
        }
        Self {
            mount, options, kernel, typed: HashMap::new(), table_drafts: HashMap::new(),
            _run: cx.subscribe_in(form, window, FreshSettings::run_plugin_action),
            _reset: cx.subscribe_in(form, window, FreshSettings::form_reset),
            _listening: cx.subscribe_in(form, window, FreshSettings::keys_listening),
        }
    }

    pub(super) fn reloaded(&self, cx: &mut Context<FreshSettings>) {
        self.options.reloaded(cx);
    }
}

pub(super) struct Problem {
    pub what: SharedString,
    pub why: SharedString,
    pub is_note: bool,
}

fn in_words(why: &str) -> Option<Word> {
    let why = why.to_lowercase();
    let has = |marks: &[&str]| marks.iter().any(|mark| why.contains(mark));
    if has(&["permission denied", "access is denied", "os error 13", "os error 5)"]) {
        Some(Word::WhyDenied)
    } else if has(&["no space", "os error 28", "os error 112", "disk full"]) {
        Some(Word::WhyFull)
    } else if has(&["timed out", "timeout"]) {
        Some(Word::WhySlow)
    } else if has(&["being used by another", "os error 32"]) {
        Some(Word::WhyInUse)
    } else if has(&["conflict"]) {
        Some(Word::WhyChanged)
    } else {
        None
    }
}

impl FreshSettings {
    pub fn connect_plugins(&mut self, kernel: Arc<Kernel>, cx: &mut Context<Self>) {
        if self.plugin_form.kernel.as_ref().is_some_and(|old| Arc::ptr_eq(old, &kernel)) {
            return;
        }
        self.plugin_form.options.connect_kernel(Arc::clone(&kernel), cx);
        self.plugin_form.kernel = Some(kernel);
        self.reload(cx);
    }

    fn run_plugin_action(&mut self, form: &Entity<Form>, event: &FormAction, window: &mut Window, cx: &mut Context<Self>) {
        let FormAction::Run { key } = event else { return };
        if form != &self.form || !self.rows.contains(key) { return; }
        let Some((plugin, name)) = spec::parts(key) else { return };
        if name == spec::RETRY {
            self.reload(cx);
        } else if let Some(id) = name.strip_prefix(spec::BLOCK) {
            self.run_block(plugin.to_owned(), id.to_owned(), window, cx);
        } else if let Some(command) = self.command_of(plugin, name) {
            self.point_command(plugin, &command, window, cx);
        }
    }

    fn command_of(&self, plugin: &str, name: &str) -> Option<String> {
        let entry = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin)?;
        let field = entry.settings.iter().find(|field| field.key == name && field.kind == SettingKind::Hotkey)?;
        field.details().ok().map(|details| details.command.clone()).filter(|command| !command.is_empty())
    }

    fn run_block(&mut self, plugin: String, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let drawn = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin).is_some_and(|entry| {
            entry.values.blocks.iter().any(|block| block.id == id && matches!(block.kind, BlockKind::View | BlockKind::Preview))
        });
        if drawn {
            self.turn(plugin, true, cx);
            return;
        }
        let lang = app_kit::Theme::of(cx).lang;
        let Some(kernel) = self.plugin_form.kernel.clone() else {
            self.say_problem(Word::NotDone, Word::PluginsNotRunning.text(lang), cx);
            return;
        };
        let runs = self.known.facts.card(&plugin).is_some_and(|card| supports_runtime(card.runtime));
        let Some(entry) = Arc::make_mut(&mut self.known.facts).entries.iter_mut().find(|entry| entry.plugin == plugin) else { return };
        let Some(block) = entry.values.blocks.iter().find(|block| block.id == id && block.kind == BlockKind::Action) else { return };
        if !runs || !entry.values.running || entry.values.busy.contains_key(&id) {
            return;
        }
        let command = block.command.clone();
        let watched = entry.settings.iter()
            .any(|field| field.key == block.result_from && field.kind != SettingKind::Password);
        entry.values.busy.insert(id.clone(), true);
        self.fill(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let done = kernel.command(&plugin, &command, None).await.is_ok();
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(entry) = Arc::make_mut(&mut this.known.facts).entries.iter_mut().find(|entry| entry.plugin == plugin) {
                    entry.values.busy.remove(&id);
                    entry.values.results.insert(id, done);
                }
                if watched {
                    this.reload(cx);
                }
                this.fill(window, cx);
            });
        }).detach();
    }

    pub(super) fn say_problem(&mut self, what: Word, why: &str, cx: &mut Context<Self>) {
        self.say_problem_of("", what, why, cx);
    }

    pub(super) fn say_problem_of(&mut self, name: &str, what: Word, why: &str, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        let what = what.text(lang);
        let cleaned = || {
            let home = std::env::var("HOME").ok().or_else(|| std::env::var("USERPROFILE").ok());
            app_kernel::redacted(why.trim(), home.as_deref()).into()
        };
        self.problem = Some(Problem {
            what: if name.is_empty() { what.into() } else { format!("{name} · {what}").into() },
            why: in_words(why).map_or_else(cleaned, |word| word.shared(lang)),
            is_note: false,
        });
        cx.notify();
    }

    pub(super) fn say_note(&mut self, what: SharedString, why: Word, cx: &mut Context<Self>) {
        self.problem = Some(Problem { what, why: why.shared(app_kit::Theme::of(cx).lang), is_note: true });
        cx.notify();
    }

    pub(super) fn send(&mut self, write: Write, cx: &mut Context<Self>) {
        self.writes.push(write);
        let before = self.writing.clone();
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        self.writing = cx.spawn(async move |this, cx| {
            before.await;
            let written = cx.background_spawn(async move { writes.next(source.as_ref()) }).await;
            let _ = this.update(cx, |this, cx| match written {
                Ok(None) => {}
                Ok(Some(aside)) => this.say_problem(Word::SetAside, &aside.display().to_string(), cx),
                Err(why) => {
                    this.say_problem(Word::NotSaved, &why, cx);
                    this.reload(cx);
                }
            });
        }).shared();
    }

    pub(super) fn save<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&dyn Source) -> T + Send + 'static,
        reply: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (sent, answer) = futures::channel::oneshot::channel();
        self.send(Box::new(move |source| {
            let _ = sent.send(work(source));
            Ok(None)
        }), cx);
        let before = self.writing.clone();
        self.writing = cx.spawn_in(window, async move |this, cx| {
            before.await;
            if let Ok(result) = answer.await {
                let _ = this.update_in(cx, |this, window, cx| reply(this, result, window, cx));
            }
        }).shared();
    }

    pub(super) fn hear(&mut self, form: &Entity<Form>, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if form != &self.form { return; }
        if pages::is_notices(&self.at) {
            self.page_heard(event);
            self.notice_event(event, window, cx);
        } else if pages::plugin_of(&self.at).is_none() {
            self.body_event(event, window, cx);
        } else {
            if let FormEvent::Change { key, .. } = event {
                self.plugin_form.typed.remove(key);
            }
            self.plugin_event(event, window, cx);
        }
    }

    pub(super) fn note_typed(&mut self, form: &Entity<Form>, event: &FormTyped, window: &mut Window, cx: &mut Context<Self>) {
        if form != &self.form { return; }
        if event.key == super::appearance::SECONDS {
            if pages::is_look(&self.at) {
                self.appearance.typed(event, &self.known.look);
            }
            return;
        }
        if home::is_size_field(&event.key) {
            if pages::is_size(&self.at) {
                self.note_size_typed(event);
            }
            return;
        }
        if self.at == old::NETWORK {
            self.note_topic_typed(event);
        } else if pages::plugin_of(&self.at).is_some() {
            let before = self.plugin_edit.has_input(&event.key);
            if !self.table_typed(form, event, cx) {
                match &event.value {
                    Some(value) => self.plugin_form.typed.insert(event.key.clone(), value.clone()),
                    None => self.plugin_form.typed.remove(&event.key),
                };
                self.plugin_typed(event, cx);
            } else {
                self.plugin_form.table_drafts = self.plugin_edit.preview_tables(&self.known.facts.entries);
            }
            if before != self.plugin_edit.has_input(&event.key) && self.options_watch(&event.key) {
                self.fill(window, cx);
            }
        }
    }

    pub(super) fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if pages::is_look(&self.at) {
            self.send_look_typed(window, cx);
        }
        self.send_size_typed(window, cx);
        self.take_topic_typed();
        self.send_plugin_typed(window, cx);
    }

    pub(super) fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.form.entity_id();
        self.bind_plugin_form(window, cx);
        if self.form.entity_id() != previous {
            self.plugin_form.mount.close(cx);
            let kernel = self.plugin_form.kernel.take();
            self.plugin_form = PluginForm::new(&self.form, kernel, window, cx);
            self.resume_option_writes();
        }
        self.check_tables();
        self.show_tables();
        self.plugin_form.table_drafts = self.plugin_edit.preview_tables(&self.known.facts.entries);
        let lang = app_kit::Theme::of(cx).lang;
        let mut made = FormSpec::default();
        if let Some(plugin) = pages::plugin_of(&self.at) {
            made.name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
            let sections = old::by_plugin(&self.known.now(lang)).into_iter().filter(|(id, _)| id == plugin);
            made.sections = sections.map(|(_, section)| section).collect();
            for section in &mut made.sections {
                section.title = SharedString::default();
            }
            self.plugin_fields(&mut made, lang);
            made.search = made.sections.iter()
                .flat_map(|section| &section.fields)
                .filter(|field| !matches!(field.control, app_kit::form::Control::Group { .. }) && !field.key.starts_with(' '))
                .count() > 16;
        } else if pages::is_notices(&self.at) {
            made.name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
            made.sections = notices::on_page(self.notices.sections(&self.known.notices, lang), &self.at, lang);
        } else if let Some(spec) = self.body_spec(&app_kit::Theme::of(cx)) {
            made = spec;
            self.show_worn_colors(&mut made.sections, cx);
        }
        self.rows = made.sections.iter().flat_map(|section| &section.fields).map(|field| field.key.clone()).collect();
        self.bare = made.sections.is_empty();
        self.plugin_form.mount.respec(&self.form, made, &self.known.facts.entries, lang, window, cx);
        self.register_form_resets(window, cx);
        self.show_places(cx);
        self.show_beside(window, cx);
        if pages::plugin_of(&self.at).is_some() {
            self.tend_tables(window, cx);
            self.tend_secrets(window, cx);
        }
    }

    pub fn on_flush(&mut self, report: impl FnOnce(Shared<Task<()>>, &mut App) + 'static) {
        self.on_flush = Some(Box::new(report));
    }

    pub fn drain_close(&mut self, cx: &mut App) -> Shared<Task<()>> {
        self.issues = None;
        let pending = self.stage.take_pending();
        self.drain_with(pending, cx)
    }

    pub(super) fn drain_with(&mut self, pending: Option<home::Pending>, cx: &mut App) -> Shared<Task<()>> {
        let pushed = self.enqueue_rest(cx);
        if let Some(existing) = &self.flushing && !pushed && pending.is_none() {
            return existing.clone();
        }
        let prev = self.flushing.take();
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        let work = cx.background_executor().spawn(async move {
            writes.rest(source.as_ref());
            drop(pending);
        });
        let task = match prev {
            Some(prev) => cx.spawn(async move |_| {
                prev.await;
                work.await;
            }).shared(),
            None => work.shared(),
        };
        self.flushing = Some(task.clone());
        task
    }

    fn enqueue_rest(&mut self, cx: &App) -> bool {
        let before = self.writes.pushed();
        if let Some(write) = self.appearance.rest(&self.known.look) {
            self.writes.push(write);
        }
        if let Some(write) = self.take_size_rest() {
            self.writes.push(write);
        }
        self.finish_plugin_edits();
        if !self.flushed_secrets {
            self.flushed_secrets = true;
            self.finish_secrets(cx);
        }
        if let Some(heading) = self.heading.take() {
            self.sizes.finish_heading(heading.to(), heading.screen().map(str::to_owned));
        }
        if let Some(write) = self.sizes.rest(SIZES, &self.kept) {
            self.writes.push(write);
        }
        self.writes.pushed() != before
    }
}
