use app_kit::{Lang, Size, Theme, Tone, button::{Button, ButtonStyle}, text::Text, unit};
use app_shell_core::settings::Language;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use super::{AtLogin, Change, FreshSettings, GENERAL, General, Notice, Outcome, Setting, Word};

impl Setting {
    fn feedback_title(self) -> Word {
        match self {
            Self::Login(_) => Word::LoginFeedback,
            _ => self.title(),
        }
    }

    pub(in crate::fresh) fn label(self) -> Word {
        match self {
            Self::Language(Language::System) => Word::FollowSystem,
            Self::Language(Language::Chinese) => Word::ChineseLanguage,
            Self::Language(Language::English) => Word::EnglishLanguage,
            Self::Show(true) => Word::IslandShown,
            Self::Show(false) => Word::IslandHidden,
            Self::Login(AtLogin::On) => Word::NoticeOn,
            Self::Login(AtLogin::Off) => Word::NoticeOff,
            Self::Login(AtLogin::Blocked) => Word::BlockedStartup,
            Self::Login(AtLogin::Elsewhere) => Word::OtherStartup,
        }
    }

    fn target(self) -> Word {
        match self {
            Self::Show(true) => Word::ShowIsland,
            Self::Show(false) => Word::HideIsland,
            Self::Login(AtLogin::On) => Word::StartAtLogin,
            Self::Login(AtLogin::Off) => Word::StopAtLogin,
            _ => self.label(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Retry(Change),
    Undo(Change),
}

pub(super) fn warning_of(change: Change, receipt: &super::Receipt) -> Option<(Option<Setting>, Word)> {
    if matches!(receipt.result, Outcome::Saved(_) | Outcome::Unchanged) {
        return None;
    }
    let current = receipt.now.as_ref().ok().copied();
    let status = match &receipt.result {
        Outcome::Unread => Word::ReadUnconfirmed,
        Outcome::Changed => Word::ReviewChange,
        Outcome::Pending if cfg!(target_os = "macos") => Word::LoginPendingMac,
        Outcome::Pending => Word::LoginPending,
        Outcome::Failed(why) => match current {
            None => Word::SaveUnconfirmed,
            Some(now) if now != change.from => Word::SaveConflict,
            Some(_) if change.undo => Word::UndoFailed,
            Some(now) if !matches!(now, Setting::Login(_)) => Word::NotApplied,
            Some(_) => match why.as_str() {
                "autostart command exceeds 260 UTF-16 characters" => Word::LoginPathLong,
                "executable path is not valid UTF-8" | "executable path contains invalid characters" => {
                    Word::LoginPathInvalid
                }
                _ if cfg!(target_os = "macos") => Word::LoginFailedMac,
                _ => Word::LoginFailed,
            },
        },
        Outcome::Saved(_) | Outcome::Unchanged => return None,
    };
    Some((current, status))
}

impl Notice {
    pub(super) fn problem(&self) -> bool {
        !matches!(self.result, Outcome::Saved(_) | Outcome::Unchanged)
    }

    fn conflict(&self) -> bool {
        matches!(self.result, Outcome::Changed)
            || matches!(self.result, Outcome::Failed(_)) && self.current.is_some_and(|now| now != self.change.from)
    }

    fn actions(&self, undo: Option<Change>) -> impl Iterator<Item = Action> + use<> {
        let retry = !matches!(self.change.to, Setting::Login(_))
            && matches!(self.result, Outcome::Failed(_)) && self.current == Some(self.change.from);
        let undo = undo.filter(|next| next.to.key() == self.change.to.key() && Some(next.from) == self.current);
        let distinct = retry && undo.is_none_or(|next| next.to != self.change.to);
        distinct.then_some(Action::Retry(self.change)).into_iter().chain(undo.map(Action::Undo))
    }

    pub(super) fn status(&self) -> (Word, Tone) {
        match &self.result {
            Outcome::Unchanged => (Word::NoticeUnchanged, Tone::Dim),
            Outcome::Unread => (Word::ReadUnconfirmed, Tone::Warn),
            Outcome::Changed => (Word::ReviewChange, Tone::Warn),
            Outcome::Pending => {
                let word = if cfg!(target_os = "macos") { Word::LoginPendingMac } else { Word::LoginPending };
                (word, Tone::Warn)
            }
            Outcome::Failed(why) => (self.failure(why), Tone::Danger),
            Outcome::Saved(aside) => {
                let enabled = self.change.to == Setting::Login(AtLogin::On) && self.current == Some(self.change.to);
                let word = match self.change.from {
                    _ if aside.is_some() => Word::SavedWithBackup,
                    _ if self.change.undo => Word::UndoneSetting,
                    Setting::Login(AtLogin::Elsewhere) if enabled => Word::LoginChanged,
                    Setting::Login(AtLogin::Blocked) if enabled => Word::LoginAllowed,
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

    fn current_label(&self, lang: Lang) -> Option<String> {
        let now = self.current.filter(|_| self.problem() && !matches!(self.result, Outcome::Pending))?;
        let label = now.label().text(lang);
        Some(match now {
            Setting::Language(_) => Word::PreferredLanguage.text(lang).replace("{}", label),
            Setting::Login(AtLogin::Blocked) => Word::LoginStillBlocked.text(lang).to_owned(),
            Setting::Login(_) => Word::CurrentSetting.text(lang).replace("{}", label),
            _ => label.to_owned(),
        })
    }

    fn message(&self, actions: &[Action], lang: Lang) -> (SharedString, Option<SharedString>, Tone) {
        let (status, tone) = self.status();
        match status {
            Word::LoginAllowed => {
                let hint = if cfg!(target_os = "macos") { Word::LoginDisableHelpMac } else { Word::LoginDisableHelp };
                return (status.shared(lang), Some(hint.shared(lang)), Tone::Plain);
            }
            Word::LoginChanged => return (status.shared(lang), Some(Word::LoginSwitchBack.shared(lang)), Tone::Plain),
            Word::LoginPending | Word::LoginPendingMac => return (Word::LoginAwaiting.shared(lang), None, tone),
            _ => {}
        }
        let title = self.change.to.feedback_title().text(lang);
        let message = format!("{title} · {}", status.text(lang));
        let offered = actions.iter().any(|action| match action {
            Action::Retry(next) | Action::Undo(next) => next.to == self.change.to,
        });
        let target = (self.problem() && !offered).then(|| {
            let value = match self.change.to {
                to @ Setting::Show(_) => to.target(),
                to => to.label(),
            };
            Word::GeneralTarget.text(lang).replace("{}", value.text(lang)).into()
        });
        (message.into(), target, tone)
    }
}

impl General {
    fn offers(&self, notice: &Notice, is_last: bool, login_current: bool) -> Vec<Action> {
        let undo = self.undo.filter(|next| login_current || !matches!(next.to, Setting::Login(_)));
        let mut all: Vec<_> = notice.actions(undo).collect();
        if is_last && !notice.problem() && let Some(next) = undo && !all.contains(&Action::Undo(next))
            && (!matches!(notice.change.to, Setting::Login(_)) || notice.change.undo)
        {
            all.push(Action::Undo(next));
        }
        all
    }

    fn button(&self, notice: &Notice, index: usize, action: Action, keys: &'static str, lang: Lang, cx: &Context<FreshSettings>) -> Button {
        let change = notice.change;
        let (next, verb, shortcut) = match action {
            Action::Retry(next) if next.undo => (next, Word::RetryUndo, false),
            Action::Retry(next) => (next, Word::RetrySetting, false),
            Action::Undo(next) if index > 0 => (next, Word::UndoLastSave, true),
            Action::Undo(next) => (next, Word::UndoSetting, true),
        };
        let target = next.to.target();
        let short = if verb == Word::UndoLastSave && target == Word::FollowSystem && lang == Lang::En {
            Word::UndoSetting
        } else {
            verb
        };
        let label = format!("{} · {}", short.text(lang), target.text(lang));
        let name = format!("{} · {} · {}", next.to.feedback_title().text(lang), verb.text(lang), target.text(lang));
        let this = cx.entity().downgrade();
        let busy = self.saving(next.to.key()) || shortcut && !self.pending.is_empty();
        let login = self.login.as_ref().map(|order| order.request.clone());
        let button = Button::new(("action", index), label)
            .name(name)
            .size(Size::S)
            .disabled(busy)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    let general = &this.general;
                    if matches!(next.to, Setting::Login(_)) && general.login.as_ref().map(|order| &order.request) != login.as_ref() {
                        return;
                    }
                    if (!shortcut || general.pending.is_empty()) && general.notices.iter().any(|notice| {
                        notice.change == change && general.offers(notice, true, this.login_current()).contains(&action)
                    }) {
                        this.save_general(next, window, cx);
                    }
                });
            });
        if shortcut { button.icon("undo-2").style(ButtonStyle::Ghost).shortcut(keys) } else { button }
    }

    fn review(&self, lang: Lang, cx: &Context<FreshSettings>) -> Option<Button> {
        let (_, earlier) = self.notices.split_last()?;
        let mut issues = earlier.iter().filter(|notice| notice.problem());
        let first = issues.next()?.change;
        let count = 1 + issues.count();
        let title = first.to.feedback_title().text(lang);
        let label = if count == 1 {
            format!("{} · {title}", Word::ReviewIssue.text(lang))
        } else {
            Word::ReviewIssues.text(lang).replace("{}", &count.to_string())
        };
        let name = if count == 1 { label.clone() } else { format!("{label} · {title}") };
        let this = cx.entity().downgrade();
        Some(Button::new("issues", label)
            .name(name)
            .size(Size::S)
            .tone(Tone::Warn)
            .icon("triangle-alert")
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.review_general(first, window, cx));
            }))
    }

