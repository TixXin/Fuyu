mod feedback;
mod login;
mod restoration;
mod save;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use app_kit::{
    Lang, Theme, Tone,
    form::{Control, Field, FormEvent, Section, Value},
};
use app_shell_core::settings::Language;
use gpui::{AnyElement, Context, FocusHandle, SharedString, Window};

pub(super) use self::restoration::copy::title as restoration_title;
pub(super) use self::save::{Change, Setting};
use self::save::{Outcome, Receipt};
use super::{FreshSettings, known::Known, undo::UndoOf};
use crate::{AtLogin, SaveId, SaveOutcome, SaveRequest, Word, language, pages::GENERAL, startup};

pub(super) const SHOW: &str = "show-island";

fn unread(key: &'static str, title: Word, help: Word, lang: Lang) -> Field {
    let retry = Control::Button {
        label: Word::ReadAgain.shared(lang),
        tone: Tone::Accent,
        confirm: None,
    };
    Field::new(key, title.shared(lang), retry).help(help.shared(lang))
}

pub(super) fn sections(known: &Known, lang: Lang) -> Vec<Section> {
    sections_with(known, true, lang)
}

fn sections_with(known: &Known, has_login_backend: bool, lang: Lang) -> Vec<Section> {
    let mut startup = Section {
        title: Word::StartupDisplay.shared(lang),
        fields: vec![login::field(known.facts.at_login, has_login_backend, lang)],
        ..Section::default()
    };
    let help = if known.island_off && cfg!(target_os = "macos") {
        Word::FuyuHiddenMac
    } else if known.island_off {
        Word::FuyuHidden
    } else if cfg!(target_os = "macos") {
        Word::ShowFuyuHelpMac
    } else {
        Word::ShowFuyuHelp
    };
    let visibility = if known.visibility_error.is_some() {
        unread(SHOW, Word::ShowFuyu, Word::ReadFailed, lang)
    } else {
        Field::new(SHOW, Word::ShowFuyu.shared(lang), Control::Toggle(!known.island_off))
            .default(Value::Flag(true))
            .help(help.shared(lang))
    };
    startup.fields.push(visibility);

    let mut language = language::section(known.language, lang);
    let field = &mut language.fields[0];
    language.title = field.title.clone();
    if known.language_error.is_some() {
        *field = unread(language::KEY, Word::AppLanguage, Word::ReadFailed, lang);
    } else {
        field.title = Word::AppLanguage.shared(lang);
        let displayed = match lang {
            Lang::Zh => Language::Chinese,
            Lang::En => Language::English,
        };
        field.help = if known.language == displayed {
            Word::AppLanguageHelp.shared(lang)
        } else {
            Word::DisplayLanguage.text(lang).replace("{}", Word::AppLanguageHelp.text(lang)).into()
        };
        if let Control::Choice { options, value, .. } = &field.control {
            field.control = Control::Select { options: options.clone(), value: value.clone(), search: false };
        }
    }
    vec![startup, language]
}

struct Notice {
    change: Change,
    current: Option<Setting>,
    result: Outcome,
}

#[derive(Default)]
pub(super) struct General {
    restoration: Option<restoration::Restoration>,
    login: Option<login::Order>,
    awaiting_approval: bool,
    pending: HashSet<&'static str>,
    pub(super) outstanding: HashSet<&'static str>,
    reading: HashSet<SharedString>,
    undo: Option<Change>,
    older: Vec<Change>,
    notices: Vec<Notice>,
    focus: Option<FocusHandle>,
}

impl General {
    pub(super) fn has_undo(&self) -> bool {
        !self.pending.is_empty() || self.undo.is_some()
    }

    pub(super) fn saving(&self, key: &str) -> bool {
        self.pending.contains(key) || self.outstanding.contains(key)
    }

