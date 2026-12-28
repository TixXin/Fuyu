use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use app_kit::{Lang, form::Value};
use app_shell_core::settings::Language;
use gpui::{Context, SharedString, Window};

use super::{SettingsWindow, Work};
use crate::{
    GeneralSave::{self, Changed, Failed, Saved, Unread},
    IslandError, IslandFailures, Source, Word, desk::island_edit::Failure, language,
};

pub(super) struct Edits {
    readable: bool,
    last: Option<Arc<Step>>,
    mailbox: IslandFailures,
    latest: Arc<AtomicU64>,
    seen: u64,
    notice: Option<Notice>,
}

#[derive(Default)]
struct Step {
    result: OnceLock<GeneralSave<Language>>,
    followed: AtomicBool,
}

struct Notice {
    failure: Arc<Failure>,
    word: Word,
    displayed: SharedString,
}

pub(super) struct Pending {
    original: Option<Language>,
    proposed: Language,
    prior: Option<Arc<Step>>,
    step: Arc<Step>,
    number: u64,
    latest: Arc<AtomicU64>,
    mailbox: IslandFailures,
}

pub(super) struct Reply {
    pending: Pending,
    result: GeneralSave<Language>,
    blocked: bool,
    delivered: bool,
}

impl Pending {
    pub(super) fn save(self, source: &dyn Source) -> Reply {
        let prior = self.prior.as_ref().map_or(Saved, |step| {
            step.result.get().copied().unwrap_or(Failed(None))
        });
        let result = match (prior, self.original) {
            (Saved, Some(original)) => source.set_language_from(original, self.proposed),
            (Saved, None) => Unread,
            (previous, _) => previous,
        };
        let _ = self.step.result.set(result);
        self.latest.fetch_max(self.number, Ordering::Relaxed);
        Reply { pending: self, result, blocked: prior != Saved, delivered: false }
    }
}

impl Reply {
    fn warning(&self) -> Option<Word> {
        match self.result {
            Saved => None,
            Changed(now) if !self.blocked && now == self.pending.proposed => None,
            Changed(_) => Some(Word::SaveConflict),
            Unread => Some(Word::ReadFailed),
            Failed(Some(_)) => Some(Word::NotSaved),
            Failed(None) => Some(Word::SaveUnconfirmed),
        }
    }

    fn failure(&self) -> Arc<Failure> {
        let number = self.pending.number;
        let latest = self.pending.latest.clone();
        let title = [Lang::Zh, Lang::En].map(|lang| {
            let name = Word::AppLanguage.text(lang);
            match self.result {
                Unread | Failed(None) => format!("{name} · {}", Word::ReadFailed.text(lang)),
                _ => name.to_owned(),
            }
        });
        let error = match self.result {
            Changed(_) => IslandError::Conflict,
            Failed(Some(_)) => IslandError::WriteFailed,
            _ => IslandError::Other(String::new()),
        };
        let failure = Arc::new(Failure::new(number, latest.clone(), title.clone(), Some(error)));
        if self.blocked {
            failure.block(number, latest, title);
        }
        failure
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if !self.delivered && !self.pending.step.followed.load(Ordering::Relaxed) {
            self.pending.mailbox.publish(self.warning().map(|_| self.failure()));
        }
    }
}

impl Edits {
    pub(super) fn new(source: &dyn Source) -> Self {
        let mailbox = source.island_failures().unwrap_or_default();
        let (_, latest) = mailbox.begin(language::KEY);
        Self { readable: false, last: None, mailbox, latest, seen: 0, notice: None }
    }

    pub(super) fn closing(&mut self) {
        if let Some(notice) = self.notice.take() {
            self.mailbox.publish([notice.failure]);
        }
    }
}

impl SettingsWindow {
    pub(super) fn read_language(&mut self) -> Option<String> {
        let edits = &mut self.language_edits;
        if edits.last.is_some() {
            return None;
        }
        edits.seen = edits.latest.load(Ordering::Relaxed);
        let (language, trouble) = self.source.language();
        self.language = language;
        edits.readable = trouble.is_none();
        trouble
    }

    pub(super) fn language_work(&mut self, value: &Value) -> Option<Work> {
        self.half_typed.remove(language::KEY);
        let proposed = language::read(value)?;
        let edits = &mut self.language_edits;
        let original = edits.readable.then_some(self.language);
        if original == Some(proposed) {
            return None;
        }
        edits.notice = None;
        let step = Arc::new(Step::default());
        let prior = edits.last.replace(step.clone());
        if let Some(previous) = &prior {
            previous.followed.store(true, Ordering::Relaxed);
        }
        let (number, latest) = edits.mailbox.begin(language::KEY);
        if original.is_some() {
            self.language = proposed;
        }
        Some(Work::Language(Pending {
            original, proposed, prior, step, number, latest, mailbox: edits.mailbox.clone(),
        }))
    }

    pub(super) fn receive_language(&mut self, mut reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        reply.delivered = true;
        if !self.language_edits.last.as_ref().is_some_and(|step| Arc::ptr_eq(step, &reply.pending.step)) {
            self.plugin_views.options.written(reply.warning().is_none(), cx);
            return;
        }
        self.language_edits.last = None;
        if self.read_language().is_some() {
            reply.result = Unread;
        } else if matches!(reply.result, Unread | Failed(None)) && reply.pending.original.is_some() {
            self.language_edits.readable = false;
        } else if reply.warning().is_none() && self.language != reply.pending.proposed {
            reply.result = Changed(self.language);
        }
        self.show_island_failures();
        let warning = reply.warning();
        if let Some(word) = warning {
            let displayed = message(word, self.lang);
            self.problem = Some(displayed.clone());
            self.language_edits.notice = Some(Notice { failure: reply.failure(), word, displayed });
        }
        self.rebuild(window, cx);
        self.plugin_views.options.written(warning.is_none(), cx);
        if warning.is_some() {
            self.plugin_views.options.reloaded(cx);
        }
    }

    pub(super) fn refresh_language_notice(&mut self) {
        if self.language_edits.last.is_none()
            && self.language_edits.latest.load(Ordering::Relaxed) != self.language_edits.seen
        {
            self.read_language();
        }
        if let Some(notice) = &mut self.language_edits.notice
            && self.problem.as_ref() == Some(&notice.displayed)
        {
            notice.displayed = message(notice.word, self.lang);
            self.problem = Some(notice.displayed.clone());
        }
    }
}

fn message(word: Word, lang: Lang) -> SharedString {
    format!("{} · {}", Word::AppLanguage.text(lang), word.text(lang)).into()
}

#[cfg(test)]
mod tests;
