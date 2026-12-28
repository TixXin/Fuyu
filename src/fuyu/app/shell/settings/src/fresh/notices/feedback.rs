use std::{rc::Rc, sync::Arc};

use app_kit::{
    Lang, Size, Theme, Tone, button::Button,
    form::{Control, Field, Section},
    text::Text,
};
use gpui::{AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};

use super::{Attempt, FreshSettings, NOTICES, NoticeSave, NoticeSaveError, Page, RESOLVE,
    Snapshot, Word, editor, reload_section, sections};
use crate::fresh::undo::UndoOf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Keep,
    Apply,
    Retry,
    Undo,
}

impl Attempt {
    fn problem(&self, snapshot: &Snapshot) -> Option<Word> {
        let Some(Err(reason)) = self.result else { return None };
        if let Err(reason) = snapshot.check(&self.change) {
            return Some(reason);
        }
        if reason == NoticeSaveError::InvalidData {
            return Some(Word::NoticeInvalid);
        }
        if self.change.target.matches(&snapshot.values) {
            return Some(Word::NoticeUnchanged);
        }
        if self.change.undo && self.conflict(snapshot) {
            return Some(Word::NoticeUndoChanged);
        }
        None
    }

    fn conflict(&self, snapshot: &Snapshot) -> bool {
        self.result == Some(Err(NoticeSaveError::Conflict)) || !self.change.original().matches(&snapshot.values)
    }

    fn decision(&self, snapshot: &Snapshot) -> (Word, Option<Action>) {
        if let Some(problem) = self.problem(snapshot) {
            return (problem, None);
        }
        if self.conflict(snapshot) {
            let word = if self.confirmed { Word::NoticeDifferent } else { Word::NoticeCompare };
            return (word, Some(Action::Apply));
        }
        let word = match self.result {
            Some(Err(NoticeSaveError::Unavailable)) => Word::NoticeUnavailable,
            _ if self.change.undo => Word::UndoFailed,
            _ => Word::NotSaved,
        };
        (word, Some(Action::Retry))
    }

    fn message(&self, snapshot: &Snapshot, lang: Lang) -> SharedString {
        let target = &self.change.target;
        let wanted = Word::NoticeWanted.text(lang).replace("{}", &target.label(lang));
        if snapshot.check(&self.change).is_err() {
            return wanted.into();
        }
        let now = target.current(&snapshot.values);
        let current = Word::NoticeCurrent.text(lang).replace("{}", &now.label(lang));
        format!("{current} · {wanted}").into()
    }

    fn status(&self, lang: Lang) -> SharedString {
        let title = self.change.target.title(lang);
        let word = match self.result {
            None => Word::SavingSetting,
            Some(Err(_)) => return format!("{} · {title}", Word::NotSaved.text(lang)).into(),
            Some(Ok(NoticeSave::Unchanged)) => Word::NoticeUnchanged,
            Some(Ok(NoticeSave::Saved)) if self.change.undo => Word::UndoneSetting,
            Some(Ok(NoticeSave::Saved)) => Word::SavedSetting,
        };
        format!("{title} · {}", word.text(lang)).into()
    }
}

impl Page {
    pub(super) fn choices(&self, key: &str, attempt: &Attempt, snapshot: &Snapshot) -> (Word, Option<Action>) {
        let decision = attempt.decision(snapshot);
        if attempt.change.undo && decision.1 == Some(Action::Retry)
            && self.undo.as_ref().is_none_or(|(saved, _)| saved != key)
        {
            return (Word::NoticeUndoChanged, None);
        }
        decision
    }

