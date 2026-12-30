use super::*;

mod entry;

pub(super) struct Incoming<'a>(&'a Listener);

impl Incoming<'_> {
    pub(super) fn push(&self, (press, at): (Press, Instant)) {
        if let Some(edge) = self.0.input.enter(press, || at) {
            self.0.enqueue(edge);
        }
    }
}

impl Listener {
    pub(super) fn pending(&self) -> Incoming<'_> {
        Incoming(self)
    }

    fn observe(&self, press: Press) {
        self.pending().push((press, Instant::now()));
    }
}

fn listener(cards: &Cards) -> (Accelerator, Arc<Listener>) {
    let key = Accelerator::parse(YES).unwrap();
    let token = Arc::clone(&cards.host.keys.state().held[&key].token);
    (key, token)
}

#[track_caller]
fn quiet(cards: &mut Cards, feedback: &mut Feedback, target: &CardKeyTarget, raw: CardKeyStatus) {
    feedback.check(target, raw, Pending);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
}

fn only_a_fresh_press_answers(
    cards: &mut Cards,
    feedback: &mut Feedback,
    target: &CardKeyTarget,
    old: &OnPress,
) {
    let current = cards.keyboard.on(YES);
    assert!(!Arc::ptr_eq(old, &current));
    old(Press::Up);
    quiet(cards, feedback, target, Registered);
    current(Press::Down);
    current(Press::Down);
    quiet(cards, feedback, target, Registered);
    current(Press::Up);
    feedback.check(target, Registered, Registered);
    feedback.changed();
    assert!(cards.inbox.try_recv().is_err());
    current(Press::Up);
    feedback.quiet();
    current(Press::Down);
    cards.hit(target);
    old(Press::Up);
    current(Press::Down);
    current(Press::Up);
    feedback.check(target, Registered, Registered);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
}

fn down_after_replacement(cx: &mut TestAppContext, result: Result<()>) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    quiet(&mut cards, &mut feedback, &first, Pending);
    let second = cards.show(cx, "b", &["Control+Option+y"]);
    cx.run_until_parked();
    feedback.gone(&first);
    feedback.check(&second, Pending, Pending);
    feedback.changed();
    old(Press::Down);
    quiet(&mut cards, &mut feedback, &second, Pending);
    old(Press::Down);
    feedback.repeat(cx, std::slice::from_ref(&second));
    quiet(&mut cards, &mut feedback, &second, Pending);
    finish(result);
    feedback.gone(&first);
    quiet(&mut cards, &mut feedback, &second, Registered);
    feedback.repeat(cx, std::slice::from_ref(&second));
    quiet(&mut cards, &mut feedback, &second, Registered);
    only_a_fresh_press_answers(&mut cards, &mut feedback, &second, &old);
}

#[gpui::test]
fn a_down_after_replacement_survives_a_successful_claim(cx: &mut TestAppContext) {
    down_after_replacement(cx, Ok(()));
}

#[gpui::test]
fn a_down_after_replacement_survives_a_failed_claim(cx: &mut TestAppContext) {
    down_after_replacement(cx, Err(Error::busy("taken")));
}

