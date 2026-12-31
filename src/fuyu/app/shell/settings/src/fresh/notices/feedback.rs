use std::{rc::Rc, sync::Arc};

use app_kit::{
    Lang, Size, Theme, Tone, button::Button, measuring,
    form::{Control, Field, Section},
    text::Text,
};
use app_shell_core::arbiter::notices::Mode;
use fuyu_api::PluginRuntime;
use gpui::{AnyElement, App, AvailableSpace, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, size};

use super::{Attempt, Change, FreshSettings, Issue, MODE, NoticeReceipt, NoticeSaveError, NoticeSeconds,
    NoticeSourceState, NoticeValue, Page, RELOAD, RESOLVE, SECONDS, Setting, Snapshot, Word, editor, pages, reload_section, sections};
use crate::fresh::undo::UndoOf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Keep,
    Apply,
    Retry,
    Reload,
    Undo,
}

impl Change {
    pub(super) fn runtime(&self) -> Option<Word> {
        let Setting::Source((plugin, id), _) = &self.target else { return None };
        let NoticeSourceState::Ready(runtime) = self.from.source_state(plugin, id) else { return None };
        Some(match runtime {
            PluginRuntime::Rust => Word::RustPlugin,
            PluginRuntime::Node => Word::NodePlugin,
        })
    }

    fn title(&self, snapshot: &Snapshot, lang: Lang) -> SharedString {
        let title = self.target.title(snapshot, &self.from, lang);
        if let Some(kind) = self.runtime() {
            return format!("{title} · {}", kind.text(lang)).into();
        }
        title
    }
}

impl Attempt {
    fn decision(&self, snapshot: &Snapshot) -> (Word, Option<Action>) {
        let Some(Err(issue)) = self.result else { return (Word::NoticeUnchanged, None) };
        if matches!(issue, Issue::Reported(NoticeReceipt::Unknown(_))) && snapshot.problem().is_none() {
            return (Word::NoticeReloadFirst, Some(Action::Reload));
        }
        if let Err(problem) = snapshot.check(&self.change) {
            return (problem, None);
        }
        if matches!(issue, Issue::Reported(NoticeReceipt::Written(_))) {
            return (Word::NoticeAfterWrite, None);
        }
        if snapshot.matches(&self.change.target) {
            return (Word::NoticeUnchanged, None);
        }
        let conflict = match issue {
            Issue::SelectionChanged | Issue::Reported(NoticeReceipt::Rejected(NoticeSaveError::Conflict)) => true,
            Issue::Blocked(reason) => return (reason, None),
            Issue::Reported(NoticeReceipt::Rejected(NoticeSaveError::InvalidData)) => return (Word::NoticeInvalid, None),
            Issue::Reported(NoticeReceipt::Rejected(_)) => !self.can_retry(snapshot),
            Issue::Reviewed(_) if !self.change.undo => return (Word::NoticeCheckedAgain, Some(Action::Apply)),
            Issue::Reviewed(_) => return (Word::NoticeUndoChanged, None),
            Issue::Reported(_) => return (Word::ChangedOutside, None),
        };
        if conflict {
            if self.change.undo {
                return (Word::NoticeUndoChanged, None);
            }
            let word = if self.confirmed { Word::NoticeDifferent } else { Word::NoticeCompare };
            return (word, Some(Action::Apply));
        }
        let word = if self.change.undo { Word::UndoFailed } else { Word::NoticeUnavailable };
        (word, Some(Action::Retry))
    }

    fn receipt(&self) -> Option<NoticeReceipt> {
        match self.result? {
            Ok(receipt) | Err(Issue::Reported(receipt) | Issue::Reviewed(receipt)) => Some(receipt),
            Err(Issue::Blocked(_) | Issue::SelectionChanged) => None,
        }
    }

    fn headline(&self, lang: Lang) -> SharedString {
        let word = match self.receipt() {
            None if self.result.is_none() => Word::SavingSetting,
            None | Some(NoticeReceipt::Rejected(_)) => Word::NoticeNotWritten,
            Some(NoticeReceipt::Unknown(_)) => Word::NoticeUnknown,
            Some(NoticeReceipt::Unchanged) => Word::NoticeAlreadySet,
            Some(NoticeReceipt::Written(_)) if self.change.undo => {
                if self.result == Some(Ok(NoticeReceipt::Written(Ok(())))) {
                    Word::NoticeRestored
                } else {
                    Word::NoticeUnverified
                }
            }
            Some(NoticeReceipt::Written(_)) if matches!(self.change.target, Setting::Seconds(_)) => Word::NoticeWritten,
            Some(NoticeReceipt::Written(_)) => Word::NoticeWrittenChoice,
        };
        word.text(lang).replace("{}", &self.change.target.label(lang)).into()
    }