    pub(in crate::fresh) fn sections(&self, snapshot: &Snapshot, lang: Lang) -> Vec<Section> {
        let mut groups = if let Some(problem) = snapshot.problem() {
            vec![reload_section(problem, self.reading, lang)]
        } else {
            sections(snapshot, lang)
        };
        let mut detached = self.attempts.iter().collect::<std::collections::BTreeMap<_, _>>();
        for group in &mut groups {
            for mut field in std::mem::take(&mut group.fields) {
                let key = field.key.clone();
                let attempt = detached.remove(&key);
                let expanded = self.focus.issue(&key).is_some_and(|issue| issue.expanded);
                if let Some(attempt) = attempt {
                    match attempt.result {
                        None => field.blocked = Word::SavingSetting.shared(lang),
                        Some(Err(_)) => {
                            let title = if expanded {
                                self.choices(&key, attempt, snapshot).0
                            } else {
                                Word::NotSaved
                            };
                            field.blocked = title.shared(lang);
                        }
                        Some(Ok(_)) => {}
                    }
                }
                editor::bind(&mut field, snapshot);
                group.fields.push(field);
                if let Some(attempt) = attempt && matches!(attempt.result, Some(Err(_))) && expanded {
                    group.fields.push(self.decision(key, attempt, snapshot, lang, false));
                }
            }
        }
        for (key, attempt) in detached {
            if matches!(attempt.result, Some(Err(_))) {
                let field = self.decision(key.clone(), attempt, snapshot, lang, true);
                groups.push(Section { fields: vec![field], ..Section::default() });
            }
        }
        groups
    }

    fn decision(
        &self, key: SharedString, attempt: &Attempt, snapshot: &Snapshot, lang: Lang, detached: bool,
    ) -> Field {
        let (reason, next) = self.choices(&key, attempt, snapshot);
        let title = attempt.change.target.title(lang);
        let message = attempt.message(snapshot, lang);
        let keep = if next.is_some() { Word::NoticeKeepCurrent } else { Word::NoticeDrop };
        let keep = self.action(&key, Action::Keep, keep, &message, lang);
        let apply = next.map(|action| {
            let word = match action {
                Action::Apply => Word::NoticeApplyMine,
                _ if attempt.change.undo => Word::RetryUndo,
                _ => Word::RetrySetting,
            };
            self.action(&key, action, word, &message, lang)
        });
        let cancel = self.handler(&key, Action::Keep);
        let anchor = self.focus.anchor(&key);
        let name = format!("{title} · {message}");
        let control = Control::Custom(Rc::new(move |_, cx| {
            div()
                .id("notice-actions")
                .when_some(anchor.as_ref(), |row, anchor| anchor(row))
                .role(Role::Group)
                .aria_label(name.clone())
                .w_full().flex().flex_wrap().gap(Theme::of(cx).space(Size::S))
                .child(keep())
                .children(apply.as_ref().map(|button| button()))
                .on_key_down(app_kit::on_escape_after_confirmation(cx, Rc::clone(&cancel)))
                .on_key_down(|event, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "left" | "up" => window.focus_prev(cx),
                        "right" | "down" => window.focus_next(cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                })
                .into_any_element()
        }));
        let title = if detached { format!("{title} · {}", reason.text(lang)).into() } else { title };
        Field::new(format!("{RESOLVE}{key}"), title, control).help(message)
    }

    fn action(
        &self, key: &SharedString, action: Action, word: Word, message: &str, lang: Lang,
    ) -> impl Fn() -> Button + use<> {
        let handler = self.handler(key, action);
        let revision = self.focus.issue(key).map_or(self.revision, |issue| issue.revision);
        let id = SharedString::from(format!("{key}/{revision}-{action:?}"));
        let title = self.attempts[key].change.target.title(lang);
        let confirm = format!("{} · {title} · {message}", Word::NoticeConfirm.text(lang));
        let disabled = self.reading;
        move || {
            let handler = Rc::clone(&handler);
            let button = Button::new(id.clone(), word.shared(lang))
                .name(format!("{} · {title}", word.text(lang)))
                .without_tooltip()
                .size(Size::S)
                .disabled(disabled)
                .on_press(move |window, cx| handler(window, cx));
            match action {
                Action::Apply => button.tone(Tone::Warn).confirm(Word::NoticeConfirm.shared(lang))
                    .confirm_name(confirm.clone()),
                Action::Retry => button.tone(Tone::Accent),
                _ => button,
            }
        }
    }

