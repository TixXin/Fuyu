use crate::open::{
    collapse::Trigger,
    session::{Change, HoverRules, OpenedBy, Session},
};

const RULES: HoverRules = HoverRules {
    trigger: Trigger::Hover,
    open_delay_ms: 100.0,
    close_delay_ms: 200.0,
    on_button: false,
    closes_on_leave: true,
};

#[test]
fn resting_on_the_bar_opens_it_after_the_delay() {
    let mut session = Session::default();
    session.hover(true, RULES, 0.0);
    session.hover(true, RULES, 60.0);
    assert_eq!(session.due_at(), Some(100.0));
    assert_eq!(session.tick(99.0), None);
    assert_eq!(session.tick(100.0), Some(Change::Open));
    assert_eq!(session.opened_by(), Some(OpenedBy::Hover));
    assert_eq!(session.tick(101.0), None);
}

#[test]
fn passing_over_the_bar_opens_nothing() {
    let mut session = Session::default();
    session.hover(true, RULES, 0.0);
    session.hover(false, RULES, 50.0);
    assert_eq!(session.due_at(), None);
    assert_eq!(session.tick(500.0), None);
}

#[test]
fn a_pointer_on_a_button_or_another_trigger_opens_nothing() {
    let on_button = HoverRules {
        on_button: true,
        open_delay_ms: 0.0,
        ..RULES
    };
    let click = HoverRules {
        trigger: Trigger::Click,
        ..RULES
    };
    for rules in [on_button, click] {
        let mut session = Session::default();
        session.hover(true, rules, 0.0);
        assert_eq!(session.tick(1_000.0), None);
    }
}

#[test]
fn leaving_closes_after_the_delay_and_coming_back_stops_it() {
    let mut session = Session::default();
    session.open(OpenedBy::Click);
    session.hover(false, RULES, 0.0);
    session.hover(true, RULES, 150.0);
    assert_eq!(session.tick(1_000.0), None);
    session.hover(false, RULES, 1_000.0);
    assert_eq!(session.tick(1_200.0), Some(Change::Close));
    assert!(!session.is_open());
}

#[test]
fn a_panel_that_does_not_close_on_leave_stays() {
    let mut session = Session::default();
    session.open(OpenedBy::Click);
    let stays = HoverRules {
        closes_on_leave: false,
        ..RULES
    };
    session.hover(false, stays, 0.0);
    assert_eq!(session.tick(10_000.0), None);
    assert!(session.is_open());
}

#[test]
fn every_quick_click_toggles_and_drops_what_was_pending() {
    let mut session = Session::default();
    session.hover(true, RULES, 0.0);
    assert_eq!(session.toggle(OpenedBy::Click), Change::Open);
    assert_eq!(session.toggle(OpenedBy::Click), Change::Close);
    assert_eq!(session.toggle(OpenedBy::Click), Change::Open);
    assert_eq!(session.due_at(), None);
}

#[test]
fn a_shortcut_on_an_island_opened_by_hover_makes_it_the_users() {
    let mut session = Session::default();
    session.open(OpenedBy::Hover);
    assert!(!session.open(OpenedBy::Shortcut));
    assert_eq!(session.opened_by(), Some(OpenedBy::Shortcut));
    session.open(OpenedBy::Hover);
    assert_eq!(session.opened_by(), Some(OpenedBy::Shortcut));
}
