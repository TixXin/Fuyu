use app_kit::{Lang, Size, Theme, Tone, button::{Button, ButtonStyle}, popover::Popover, text::{Span, Text}, unit};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use super::{
    Edit, FONT, FreshSettings, Intent, LookError, LookUndo, Page, Request, Snapshot, Word,
    blocked_by, copy::{Detail, Lines}, enabled, values::Reading,
};
use crate::fresh::{pages::is_tab, undo::UndoOf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Attempt {
    Skipped,
    Elsewhere,
    Unchanged,
    Failed,
    Written,
}

pub(super) enum Outcome {
    Saved(LookUndo),
    Unchanged,
    Undone,
    Unconfirmed,
    Failed(Box<Edit>),
    UndoFailed,
    Checked,
    Error(LookError),
}

impl Outcome {
    pub(super) fn problem(&self) -> bool {
        !matches!(self, Self::Saved(_) | Self::Unchanged | Self::Undone)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Undo,
    Retry,
    Keep,
    Edit,
    Parent,
    Reload,
    Next,
}

pub(super) struct Notice {
    serial: u64,
    pub(super) batch: u64,
    pub(super) key: SharedString,
    titles: [SharedString; 2],
    pub(super) intent: Intent,
    pub(super) attempt: Attempt,
    pub(super) target_row: Option<Box<super::LookSnapshot>>,
    pub(super) last_known: Option<Reading>,
    pub(super) retrying: bool,
    pub(super) raw_difference: bool,
    pub(super) outcome: Outcome,
}

impl Notice {
    pub(super) fn new(serial: u64, key: &str, look: &Snapshot) -> Self {
        let titles = [Lang::Zh, Lang::En].map(|lang| {
            look.field(key, lang).map_or_else(|| Word::TabLook.shared(lang), |field| field.title)
        });
        Self {
            serial, batch: 0, key: key.to_owned().into(), titles, intent: Intent::default(),
            attempt: Attempt::Skipped, target_row: None,
            last_known: None, retrying: false, raw_difference: false, outcome: Outcome::Unconfirmed,
        }
    }

    pub(super) fn title(&self, lang: Lang) -> &str {
        &self.titles[usize::from(lang == Lang::En)]
    }

    pub(super) const fn is_saved(&self) -> bool {
        matches!(self.outcome, Outcome::Saved(_))
    }

    pub(super) fn can_undo(&self, look: &Snapshot) -> bool {
        let Outcome::Saved(undo) = &self.outcome else { return false };
        look.raw.as_ref().is_ok_and(|snapshot| self.key == undo.key() && undo.is_current(snapshot) && enabled(snapshot, &self.key))
    }

    pub(super) fn at_target(&self, look: &Snapshot, current: Option<&Reading>) -> bool {
        self.intent.reached(current) && self.target_row.as_ref().is_some_and(|target| {
            look.raw.as_ref().is_ok_and(|now| now.same_raw(&self.key, target) == Ok(true))
        })
    }

    pub(super) fn set_elsewhere(&self, look: &Snapshot) -> bool {
        self.intent.before.is_some() && self.intent.before != self.intent.target
            && self.at_target(look, self.current(look).as_ref())
            && look.snapshot().is_some_and(|now| blocked_by(now, &self.key).is_ok())
    }

    pub(super) fn current(&self, look: &Snapshot) -> Option<Reading> {
        Reading::read(look.raw.as_ref().ok()?, &self.key)
    }

    fn blocked(&self, look: &Snapshot) -> Option<&'static str> {
        blocked_by(look.raw.as_ref().ok()?, &self.key).ok().flatten()
    }

    pub(super) fn review(&mut self, look: &Snapshot, rechecking: bool, fonts_ready: bool) {
        let (Ok(snapshot), Some(current)) = (&look.raw, self.current(look)) else {
            self.outcome = Outcome::Unconfirmed;
            return;
        };
        self.last_known = Some(current.clone());
        match blocked_by(snapshot, &self.key) {
            Ok(None) => {}
            Ok(Some(_)) => {
                self.outcome = Outcome::Error(LookError::Conflict);
                return;
            }
            Err(_) => {
                self.outcome = Outcome::Error(LookError::InvalidData);
                return;
            }
        }
        if matches!(self.outcome, Outcome::Unconfirmed)
            || rechecking && matches!(self.outcome, Outcome::UndoFailed | Outcome::Error(LookError::InvalidData | LookError::Unavailable))
        {
            self.outcome = Outcome::Checked;
            return;
        }
        let reached = self.at_target(look, Some(&current));
        let stale = match &self.outcome {
            Outcome::Saved(_) => !reached || self.intent.before.is_none() || !self.can_undo(look),
            Outcome::Failed(edit) => {
                self.raw_difference = self.intent.before.as_ref() == Some(&current)
                    && snapshot.same_raw(&edit.key, &edit.original) == Ok(false);
                reached || self.key != edit.key || !edit.applies(snapshot)
                    || self.intent.target.is_none() || self.key == FONT && !fonts_ready
            }
            Outcome::Undone => !reached,
            Outcome::Unchanged => !reached || self.intent.before != self.intent.target,
            _ => false,
        };
        if stale {
            self.outcome = Outcome::Error(LookError::Conflict);
        }
    }
}

fn detail(id: &'static str, item: Detail) -> Text {
    let value = item.brief.unwrap_or(item.value);
    Text::new(id, [Span::new(format!("{} ", item.label)), Span::new(value).bold()]).size(Size::S)
}

fn details(lines: &Lines, lang: Lang) -> Option<Popover> {
    if lines.current.brief.is_none() && lines.intended.brief.is_none()
        && lines.before.as_ref().is_none_or(|item| item.brief.is_none())
        && lines.hint.as_ref().is_none_or(|hint| hint.chars().count() <= 55)
    {
        return None;
    }
    let title = lines.heading.clone();
    let text = lines.spoken.replace(" · ", "\n");
    let button = Button::new("show-values", Word::PluginDetails.shared(lang)).size(Size::S).name(lines.spoken.clone());
    Some(Popover::button("values", button, move |_, _| {
        Text::plain("all-values", text.clone()).into_any_element()
    }).name(title).in_the_middle())
}

impl Page {
    fn actions(&self, notice: &Notice, look: &Snapshot) -> Vec<Action> {
        let key = notice.key.as_ref();
        let writable = self.pending.is_empty() && self.editable(key, look);
        match &notice.outcome {
            Outcome::Unconfirmed | Outcome::UndoFailed
            | Outcome::Error(LookError::Unavailable | LookError::InvalidData) => vec![Action::Reload],
            _ if notice.current(look).is_none()
                || look.snapshot().is_some_and(|now| blocked_by(now, key).is_err()) => vec![Action::Reload],
            _ if notice.blocked(look).is_some() => vec![Action::Keep, Action::Parent],
            Outcome::Saved(_) if writable && notice.can_undo(look) => vec![Action::Undo],
            Outcome::Failed(edit) if writable && key == edit.key.as_ref()
                && look.raw.as_ref().is_ok_and(|snapshot| edit.applies(snapshot)) => vec![Action::Retry, Action::Keep],
            Outcome::Undone if self.pending.is_empty() && !self.reading.get() && self.next_undo(look).is_some() => vec![Action::Undo],
            Outcome::Undone | Outcome::Unchanged => Vec::new(),
            _ if !writable => Vec::new(),
            _ => vec![Action::Keep, Action::Edit],
        }
    }

    fn button(&self, notice: &Notice, action: Action, lines: &Lines, look: &Snapshot, lang: Lang, cx: &Context<FreshSettings>) -> Button {
        let this = cx.entity().downgrade();
        let serial = notice.serial;
        let is_more = action == Action::Undo && !notice.is_saved();
        let earlier = if is_more { self.next_undo(look).map(|at| &self.older[at]) } else { None };
        let expected = earlier.map(|prior| prior.serial);
        let label = if is_more { Word::UndoMore.shared(lang) } else if action == Action::Undo { Word::UndoSetting.shared(lang) } else { action.label(lang, self.notices.len(), lines) };
        let name = if action == Action::Next {
            let next = &self.notices[0];
            format!("{label} · {} · {}", next.title(lang), next.target_label(lang))
        } else if let Some(prior) = earlier {
            format!("{label} · {}", prior.title(lang))
        } else {
            action.name(&label, notice.title(lang), lines)
        };
        let reloading = action == Action::Reload && self.reading.get();
        let button = Button::new(("look-action", action as usize), label)
            .name(name)
            .size(Size::S)
            .busy(reloading)
            .disabled(action != Action::Reload && (self.reading.get() || !self.pending.is_empty()))
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.look_action(serial, action, expected, window, cx));
            });
        match action {
            Action::Undo => button.icon("undo-2").style(ButtonStyle::Ghost),
            Action::Retry => button.tone(Tone::Accent),
            _ => button,
        }
    }

    pub(in crate::fresh) fn has_undo(&self, look: &Snapshot) -> bool {
        !self.pending.is_empty() || self.notices.iter().any(|notice| self.actions(notice, look).contains(&Action::Undo))
    }

    pub(in crate::fresh) fn feedback(&self, look: &Snapshot, keys: &'static str, theme: &Theme, cx: &Context<FreshSettings>) -> Vec<AnyElement> {
        let lang = theme.lang;
        self.notices.iter().enumerate().map(|(index, notice)| {
            let lines = notice.lines(look, lang);
            let mut actions = self.actions(notice, look);
            let last = index + 1 == self.notices.len();
            if index > 0 && last {
                actions.push(Action::Next);
            }
            let is_plain = matches!(notice.outcome, Outcome::Saved(_) | Outcome::Undone | Outcome::Unchanged);
            let more = if is_plain { None } else { details(&lines, lang) };
            let buttons = (!actions.is_empty() || more.is_some()).then(|| {
                div().flex_none().max_w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
                    .children(actions.into_iter().map(|action| {
                        let button = self.button(notice, action, &lines, look, lang, cx);
                        if action == Action::Undo { button.shortcut(keys) } else { button }
                    }))
                    .children(more)
            });
            let previous = if last && notice.is_saved() && self.has_trouble() && self.registered.contains_key(&notice.key) {
                notice.previous_label(lang)
            } else {
                None
            };
            let values = div()
                .w_full().flex().flex_wrap().gap_x(theme.space(Size::Xl))
                .child(detail("current", lines.current))
                .child(detail("target", lines.intended));
            div()
                .id(("look-feedback", notice.serial as usize))
                .role(Role::Status)
                .aria_label(lines.spoken)
                .when_some(previous, |row, previous| row.aria_description(previous))
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(Size::S))
                .child(div().flex_1().min_w(unit(220.0)).flex().flex_col().gap(theme.space(Size::Xs))
                    .child(Text::plain("result", lines.heading).size(Size::S).paint(lines.tone))
                    .children((!is_plain).then_some(values))
                    .children(lines.before.filter(|_| !is_plain).map(|before| detail("before", before).paint(Tone::Dim)))
                    .children(lines.hint.filter(|_| !is_plain).map(|hint| Text::plain("hint", hint).size(Size::S).lines(2).expands(false))))
                .children(buttons)
                .into_any_element()
        }).collect()
    }
}

