use super::*;

fn entered(token: &Listener, press: Press, at: Instant) -> Mark {
    token.input.enter(press, || at).expect("expected a new edge")
}

fn finish_edge(cards: &Cards, key: Accelerator, token: &Arc<Listener>, edge: Mark) {
    token.enqueue(edge);
    cards.host.keys.deliver(key, token);
}

#[track_caller]
fn ready(cards: &mut Cards, feedback: &mut Feedback, target: &CardKeyTarget) {
    feedback.check(target, Registered, Registered);
    feedback.quiet();
    assert!(cards.inbox.try_recv().is_err());
}

#[track_caller]
fn same_claim(cards: &Cards, on: &OnPress) {
    assert_eq!(cards.keyboard.held(), [Accelerator::parse(YES).unwrap()]);
    assert!(Arc::ptr_eq(on, &cards.keyboard.on(YES)));
}

#[gpui::test]
fn a_callback_not_yet_called_and_an_edge_already_queued_straddle_different_cards(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let on = cards.keyboard.on(YES);
    let (key, token) = listener(&cards);
    ready(&mut cards, &mut feedback, &first);
    let second = cards.show(cx, "b", &[YES]);
    feedback.gone(&first);
    feedback.changed();
    same_claim(&cards, &on);
    ready(&mut cards, &mut feedback, &second);
    let before = Instant::now();
    on(Press::Down);
    let after = Instant::now();
    on(Press::Up);
    assert!((before..=after).contains(&cards.hit(&second)));
    ready(&mut cards, &mut feedback, &second);
    token.enqueue(entered(&token, Press::Down, Instant::now()));
    ready(&mut cards, &mut feedback, &second);
    let third = cards.show(cx, "a", &[YES]);
    assert!(first != third);
    feedback.gone(&second);
    feedback.changed();
    same_claim(&cards, &on);
    quiet(&mut cards, &mut feedback, &third, Registered);
    cards.host.keys.deliver(key, &token);
    on(Press::Down);
    quiet(&mut cards, &mut feedback, &third, Registered);
    on(Press::Up);
    feedback.changed();
    ready(&mut cards, &mut feedback, &third);
}

#[gpui::test]
fn a_down_entering_during_the_first_claim_is_held_before_it_can_queue(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    let first = cards.show(cx, "a", &[YES]);
    let (on, finish) = pending_claim(&cards);
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    let down = entered(&token, Press::Down, Instant::now());
    assert!(cards.keyboard.held().is_empty());
    quiet(&mut cards, &mut feedback, &first, Pending);
    finish(Ok(()));
    same_claim(&cards, &on);
    quiet(&mut cards, &mut feedback, &first, Registered);
    finish_edge(&cards, key, &token, down);
    on(Press::Down);
    quiet(&mut cards, &mut feedback, &first, Registered);
    on(Press::Up);
    feedback.changed();
    ready(&mut cards, &mut feedback, &first);
    let at = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, at));
    assert_eq!(cards.hit(&first), at);
    on(Press::Up);
    ready(&mut cards, &mut feedback, &first);
}

#[gpui::test]
fn a_down_before_the_queue_cannot_answer_another_plugin_or_block_its_other_key(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES, NO]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let yes = cards.keyboard.on(YES);
    let no = cards.keyboard.on(NO);
    let (key, token) = listener(&cards);
    let down = entered(&token, Press::Down, Instant::now());
    ready(&mut cards, &mut feedback, &first);
    let mut next = Cards::banner("a", &["Control+Option+y", NO]);
    next.plugin = "other".into();
    cards.offer(cx, next);
    cards.island.update(cx, |island, window, cx| island.withdraw("request", "same", window, cx)).unwrap();
    cx.run_until_parked();
    let targets = cards.host.targets.borrow().clone();
    let [second, other] = targets.as_slice() else { panic!("missing keys") };
    assert_eq!(cards.keyboard.held(), [key, Accelerator::parse(NO).unwrap()]);
    assert!(Arc::ptr_eq(&yes, &cards.keyboard.on(YES)));
    assert!(Arc::ptr_eq(&no, &cards.keyboard.on(NO)));
    feedback.gone(&first);
    feedback.changed();
    feedback.check(other, Registered, Registered);
    quiet(&mut cards, &mut feedback, second, Registered);
    let before = Instant::now();
    no(Press::Down);
    let after = Instant::now();
    no(Press::Up);
    assert!((before..=after).contains(&cards.hit(other)));
    finish_edge(&cards, key, &token, down);
    yes(Press::Down);
    quiet(&mut cards, &mut feedback, second, Registered);
    yes(Press::Up);
    feedback.changed();
    ready(&mut cards, &mut feedback, second);
    let at = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, at));
    assert_eq!(cards.hit(second), at);
    yes(Press::Up);
    ready(&mut cards, &mut feedback, second);
}

