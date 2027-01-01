use std::sync::Arc;

use app_kit::{Lang, form::Value};
use gpui::{Context, SharedString, Window};

use super::{Batch, FreshSettings, Issue, Known, Panel, Report, Trouble, Word, pages};
use crate::{DesktopSave, Source, fresh::kept::read, pages::DESKTOP};

#[cfg(test)]
mod tests;

const LOCKED: &str = "desktop/locked";

pub(super) fn handles(id: &str) -> bool {
    pages::page_of(id) == DESKTOP && pages::field_of(id) == Some(LOCKED)
}

pub(super) fn problem(reason: Word, lang: Lang) -> String {
    match (reason, lang) {
        (Word::NoticeUnchanged, Lang::Zh) => "位置和大小已解锁，无需保存".into(),
        (Word::NoticeUnchanged, Lang::En) => "Widgets already unlocked".into(),
        (_, Lang::Zh) => format!("锁定位置和大小 · {}", reason.text(lang)),
        (_, Lang::En) => format!("Widget lock · {}", reason.text(lang)),
    }
}

pub(super) struct Lock {
    id: SharedString,
    pub(super) read: u64,
    from: bool,
    to: bool,
}

struct Receipt {
    outcome: Result<DesktopSave, Word>,
    now: Option<bool>,
}

impl Lock {
    pub(super) fn current(&self, known: &Known, read: u64) -> bool {
        self.read == read && self.from == known.desktop.settings.locked
    }

    pub(super) fn ready(&self, view: &FreshSettings, batch: &Batch, window: &Window) -> bool {
        view.loaded && !view.asking_quit && view.window == window.window_handle()
            && view.panels.panel == Panel::Changed && view.reading.get() == batch.read
            && view.plugin_edit.has_read(batch.read) && self.current(&view.known, batch.read)
            && (batch.report.undo || view.panels.listed(&self.id) && self.listed(view))
    }

    fn listed(&self, view: &FreshSettings) -> bool {
        matches!(view.panels.index.usual(&self.id).as_slice(),
            [(key, [Value::Flag(to), Value::Flag(from)])]
                if key == LOCKED && *to == self.to && *from == self.from)
    }

    fn send(&self, source: &dyn Source) -> Receipt {
        let Ok(original) = read(source.desktop()) else {
            return Receipt { outcome: Err(Word::ReadFailed), now: None };
        };
        if original.settings.locked != self.from {
            return Receipt { outcome: Ok(DesktopSave::Conflict), now: Some(original.settings.locked) };
        }
        let mut proposed = original.clone();
        proposed.settings.locked = self.to;
        let outcome = source.set_desktop_from(&original, &proposed).map_err(|_| Word::NotApplied);
        let now = read(source.desktop()).ok().map(|saved| saved.settings.locked);
        Receipt { outcome, now }
    }
}

impl Report {
    pub(super) fn expire_lock(&mut self, lock: Lock, reason: Word) {
        self.expired += 1;
        self.issues.push(Issue {
            id: lock.id, label: None, status: Word::RestoreExpired, reason,
        });
    }
}

impl Batch {
    pub(super) fn collect_lock(&mut self, view: &FreshSettings, id: SharedString) {
        let lock = Lock { id, read: self.read, from: view.known.desktop.settings.locked, to: false };
        if self.queue.lock.is_none() && lock.from != lock.to && lock.listed(view) {
            self.queue.lock = Some(lock);
        } else {
            self.miss_lock(lock);
        }
    }

    pub(super) fn miss_lock(&mut self, lock: Lock) {
        if self.report.undo {
            self.report.expire_lock(lock, Word::SidebarChanged);
        } else {
            self.report.miss(lock.id, Trouble::Skip(Word::GeneralListChanged));
        }
    }

    fn receive_lock(&mut self, lock: Lock, receipt: Receipt, current: bool) {
        let reason = match receipt.outcome {
            Ok(DesktopSave::Saved) if current && receipt.now == Some(lock.to) => {
                self.report.done += 1;
                if !self.report.undo {
                    self.saved.lock = Some(Lock { from: lock.to, to: lock.from, ..lock });
                }
                return;
            }
            Ok(DesktopSave::Saved) => {
                self.report.unconfirmed += 1;
                self.report.issues.push(Issue {
                    id: lock.id, label: None, status: Word::RestoreUnconfirmed, reason: Word::NoticeAfterWrite,
                });
                return;
            }
            Ok(DesktopSave::Unchanged | DesktopSave::Conflict) if self.report.undo => {
                self.report.expire_lock(lock, Word::GeneralUndoExpired);
                return;
            }
            Ok(DesktopSave::Unchanged) => Word::NoticeUnchanged,
            Ok(DesktopSave::Conflict) => Word::GeneralOtherWindow,
            Err(why) => why,
        };
        self.report.miss(lock.id, Trouble::Skip(reason));
    }
}

impl FreshSettings {
    pub(super) fn send_sidebar_lock(
        &mut self, mut batch: Batch, lock: Lock, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let operation = self.panels.restore.operation;
        let active = Arc::downgrade(&batch.active);
        batch.sending = true;
        self.panels.restore.run = Some(batch);
        self.changes += 1;
        let serial = self.changes;
        self.save(move |source| {
            active.upgrade()?;
            let receipt = lock.send(source);
            Some((lock, receipt))
        }, move |view, reply, window, cx| {
            let Some((lock, receipt)) = reply else { return };
            let current = view.changes == serial && view.plugin_edit.has_read(lock.read)
                && lock.current(&view.known, view.reading.get());
            if current && let Some(now) = receipt.now && now != lock.from {
                view.known.desktop.settings.locked = now;
                if view.at == DESKTOP {
                    view.fill(window, cx);
                }
                view.panels.look_again(cx);
            }
            if view.panels.restore.operation != operation { return; }
            let Some(mut batch) = view.panels.restore.run.take() else { return };
            batch.sending = false;
            batch.receive_lock(lock, receipt, current);
            view.continue_restore(batch, window, cx);
        }, window, cx);
        cx.notify();
    }
}