    fn message(&self, snapshot: &Snapshot, lang: Lang, standalone: bool) -> SharedString {
        let target = &self.change.target;
        let mut parts = Vec::new();
        if standalone {
            parts.push(self.headline(lang).to_string());
        }
        let includes_target = matches!(self.receipt(), Some(NoticeReceipt::Written(_) | NoticeReceipt::Unchanged))
            && !(self.change.undo && matches!(self.result, Some(Err(_))));
        if let Setting::Seconds(wanted) = target {
            let seconds = snapshot.seconds();
            match seconds {
                NoticeSeconds::Stored(n) if includes_target && n == *wanted => {}
                NoticeSeconds::Stored(n) | NoticeSeconds::Defaulted(n) => {
                    let word = if matches!(seconds, NoticeSeconds::Defaulted(_)) { Word::NoticeDefaultNow } else { Word::NoticeNow };
                    parts.push(word.text(lang).replace("{}", &Setting::Seconds(n).label(lang)));
                }
                NoticeSeconds::Invalid => parts.push(Word::NoticeSecondsInvalid.text(lang).into()),
                NoticeSeconds::Unreadable => parts.push(Word::NoticeSecondsUnread.text(lang).into()),
            }
            if let Some(NoticeValue::Stored(mode) | NoticeValue::Defaulted(mode)) = snapshot.raw.as_ref().map(|s| s.mode())
                && mode != Mode::Panel
            {
                let style = if matches!(self.receipt(), Some(NoticeReceipt::Written(_))) {
                    Word::NoticeStyleLater
                } else {
                    Word::NoticeStyleNow
                };
                parts.push(style.text(lang).replace("{}", &Setting::Mode(mode).label(lang)));
            }
        } else if let Err(reason) = snapshot.check(&self.change) {
            parts.push(reason.text(lang).into());
        } else if !includes_target || !target.matches(&snapshot.values) {
            let now = target.current(&snapshot.values);
            parts.push(Word::NoticeCurrent.text(lang).replace("{}", &now.label(lang)));
        }
        if !includes_target && !matches!(self.receipt(), Some(NoticeReceipt::Unknown(_))) {
            parts.push(Word::NoticeWanted.text(lang).replace("{}", &target.label(lang)));
        }
        if standalone {
            if matches!(self.result, Some(Err(Issue::Reported(NoticeReceipt::Unknown(_))))) {
                parts.push(Word::NoticeReloadFirst.text(lang).into());
            } else if parts.len() == 1 && matches!(self.result, Some(Err(Issue::Reported(NoticeReceipt::Written(_))))) {
                parts.push(Word::NoticeAfterWrite.text(lang).into());
            }
        }
        parts.join(match lang { Lang::Zh => "。", Lang::En => ". " }).into()
    }

    fn status(&self, snapshot: &Snapshot, lang: Lang) -> SharedString {
        if self.result == Some(Ok(NoticeReceipt::Written(Ok(())))) {
            let outcome = match self.change.target {
                Setting::Paused(true) => Some((Word::NoticeAlerts, Word::NoticeSuspended)),
                Setting::Paused(false) => Some((Word::NoticeAlerts, Word::NoticeResumed)),
                Setting::Bell(true) => Some((Word::NoticeIslandBell, Word::NoticeOn)),
                Setting::Bell(false) => Some((Word::NoticeIslandBell, Word::NoticeOff)),
                Setting::Waits(on) => Some((Word::NoticeWaits, if on { Word::NoticeOn } else { Word::NoticeOff })),
                Setting::Missed(on) => Some((Word::NoticeMissed, if on { Word::NoticeOn } else { Word::NoticeOff })),
                Setting::Merges(on) => Some((Word::NoticeMerges, if on { Word::NoticeOn } else { Word::NoticeOff })),
                Setting::Brief(on) => Some((Word::NoticeBrief, if on { Word::NoticeOn } else { Word::NoticeOff })),
                Setting::Edge(on) => Some((Word::NoticeEdge, if on { Word::NoticeOn } else { Word::NoticeOff })),
                Setting::Tide(on) => Some((Word::NoticeTide, if on { Word::NoticeOn } else { Word::NoticeOff })),
                _ => None,
            };
            if let Some((item, state)) = outcome {
                let result = format!("{} · {}", item.text(lang), state.text(lang));
                return if self.change.undo {
                    format!("{} · {result}", Word::UndoneSetting.text(lang)).into()
                } else {
                    result.into()
                };
            }
        }
        let seconds = matches!(self.change.target, Setting::Seconds(_));
        if matches!(self.result, Some(Err(_))) || seconds && matches!(snapshot.seconds(), NoticeSeconds::Defaulted(_))
            && self.result == Some(Ok(NoticeReceipt::Unchanged))
        {
            let message = self.message(snapshot, lang, true);
            if seconds {
                return message;
            }
            return format!("{} · {message}", self.change.decision_title(snapshot, lang)).into();
        }
        let title = self.change.title(snapshot, lang);
        format!("{title} · {}", self.headline(lang)).into()
    }
}

