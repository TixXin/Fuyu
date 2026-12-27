use std::{mem, sync::Arc};

use app_kit::form::{Form, FormBrowse, FormEvent, FormSpec, FormTyped, Value};
use futures::FutureExt;
use gpui::{AppContext, Context, Entity, PathPromptOptions, SharedString, Window};

use super::{FreshSettings, SIZES, before::Before, pages};
use crate::{Source, Word, pages as old, window::writes::Write};

pub(super) struct Problem {
    pub what: SharedString,
    pub why: SharedString,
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
    pub(super) fn say_problem(&mut self, what: Word, why: &str, cx: &mut Context<Self>) {
        self.say_problem_of("", what, why, cx);
    }

    pub(super) fn say_problem_of(&mut self, name: &str, what: Word, why: &str, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        let what = what.text(lang);
        self.problem = Some(Problem {
            what: if name.is_empty() { what.into() } else { format!("{name} · {what}").into() },
            why: in_words(why).map_or_else(|| why.trim().to_owned().into(), |word| word.shared(lang)),
        });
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

    fn change(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        let sections = old::by_plugin(&self.known.now(lang));
        let field = sections.iter().flat_map(|(_, section)| &section.fields).find(|field| field.key == key);
        let before = field.map(|field| (field.title.clone(), field.control.value())).filter(|(_, now)| now.as_ref() != Some(value));
        let Some(write) = self.written(key, value) else { return };
        self.changes += 1;
        self.problem = None;
        self.send(write, cx);
        self.fill(window, cx);
        self.panels.look_again(&self.known, cx);
        if let Some((title, now)) = before {
            self.remember(key.to_owned().into(), title, now.map(Before::Value), cx);
        }
    }

    pub(super) fn hear(&mut self, _: &Entity<Form>, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == old::NOTICES {
            self.page_heard(event);
            self.notice_event(event, window, cx);
        } else if pages::plugin_of(&self.at).is_none() {
            self.body_event(event, window, cx);
        } else if let FormEvent::Change { key, value } = event {
            self.change(key, value, window, cx);
        }
    }

    pub(super) fn note_typed(&mut self, _: Entity<Form>, event: &FormTyped, _: &mut Context<Self>) {
        if event.key == super::appearance::SECONDS {
            if self.at == old::LOOK {
                self.appearance.typed(event, &self.known.look);
            }
            return;
        }
        match &event.value {
            Some(value) => self.half_typed.insert(event.key.clone(), value.clone()),
            None => self.half_typed.remove(&event.key),
        };
    }

    pub(super) fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == old::LOOK {
            self.send_look_typed(window, cx);
        }
        for (key, value) in mem::take(&mut self.half_typed) {
            self.change(&key, &value, window, cx);
        }
    }

    pub(super) fn browse(&mut self, _: &Entity<Form>, event: &FormBrowse, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: !event.folder,
            directories: event.folder,
            multiple: false,
            prompt: None,
        });
        let key = event.key.clone();
        self.asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.first().map(|path| path.to_string_lossy().into_owned()) else { return };
            let _ = this.update_in(cx, |this, window, cx| this.change(&key, &Value::Text(path.into()), window, cx));
        });
    }

    pub(super) fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        let mut made = FormSpec::default();
        if let Some(plugin) = pages::plugin_of(&self.at) {
            made.name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
            let sections = old::by_plugin(&self.known.now(lang)).into_iter().filter(|(id, _)| id == plugin);
            made.sections = sections.map(|(_, section)| section).collect();
            for section in &mut made.sections {
                section.title = SharedString::default();
            }
        } else if self.at == old::NOTICES {
            made.name = pages::title(&self.at, &self.known.facts.cards, lang, &self.panels.layout);
            made.sections = self.notices.sections(&self.known.notices, lang);
        } else if let Some(spec) = self.body_spec(lang) {
            made = spec;
        }
        self.rows = made.sections.iter().flat_map(|section| &section.fields).map(|field| field.key.clone()).collect();
        self.bare = made.sections.is_empty();
        self.show_form(made, window, cx);
        self.show_places(cx);
        self.show_beside(window, cx);
    }

    pub(super) fn rest(&mut self) -> impl FnOnce() + Send + 'static {
        if let Some(write) = self.appearance.rest(&self.known.look) {
            self.writes.push(write);
        }
        for (key, value) in mem::take(&mut self.half_typed) {
            if let Some(write) = self.written(&key, &value) {
                self.writes.push(write);
            }
        }
        let (kept, sizes) = (self.kept.clone(), self.sizes.clone());
        self.writes.push(Box::new(move |_| kept.set(SIZES, &sizes).map(|()| None).map_err(|error| error.to_string())));
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        move || writes.rest(source.as_ref())
    }
}
