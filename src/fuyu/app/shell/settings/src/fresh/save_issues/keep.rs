use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use app_kit::Lang;
use futures::channel::oneshot;
use gpui::{AppContext, Context, SharedString, Window};

use super::{FreshSettings, GENERAL, Known, Review, SaveId, SaveSnapshot, Setting, pending};
use crate::{
    AtLogin, Source,
    desk::save_issues::{KeepResult, Preference},
    fresh::try_update::TryUpdate,
    spec::text,
};

pub(super) enum Problem {
    Changed,
    Unread,
}

impl Problem {
    pub(super) fn words(&self, lang: Lang) -> (SharedString, SharedString) {
        match self {
            Self::Changed => (
                text(lang, "当前值已变", "Value changed"),
                text(lang, "请核对新值。这次保留没有改动设置。", "Check the new value. No settings were changed."),
            ),
            Self::Unread => (
                text(lang, "无法核对", "Could not verify"),
                text(lang, "请重新读取。这次保留没有改动设置。", "Reload to check the value. No settings were changed."),
            ),
        }
    }
}

struct Attempt {
    shown: Arc<SaveSnapshot>,
    id: SaveId,
    value: Setting,
    active: AtomicBool,
}

pub(super) struct Pending {
    attempt: Arc<Attempt>,
    ready: Option<oneshot::Sender<()>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.attempt.active.store(false, Ordering::Release);
    }
}

impl Review {
    pub(super) fn cancel_keep(&mut self) {
        self.generation += 1;
        if let Some(keep) = self.keeping.take() {
            self.checking = keep.ready.is_some();
        }
    }

    pub(super) fn checked_keep(&mut self, known: &Known) {
        let Some(keep) = &mut self.keeping else {
            self.checking = false;
            return;
        };
        let ready = keep.ready.take();
        let attempt = &keep.attempt;
        if !self.open || !Arc::ptr_eq(&self.shown, &attempt.shown)
            || !Arc::ptr_eq(&self.log.view(), &attempt.shown) || pending(&self.shown, attempt.value.key())
        {
            self.cancel_keep();
            return;
        }
        let now = attempt.value.current(known);
        if now != Some(attempt.value) {
            let problem = if now.is_some() { Problem::Changed } else { Problem::Unread };
            self.feedback.insert(attempt.id.number(), problem);
            self.cancel_keep();
            return;
        }
        if let Some(ready) = ready {
            let _ = ready.send(());
        }
    }
}

enum Checked {
    Preference(KeepResult),
    Login(Option<AtLogin>),
}

impl Attempt {
    fn confirm(&self, source: &dyn Source) -> Checked {
        let expected = match self.value {
            Setting::Language(language) => Preference::Language(language),
            Setting::Show(on) => Preference::IslandShown(on),
            Setting::Login(_) => return Checked::Login(match source.login_saves() {
                Some(login) => login.now(),
                None => source.facts().at_login,
            }),
        };
        let Some(desk) = source.review_desk() else { return Checked::Preference(KeepResult::Unread) };
        Checked::Preference(desk.keep_shown(&self.shown, &self.id, expected, &self.active))
    }
}

impl FreshSettings {
    pub(super) fn keep_current(
        &mut self,
        shown: Arc<SaveSnapshot>,
        id: SaveId,
        value: Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(review) = &mut self.issues else { return };
        let attempt = Arc::new(Attempt { shown, id, value, active: AtomicBool::new(true) });
        let (ready, read) = oneshot::channel();
        review.generation += 1;
        review.checking = true;
        review.feedback.remove(&attempt.id.number());
        review.keeping = Some(Pending { attempt: attempt.clone(), ready: Some(ready) });
        let source = self.source.clone();
        self.reload(cx);
        cx.spawn_in(window, async move |this, cx| {
            if read.await.is_err() || !attempt.active.load(Ordering::Acquire) {
                return;
            }
            let check = attempt.clone();
            let result = cx.background_spawn(async move { check.confirm(&*source) }).await;
            this.try_update_in(cx, |this, window, cx| this.finish_keep(&attempt, result, window, cx));
        }).detach();
    }

    fn finish_keep(&mut self, attempt: &Arc<Attempt>, result: Checked, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        if !review.open || !review.keeping.as_ref().is_some_and(|keep| Arc::ptr_eq(&keep.attempt, attempt)) {
            return;
        }
        review.cancel_keep();
        if !Arc::ptr_eq(&attempt.shown, &review.log.view()) || self.general.saving(attempt.value.key()) {
            return;
        }
        let problem = match result {
            Checked::Preference(KeepResult::Confirmed) => return,
            Checked::Login(Some(now)) if Setting::Login(now) == attempt.value => {
                review.log.acknowledge_shown(&attempt.shown, &attempt.id);
                return;
            }
            Checked::Login(Some(now)) => {
                Arc::make_mut(&mut self.known.facts).at_login = Some(now);
                Problem::Changed
            }
            Checked::Preference(KeepResult::Changed(Preference::Language(now))) => {
                self.known.language = now;
                Problem::Changed
            }
            Checked::Preference(KeepResult::Changed(Preference::IslandShown(on))) => {
                self.known.island_off = !on;
                Problem::Changed
            }
            Checked::Login(None) | Checked::Preference(KeepResult::Unread | KeepResult::Stale) => {
                match attempt.value {
                    Setting::Language(_) => self.known.language_error = Some(String::new()),
                    Setting::Show(_) => self.known.visibility_error = Some(String::new()),
                    Setting::Login(_) => Arc::make_mut(&mut self.known.facts).at_login = None,
                }
                Problem::Unread
            }
        };
        review.feedback.insert(attempt.id.number(), problem);
        review.changed.insert(attempt.id.number());
        self.general.reloaded(&self.known);
        if self.at == GENERAL {
            self.fill(window, cx);
        }
        cx.notify();
    }
}