#[gpui::test]
fn a_release_before_the_replaced_claim_finishes_counts(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    let second = cards.show(cx, "b", &[YES]);
    feedback.changed();
    feedback.gone(&first);
    old(Press::Down);
    quiet(&mut cards, &mut feedback, &second, Pending);
    let (key, token) = listener(&cards);
    token.observe(Press::Up);
    quiet(&mut cards, &mut feedback, &second, Pending);
    finish(Ok(()));
    feedback.check(&second, Registered, Registered);
    feedback.changed();
    cards.host.keys.deliver(key, &token);
    old(Press::Down);
    feedback.check(&second, Registered, Registered);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&second);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn finishing_the_first_claim_sees_a_down_before_its_callback_takes_the_lock(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (on, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    token.observe(Press::Down);
    quiet(&mut cards, &mut feedback, &first, Pending);
    finish(Ok(()));
    quiet(&mut cards, &mut feedback, &first, Registered);
    cards.host.keys.deliver(key, &token);
    on(Press::Down);
    quiet(&mut cards, &mut feedback, &first, Registered);
    on(Press::Up);
    feedback.changed();
    feedback.check(&first, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    cards.hit(&first);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn returning_to_the_same_target_cannot_replay_an_incoming_down(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    let second = cards.show(cx, "b", &[YES]);
    feedback.gone(&first);
    feedback.check(&second, Pending, Pending);
    feedback.changed();
    let (key, token) = listener(&cards);
    token.observe(Press::Down);
    token.observe(Press::Up);
    token.observe(Press::Down);
    feedback.repeat(cx, std::slice::from_ref(&first));
    feedback.changed();
    feedback.gone(&second);
    quiet(&mut cards, &mut feedback, &first, Pending);
    finish(Ok(()));
    quiet(&mut cards, &mut feedback, &first, Registered);
    cards.host.keys.deliver(key, &token);
    quiet(&mut cards, &mut feedback, &first, Registered);
    only_a_fresh_press_answers(&mut cards, &mut feedback, &first, &old);
}

#[gpui::test]
fn a_failure_after_withdrawal_keeps_the_down_but_not_the_old_callback(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let target = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    feedback.repeat(cx, &[]);
    feedback.gone(&target);
    feedback.changed();
    let (key, token) = listener(&cards);
    token.observe(Press::Down);
    feedback.gone(&target);
    feedback.quiet();
    feedback.repeat(cx, std::slice::from_ref(&target));
    feedback.changed();
    quiet(&mut cards, &mut feedback, &target, Pending);
    finish(Err(Error::busy("taken")));
    quiet(&mut cards, &mut feedback, &target, Registered);
    cards.host.keys.deliver(key, &token);
    quiet(&mut cards, &mut feedback, &target, Registered);
    only_a_fresh_press_answers(&mut cards, &mut feedback, &target, &old);
}

#[gpui::test]
fn switching_ready_cards_sees_a_down_before_its_callback_takes_the_lock(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let on = cards.keyboard.on(YES);
    let (key, token) = listener(&cards);
    token.observe(Press::Down);
    feedback.check(&first, Registered, Registered);
    feedback.quiet();
    let second = cards.show(cx, "b", &[YES]);
    feedback.gone(&first);
    feedback.changed();
    quiet(&mut cards, &mut feedback, &second, Registered);
    cards.host.keys.deliver(key, &token);
    on(Press::Down);
    quiet(&mut cards, &mut feedback, &second, Registered);
    on(Press::Up);
    feedback.changed();
    feedback.check(&second, Registered, Registered);
    assert!(cards.inbox.try_recv().is_err());
    on(Press::Down);
    cards.hit(&second);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn an_ordinary_refresh_keeps_each_distinct_press_in_order(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let target = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    token.observe(Press::Down);
    token.observe(Press::Down);
    token.observe(Press::Up);
    token.observe(Press::Down);
    feedback.repeat(cx, std::slice::from_ref(&target));
    feedback.check(&target, Registered, Registered);
    feedback.quiet();
    cards.host.keys.deliver(key, &token);
    let first = cards.hit(&target);
    let second = cards.hit(&target);
    assert!(first <= second);
    cards.host.keys.deliver(key, &token);
    cards.keyboard.on(YES)(Press::Down);
    cards.keyboard.on(YES)(Press::Up);
    feedback.check(&target, Registered, Registered);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn a_down_arriving_before_replacement_starts_the_existing_release_wait(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    token.observe(Press::Down);
    let second = cards.show(cx, "b", &[YES]);
    cx.run_until_parked();
    feedback.gone(&first);
    feedback.changed();
    quiet(&mut cards, &mut feedback, &second, Pending);
    finish(Ok(()));
    quiet(&mut cards, &mut feedback, &second, Pending);
    cards.host.keys.deliver(key, &token);
    assert!(Arc::ptr_eq(&old, &cards.keyboard.on(YES)));
    quiet(&mut cards, &mut feedback, &second, Pending);
    cx.executor().advance_clock(RELEASE_WAIT);
    cx.run_until_parked();
    quiet(&mut cards, &mut feedback, &second, Registered);
    only_a_fresh_press_answers(&mut cards, &mut feedback, &second, &old);
}

#[gpui::test]
fn a_release_observed_before_timeout_is_not_lost_when_retirement_gets_the_lock(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&first);
    feedback.check(&first, Registered, Registered);
    feedback.quiet();
    feedback.repeat(cx, &[]);
    feedback.gone(&first);
    feedback.changed();
    assert!(cards.host.keys.holds(YES));
    token.observe(Press::Up);
    cx.executor().advance_clock(RELEASE_WAIT);
    cx.run_until_parked();
    assert!(!cards.host.keys.holds(YES));
    assert!(cards.keyboard.held().is_empty());
    feedback.gone(&first);
    feedback.quiet();
    feedback.repeat(cx, std::slice::from_ref(&first));
    feedback.changed();
    feedback.check(&first, Registered, Registered);
    cards.host.keys.deliver(key, &token);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(YES)(Press::Down);
    cards.hit(&first);
    assert!(cards.inbox.try_recv().is_err());
}

#[gpui::test]
fn two_plugins_conflict_on_aliases_without_blocking_a_different_key(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (old, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    let mut next = Cards::banner("b", &["Control+Option+y", NO]);
    next.plugin = "other".into();
    cards.offer(cx, next);
    cards.island.update(cx, |island, window, cx| island.withdraw("request", "same", window, cx)).unwrap();
    let targets = cards.host.targets.borrow().clone();
    let [second, other] = targets.as_slice() else { panic!("missing keys") };
    feedback.gone(&first);
    feedback.check(second, Pending, Pending);
    feedback.check(other, Pending, Pending);
    feedback.changed();
    old(Press::Down);
    quiet(&mut cards, &mut feedback, second, Pending);
    feedback.repeat(cx, &[first.clone(), second.clone(), other.clone()]);
    feedback.check(&first, Conflict, Conflict);
    feedback.check(second, Conflict, Conflict);
    feedback.check(other, Pending, Pending);
    feedback.changed();
    finish(Ok(()));
    feedback.check(&first, Conflict, Conflict);
    feedback.check(second, Conflict, Conflict);
    feedback.check(other, Registered, Registered);
    feedback.changed();
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(NO).unwrap()]);
    assert!(cards.inbox.try_recv().is_err());
    cards.keyboard.on(NO)(Press::Down);
    cards.keyboard.on(NO)(Press::Up);
    cards.hit(other);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
    feedback.repeat(cx, &targets);
    feedback.gone(&first);
    feedback.changed();
    feedback.check(other, Registered, Registered);
    quiet(&mut cards, &mut feedback, second, Registered);
    feedback.repeat(cx, &targets);
    cards.keyboard.on(NO)(Press::Down);
    cards.keyboard.on(NO)(Press::Up);
    cards.hit(other);
    quiet(&mut cards, &mut feedback, second, Registered);
    only_a_fresh_press_answers(&mut cards, &mut feedback, second, &old);
}