    fn keep(&self, notice: &Notice, lang: Lang, cx: &Context<FreshSettings>) -> Option<Button> {
        let current = notice.current.filter(|_| notice.conflict())?;
        let change = notice.change;
        let key = change.to.key();
        let title = change.to.feedback_title().text(lang);
        let label = Word::KeepSetting.text(lang);
        let this = cx.entity().downgrade();
        Some(Button::new("keep", label)
            .name(format!("{title} · {label} · {}", current.label().text(lang)))
            .size(Size::S)
            .disabled(self.saving(key))
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.at != GENERAL || this.general.saving(key) {
                        return;
                    }
                    let notices = &mut this.general.notices;
                    if let Some(index) = notices.iter().position(|notice| {
                        notice.change == change && notice.current == Some(current) && notice.conflict()
                    }) {
                        notices.remove(index);
                        this.point_general(key, cx);
                        cx.notify();
                    }
                });
            }))
    }

    pub(super) fn feedback(&self, keys: &'static str, login_current: bool, theme: &Theme, cx: &Context<FreshSettings>) -> Vec<AnyElement> {
        let lang = theme.lang;
        let mut review = self.review(lang, cx);
        let visible: Vec<_> = self.notices.iter().filter(|notice| login_current || !matches!(notice.change.to, Setting::Login(_))).collect();
        let count = visible.len();
        visible.into_iter().enumerate().map(|(index, notice)| {
            let last = index + 1 == count;
            let change = notice.change;
            let actions = self.offers(notice, last, login_current);
            let (message, hint, tone) = notice.message(&actions, lang);
            let (name, detail) = if let Some(now) = notice.current_label(lang) {
                let name = format!("{message} · {now}").into();
                let detail = hint.as_ref().map_or(now.clone(), |target| format!("{now} · {target}"));
                (name, Some(detail.into()))
            } else {
                (message.clone(), hint.clone())
            };
            let keep = self.keep(notice, lang, cx);
            div()
                .id(change.to.key())
                .role(Role::Group)
                .aria_label(name)
                .when_some(hint, |row, hint| row.aria_description(hint))
                .when(matches!(notice.result, Outcome::Pending), |row| row.aria_description(notice.status().0.shared(lang)))
                .when(last, |row| row.when_some(self.focus.as_ref(), |row, focus| row.track_focus(focus)))
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(Size::S))
                .child(div().flex_1().min_w(unit(160.0)).flex().flex_col()
                    .child(Text::plain("result", message).size(Size::S).paint(tone))
                    .children(detail.map(|words| Text::plain("detail", words).size(Size::S).paint(Tone::Dim))))
                .children(actions.into_iter().enumerate().map(|(i, action)| self.button(notice, i, action, keys, lang, cx)))
                .children(keep)
                .when(last, |row| row.children(review.take()))
                .into_any_element()
        }).collect()
    }
}

impl FreshSettings {
    fn review_general(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != GENERAL {
            return;
        }
        let notices = &mut self.general.notices;
        let Some(index) = notices.iter().position(|notice| notice.change == change && notice.problem()) else {
            return;
        };
        let notice = notices.remove(index);
        notices.push(notice);
        let focus = self.general.focus.get_or_insert_with(|| cx.focus_handle());
        window.focus(focus, cx);
        self.point_general(change.to.key(), cx);
        cx.notify();
    }
}
