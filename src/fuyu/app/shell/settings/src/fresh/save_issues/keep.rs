use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use futures::channel::oneshot;
use gpui::{AppContext, Context, Window};

use super::{FreshSettings, GENERAL, Known, Review, SaveId, SaveSnapshot, Setting, pending};
use crate::{
    AtLogin, Source,
    desk::save_issues::{KeepResult, Preference},
    fresh::try_update::TryUpdate,
};

pub(super) enum Problem {
    ListChanged,
    Changed(Setting),
    Unread(Setting),
}

impl Problem {
    pub(super) fn current(&self, known: &Known) -> bool {
        match self {
            Self::ListChanged => true,
            Self::Changed(value) => value.current(known) == Some(*value),
            Self::Unread(value) => value.current(known).is_none(),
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
    pub(super) fn recheck(&mut self) {
        self.cancel_keep();
        self.feedback.retain(|_, problem| !matches!(problem, Problem::ListChanged));
        self.checking = true;
    }

    pub(super) fn list_changed(&mut self, latest: &SaveSnapshot) {
        if self.open && let Some(keep) = &self.keeping
            && keep.attempt.active.load(Ordering::Acquire)
            && latest.entries.iter().filter(super::attention).any(|entry| entry.id == keep.attempt.id)
        {
            self.feedback.insert(keep.attempt.id.number(), Problem::ListChanged);
        }
        self.cancel_keep();
    }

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
        let latest = self.log.view();
        if !Arc::ptr_eq(&latest, &attempt.shown) {
            self.list_changed(&latest);
            return;
        }
        if !self.open || !Arc::ptr_eq(&self.shown, &attempt.shown) || pending(&self.shown, attempt.value.key()) {
            self.cancel_keep();
            return;
        }
        let now = attempt.value.current(known);
        if now != Some(attempt.value) {
            let problem = now.map_or(Problem::Unread(attempt.value), Problem::Changed);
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
        let latest = review.log.view();
        if !Arc::ptr_eq(&attempt.shown, &latest) {
            review.list_changed(&latest);
            cx.notify();
            return;
        }
        if self.general.saving(attempt.value.key()) {
            review.cancel_keep();
            cx.notify();
            return;
        }
        let problem = match result {
            Checked::Preference(KeepResult::Confirmed) => {
                review.cancel_keep();
                return;
            }
            Checked::Login(Some(now)) if Setting::Login(now) == attempt.value => {
                if review.log.acknowledge_shown(&attempt.shown, &attempt.id) {
                    review.cancel_keep();
                } else {
                    review.list_changed(&review.log.view());
                }
                cx.notify();
                return;
            }
            Checked::Login(Some(now)) => {
                Arc::make_mut(&mut self.known.facts).at_login = Some(now);
                Problem::Changed(Setting::Login(now))
            }
            Checked::Preference(KeepResult::Changed(Preference::Language(now))) => {
                self.known.language = now;
                Problem::Changed(Setting::Language(now))
            }
            Checked::Preference(KeepResult::Changed(Preference::IslandShown(on))) => {
                self.known.island_off = !on;
                Problem::Changed(Setting::Show(on))
            }
            Checked::Login(None) | Checked::Preference(KeepResult::Unread | KeepResult::Stale) => {
                match attempt.value {
                    Setting::Language(_) => self.known.language_error = Some(String::new()),
                    Setting::Show(_) => self.known.visibility_error = Some(String::new()),
                    Setting::Login(_) => Arc::make_mut(&mut self.known.facts).at_login = None,
                }
                Problem::Unread(attempt.value)
            }
        };
        review.cancel_keep();
        review.feedback.insert(attempt.id.number(), problem);
        review.changed.insert(attempt.id.number());
        self.general.reloaded(&self.known);
        if self.at == GENERAL {
            self.fill(window, cx);
        }
        cx.notify();
    }
}
