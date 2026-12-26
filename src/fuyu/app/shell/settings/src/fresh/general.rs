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
        Some(AtLogin::Off | AtLogin::On) => startup.fields[0].help = SharedString::default(),
        Some(AtLogin::Blocked | AtLogin::Elsewhere) => {}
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
        field.help = SharedString::default();
        if let Control::Choice { options, value, .. } = &field.control {
            field.control = Control::Select { options: options.clone(), value: value.clone(), search: false };
        }
    }
    vec![startup, language]
}

#[derive(Default)]
pub(super) struct General {
    pending: HashSet<&'static str>,
    reading: Option<SharedString>,
    undo: Option<Change>,
    notices: Vec<(Change, Outcome)>,
}

impl General {
    pub(super) fn sections(&self, known: &Known, lang: Lang) -> Vec<Section> {
        let mut groups = sections(known, lang);
        for field in groups.iter_mut().flat_map(|section| &mut section.fields) {
            if self.pending.contains(field.key.as_ref()) {
                field.blocked = Word::SavingSetting.shared(lang);
            } else if self.reading.as_ref() == Some(&field.key) {
                field.blocked = Word::ReadingSetting.shared(lang);
            }
        }
        groups
    }

    pub(super) fn reloaded(&mut self, known: &Known) {
        self.reading = None;
        self.reconcile(known);
    }

    fn reconcile(&mut self, known: &Known) {
        if let Some(undo) = self.undo && undo.from.current(known) != Some(undo.from) {
            self.undo = None;
        }
        self.notices.retain(|(change, result)| {
            let now = change.to.current(known);
            match result {
                Outcome::Saved(_) => now == Some(change.to),
                Outcome::Pending => now == Some(Setting::Login(AtLogin::Blocked)),
                Outcome::Failed(_) => now == Some(change.from),
                Outcome::Changed | Outcome::Unread => false,
            }
        });
    }

    fn received(&mut self, change: Change, receipt: Receipt, known: &mut Known) {
        self.pending.remove(change.to.key());
        let result = receipt.apply(change.to, known);
        self.reconcile(known);
        if matches!(result, Outcome::Saved(_)) {
            self.undo = change.reverse();
            self.notices.retain(|(_, outcome)| !matches!(outcome, Outcome::Saved(_)));
        }
        self.notices.push((change, result));
    }
}

impl FreshSettings {
    pub(super) fn general_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            FormEvent::Press(key) if self.rows.contains(key) => {
                self.general.reading = Some(key.clone());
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
        self.general.notices.retain(|(previous, outcome)| {
            previous.to.key() != key || matches!(outcome, Outcome::Saved(_))
        });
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
        self.general.notices.iter().map(|&(change, ref result)| {
            let mut action = None;
            let (words, tone) = match result {
                Outcome::Unread => (Word::ReadFailed.shared(lang), Tone::Warn),
                Outcome::Changed => (Word::ChangedOutside.shared(lang), Tone::Warn),
                Outcome::Pending => (Word::LoginPending.shared(lang), Tone::Warn),
                Outcome::Failed(why) => {
                    if !change.undo && change.from.current(&self.known) == Some(change.from) {
                        action = Some((Word::RetrySetting, change));
                    }
                    let words = if why.is_empty() {
                        Word::NotApplied.shared(lang)
                    } else {
                        format!("{} · {why}", Word::NotSaved.text(lang)).into()
                    };
                    (words, Tone::Danger)
                }
                Outcome::Saved(aside) => {
                    action = self.general.undo.map(|undo| (Word::UndoSetting, undo));
                    let words = if let Some(path) = aside {
                        format!("{} {}", Word::SetAside.text(lang), path.display()).into()
                    } else if change.undo {
                        Word::UndoneSetting.shared(lang)
                    } else if change.from == Setting::Login(AtLogin::Elsewhere) {
                        Word::LoginChanged.shared(lang)
                    } else if change.from == Setting::Login(AtLogin::Blocked) {
                        Word::LoginAllowed.shared(lang)
                    } else {
                        Word::SavedSetting.shared(lang)
                    };
                    (words, Tone::Dim)
                }
            };
            let action = action.map(|(word, next)| {
                let this = cx.entity().downgrade();
                let button = Button::new("action", word.shared(lang))
                    .size(Size::S)
                    .disabled(!self.general.pending.is_empty())
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.save_general(next, window, cx));
                    });
                if word == Word::UndoSetting { button.shortcut("Ctrl+Z") } else { button }
            });
            let message = format!("{} · {words}", change.to.title().text(lang));
            div()
                .id((change.to.key(), usize::from(matches!(result, Outcome::Saved(_)))))
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(Size::M))
                .child(div().flex_1().min_w(app_kit::unit(120.0))
                    .child(Text::plain("result", message).size(Size::S).paint(tone).lines(3)))
                .children(action)
                .into_any_element()
        }).collect()
    }
}
