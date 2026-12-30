use std::sync::Arc;

use gpui::{Context, Window};

use super::{
    AtLogin, Change, FreshSettings, GENERAL, LoginOutcome, LoginReceipt, Order, SaveId, SaveOutcome,
    SaveRequest, Setting, lock, startup,
};

#[derive(Default)]
pub(super) struct Sequence {
    written: Option<Setting>,
}

impl Sequence {
    pub(super) fn before(&self, original: Setting) -> Setting {
        self.written.unwrap_or(original)
    }

    pub(super) fn saved(&self, change: Change) -> bool {
        change.from != change.to && self.written == Some(change.to)
    }

    pub(super) fn wrote(&mut self, to: Setting) {
        self.written = Some(to);
    }

    pub(super) fn record(&mut self, change: Change, reply: Option<&LoginReceipt>, current: bool) -> SaveOutcome {
        let Some(reply) = reply else { return SaveOutcome::Cancelled };
        if reply.result == LoginOutcome::Saved && reply.now.map(Setting::Login) == Some(change.to) {
            self.written = Some(change.to);
        }
        match reply.result {
            LoginOutcome::Superseded => SaveOutcome::Cancelled,
            LoginOutcome::Saved | LoginOutcome::Unchanged if !current => SaveOutcome::Cancelled,
            LoginOutcome::Saved => SaveOutcome::Saved,
            LoginOutcome::Unchanged if self.saved(change) => SaveOutcome::Saved,
            LoginOutcome::Unchanged => SaveOutcome::Cancelled,
            _ => SaveOutcome::NeedsCheck,
        }
    }
}

impl FreshSettings {
    pub(super) fn begin_login(
        &mut self,
        mut change: Change,
        retry: Option<&SaveId>,
        checked: bool,
    ) -> Option<(Order, Option<SaveRequest>)> {
        let Setting::Login(from) = change.from else { return None };
        let on = change.to == Setting::Login(AtLogin::On);
        let saves = self.source.login_saves()?;
        let previous = self.general.changing_login();
        let sequence = previous.map(|order| Arc::clone(&order.sequence)).unwrap_or_default();
        let publication = lock(&sequence);
        if !self.login_current() {
            return None;
        }
        let next = if let Some(order) = previous {
            if order.id.is_some() != self.issues.is_some() {
                return None;
            }
            if let Some(id) = &order.id {
                let shown = self.source.save_issues()?.view();
                if shown.omitted_pending != 0 || !shown.entries.iter().any(|entry| entry.id == *id) {
                    return None;
                }
            }
            change.from = order.change.from;
            Some(saves.begin_after(&order.request, on)?)
        } else {
            None
        };
        let registration = match &mut self.issues {
            Some(review) => Some(review.register(change, retry, previous.and_then(|order| order.id.as_ref()))?),
            None if retry.is_some() => return None,
            None => None,
        };
        let request = match next {
            Some(request) => request,
            None if checked => saves.begin_checked(from, on),
            None => saves.begin(from, on),
        };
        drop(publication);
        let id = registration.as_ref().map(SaveRequest::id);
        let order = Order { request, change, id, visible: true, checked, sequence };
        Some((order, registration))
    }