impl Page {
    pub(in crate::fresh) fn has_trouble(&self) -> bool {
        self.notices.iter().any(|notice| notice.outcome.problem())
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn undo_look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (page, look) = (&self.appearance, &self.known.look);
        let Some(notice) = page.notices.iter().rev().find(|notice| page.actions(notice, look).contains(&Action::Undo)) else { return };
        let expected = page.next_undo(look).map(|at| page.older[at].serial);
        self.look_action(notice.serial, Action::Undo, expected, window, cx);
    }

    fn look_action(&mut self, serial: u64, action: Action, expected: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if !is_tab(&self.at) || !self.loaded {
            return;
        }
        let page = &mut self.appearance;
        let look = &self.known.look;
        let Some(index) = page.notices.iter().position(|notice| notice.serial == serial) else { return };
        if page.reading.get() || (action != Action::Reload && !page.pending.is_empty()) {
            return;
        }
        if action == Action::Next && index > 0 && index + 1 == page.notices.len() {
            page.notices.rotate_left(1);
            cx.notify();
            return;
        }
        page.notices[index].review(look, false, page.fonts.is_some());
        if !page.actions(&page.notices[index], look).contains(&action) {
            cx.notify();
            return;
        }
        match action {
            Action::Undo => {
                let notice = if page.notices[index].is_saved() {
                    page.notices.remove(index)
                } else {
                    let Some(at) = page.next_undo(look) else { return };
                    if Some(page.older[at].serial) != expected {
                        return;
                    }
                    page.notices.remove(index);
                    page.older.remove(at)
                };
                let rest = page.take_batch(notice.batch);
                for notice in std::iter::once(notice).chain(rest) {
                    if let Outcome::Saved(undo) = notice.outcome {
                        self.undid(UndoOf::Page);
                        self.save_look(Request::Undo(undo, notice.intent.undo()), window, cx);
                    }
                }
            }
            Action::Retry => {
                if let Outcome::Failed(edit) = page.notices.remove(index).outcome {
                    self.save_look(Request::Retry(*edit), window, cx);
                }
            }
            Action::Keep => {
                page.notices.remove(index);
                cx.notify();
            }
            Action::Edit | Action::Parent => {
                let notice = &page.notices[index];
                let key = notice.blocked(look).map_or_else(|| notice.key.clone(), SharedString::from);
                let scroll = self.scroll.clone();
                self.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
                cx.notify();
            }
            Action::Reload => self.reload_look(window, cx),
            Action::Next => {}
        }
    }
}
