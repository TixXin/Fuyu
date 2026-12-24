use std::{mem, sync::Arc};

use app_kit::{
    Lang, Size, Theme,
    empty::{Empty, EmptyKind},
    form::{Form, FormEvent, FormSpec, Value},
    icon::IconSource,
};
use app_shell_ui::{PageEntry, Standing};
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder,
};

use crate::{Deputy, Entry, Hook, Store, Word, deputy, spec};

pub const PAGE: &str = "plugin-settings";
const HEIGHT: f64 = 412.0;

pub fn page_entry(lang: Lang) -> PageEntry {
    PageEntry {
        key: PAGE.into(),
        plugin: SharedString::default(),
        title: Word::PluginSettings.shared(lang),
        icon: IconSource::Name("settings".into()),
        rank: Some(i32::MAX),
        height: Some(HEIGHT),
        standing: Standing::Ready,
    }
}

pub struct SettingsPage {
    store: Arc<dyn Store>,
    entries: Vec<Entry>,
    pub(crate) deputy: Deputy,
    pub(crate) hooks: Vec<Hook>,
    pub(crate) form: Entity<Form>,
    first: Option<String>,
    lang: Lang,
    loaded: bool,
    pub(crate) problem: Option<SharedString>,
    changes: u64,
    queue: Task<()>,
    _heard: Subscription,
}

impl SettingsPage {
    pub fn new(store: Arc<dyn Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let lang = Theme::of(cx).lang;
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let heard = cx.subscribe_in(&form, window, Self::hear);
        let mut page = Self {
            store,
            entries: Vec::new(),
            deputy: Deputy::default(),
            hooks: Vec::new(),
            form,
            first: None,
            lang,
            loaded: false,
            problem: None,
            changes: 0,
            queue: Task::ready(()),
            _heard: heard,
        };
        page.reload(window, cx);
        page
    }

    pub fn open(&mut self, plugin: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.first = plugin.map(str::to_owned);
        self.problem = None;
        self.rebuild(window, cx);
        self.reload(window, cx);
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = mem::replace(&mut self.queue, Task::ready(()));
        let store = Arc::clone(&self.store);
        let asked = self.changes;
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            let (entries, deputy, hooks) = cx
                .background_spawn(async move { (store.read(), store.deputy(), store.hooks()) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.changes != asked {
                    this.reload(window, cx);
                    return;
                }
                this.entries = entries;
                this.deputy = deputy;
                this.hooks = hooks;
                this.loaded = true;
                this.rebuild(window, cx);
            });
        });
    }

    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut made = spec::form(&self.entries, self.first.as_deref(), self.lang);
        if let Some(section) = deputy::section(&self.deputy, &self.hooks, self.lang) {
            let after = usize::from(self.first.is_some()).min(made.sections.len());
            made.sections.insert(after, section);
        }
        self.form
            .update(cx, |form, cx| form.respec(made, window, cx));
        cx.notify();
    }

    fn hear(
        &mut self,
        _: &Entity<Form>,
        event: &FormEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (key, value) = match event {
            FormEvent::Press(key) => {
                if key.as_ref() == deputy::OFF {
                    self.choose(None, window, cx);
                }
                return;
            }
            FormEvent::Change { key, value } => (key, value),
        };
        if key.as_ref() == deputy::KEY {
            if let Value::Text(chosen) = value {
                let chosen = Some(chosen.to_string()).filter(|id| !id.is_empty());
                self.choose(chosen, window, cx);
            }
            return;
        }
        if let Some(agent) = key.strip_prefix(deputy::HOOKS) {
            if let Value::Text(chosen) = value {
                self.take(agent.to_owned(), chosen.to_string(), window, cx);
            }
            return;
        }
        let Some((plugin, name)) = spec::parts(key) else {
            return;
        };
        let (plugin, name) = (plugin.to_owned(), name.to_owned());
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.plugin == plugin) else {
            return;
        };
        let Some(setting) = entry.settings.iter().find(|setting| setting.key == name) else {
            return;
        };
        let Some(value) = spec::stored(setting, value) else {
            return;
        };
        let kept = (!spec::same(&value, &setting.default)).then(|| value.clone());
        entry.values.insert(name.clone(), value);
        self.send(window, cx, move |store| store.write(&plugin, &name, kept));
    }

    fn choose(&mut self, chosen: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.deputy.chosen = chosen.clone();
        self.send(window, cx, move |store| {
            store.choose_deputy(chosen.as_deref())
        });
    }

    fn take(&mut self, agent: String, chosen: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hook) = self.hooks.iter_mut().find(|hook| hook.agent == agent) {
            hook.taker = Some(chosen.clone());
        }
        self.send(window, cx, move |store| store.choose_hooks(&agent, &chosen));
    }

    fn send(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        write: impl FnOnce(&dyn Store) -> Result<(), String> + Send + 'static,
    ) {
        self.changes += 1;
        self.problem = None;
        self.rebuild(window, cx);

        let before = mem::replace(&mut self.queue, Task::ready(()));
        let store = Arc::clone(&self.store);
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            let written = cx
                .background_spawn(async move { write(store.as_ref()) })
                .await;
            if let Err(why) = written {
                let _ = this.update_in(cx, |this, window, cx| {
                    let said = Word::NotSaved.text(this.lang);
                    this.problem = Some(format!("{said}: {why}").into());
                    this.reload(window, cx);
                });
            }
        });
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        if theme.lang != self.lang {
            self.lang = theme.lang;
            cx.defer_in(window, Self::rebuild);
        }
        let empty = self.loaded
            && deputy::section(&self.deputy, &self.hooks, theme.lang).is_none()
            && !self
                .entries
                .iter()
                .any(|entry| entry.settings.iter().any(spec::shown));
        div()
            .id(PAGE)
            .role(Role::Group)
            .aria_label(Word::PluginSettings.shared(theme.lang))
            .w_full()
            .flex()
            .flex_col()
            .gap(theme.space(Size::M))
            .children(self.problem.clone().map(|why| {
                div()
                    .id("problem")
                    .role(Role::Alert)
                    .aria_label(why.clone())
                    .text_color(theme.colors.warn)
                    .child(why)
            }))
            .when(empty, |made| {
                made.child(
                    Empty::new("none", EmptyKind::Nothing, Word::Nothing.shared(theme.lang))
                        .hint(Word::NothingHint.shared(theme.lang)),
                )
            })
            .when(!empty, |made| made.child(self.form.clone()))
    }
}
