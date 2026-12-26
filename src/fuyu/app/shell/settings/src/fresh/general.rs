mod feedback;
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

use self::save::{Change, Outcome, Receipt, Setting};
use super::{FreshSettings, known::Known};
use crate::{AtLogin, Word, language, pages::GENERAL, startup};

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
    let mut startup = startup::sections(known.facts.at_login, lang).pop().unwrap_or_default();
    startup.title = Word::StartupDisplay.shared(lang);
    match known.facts.at_login {
        None => startup.fields.push(unread(startup::KEY, Word::AtLogin, Word::LoginUnknown, lang)),
        Some(state) => {
            startup.fields[0].help = match state {
                AtLogin::Off | AtLogin::On => SharedString::default(),
                AtLogin::Blocked if cfg!(target_os = "macos") => Word::LoginBlockedMac.shared(lang),
                AtLogin::Blocked => Word::LoginBlocked.shared(lang),
                AtLogin::Elsewhere => Word::LoginElsewhere.shared(lang),
            };
        }
    }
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
    pending: HashSet<&'static str>,
    reading: HashSet<SharedString>,
    undo: Option<Change>,
    notices: Vec<Notice>,
    focus: Option<FocusHandle>,
}

impl General {
    pub(super) fn sections(&self, known: &Known, lang: Lang) -> Vec<Section> {
        let mut groups = sections(known, lang);
        for field in groups.iter_mut().flat_map(|section| &mut section.fields) {
            if self.pending.contains(field.key.as_ref()) {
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
        if let Some(undo) = self.undo && undo.from.current(known) != Some(undo.from) {
            self.undo = None;
        }
        self.notices.retain_mut(|notice| {
            let current = notice.change.to.current(known);
            if current == notice.current {
                return true;
            }
            if notice.current.is_none()
                || matches!(notice.result, Outcome::Saved(_))
                || matches!(notice.result, Outcome::Pending) && current == Some(notice.change.to)
            {
                return false;
            }
            notice.current = current;
            notice.result = if current.is_some() { Outcome::Changed } else { Outcome::Unread };
            true
        });
    }

    fn received(&mut self, change: Change, receipt: Receipt, known: &mut Known) {
        self.pending.remove(change.to.key());
        let result = receipt.apply(change.to, known);
        let current = change.to.current(known);
        let saved = matches!(result, Outcome::Saved(_));
        if self.undo == Some(change)
            || matches!(result, Outcome::Changed) && self.undo.is_some_and(|undo| undo.to.key() == change.to.key())
        {
            self.undo = None;
        } else if saved && !change.undo {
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
            FormEvent::Press(key) if self.rows.contains(key) && self.general.reading.insert(key.clone()) => {
                self.fill(window, cx);
                self.reload(cx);
            }
            FormEvent::Change { key, value } => {
                if let Some(to) = Setting::from_field(key, value)
                    && let Some(from) = to.current(&self.known)
                {
                    self.save_general(Change { from, to, undo: false }, window, cx);
                }
            }
            _ => {}
        }
    }

    fn save_general(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        let key = change.to.key();
        if self.at != GENERAL || change.from == change.to
            || change.from.current(&self.known) != Some(change.from)
            || !self.general.pending.insert(key)
        {
            return;
        }
        self.changes += 1;
        let request = self.changes;
        self.fill(window, cx);
        cx.notify();
        let kept = self.kept.clone();
        self.save(
            move |source| change.run(source, &kept),
            move |this, receipt, window, cx| {
                this.general.received(change, receipt, &mut this.known);
                if this.at == GENERAL {
                    this.fill(window, cx);
                    if this.changes == request {
                        this.point_general(key, cx);
                    }
                }
                this.panels.look_again(&this.known, cx);
            },
            window,
            cx,
        );
    }

    fn point_general(&self, key: &'static str, cx: &mut Context<Self>) {
        let scroll = self.scroll.clone();
        self.form.update(cx, |form, cx| form.point(key, Some(scroll), cx));
    }

    pub(super) fn general_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        self.general.feedback(theme, cx)
    }
}
