use app_shell_native::Toast;
use tempfile::TempDir;

use super::*;
use crate::{
    ring::Desktop,
    tastes::Tastes,
    toasts::{Post, Slips},
    words::Lang,
};

struct NoToasts;

impl Post for NoToasts {
    fn show(&self, _: Toast) { panic!("审批键不发系统通知") }
    fn close(&self, _: &str) {}
    fn sweep(&self) {}
    fn finish(&self, _: Duration) {}
}

pub(super) struct Feedback {
    host: Desktop,
    changes: CardKeyChanges,
    _home: TempDir,
}

impl Feedback {
    pub(super) fn new(cards: &Cards) -> Self {
        let home = tempfile::tempdir().unwrap();
        let tastes = Tastes::open(home.path().join("settings.json"), unbounded().0);
        let slips = Slips::with(
            Box::new(NoToasts), Box::new(|_, _| None), Box::new(|| None),
            Lang::En, home.path().join("tray.png"),
        );
        let host = Desktop {
            notices: Arc::new(app_shell_settings::Desk::new(tastes.kept())),
            plugins: cards.host.clone(),
            engine: Default::default(),
            events: cards.host.keys.events.clone(),
            card_keys: Arc::clone(&cards.host.keys),
            last_page: tastes.last_page(),
            position: tastes.position(),
            sizes: unbounded().0,
            slips: Arc::new(slips),
            queued: Default::default(),
        };
        let changes = host.card_key_changes();
        Self { host, changes, _home: home }
    }

    #[track_caller]
    pub(super) fn check(&self, target: &CardKeyTarget, raw: CardKeyStatus, shown: CardKeyStatus) {
        assert_eq!(self.host.card_keys.status(target), Some(raw));
        assert_eq!(self.host.card_key_status(target), Some(shown));
    }

    #[track_caller]
    pub(super) fn gone(&self, target: &CardKeyTarget) {
        assert_eq!(self.host.card_keys.status(target), None);
        assert_eq!(self.host.card_key_status(target), None);
    }

    #[track_caller]
    pub(super) fn changed(&mut self) {
        assert_eq!(self.changes.next().now_or_never(), Some(Some(())));
    }

    #[track_caller]
    pub(super) fn quiet(&mut self) {
        assert_eq!(self.changes.next().now_or_never(), None);
    }

    pub(super) fn repeat(&self, cx: &mut TestAppContext, targets: &[CardKeyTarget]) {
        cx.update(|cx| self.host.card_targets(targets, false, cx));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_key_pressed_during_registration_is_not_ready_until_release(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let target = cards.show(cx, "a", &[YES, "Ctrl+F25"]);
    let invalid = cards.host.targets.borrow()[1].clone();
    let mut feedback = Feedback::new(&cards);
    feedback.check(&target, Unavailable, Unavailable);
    feedback.check(&invalid, Invalid, Invalid);
    let (on, finish) = pending_claim(&cards);
    feedback.changed();
    feedback.check(&target, Pending, Pending);
    on(Press::Down);
    feedback.quiet();
    finish(Ok(()));
    feedback.check(&target, Registered, Pending);
    feedback.quiet();
    feedback.repeat(cx, &[target.clone(), invalid.clone()]);
    on(Press::Down);
    feedback.check(&target, Registered, Pending);
    feedback.check(&invalid, Invalid, Invalid);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    feedback.changed();
    feedback.check(&target, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    on(Press::Down);
    feedback.check(&target, Registered, Registered);
    feedback.quiet();
    on(Press::Up);
    feedback.quiet();
    cards.hit(&target);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn a_late_down_with_a_time_before_registration_still_blocks_the_key(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let target = cards.show(cx, "a", &[YES]);
    let (on, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    on(Press::Down);
    on(Press::Up);
    feedback.check(&target, Pending, Pending);
    feedback.quiet();
    let at = Instant::now();
    finish(Ok(()));
    feedback.changed();
    feedback.check(&target, Registered, Registered);
    let key = Accelerator::parse(YES).unwrap();
    let keys = &cards.host.keys;
    let token = Arc::clone(&keys.state().held[&key].token);
    token.pending().push((Press::Down, at));
    keys.deliver(key, &token);
    feedback.changed();
    feedback.check(&target, Registered, Pending);
    on(Press::Down);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    feedback.changed();
    feedback.check(&target, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    cards.hit(&target);
    assert!(cards.inbox.try_recv().is_err());
    feedback.quiet();
}

#[gpui::test]
fn a_replacement_waiting_on_a_late_claim_stays_pending_across_timeout(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    old(Press::Down);
    feedback.check(&first, Pending, Pending);
    feedback.quiet();
    let second = cards.show(cx, "b", &["Control+Option+y"]);
    cx.run_until_parked();
    feedback.gone(&first);
    feedback.check(&second, Pending, Pending);
    feedback.changed();
    finish(Ok(()));
    feedback.check(&second, Pending, Pending);
    feedback.quiet();
    cx.executor().advance_clock(RELEASE_WAIT);
    cx.run_until_parked();
    feedback.gone(&first);
    feedback.check(&second, Registered, Pending);
    feedback.quiet();
    old(Press::Up);
    feedback.check(&second, Registered, Pending);
    feedback.quiet();
    let current = cards.keyboard.on(YES);
    current(Press::Up);
    feedback.changed();
    feedback.check(&second, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    current(Press::Down);
    cards.hit(&second);
    assert!(cards.inbox.try_recv().is_err());
    feedback.quiet();
}

#[gpui::test]
fn a_failed_claim_cannot_release_a_retry_of_the_same_target(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let target = cards.show(cx, "a", &[YES]);
    let (stale, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    stale(Press::Down);
    feedback.check(&target, Pending, Pending);
    feedback.quiet();
    finish(Err(Error::busy("taken")));
    feedback.changed();
    feedback.check(&target, Unavailable, Unavailable);
    assert!(!cards.host.keys.holds(YES));
    feedback.repeat(cx, std::slice::from_ref(&target));
    feedback.changed();
    feedback.check(&target, Registered, Pending);
    stale(Press::Up);
    let on = cards.keyboard.on(YES);
    on(Press::Down);
    feedback.check(&target, Registered, Pending);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Up);
    feedback.changed();
    feedback.check(&target, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    cards.hit(&target);
    assert!(cards.inbox.try_recv().is_err());
    feedback.quiet();
}