    pub(super) fn read_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.general.changing_login().is_some() || !self.general.reading.insert(startup::KEY.into()) {
            return;
        }
        if self.at == GENERAL {
            self.fill(window, cx);
        }
        let request = self.general.login.as_ref().map(|order| order.request.clone());
        let legacy = request.is_none();
        self.save(
            move |source| match source.login_saves() {
                Some(saves) => saves.now(),
                None if legacy => source.facts().at_login,
                None => None,
            },
            move |this, now, window, cx| {
                if this.general.login.as_ref().map(|order| &order.request) != request.as_ref()
                    || !this.general.reading.remove(startup::KEY)
                {
                    return;
                }
                if !this.login_current() {
                    this.general.clear_login_feedback();
                    this.general.login = None;
                }
                Arc::make_mut(&mut this.known.facts).at_login = now;
                this.show_login(window, cx);
            },
            window,
            cx,
        );
    }

    pub(super) fn show_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.general.reconcile(&self.known);
        if self.at == GENERAL {
            self.fill(window, cx);
        }
        self.panels.look_again(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use app_kernel::Preferences;
    use app_kit::{Spec, Theme, form::{FormEvent, Value}, install};
    use gpui::TestAppContext;

    use super::*;
    use crate::{AtLogin::{Off, On}, Desk, LoginItem, OpenFresh, Source};

    struct Item {
        initial: AtLogin,
        writes: Mutex<Vec<bool>>,
        denied: bool,
    }

    impl LoginItem for Item {
        fn now(&self) -> Option<AtLogin> {
            if self.denied {
                return Some(self.initial);
            }
            Some(match lock(&self.writes).last() {
                Some(true) => On,
                Some(false) => Off,
                None => self.initial,
            })
        }

        fn set(&self, on: bool) -> Result<(), String> {
            lock(&self.writes).push(on);
            if self.denied { Err("denied".into()) } else { Ok(()) }
        }
    }

    fn switch(on: bool) -> FormEvent {
        FormEvent::Change { key: startup::KEY.into(), value: Value::Flag(on) }
    }

    enum Handoff {
        Reverse,
        Three,
        Denied,
        Taken,
    }

    fn reverse(cx: &mut TestAppContext, initial: AtLogin, handoff: Handoff) {
        let denied = matches!(handoff, Handoff::Denied);
        let taken = matches!(handoff, Handoff::Taken);
        let third = matches!(handoff, Handoff::Three);
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let desk = Arc::new(Desk::new(kept.clone()));
        let item = Arc::new(Item { initial, writes: Mutex::default(), denied });
        desk.login_ready(item.clone());
        let log = desk.save_issues().unwrap();
        let opened = OpenFresh { source: desk.clone(), kept, island: None };
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let (shown, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
        cx.run_until_parked();
        let enable = initial == Off;
        let first = shown.update_in(cx, |view, window, cx| {
            view.go(GENERAL.into(), window, cx);
            view.general_event(&switch(enable), window, cx);
            let order = view.general.changing_login().unwrap();
            let first = order.id.clone().unwrap();
            let reply = order.save(&*desk, None).unwrap();
            assert_eq!(reply.result == LoginOutcome::Saved, !denied);
            assert!(first.completion().is_none());
            if taken {
                assert!(desk.login_saves().unwrap().take(&reply));
            }
            view.general_event(&switch(!enable), window, cx);
            if third {
                view.general_event(&switch(enable), window, cx);
            }
            first
        });
        cx.run_until_parked();
        let entries = &log.view().entries;
        assert!(entries.iter().all(|entry| entry.outcome.is_some()));
        if denied {
            assert_eq!(first.completion().unwrap().1, SaveOutcome::NeedsCheck);
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].id, first);
        } else {
            assert!(entries.iter().all(|entry| !entry.outcome.unwrap().needs_attention()));
            assert_eq!(entries.last().unwrap().outcome, Some(SaveOutcome::Saved));
        }
        let expected = if matches!(handoff, Handoff::Reverse) { vec![enable, !enable] } else { vec![enable] };
        assert_eq!(*lock(&item.writes), expected);
        shown.read_with(cx, |view, _| {
            assert_eq!(view.known.facts.at_login, item.now());
            assert_eq!(view.general.undo.map(|undo| undo.to), third.then_some(Setting::Login(initial)));
            assert!(!view.general.saving(startup::KEY));
        });
    }

    #[gpui::test]
    fn a_completed_enable_can_be_reversed_before_publication(cx: &mut TestAppContext) {
        reverse(cx, Off, Handoff::Reverse);
    }

    #[gpui::test]
    fn a_completed_disable_can_be_reversed_before_publication(cx: &mut TestAppContext) {
        reverse(cx, On, Handoff::Reverse);
    }

    #[gpui::test]
    fn three_choices_keep_one_undo_for_the_confirmed_write(cx: &mut TestAppContext) {
        reverse(cx, Off, Handoff::Three);
    }

    #[gpui::test]
    fn a_refused_reversal_keeps_the_original_failure(cx: &mut TestAppContext) {
        reverse(cx, Off, Handoff::Denied);
    }

    #[gpui::test]
    fn a_taken_receipt_cannot_be_replaced_or_replayed(cx: &mut TestAppContext) {
        reverse(cx, On, Handoff::Taken);
    }

    #[test]
    fn an_external_change_seen_by_a_superseded_read_is_not_a_saved_edit() {
        let item = Arc::new(Item { initial: On, writes: Mutex::default(), denied: false });
        let saves = crate::LoginSaves::new(item.clone());
        let first = saves.begin(Off, true);
        let second = saves.begin_after(&first, false).unwrap();
        let third = saves.begin_after(&second, true).unwrap();
        let mut sequence = Sequence::default();
        let change = Change { from: Setting::Login(Off), to: Setting::Login(On), undo: false };
        let before = saves.save(&first);
        let latest = saves.save(&third);
        assert_eq!(sequence.record(change, Some(&before), false), SaveOutcome::Cancelled);
        assert_eq!(sequence.record(change, Some(&latest), true), SaveOutcome::Cancelled);
        assert!(!sequence.saved(change));
        assert!(lock(&item.writes).is_empty());
    }
}