#[gpui::test]
fn switching_back_to_the_exact_object_during_entry_still_excludes_the_old_down(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    let on = cards.keyboard.on(YES);
    let down = token.input.enter(Press::Down, || {
        let second = cards.show(cx, "b", &[YES]);
        feedback.gone(&first);
        feedback.changed();
        quiet(&mut cards, &mut feedback, &second, Registered);
        feedback.repeat(cx, std::slice::from_ref(&first));
        feedback.gone(&second);
        feedback.changed();
        quiet(&mut cards, &mut feedback, &first, Registered);
        cards.host.keys.state().held[&key].ready.unwrap().at
    }).unwrap();
    same_claim(&cards, &on);
    on(Press::Up);
    feedback.changed();
    ready(&mut cards, &mut feedback, &first);
    finish_edge(&cards, key, &token, down);
    ready(&mut cards, &mut feedback, &first);
    let at = cards.host.keys.state().held[&key].ready.unwrap().at;
    finish_edge(&cards, key, &token, entered(&token, Press::Down, at));
    assert_eq!(cards.hit(&first), at);
    on(Press::Up);
    ready(&mut cards, &mut feedback, &first);
}

#[gpui::test]
fn a_delayed_release_cannot_undo_a_later_press_at_the_same_instant(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    let on = cards.keyboard.on(YES);
    let initial = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, initial));
    let second = cards.show(cx, "b", &[YES]);
    feedback.gone(&first);
    feedback.changed();
    assert_eq!(cards.hit(&first), initial);
    quiet(&mut cards, &mut feedback, &second, Registered);
    let at = Instant::now();
    let up = entered(&token, Press::Up, at);
    let next = entered(&token, Press::Down, at);
    finish_edge(&cards, key, &token, next);
    feedback.changed();
    assert_eq!(cards.hit(&second), at);
    ready(&mut cards, &mut feedback, &second);
    finish_edge(&cards, key, &token, up);
    on(Press::Down);
    ready(&mut cards, &mut feedback, &second);
    let third = cards.show(cx, "c", &[YES]);
    feedback.gone(&second);
    feedback.changed();
    same_claim(&cards, &on);
    quiet(&mut cards, &mut feedback, &third, Registered);
    on(Press::Up);
    feedback.changed();
    ready(&mut cards, &mut feedback, &third);
    let fresh = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, fresh));
    assert_eq!(cards.hit(&third), fresh);
    on(Press::Up);
    ready(&mut cards, &mut feedback, &third);
}

#[gpui::test]
fn a_release_overtaking_both_downs_preserves_only_the_fresh_hit_and_no_hold(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let (key, token) = listener(&cards);
    let on = cards.keyboard.on(YES);
    let old = entered(&token, Press::Down, Instant::now());
    let second = cards.show(cx, "b", &[YES]);
    feedback.gone(&first);
    feedback.changed();
    quiet(&mut cards, &mut feedback, &second, Registered);
    let at = cards.host.keys.state().held[&key].ready.unwrap().at;
    let release = entered(&token, Press::Up, at);
    let fresh = entered(&token, Press::Down, at);
    let latest = entered(&token, Press::Up, at);
    finish_edge(&cards, key, &token, latest);
    feedback.changed();
    ready(&mut cards, &mut feedback, &second);
    finish_edge(&cards, key, &token, old);
    finish_edge(&cards, key, &token, release);
    ready(&mut cards, &mut feedback, &second);
    finish_edge(&cards, key, &token, fresh);
    assert_eq!(cards.hit(&second), at);
    ready(&mut cards, &mut feedback, &second);
    let third = cards.show(cx, "c", &[YES]);
    feedback.gone(&second);
    feedback.changed();
    same_claim(&cards, &on);
    ready(&mut cards, &mut feedback, &third);
    let again = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, again));
    assert_eq!(cards.hit(&third), again);
    on(Press::Up);
    ready(&mut cards, &mut feedback, &third);
}