    fn handler(&self, key: &SharedString, action: Action) -> app_kit::Press {
        let revision = self.revision;
        let key = key.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            let Some(view) = window.root::<FreshSettings>().flatten() else { return };
            view.update(cx, |this, cx| {
                if this.notices.revision == revision {
                    this.decide_notice(&key, action, window, cx);
                }
            });
        })
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn notices_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let page = &self.notices;
        let lang = theme.lang;
        let issue = page.focus.next_issue();
        let saved = page.attempts.values().find(|attempt| matches!(attempt.result, Some(Ok(_))));
        let pending = page.attempts.values().find(|attempt| attempt.result.is_none());
        let attempt = issue.and_then(|(key, _)| page.attempts.get(key)).or(pending).or(saved)?;
        let message = attempt.status(lang);
        let also_saved = saved.filter(|_| issue.is_some() && pending.is_none()).map(|saved| saved.status(lang));
        let review = issue.map(|(key, count)| {
            let title = attempt.change.target.title(lang);
            let label = if count == 1 {
                Word::ReviewIssue.text(lang).to_owned()
            } else {
                Word::ReviewIssues.text(lang).replace("{}", &count.to_string())
            };
            let revision = page.revision;
            let key = key.clone();
            let view = cx.weak_entity();
            Button::new("review-notice", label.clone())
                .name(format!("{label} · {title}")).size(Size::S).tone(Tone::Warn)
                .disabled(page.reading)
                .on_press(move |window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if this.notices.revision == revision {
                            this.locate_notice(&key, window, cx);
                        }
                    });
                })
        });
        let next = page.undo.as_ref().filter(|_| pending.is_none() && saved.is_some());
        let undo = next.map(|(key, change)| {
            let label = if saved.is_some_and(|attempt| attempt.change.undo) { Word::UndoMore } else { Word::UndoSetting };
            let handler = page.handler(key, Action::Undo);
            let name = format!("{} · {} · {}", label.text(lang), change.target.title(lang), change.target.label(lang));
            Button::undo("undo-notice", label.shared(lang), self.undo_keys(UndoOf::Page, cx)).name(name).disabled(page.reading)
                .on_press(move |window, cx| handler(window, cx))
        });
        let tone = if issue.is_some() { Tone::Warn } else { Tone::Dim };
        let spoken = also_saved.as_ref().map_or_else(|| message.clone(), |saved| format!("{message} · {saved}").into());
        let lines = if also_saved.is_some() { 1 } else { 2 };
        let summary = div().flex_1().min_w_0().flex().flex_col()
            .child(Text::plain("result", message).size(Size::S).paint(tone).lines(lines))
            .children(also_saved.map(|saved| Text::plain("saved", saved).size(Size::S).paint(Tone::Dim).lines(1)));
        Some(div().id("notice-feedback").role(Role::Status).aria_label(spoken)
            .w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::S))
            .child(page.focus.listen())
            .child(summary)
            .children(review)
            .children(undo)
            .into_any_element())
    }

    pub(super) fn decide_notice(&mut self, key: &SharedString, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != NOTICES || self.notices.reading {
            return;
        }
        if action == Action::Undo {
            if !self.notices.pending() && let Some((saved, change)) = &self.notices.undo && saved == key {
                let change = change.clone();
                self.undid(UndoOf::Page);
                self.save_notice(key.clone(), change, false, window, cx);
            }
            return;
        }
        let Some(attempt) = self.notices.attempts.get(key) else { return };
        if !matches!(attempt.result, Some(Err(_))) {
            return;
        }
        if action == Action::Keep {
            self.notices.revision += 1;
            self.notices.attempts.remove(key);
            self.notices.focus.forget(key);
            self.fill(window, cx);
            return;
        }
        let snapshot = &self.known.notices;
        if self.notices.choices(key, attempt, snapshot).1 != Some(action)
            || attempt.change.undo && self.notices.pending()
        {
            return;
        }
        let mut change = attempt.change.clone();
        if action == Action::Apply {
            let Some(current) = &snapshot.raw else { return };
            change.from = Arc::clone(current);
        }
        self.save_notice(key.clone(), change, action == Action::Apply, window, cx);
    }
}
