use crate::open::tuck::{
    TuckEvent::{self, PeekEnded, Shown, Tuck},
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
