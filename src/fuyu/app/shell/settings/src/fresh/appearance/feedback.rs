use app_kit::{Lang, Size, Theme, Tone, button::Button, text::Text, unit};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};

use super::{Edit, FreshSettings, LOOK, LookError, LookUndo, Page, Request, Snapshot, Word};

pub(super) enum Outcome {
    Saved(LookUndo),
    Unchanged,
    Undone,
    Unconfirmed,
    Failed(Option<Edit>),
    Error(LookError),
}

impl Outcome {
    pub(super) fn problem(&self) -> bool {
        !matches!(self, Self::Saved(_) | Self::Unchanged | Self::Undone)
    }

    fn message(&self) -> (Word, Tone) {
        match self {
            Self::Saved(_) => (Word::SavedSetting, Tone::Dim),
            Self::Unchanged => (Word::NoticeUnchanged, Tone::Dim),
            Self::Undone => (Word::UndoneSetting, Tone::Dim),
            Self::Unconfirmed => (Word::ReadUnconfirmed, Tone::Warn),
            Self::Failed(Some(_)) => (Word::NotSaved, Tone::Danger),
            Self::Failed(None) => (Word::UndoFailed, Tone::Danger),
            Self::Error(LookError::Conflict) => (Word::ChangedOutside, Tone::Warn),
            Self::Error(LookError::Unavailable) => (Word::LookUnavailable, Tone::Warn),
            Self::Error(LookError::InvalidData) => (Word::LookInvalid, Tone::Danger),
            Self::Error(LookError::InvalidColor) => (Word::LookBadColor, Tone::Danger),
            Self::Error(LookError::NonFinite | LookError::OutOfRange) => (Word::LookRange, Tone::Danger),
            Self::Error(_) => (Word::LookInput, Tone::Danger),
        }
    }

    fn action(&self) -> Option<Word> {
        match self {
            Self::Saved(_) => Some(Word::UndoSetting),
            Self::Failed(Some(_)) => Some(Word::RetrySetting),
            Self::Error(LookError::Unavailable | LookError::InvalidData) | Self::Unconfirmed | Self::Failed(None) => Some(Word::ReadAgain),
            Self::Error(LookError::Conflict) => Some(Word::NoticeKeep),
            _ => None,
        }
    }
}

pub(super) struct Notice {
    serial: u64,
    pub(super) key: SharedString,
    titles: [SharedString; 2],
    pub(super) outcome: Outcome,
}

impl Notice {
    pub(super) fn new(serial: u64, key: &str, look: &Snapshot) -> Self {
        let titles = [Lang::Zh, Lang::En].map(|lang| {
            look.field(key, lang).map_or_else(|| Word::TabLook.shared(lang), |field| field.title)
        });
        Self { serial, key: key.to_owned().into(), titles, outcome: Outcome::Unconfirmed }
    }

    pub(super) fn review(&mut self, look: &Snapshot) {
        let Ok(snapshot) = &look.raw else {
            if !self.outcome.problem() {
                self.outcome = Outcome::Unconfirmed;
            }
            return;
        };
        let stale = match &self.outcome {
            Outcome::Saved(undo) => self.key != undo.key() || !undo.is_current(snapshot),
            Outcome::Failed(Some(edit)) => snapshot.value(&edit.key) != edit.original.value(&edit.key),
            _ => false,
        };
        if stale {
            self.outcome = Outcome::Error(LookError::Conflict);
        }
    }

    fn title(&self, lang: Lang) -> &str {
        &self.titles[usize::from(lang == Lang::En)]
    }
}

impl Page {
    fn allowed(&self, notice: &Notice, action: Word, look: &Snapshot) -> bool {
        if self.reading || self.pending.contains(&notice.key) || notice.outcome.action() != Some(action) {
            return false;
        }
        match &notice.outcome {
            Outcome::Saved(undo) => self.pending.is_empty()
                && self.editable(&notice.key, look)
                && look.raw.as_ref().is_ok_and(|snapshot| undo.is_current(snapshot)),
            Outcome::Failed(Some(_)) => self.editable(&notice.key, look),
            _ => true,
        }
    }

    pub(in crate::fresh) fn feedback(&self, look: &Snapshot, theme: &Theme, cx: &Context<FreshSettings>) -> Vec<AnyElement> {
        self.notices.iter().enumerate().map(|(index, notice)| {
            let (status, tone) = match (&notice.outcome, &look.raw) {
                (Outcome::Error(LookError::Conflict), Err(_)) => (Word::ReviewChange, Tone::Warn),
                (Outcome::Failed(Some(_)), Err(_)) => (Word::SaveUnconfirmed, Tone::Danger),
                _ => notice.outcome.message(),
            };
            let title = notice.title(theme.lang);
            let message: SharedString = format!("{title} · {}", status.text(theme.lang)).into();
            let action = notice.outcome.action().filter(|word| {
                look.raw.is_ok() || !matches!(word, Word::ReadAgain | Word::RetrySetting)
            }).map(|word| {
                let this = cx.entity().downgrade();
                let serial = notice.serial;
                let label = word.text(theme.lang);
                let button = Button::new("look-action", label)
                    .name(format!("{label} · {title}"))
                    .size(Size::S)
                    .disabled(!self.allowed(notice, word, look))
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.look_action(serial, word, window, cx));
                    });
                if word == Word::UndoSetting { button.shortcut("Ctrl+Z") } else { button }
            });
            div()
                .id(("look-feedback", index))
                .role(Role::Status)
                .aria_label(message.clone())
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(Size::S))
                .child(div().flex_1().min_w(unit(145.0)).child(Text::plain("result", message).size(Size::S).paint(tone)))
                .children(action)
                .into_any_element()
        }).collect()
    }
}

impl FreshSettings {
    fn look_action(&mut self, serial: u64, action: Word, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != LOOK {
            return;
        }
        let Some(index) = self.appearance.notices.iter().position(|notice| {
            notice.serial == serial && self.appearance.allowed(notice, action, &self.known.look)
        }) else { return };
        let notice = self.appearance.notices.remove(index);
        match notice.outcome {
            Outcome::Saved(undo) => self.save_look(Request::Undo(undo), window, cx),
            Outcome::Failed(Some(edit)) => self.save_look(Request::Edit(edit), window, cx),
            Outcome::Error(LookError::Conflict) => {
                let scroll = self.scroll.clone();
                self.form.update(cx, |form, cx| form.point(notice.key, Some(scroll), cx));
                cx.notify();
            }
            _ => self.reload_look(window, cx),
        }
    }
}
