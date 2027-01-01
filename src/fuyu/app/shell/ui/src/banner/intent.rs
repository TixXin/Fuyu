use std::time::Instant;

use app_kit::{Lang, Word as KitWord};
use gpui::{SharedString, px};

use super::{Answer, Card, labels};
use crate::{host::AnswerOutcome, words::{Word, close_with}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Hovered {
    Close,
    Answer(usize),
}

pub(super) fn close_name(buttons: &[Answer], action: Option<&str>, lang: Lang) -> (SharedString, bool) {
    let Some(action) = action else { return (Word::Dismiss.shared(lang), false) };
    let mut matches = buttons.iter().filter(|button| button.action == action);
    if let Some(button) = matches.next()
        && matches.next().is_none()
        && !action.trim().is_empty()
        && !button.label.trim().is_empty()
        && !buttons.iter().any(|other| other.action.trim() == button.label.trim())
        && buttons.iter().filter(|other| other.label == button.label).count() == 1
    {
        (close_with(&labels::name(button), lang), labels::complete(button))
    } else {
        (Word::Close.shared(lang), false)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reason {
    Confirm,
    Read,
    Lists,
    AtEnd,
    Wait,
    Disabled,
    Busy,
    Conflict,
    Unavailable,
}

impl Reason {
    pub fn is_shortcut(self) -> bool {
        matches!(self, Self::Conflict | Self::Unavailable)
    }

    pub fn text(self, lang: Lang) -> &'static str {
        match self {
            Self::Read => Word::ReadToEnd.text(lang),
            Self::Lists => match lang {
                Lang::Zh => "请读完清单",
                Lang::En => "Read all lists",
            },
            Self::Wait => Word::WaitBriefly.text(lang),
            Self::AtEnd => Word::AtEndWait.text(lang),
            Self::Disabled => Word::AnswerDisabled.text(lang),
            Self::Busy => KitWord::Busy.text(lang),
            Self::Confirm => Word::ConfirmAgain.text(lang),
            Self::Conflict => Word::CardKeyConflict.text(lang),
            Self::Unavailable => Word::CardKeyUnavailable.text(lang),
        }
    }
}

impl Card<'_> {
    pub(super) fn reason(&self, button: &Answer, at: Instant, asking: bool) -> Option<Reason> {
        if button.busy {
            return Some(Reason::Busy);
        }
        if button.disabled {
            return Some(Reason::Disabled);
        }
        if button.after_reading && !self.is_read {
            return if self.has_more {
                Some(Reason::Read)
            } else {
                (self.notice.banner.has_view && self.scroll.shown_at.is_some()).then_some(Reason::Lists)
            };
        }
        if at < self.scroll.ready_at(button)? {
            let at_end = button.after_reading && !self.has_more
                && self.scroll.handle.max_offset().y > px(0.0);
            return Some(if at_end { Reason::AtEnd } else { Reason::Wait });
        }
        asking.then_some(Reason::Confirm)
    }

    pub(super) fn hint(
        &self,
        hints: &[(usize, Reason)],
        hovered: Option<usize>,
    ) -> Option<(Option<usize>, Reason)> {
        let &(index, reason) = hints.iter()
            .min_by_key(|&&(index, reason)| (reason != Reason::Confirm, hovered != Some(index), reason))?;
        let buttons = &self.notice.banner.buttons;
        let all_wait = reason == Reason::Wait && hints.len() == buttons.len()
            && hints.iter().all(|(_, why)| *why == reason);
        Some(((!all_wait).then_some(index), reason))
    }
}

pub(crate) fn answer_words(outcome: Option<AnswerOutcome>, lang: Lang) -> &'static str {
    let (zh, en) = match outcome {
        None => ("正在送出…", "Sending…"),
        Some(AnswerOutcome::NotQueued) => ("没送出，可以再点一次", "Not sent. Try again"),
        Some(AnswerOutcome::Unknown) => ("结果不明，点按钮查询", "Unknown. Press to check"),
        Some(AnswerOutcome::Queued) => ("答复已排队", "Reply queued"),
        Some(AnswerOutcome::Stale) => ("这次答复已失效", "This reply expired"),
    };
    match lang {
        Lang::Zh => zh,
        Lang::En => en,
    }
}
