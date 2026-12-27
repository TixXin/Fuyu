use std::sync::Arc;

use app_kit::form::{Form, FormEvent, FormSpec, FormTyped};
use futures::FutureExt;
use gpui::{AppContext, Context, Entity, SharedString, Window};

use super::{FreshSettings, SIZES, pages};
use crate::{Source, Word, pages as old, window::writes::Write};

impl FreshSettings {
    pub(super) fn say_problem(&mut self, what: Word, why: &str, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        self.problem = Some(format!("{}: {why}", what.text(lang)).into());
        cx.notify();
    }

    pub(super) fn send(&mut self, write: Write, cx: &mut Context<Self>) {
        self.writes.push(write);
        let before = self.writing.clone();
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        self.writing = cx.spawn(async move |this, cx| {
            before.await;
            let written = cx.background_spawn(async move { writes.next(source.as_ref()) }).await;
            let Err(why) = written else { return };
            let _ = this.update(cx, |this, cx| {
                this.say_problem(Word::NotSaved, &why, cx);
                this.reload(cx);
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
        if self.at == old::NOTICES {
            self.notice_event(event, window, cx);
        } else if pages::plugin_of(&self.at).is_none() {
            self.body_event(event, window, cx);
        } else {
            self.plugin_event(event, window, cx);
        }
    }

    pub(super) fn note_typed(&mut self, form: Entity<Form>, event: &FormTyped, _: &mut Context<Self>) {
        if form != self.form { return; }
        if event.key == super::appearance::SECONDS {
            if self.at == old::LOOK {
                self.appearance.typed(event, &self.known.look);
            }
            return;
        }
        self.plugin_typed(event);
    }

    pub(super) fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == old::LOOK {
            self.send_look_typed(window, cx);
        }
        self.send_plugin_typed(window, cx);
    }

    pub(super) fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bind_plugin_form(window, cx);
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
        } else if self.at == old::NOTICES {
            made.name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
            made.sections = self.notices.sections(&self.known.notices, lang);
        } else if let Some(spec) = self.body_spec(lang) {
            made = spec;
        }
        self.rows = made.sections.iter().flat_map(|section| &section.fields).map(|field| field.key.clone()).collect();
        self.bare = made.sections.is_empty();
        self.form.update(cx, |form, cx| form.respec(made, window, cx));
    }

    pub(super) fn rest(&mut self) -> impl FnOnce() + Send + 'static {
        if let Some(write) = self.appearance.rest(&self.known.look) {
            self.writes.push(write);
        }
        self.finish_plugin_edits();
        let (kept, sizes) = (self.kept.clone(), self.sizes.clone());
        self.writes.push(Box::new(move |_| kept.set(SIZES, &sizes).map(|()| None).map_err(|error| error.to_string())));
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        move || writes.rest(source.as_ref())
    }
}
