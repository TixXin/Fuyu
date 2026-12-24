use std::{mem, sync::Arc};

use app_kit::{
    Lang, Size, Theme,
    empty::{Empty, EmptyKind},
    form::{Form, FormEvent, FormSpec},
    icon::IconSource,
};
use app_shell_ui::{PageEntry, Standing};
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder,
};

use crate::{
    Entry, Store, Word,
    permit::{self, Press},
    spec,
};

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
    form: Entity<Form>,
    first: Option<String>,
    lang: Lang,
    loaded: bool,
    problem: Option<SharedString>,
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
            let entries = cx.background_spawn(async move { store.read() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.changes != asked {
                    this.reload(window, cx);
                    return;
                }
                this.entries = entries;
                this.loaded = true;
                this.rebuild(window, cx);
            });
        });
    }

    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = spec::form(&self.entries, self.first.as_deref(), self.lang);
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
            FormEvent::Change { key, value } => (key, value),
            FormEvent::Press(key) => return self.press(key, window, cx),
        };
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
        self.changes += 1;
        self.problem = None;
        self.rebuild(window, cx);

        let before = mem::replace(&mut self.queue, Task::ready(()));
        let store = Arc::clone(&self.store);
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            let written = cx
                .background_spawn(async move { store.write(&plugin, &name, kept) })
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

    fn press(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = permit::pressed(key) else {
            return;
        };
        let (plugin, more, less) = match press {
            Press::Allow(plugin) => {
                let Some(entry) = self.entries.iter().find(|entry| entry.plugin == plugin) else {
                    return;
                };
                let asks = entry.asks.clone();
                (plugin, Some(asks), None)
            }
            Press::Forbid(plugin, less) => (plugin, None, Some(less)),
        };
        self.changes += 1;
        self.problem = None;

        let before = mem::replace(&mut self.queue, Task::ready(()));
        let store = Arc::clone(&self.store);
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            let done = cx
                .background_spawn(async move {
                    if let Some(more) = more {
                        store.allow(&plugin, more).await?;
                    }
                    if let Some(less) = less {
                        store.forbid(&plugin, less).await?;
                    }
                    Ok::<(), String>(())
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Err(why) = done {
                    let said = Word::NotSaved.text(this.lang);
                    this.problem = Some(format!("{said}: {why}").into());
                }
                this.reload(window, cx);
            });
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
        let empty = self.loaded && !self.entries.iter().any(spec::has_content);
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