    pub(super) fn sections(&self, known: &Known, has_login_backend: bool, lang: Lang) -> Vec<Section> {
        let mut groups = sections_with(known, has_login_backend, lang);
        for field in groups.iter_mut().flat_map(|section| &mut section.fields) {
            if field.key == startup::KEY {
                if self.awaiting_approval && known.facts.at_login == Some(AtLogin::Blocked) {
                    *field = unread(startup::KEY, Word::AtLogin, Word::LoginPending, lang);
                }
                if self.preview_login(field, lang) {
                    continue;
                }
            }
            if self.saving(&field.key) {
                field.blocked = Word::SavingSetting.shared(lang);
            } else if self.reading.contains(&field.key) {
                field.blocked = Word::ReadingSetting.shared(lang);
            }
        }
        groups
    }

    pub(super) fn reloaded(&mut self, known: &Known) {
        self.reading.clear();
        self.reconcile(known);
    }

    fn reconcile(&mut self, known: &Known) {
        self.awaiting_approval &= known.facts.at_login == Some(AtLogin::Blocked);
        if let Some(undo) = self.undo && undo.from.current(known) != Some(undo.from) {
            self.undo = None;
        }
        while self.undo.is_none() && let Some(prior) = self.older.pop() {
            self.undo = Some(prior).filter(|prior| prior.from.current(known) == Some(prior.from));
        }
        self.notices.retain_mut(|notice| {
            let current = notice.change.to.current(known);
            if current == notice.current {
                return true;
            }
            if notice.current.is_none()
                || matches!(notice.result, Outcome::Saved(_) | Outcome::Unchanged)
                || matches!(notice.result, Outcome::Pending) && current == Some(notice.change.to)
            {
                return false;
            }
            notice.current = current;
            notice.result = if current.is_some() { Outcome::Changed } else { Outcome::Unread };
            true
        });
    }

    fn push_older(&mut self, prior: Change) {
        if self.older.len() >= super::undo::MOST {
            let excess = self.older.len() + 1 - super::undo::MOST;
            self.older.drain(0..excess);
        }
        self.older.push(prior);
    }

    fn received(&mut self, change: Change, receipt: Receipt, known: &mut Known) {
        self.pending.remove(change.to.key());
        let result = receipt.apply(change.to, known);
        let current = change.to.current(known);
        if change.to.key() == startup::KEY {
            self.awaiting_approval = matches!(result, Outcome::Pending) && !cfg!(target_os = "macos");
        }
        let saved = matches!(result, Outcome::Saved(_));
        if self.undo == Some(change)
            || matches!(result, Outcome::Changed) && self.undo.is_some_and(|undo| undo.to.key() == change.to.key())
        {
            self.undo = None;
        } else if saved && !change.undo {
            if let Some(prior) = self.undo.take() {
                self.push_older(prior);
            }
            self.undo = change.reverse();
        }
        self.reconcile(known);
        self.notices.retain(|notice| {
            let key = notice.change.to.key();
            let still_undoable = self.undo.is_some_and(|undo| undo.to.key() == key);
            key != change.to.key() && (!saved || notice.problem() || still_undoable)
        });
        self.notices.push(Notice { change, current, result });
    }
}

