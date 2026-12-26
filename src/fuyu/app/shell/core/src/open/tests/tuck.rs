use crate::open::tuck::{
    Idle as Wait, OUT_BEFORE_OPEN_MS, RETRACT_MS, RULE_RETRACT_MS, Reach, Tuck as Hide,
    TuckEvent::{self, PeekEnded, Shown, Tuck},
    TuckMove,
    TuckedBy::{self, Idle, Rule, User},
    comes_back_for_hold, tucked_by,
};

fn replay(events: &[TuckEvent]) -> Option<TuckedBy> {
    events
        .iter()
        .fold(None, |before, event| tucked_by(before, *event))
}

#[test]
fn an_idle_tucked_island_comes_back_when_something_holds_it() {
    assert!(comes_back_for_hold(Some(Idle), true, true));
}

#[test]
fn an_island_the_user_tucked_away_stays_tucked() {
    assert!(!comes_back_for_hold(replay(&[Tuck(User)]), true, true));
}

#[test]
fn nothing_happens_without_a_hold_when_not_tucked_or_with_idle_tucking_off() {
    assert!(!comes_back_for_hold(Some(Idle), false, true));
    assert!(!comes_back_for_hold(Some(Idle), true, false));
    assert!(!comes_back_for_hold(None, true, true));
}

#[test]
fn tucking_again_after_a_peek_keeps_who_tucked_it() {
    for by in [Idle, User, Rule] {
        assert_eq!(replay(&[Tuck(by), PeekEnded]), Some(by));
    }
}

#[test]
fn a_later_tuck_replaces_who_tucked_it_and_showing_the_island_clears_it() {
    assert_eq!(replay(&[Tuck(Idle), Tuck(User)]), Some(User));
    assert_eq!(replay(&[Tuck(User), Tuck(Idle)]), Some(Idle));
    assert_eq!(replay(&[Tuck(Idle), Shown]), None);
}

const REVEAL: Reach = Reach {
    out_ms: 150.0,
    open_ms: None,
};
const OPENS: Reach = Reach {
    out_ms: 150.0,
    open_ms: Some(0.0),
};

fn away(by: TuckedBy, back_after: Option<f64>) -> Hide {
    let mut tuck = Hide::default();
    tuck.tuck(by, back_after);
    tuck
}

#[test]
fn a_pointer_that_stays_long_enough_brings_it_out_and_leaving_takes_it_back() {
    let mut tuck = away(Idle, Some(500.0));
    tuck.hover(true, REVEAL, 0.0);
    assert_eq!(tuck.tick(REVEAL, false, 149.0), None);
    assert_eq!(tuck.tick(REVEAL, false, 150.0), Some(TuckMove::Out));
    assert!(tuck.is_peeking() && tuck.due_at().is_none());
    tuck.hover(false, REVEAL, 1_000.0);
    tuck.hover(true, REVEAL, 1_400.0);
    assert_eq!(tuck.due_at(), None);
    tuck.hover(false, REVEAL, 2_000.0);
    assert_eq!(tuck.tick(REVEAL, false, 2_500.0), Some(TuckMove::In));
    assert_eq!((tuck.is_tucked(), tuck.by()), (true, Some(Idle)));
}

#[test]
fn brushing_past_the_strip_does_not_bring_it_out() {
    let mut tuck = away(User, Some(RETRACT_MS));
    tuck.hover(true, REVEAL, 0.0);
    tuck.hover(false, REVEAL, 100.0);
    assert_eq!(tuck.due_at(), None);
    assert!(tuck.is_tucked());
}

#[test]
fn a_pointer_that_never_moved_after_it_went_back_does_not_bring_it_out_until_it_moves() {
    let mut tuck = Hide::default();
    tuck.hover(true, REVEAL, 0.0);
    tuck.tuck(User, Some(RETRACT_MS));
    tuck.hover(true, REVEAL, 10.0);
    assert_eq!(tuck.due_at(), None);
    tuck.moved(REVEAL, 30.0);
    assert_eq!(tuck.due_at(), Some(180.0));
    tuck.moved(REVEAL, 60.0);
    assert_eq!(tuck.due_at(), Some(180.0));
}

#[test]
fn when_touching_it_opens_the_panel_it_slides_out_first() {
    let mut tuck = away(User, Some(RETRACT_MS));
    tuck.hover(true, OPENS, 0.0);
    assert_eq!(tuck.tick(OPENS, false, 150.0), Some(TuckMove::Out));
    assert_eq!(tuck.due_at(), Some(150.0 + OUT_BEFORE_OPEN_MS));
    assert_eq!(tuck.tick(OPENS, false, 470.0), Some(TuckMove::Open));
    tuck.opened_by_hover();
    tuck.hover(false, OPENS, 600.0);
    tuck.closed(700.0);
    assert_eq!(tuck.tick(OPENS, false, 1_000.0), Some(TuckMove::In));
}

#[test]
fn opening_it_by_hover_in_full_screen_leaves_the_way_back_to_the_rule() {
    let mut tuck = away(Rule, Some(RULE_RETRACT_MS));
    tuck.hover(true, OPENS, 0.0);
    tuck.tick(OPENS, false, 150.0);
    tuck.tick(OPENS, false, 470.0);
    tuck.opened_by_hover();
    assert_eq!((tuck.is_peeking(), tuck.by()), (false, None));
}

#[test]
fn it_does_not_go_back_while_something_is_going_on() {
    let mut tuck = away(Idle, Some(0.0));
    tuck.hover(true, REVEAL, 0.0);
    tuck.tick(REVEAL, false, 150.0);
    tuck.hover(false, REVEAL, 1_000.0);
    assert_eq!(tuck.tick(REVEAL, true, 1_000.0), None);
    assert_eq!(tuck.due_at(), Some(1_200.0));
    assert_eq!(tuck.tick(REVEAL, false, 1_200.0), Some(TuckMove::In));
}

#[test]
fn without_a_way_back_it_stays_out_once_it_was_touched() {
    let mut tuck = away(Idle, None);
    tuck.hover(true, REVEAL, 0.0);
    tuck.tick(REVEAL, false, 150.0);
    tuck.hover(false, REVEAL, 1_000.0);
    assert!(!tuck.is_tucked() && !tuck.is_peeking() && tuck.due_at().is_none());
}

const SECOND: f64 = 1_000.0;

#[test]
fn idle_tucking_is_opt_in_and_doing_anything_starts_the_wait_again() {
    let mut idle = Wait::default();
    idle.watch(None, "bar", 0.0);
    assert!(!idle.tick(false, 30.0 * SECOND));
    idle.watch(Some(3.0 * SECOND), "bar", 0.0);
    for turn in 1..=4 {
        let now = f64::from(turn) * 2.0 * SECOND;
        assert!(!idle.tick(false, now));
        idle.touched(now);
    }
    idle.watch(Some(2.0 * SECOND), "panel layout", 10.0 * SECOND);
    assert!(!idle.tick(false, 11_999.0));
    assert!(idle.tick(false, 12.0 * SECOND));
    idle.watch(None, "bar", 12.0 * SECOND);
    assert_eq!(idle.due_at(), None);
}

#[test]
fn while_the_user_is_busy_the_wait_starts_over_and_goes_on_afterwards() {
    let mut idle = Wait::default();
    idle.watch(Some(2.0 * SECOND), "panel", 0.0);
    assert!(!idle.tick(true, 2.0 * SECOND));
    assert_eq!(idle.due_at(), Some(4.0 * SECOND));
    assert!(idle.tick(false, 4.0 * SECOND));
}
