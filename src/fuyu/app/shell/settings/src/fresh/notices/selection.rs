use std::sync::Arc;

use gpui::{AppContext, Context, SharedString, Window};

use super::{Attempt, Change, FreshSettings, Issue, NoticeReceipt, NoticeSnapshot, Snapshot, Word};
use crate::fresh::try_update::TryUpdate;

#[derive(Clone)]
struct Check {
    key: SharedString,
    change: Change,
    request: u64,
    page: SharedString,
    reading: u64,
}

struct Basis {
    raw: Arc<NoticeSnapshot>,
    written: u64,
    changes: u64,
}

impl Basis {
    fn accept(self, view: &mut FreshSettings, latest: Snapshot) -> bool {
        let page = &mut view.notices;
        if !page.saving.is_empty() || page.checking.values().any(|&request| request > self.changes) {
            return false;
        }
        let current = &mut view.known.notices;
        if current.raw.as_ref().is_some_and(|raw| Arc::ptr_eq(raw, &self.raw)) {
            *current = latest;
            page.checked_through = self.changes;
            return true;
        }
        page.latest > self.written || page.checked_through > self.changes
    }
}

impl Check {
    fn active(&self, view: &mut FreshSettings) -> bool {
        let page = &mut view.notices;
        if page.checking.get(&self.key) != Some(&self.request) {
            return false;
        }
        if view.at != self.page || view.reading.get() != self.reading || page.reading
            || view.flushing.is_some() || page.saving.contains_key(&self.key)
            || page.attempts.get(&self.key).is_some_and(|attempt| !matches!(attempt.result, Some(Ok(_))))
        {
            page.checking.remove(&self.key);
            return false;
        }
        true
    }

    fn finish(&self, view: &mut FreshSettings, window: &mut Window, cx: &mut Context<FreshSettings>) {
        let page = &mut view.notices;
        page.checking.remove(&self.key);
        let current = &view.known.notices;
        let result = if let Err(reason) = current.check(&self.change) {
            Err(Issue::Blocked(reason))
        } else if current.matches(&self.change.target) {
            Ok(NoticeReceipt::Unchanged)
        } else {
            Err(Issue::SelectionChanged)
        };
        if self.request == view.changes || result.is_err() {
            let attempt = Attempt { change: self.change.clone(), result: None, confirmed: false };
            page.attempts.insert(self.key.clone(), attempt);
            page.finish(&self.key, result, current);
        } else {
            page.reconcile(current);
        }
        view.fill(window, cx);
        view.panels.look_again(cx);
    }

    fn run(self, view: &mut FreshSettings, retry: bool, window: &mut Window, cx: &mut Context<FreshSettings>) {
        let writing = view.writing.clone();
        let source = Arc::clone(&view.source);
        cx.spawn_in(window, async move |this, cx| {
            writing.await;
            let basis = this.try_update_in(cx, |view, window, cx| {
                if !self.active(view) {
                    return None;
                }
                if !view.notices.saving.is_empty() {
                    self.retry_or_stop(retry, view, window, cx);
                    return None;
                }
                let current = &view.known.notices;
                if current.check(&self.change).is_err() {
                    self.finish(view, window, cx);
                    return None;
                }
                Some(Basis {
                    raw: current.raw.clone()?,
                    written: view.notices.latest,
                    changes: view.changes,
                })
            });
            let Some(Some(basis)) = basis else { return };
            let latest = cx.background_spawn(async move { Snapshot::read(source.as_ref()) }).await;
            this.try_update_in(cx, |view, window, cx| {
                if !self.active(view) {
                    return;
                }
                if basis.accept(view, latest) {
                    self.finish(view, window, cx);
                } else {
                    self.retry_or_stop(retry, view, window, cx);
                }
            });
        }).detach();
    }

    fn retry_or_stop(
        &self, retry: bool, view: &mut FreshSettings, window: &mut Window, cx: &mut Context<FreshSettings>,
    ) {
        if retry {
            self.clone().run(view, false, window, cx);
        } else {
            view.notices.checking.remove(&self.key);
            let lang = app_kit::Theme::of(cx).lang;
            let title = self.change.decision_title(&view.known.notices, lang);
            let wanted = Word::NoticeWanted.text(lang).replace("{}", &self.change.target.label(lang));
            view.say_note(format!("{title} · {wanted}").into(), Word::NoticeSnapshotMissing, cx);
        }
    }
}

impl FreshSettings {
    pub(super) fn check_selection(
        &mut self, key: SharedString, change: Change,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.changes += 1;
        self.notices.checking.insert(key.clone(), self.changes);
        let check = Check {
            key, change, request: self.changes, page: self.at.clone(), reading: self.reading.get(),
        };
        check.run(self, true, window, cx);
    }
}