impl FreshSettings {
    pub(super) fn general_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Press(key) if key == startup::KEY => self.press_login(window, cx),
            FormEvent::Press(key) if self.rows.contains(key) && self.general.reading.insert(key.clone()) => {
                self.fill(window, cx);
                self.reload(cx);
            }
            FormEvent::Change { key, value } => {
                if key == startup::KEY && !matches!(self.known.facts.at_login, Some(AtLogin::On | AtLogin::Off)) {
                    return;
                }
                if self.intercept_confirm(key, value, window, cx) {
                    return;
                }
                if let Some(to) = Setting::from_field(key, value)
                    && let Some(from) = to.current(&self.known)
                {
                    self.save_general(Change { from, to, undo: false }, window, cx);
                }
            }
            _ => {}
        }
    }

    pub(in crate::fresh) fn apply_hide_island(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(from) = Setting::Show(false).current(&self.known) {
            self.save_general(Change { from, to: Setting::Show(false), undo: false }, window, cx);
        }
    }

    fn save_general(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        if self.at == GENERAL {
            self.submit_general(change, None, window, cx);
        }
    }

    pub(super) fn submit_general(
        &mut self,
        change: Change,
        retry: Option<&SaveId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.queue_general(change, retry, None, window, cx);
    }

    pub(super) fn queue_general(
        &mut self,
        change: Change,
        retry: Option<&SaveId>,
        batch: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = change.to.key();
        if change.from.current(&self.known) != Some(change.from) || change.target().is_none() {
            return false;
        }
        if batch.is_some() && (self.general.reading.contains(key) || self.general.saving(key)) {
            return false;
        }
        if key == startup::KEY && (self.general.login.is_some() || self.source.login_saves().is_some()) {
            let checked = batch.is_some() || change.undo || retry.is_some();
            let sent = self.submit_login(change, retry, batch, checked, window, cx);
            return batch.is_some() && sent;
        }
        if change.from == change.to || self.general.saving(key) {
            return false;
        }
        let registration = match &mut self.issues {
            Some(review) => {
                let Some(request) = review.register(change, retry, None) else {
                    self.reload(cx);
                    return false;
                };
                Some(request)
            }
            None if retry.is_some() => return false,
            None => None,
        };
        let id = registration.as_ref().map(SaveRequest::id);
        let retrying = retry.is_some();
        let request = if batch.is_some() {
            self.mark_general_pending(key, window, cx)
        } else {
            self.start_general(change, window, cx)
        };
        let kept = self.kept.clone();
        self.save(
            move |source| {
                let receipt = if retrying { change.retry(source, &kept) } else { change.run(source, &kept) };
                if let Some(registration) = registration {
                    registration.finish(receipt.outcome(change));
                }
                receipt
            },
            move |this, receipt, window, cx| {
                if let Some(id) = &id && !this.issues.as_ref().is_some_and(|review| review.current(id, change)) {
                    this.general.pending.remove(key);
                    if let Some(batch) = batch {
                        this.general_reply(batch, change, SaveOutcome::Unknown, None, cx);
                    }
                    this.reload(cx);
                    return;
                }
                if let Some(batch) = batch {
                    let outcome = receipt.outcome(change);
                    this.general.pending.remove(key);
                    receipt.apply(change.to, &mut this.known);
                    if outcome == SaveOutcome::Saved || change.from.current(&this.known) != Some(change.from) {
                        this.general.undo.take_if(|undo| undo.to.key() == key);
                        this.general.older.retain(|undo| undo.to.key() != key);
                        this.general.notices.retain(|notice| notice.change.to.key() != key);
                    }
                    this.general.reconcile(&this.known);
                    this.general_reply(batch, change, outcome, id, cx);
                    if this.at == GENERAL {
                        this.fill(window, cx);
                    }
                    this.panels.look_again(cx);
                    return;
                }
                let locate = !retrying && this.changes == request;
                this.receive_general(change, receipt, id, locate, window, cx);
            },
            window,
            cx,
        );
        true
    }

    fn start_general(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        if change.undo {
            self.undid(UndoOf::Page);
        }
        self.mark_general_pending(change.to.key(), window, cx)
    }

    fn mark_general_pending(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        self.general.pending.insert(key);
        self.changes += 1;
        if self.at == GENERAL {
            self.fill(window, cx);
        }
        cx.notify();
        self.changes
    }

    fn receive_general(
        &mut self,
        change: Change,
        receipt: Receipt,
        id: Option<SaveId>,
        locate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = change.to.key();
        self.general.received(change, receipt, &mut self.known);
        let problem = self.general.notices.last().filter(|notice| notice.problem());
        let point = problem.is_some() && locate && id.is_none();
        if let (Some(notice), Some(id), Some(review)) = (problem, id, &mut self.issues) {
            if key == startup::KEY {
                review.login_warning = Some((id, notice.current, notice.status().0));
            }
            self.general.notices.pop();
        }
        if self.at == GENERAL {
            self.fill(window, cx);
            if point {
                self.point_general(key, cx);
            }
        }
        self.panels.look_again(cx);
        cx.notify();
    }

    pub(super) fn point_general(&self, key: &'static str, cx: &mut Context<Self>) {
        let scroll = self.scroll.clone();
        self.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
    }

    pub(super) fn general_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        self.general.feedback(self.undo_keys(UndoOf::Page, cx), self.login_current(), theme, cx)
    }
}