fn apply_width(lang: Lang, window: &mut Window, cx: &mut App) -> Pixels {
    measuring(window, cx, |window, cx| {
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let mut width = |label: Word| {
            let button = Button::new("notice-measure", label.shared(lang)).size(Size::S);
            div().flex().child(button).into_any_element().layout_as_root(room, window, cx).width
        };
        width(Word::NoticeApplyMine).max(width(Word::NoticeConfirm)).ceil()
    })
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
        let mut detached = self.attempts.iter().map(|(key, attempt)| (key.clone(), attempt))
            .collect::<std::collections::BTreeMap<_, _>>();
        for group in &mut groups {
            for mut field in std::mem::take(&mut group.fields) {
                let key = field.key.clone();
                if key == RELOAD && self.reading {
                    field.blocked = Word::ReadingSetting.shared(lang);
                }
                let attempt = detached.remove(&key);
                let expanded = self.focus.issue(&key).is_some_and(|issue| issue.expanded);
                if let Some(attempt) = attempt {
                    match attempt.result {
                        None => field.blocked = Word::SavingSetting.shared(lang),
                        Some(Err(_)) => {
                            if matches!(attempt.change.target, Setting::Source(..) | Setting::Form(..)) && snapshot.check(&attempt.change).is_err() {
                                group.fields.push(self.decision(key, attempt, snapshot, lang, true));
                                continue;
                            }
                            field.blocked = if expanded || matches!(attempt.receipt(), Some(NoticeReceipt::Unknown(_))) {
                                self.choices(&key, attempt, snapshot).0.shared(lang)
                            } else {
                                attempt.headline(lang)
                            };
                        }
                        Some(Ok(_)) => {}
                    }
                }
                editor::bind(&mut field, snapshot, self.revision, lang);
                group.fields.push(field);
                if key == MODE && (snapshot.values.mode != Mode::Panel || snapshot.seconds() == NoticeSeconds::Invalid)
                    && let Some(seconds) = detached.remove(SECONDS)
                    && matches!(seconds.result, Some(Err(_)))
                {
                    group.fields.push(self.decision(SECONDS.into(), seconds, snapshot, lang, true));
                }
                if let Some(attempt) = attempt && matches!(attempt.result, Some(Err(_))) && expanded {
                    group.fields.push(self.decision(key, attempt, snapshot, lang, false));
                }
            }
        }
        for (key, attempt) in detached {
            if matches!(attempt.result, Some(Err(_))) {
                let field = self.decision(key, attempt, snapshot, lang, true);
                groups.push(Section { fields: vec![field], ..Section::default() });
            }
        }
        groups
    }

    fn decision(
        &self, key: SharedString, attempt: &Attempt, snapshot: &Snapshot, lang: Lang, detached: bool,
    ) -> Field {
        let (reason, next) = self.choices(&key, attempt, snapshot);
        let title = attempt.change.decision_title(snapshot, lang);
        let message = attempt.message(snapshot, lang, true);
        let target = &attempt.change.target;
        let (keep, choice) = match next {
            Some(Action::Apply | Action::Retry) => (Word::NoticeKeepCurrent, target.current(&snapshot.values).label(lang)),
            _ if matches!(attempt.receipt(), None | Some(NoticeReceipt::Rejected(_))) => {
                (Word::Close, format!("{} · {}", Word::NoticeDrop.text(lang), target.label(lang)).into())
            }
            _ => (Word::Close, message.clone()),
        };
        let keep = self.action(&key, Action::Keep, keep, &title, &choice, lang);
        let apply = next.map(|action| {
            let word = match action {
                Action::Apply => Word::NoticeApplyMine,
                Action::Reload => Word::ReadAgain,
                _ if attempt.change.undo => Word::RetryUndo,
                _ => Word::RetrySetting,
            };
            self.action(&key, action, word, &title, &message, lang)
        });
        let cancel = self.handler(&key, Action::Keep);
        let anchor = self.focus.anchor(&key);
        let name = format!("{title} · {message}");
        let control = Control::Custom(Rc::new(move |window, cx| {
            let narrow = next == Some(Action::Apply)
                && window.viewport_size().width <= app_kit::unit(crate::fresh::LEAST.0).to_pixels(window.rem_size());
            let choice = apply.as_ref().map(|button| {
                if next == Some(Action::Apply) {
                    div().flex_none().w(apply_width(lang, window, cx)).max_w_full()
                        .child(button(window).wide(true)).into_any_element()
                } else {
                    button(window).into_any_element()
                }
            });
            div()
                .id("notice-actions")
                .when_some(anchor.as_ref(), |row, anchor| anchor(row))
                .role(Role::Group)
                .aria_label(name.clone())
                .w_full().flex().gap(Theme::of(cx).space(Size::S))
                .map(|row| if narrow { row.flex_col().items_start() } else { row.flex_wrap() })
                .child(keep(window))
                .children(choice)
                .capture_key_down(|event, window, cx| {
                    if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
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
        let (title, help) = if !detached {
            let headline = attempt.headline(lang);
            let title = match attempt.change.runtime() {
                Some(kind) => format!("{} · {headline}", kind.text(lang)).into(),
                None => headline,
            };
            (title, attempt.message(snapshot, lang, false))
        } else if reason == Word::NoticeDurationFirst
            && matches!(attempt.receipt(), None | Some(NoticeReceipt::Rejected(_)))
            && !snapshot.matches(&attempt.change.target)
        {
            let title = format!("{} · {}", attempt.headline(lang), reason.text(lang));
            (title.into(), attempt.message(snapshot, lang, false))
        } else {
            (title, message)
        };
        Field::new(format!("{RESOLVE}{key}"), title, control).help(help)
    }

    fn action(
        &self, key: &SharedString, action: Action, word: Word, title: &str, details: &SharedString, lang: Lang,
    ) -> impl Fn(&Window) -> Button + use<> {
        let handler = self.handler(key, action);
        let id = self.action_id(key, action);
        let id = if word == Word::Close { format!("{id}/close").into() } else { id };
        let choice = match action {
            Action::Apply | Action::Retry => self.attempts[key].change.target.label(lang),
            _ => details.clone(),
        };
        let name = SharedString::from(format!("{} · {title} · {choice}", word.text(lang)));
        let confirm = (action == Action::Apply).then(|| {
            SharedString::from(format!("{} · {title} · {details}", Word::NoticeConfirm.text(lang)))
        });
        let revision = self.revision;
        let key = key.clone();
        let disabled = self.reading;
        move |window| {
            let owner = window.window_handle();
            let handler = Rc::clone(&handler);
            let button = Button::new(id.clone(), word.shared(lang))
                .name(name.clone())
                .without_tooltip()
                .size(Size::S)
                .disabled(disabled)
                .on_press(move |window, cx| {
                    if window.window_handle() == owner {
                        handler(window, cx);
                    }
                });
            if let Some(confirm) = &confirm {
                let key = key.clone();
                button.tone(Tone::Warn).confirm(Word::NoticeConfirm.shared(lang))
                    .confirm_name(confirm.clone())
                    .on_confirm_escape(move |event, window, cx| {
                        if window.window_handle() == owner && let Some(view) = window.root::<FreshSettings>().flatten() {
                            view.update(cx, |this, cx| this.cancelled_notice(&key, revision, event, window, cx));
                        }
                    })
            } else if matches!(action, Action::Retry | Action::Reload) {
                button.tone(Tone::Accent)
            } else {
                button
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
        let saved = page.feedback.as_ref().and_then(|key| page.attempts.get(key))
            .filter(|attempt| matches!(attempt.result, Some(Ok(_))));
        let pending = page.saving.iter().max_by_key(|(_, order)| **order)
            .and_then(|(key, _)| page.attempts.get(key));
        let attempt = issue.and_then(|(key, _)| page.attempts.get(key)).or(pending).or(saved);
        let snapshot = &self.known.notices;
        let message = match attempt {
            Some(attempt) => attempt.status(snapshot, lang),
            None => page.undo.as_ref()?.1.title(snapshot, lang),
        };
        let also_saved = saved.filter(|_| issue.is_some() && pending.is_none()).map(|saved| saved.status(snapshot, lang));
        let review = issue.map(|(key, count)| {
            let attempt = &page.attempts[key];
            let title = attempt.change.decision_title(snapshot, lang);
            let label = if count == 1 && page.choices(key, attempt, snapshot).1.is_none() {
                Word::PluginDetails.text(lang).to_owned()
            } else if count == 1 {
                Word::ReviewIssue.text(lang).to_owned()
            } else {
                Word::ReviewIssues.text(lang).replace("{}", &count.to_string())
            };
            let revision = page.revision;
            let key = key.clone();
            let view = cx.weak_entity();
            let target = page.focus.issue(&key).map_or(revision, |issue| issue.revision);
            Button::new(SharedString::from(format!("review-notice/{key}/{target}")), label.clone())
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
        let next = page.undo.as_ref().filter(|(key, _)| pending.is_none() && page.focus.issue(key).is_none());
        let mut hint = None;
        let undo = next.map(|(key, change)| {
            let label = match saved {
                Some(attempt) if attempt.result == Some(Ok(NoticeReceipt::Written(Ok(())))) => {
                    if attempt.change.undo { Word::UndoMore } else { Word::UndoSetting }
                }
                _ => Word::UndoLastSave,
            };
            let handler = page.handler(key, Action::Undo);
            let name = match change.target {
                Setting::Paused(true) => format!("{} · {}", label.text(lang), Word::NoticePause.text(lang)),
                Setting::Paused(false) => format!("{} · {}", label.text(lang), Word::NoticeResume.text(lang)),
                _ => format!("{} · {} · {}", label.text(lang), change.title(snapshot, lang), change.target.label(lang)),
            };
            if attempt.is_some() && (label != Word::UndoSetting || page.feedback.as_ref() != Some(key)) {
                hint = Some(match (&change.target, change.runtime()) {
                    (Setting::Source((plugin, id), _), Some(kind)) => format!(
                        "{} · {plugin}#{id} · {} → {}",
                        Word::UndoSetting.text(lang), kind.text(lang), change.target.label(lang)
                    ).into(),
                    _ => SharedString::from(name.clone()),
                });
            }
            let id = SharedString::from(format!("undo-notice/{}", page.order));
            Button::undo(id, label.shared(lang), self.undo_keys(UndoOf::Notice, cx))
                .name(name).disabled(page.reading)
                .on_press(move |window, cx| handler(window, cx))
        });
        let tone = if issue.is_some() { Tone::Warn } else { Tone::Dim };
        let cancelled = page.cancellation(snapshot, lang);
        let status = cancelled.as_ref().map_or(&message, |(_, spoken)| spoken);
        let spoken = also_saved.as_ref().map_or_else(|| status.clone(), |saved| format!("{status} · {saved}").into());
        let summary_text = issue.and_then(|(key, _)| {
            let attempt = &page.attempts[key];
            let issue = page.focus.issue(key)?;
            if !issue.expanded || !self.rows.contains(&SharedString::from(format!("{RESOLVE}{key}"))) {
                return None;
            }
            let state = match page.choices(key, attempt, snapshot).0 {
                Word::NoticeReloadFirst => Word::NoticeSaveUnknown.shared(lang),
                Word::NoticeAfterWrite => Word::NoticeUnverified.shared(lang),
                _ if matches!(attempt.receipt(), None | Some(NoticeReceipt::Rejected(_))) => attempt.headline(lang),
                _ => return None,
            };
            let item = match attempt.change.target {
                Setting::Paused(true) => Word::NoticePauseShort.shared(lang),
                Setting::Paused(false) => Word::NoticeResumeShort.shared(lang),
                Setting::Bell(_) => Word::NoticeIslandBell.shared(lang),
                Setting::Source(..) if snapshot.check(&attempt.change).is_err() => attempt.change.decision_title(snapshot, lang),
                _ => attempt.change.title(snapshot, lang),
            };
            Some(format!("{item} · {state}").into())
        }).unwrap_or(message);
        let summary_text = cancelled.map_or(summary_text, |(short, _)| short);
        let summary = div().flex_1().min_w_0().flex().flex_col()
            .child(Text::plain("result", summary_text).size(Size::S).paint(tone).lines(2))
            .children(also_saved.map(|saved| Text::plain("saved", saved).size(Size::S).paint(Tone::Dim).lines(2)))
            .children(hint.map(|name| Text::plain("next", name).size(Size::S).lines(2)));
        Some(div().id("notice-feedback").role(Role::Status).aria_label(spoken)
            .w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::S))
            .child(page.focus.listen())
            .child(summary)
            .children(review)
            .children(undo)
            .into_any_element())
    }

    pub(super) fn decide_notice(&mut self, key: &SharedString, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !pages::is_notices(&self.at) || self.notices.reading {
            return;
        }
        if action == Action::Undo {
            if self.notices.undo_stamp().is_some()
                && let Some((saved, change)) = &self.notices.undo && saved == key
            {
                let change = change.clone();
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
        if action == Action::Reload {
            self.notices.reading = true;
            self.notices.revision += 1;
            self.fill(window, cx);
            self.reload(cx);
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