#[gpui::test]
fn redraw_keeps_the_entered_press_and_queued_edges_in_order(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let on = cards.keyboard.on(YES);
    let (key, token) = listener(&cards);
    let at = Instant::now();
    let down = entered(&token, Press::Down, at);
    feedback.repeat(cx, std::slice::from_ref(&first));
    same_claim(&cards, &on);
    ready(&mut cards, &mut feedback, &first);
    on(Press::Down);
    let up = entered(&token, Press::Up, at);
    let again = at + Duration::from_millis(1);
    let next = entered(&token, Press::Down, again);
    token.enqueue(next);
    token.enqueue(down);
    token.enqueue(up);
    feedback.repeat(cx, std::slice::from_ref(&first));
    ready(&mut cards, &mut feedback, &first);
    cards.host.keys.deliver(key, &token);
    assert_eq!(cards.hit(&first), at);
    assert_eq!(cards.hit(&first), again);
    cards.host.keys.deliver(key, &token);
    on(Press::Down);
    on(Press::Up);
    ready(&mut cards, &mut feedback, &first);
    let before = Instant::now();
    on(Press::Down);
    let after = Instant::now();
    on(Press::Up);
    assert!((before..=after).contains(&cards.hit(&first)));
    ready(&mut cards, &mut feedback, &first);
}

#[gpui::test]
fn entry_before_retirement_and_old_callbacks_after_rebinding_are_distinct(cx: &mut TestAppContext) {
    let mut cards = Cards::new(cx);
    cards.start();
    let first = cards.show(cx, "a", &[YES]);
    cx.run_until_parked();
    let mut feedback = Feedback::new(&cards);
    let (key, old) = listener(&cards);
    let previous = cards.keyboard.on(YES);
    let down = entered(&old, Press::Down, Instant::now());
    feedback.repeat(cx, &[]);
    feedback.gone(&first);
    feedback.changed();
    same_claim(&cards, &previous);
    feedback.repeat(cx, std::slice::from_ref(&first));
    feedback.changed();
    quiet(&mut cards, &mut feedback, &first, Pending);
    let up = entered(&old, Press::Up, Instant::now());
    cx.executor().advance_clock(RELEASE_WAIT);
    cx.run_until_parked();
    let current = cards.keyboard.on(YES);
    assert!(!Arc::ptr_eq(&previous, &current));
    same_claim(&cards, &current);
    feedback.changed();
    ready(&mut cards, &mut feedback, &first);
    let (_, token) = listener(&cards);
    let at = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, at));
    assert_eq!(cards.hit(&first), at);
    finish_edge(&cards, key, &old, up);
    finish_edge(&cards, key, &old, down);
    previous(Press::Down);
    previous(Press::Up);
    current(Press::Down);
    ready(&mut cards, &mut feedback, &first);
    let second = cards.show(cx, "b", &[YES]);
    feedback.changed();
    feedback.gone(&first);
    quiet(&mut cards, &mut feedback, &second, Registered);
    previous(Press::Down);
    previous(Press::Up);
    quiet(&mut cards, &mut feedback, &second, Registered);
    current(Press::Up);
    feedback.changed();
    ready(&mut cards, &mut feedback, &second);
    let fresh = Instant::now();
    finish_edge(&cards, key, &token, entered(&token, Press::Down, fresh));
    assert_eq!(cards.hit(&second), fresh);
    current(Press::Up);
    ready(&mut cards, &mut feedback, &second);
}
