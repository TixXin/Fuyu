mod save;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use app_kit::{
    Lang, Size, Theme, Tone,
    button::Button,
    form::{Control, Field, FormEvent, Section, Value},
    text::Text,
};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div};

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
    let help = if known.island_off {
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
        field.help = Word::AppLanguageHelp.shared(lang);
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

impl Notice {
    fn message(&self) -> (Word, Tone) {
        match &self.result {
            Outcome::Unread => (Word::ReadUnconfirmed, Tone::Warn),
            Outcome::Changed => (Word::ChangedOutside, Tone::Warn),
            Outcome::Pending => {
                let word = if cfg!(target_os = "macos") { Word::LoginPendingMac } else { Word::LoginPending };
                (word, Tone::Warn)
            }
            Outcome::Failed(why) => (self.failure(why), Tone::Danger),
            Outcome::Saved(aside) => {
                let word = match self.change.from {
                    _ if aside.is_some() => Word::SavedWithBackup,
                    _ if self.change.undo => Word::UndoneSetting,
                    Setting::Login(AtLogin::Elsewhere) => Word::LoginChanged,
                    Setting::Login(AtLogin::Blocked) => Word::LoginAllowed,
                    _ => Word::SavedSetting,
                };
                (word, Tone::Dim)
            }
        }
    }

    fn failure(&self, why: &str) -> Word {
        let Some(current) = self.current else {
            return Word::SaveUnconfirmed;
        };
        if current != self.change.from {
            return Word::SaveConflict;
        }
        if self.change.undo {
            return Word::UndoFailed;
        }
        if !matches!(current, Setting::Login(_)) {
            return Word::NotApplied;
        }
        match why {
            "autostart command exceeds 260 UTF-16 characters" => Word::LoginPathLong,
            "executable path is not valid UTF-8" | "executable path contains invalid characters" => {
                Word::LoginPathInvalid
            }
            _ if cfg!(target_os = "macos") => Word::LoginFailedMac,
            _ => Word::LoginFailed,
        }
    }
}

#[derive(Default)]
pub(super) struct General {
    pending: HashSet<&'static str>,
    reading: HashSet<SharedString>,
    undo: Option<Change>,
    notices: Vec<Notice>,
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
        self.notices.retain(|notice| notice.change.to.current(known) == notice.current);
    }

    fn received(&mut self, change: Change, receipt: Receipt, known: &mut Known) {
        self.pending.remove(change.to.key());
        let result = receipt.apply(change.to, known);
        let current = change.to.current(known);
        let saved = matches!(result, Outcome::Saved(_));
        if saved {
            self.undo = change.reverse();
        }
        self.reconcile(known);
        self.notices.retain(|notice| {
            notice.change.to.key() != change.to.key() && !(saved && matches!(notice.result, Outcome::Saved(_)))
        });
        self.notices.push(Notice { change, current, result });
    }
}

impl FreshSettings {
    pub(super) fn general_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Press(key) if self.rows.contains(key) && self.general.reading.insert(key.clone()) => {
                self.general.notices.retain(|notice| notice.change.to.key() != key.as_ref());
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
        self.general.notices.retain(|notice| notice.change.to.key() != key);
        self.fill(window, cx);
        cx.notify();
        let kept = self.kept.clone();
        self.save(
            move |source| change.run(source, &kept),
            move |this, receipt, window, cx| {
                this.general.received(change, receipt, &mut this.known);
                if this.at == GENERAL {
                    this.fill(window, cx);
                }
                this.panels.look_again(&this.known, cx);
            },
            window,
            cx,
        );
    }

    pub(super) fn general_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let lang = theme.lang;
        self.general.notices.iter().map(|notice| {
            let change = notice.change;
            let (words, tone) = notice.message();
            let action = |word: Word, next: Change| {
                let this = cx.entity().downgrade();
                let id = if next.undo { "undo" } else { "retry" };
                let button = Button::new(id, word.shared(lang))
                    .size(Size::S)
                    .disabled(!self.general.pending.is_empty())
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if this.general.notices.iter().any(|notice| notice.change == change)
                                && (!next.undo || this.general.undo == Some(next))
                            {
                                this.save_general(next, window, cx);
                            }
                        });
                    });
                if next.undo { button.shortcut("Ctrl+Z") } else { button }
            };
            let retry = matches!(notice.result, Outcome::Failed(_)) && notice.current == Some(change.from);
            let undo = self.general.undo.filter(|undo| undo.to.key() == change.to.key());
            let undo = undo.map(|next| {
                let label = if retry && change.undo {
                    Word::RetrySetting
                } else if retry {
                    Word::UndoLastSave
                } else {
                    Word::UndoSetting
                };
                action(label, next)
            });
            let title = match change.to {
                Setting::Login(_) => Word::LoginFeedback,
                _ => change.to.title(),
            };
            let message = format!("{} · {}", title.text(lang), words.text(lang));
            div()
                .id(change.to.key())
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(Size::M))
                .child(div().flex_1().min_w(app_kit::unit(120.0))
                    .child(Text::plain("result", message).size(Size::S).paint(tone)))
                .children((retry && !change.undo).then(|| action(Word::RetrySetting, change)))
                .children(undo)
                .into_any_element()
        }).collect()
    }
}
