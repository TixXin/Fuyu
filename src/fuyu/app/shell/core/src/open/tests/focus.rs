use crate::open::focus::{
    CARD_HOVER_MAX_MS, CLICK_WINDOW_MS, FocusMove, Keyboard, Pointer, RETRIES, RETRY_MS, Retry,
    card_stays, opened_by_click,
};

const INSIDE: Pointer = Pointer {
    expanded: true,
    hovering: true,
    editing: false,
    selecting: false,
    blocked: false,
};
const OUTSIDE: Pointer = Pointer {
    hovering: false,
    ..INSIDE
};
const BAR: Pointer = Pointer {
    expanded: false,
    ..INSIDE
};
const BAR_LEFT: Pointer = Pointer {
    expanded: false,
    ..OUTSIDE
};

#[test]
fn the_panel_and_the_bar_under_the_pointer_take_the_focus() {
    assert_eq!(INSIDE.focus(), FocusMove::Take);
    assert_eq!(BAR.focus(), FocusMove::Take);
}

#[test]
fn leaving_hands_the_focus_back() {
    assert_eq!(OUTSIDE.focus(), FocusMove::Release);
    assert_eq!(BAR_LEFT.focus(), FocusMove::Release);
}

#[test]
fn a_draft_or_a_selection_keeps_the_focus_while_the_panel_stays_open() {
    for (editing, selecting) in [(true, false), (false, true)] {
        let open = Pointer {
            editing,
            selecting,
            ..OUTSIDE
        };
        assert_eq!(open.focus(), FocusMove::Keep);
        let closed = Pointer {
            expanded: false,
            ..open
        };
        assert_eq!(closed.focus(), FocusMove::Release);
    }
}

#[test]
fn a_blocked_island_never_takes_the_focus_but_still_lets_it_go() {
    let blocked = |pointer| Pointer {
        blocked: true,
        ..pointer
    };
    assert_eq!(blocked(INSIDE).focus(), FocusMove::Keep);
    assert_eq!(blocked(OUTSIDE).focus(), FocusMove::Release);
    assert_eq!(blocked(BAR).focus(), FocusMove::Release);
}

#[test]
fn only_an_open_right_after_a_press_on_the_island_counts_as_a_click() {
    assert!(!opened_by_click(None, 5_000.0));
    assert!(opened_by_click(Some(4_900.0), 5_000.0));
    assert!(opened_by_click(Some(5_000.0 - CLICK_WINDOW_MS), 5_000.0));
    assert!(!opened_by_click(Some(4_999.0 - CLICK_WINDOW_MS), 5_000.0));
    assert!(!opened_by_click(Some(5_100.0), 5_000.0));
}

#[test]
fn hovering_holds_a_card_that_opened_by_itself_for_a_limited_time() {
    assert!(card_stays(true, 1_000.0, 2_000.0));
    assert!(!card_stays(false, 1_000.0, 2_000.0));
    assert!(card_stays(true, 0.0, CARD_HOVER_MAX_MS - 1.0));
    assert!(!card_stays(true, 0.0, CARD_HOVER_MAX_MS));
}

#[test]
fn the_keyboard_is_asked_for_again_until_it_comes_or_the_tries_run_out() {
    let mut retry = Retry::default();
    retry.start(0.0);
    retry.tick(RETRY_MS - 1.0, || panic!("too early"));
    retry.tick(RETRY_MS, || false);
    assert_eq!(retry.due_at(), Some(2.0 * RETRY_MS));
    retry.tick(2.0 * RETRY_MS, || true);
    assert_eq!(retry.due_at(), None);

    retry.start(0.0);
    let mut tries = 0;
    while let Some(due) = retry.due_at() {
        retry.tick(due, || {
            tries += 1;
            false
        });
    }
    assert_eq!(tries, RETRIES);

    retry.start(0.0);
    retry.stop();
    retry.tick(RETRY_MS, || panic!("it was called off"));
}

#[test]
fn an_answer_that_comes_after_the_island_let_go_does_not_count() {
    let mut keyboard = Keyboard::default();
    assert!(!keyboard.release());
    let early = keyboard.ask().expect("it is free");
    assert!(!keyboard.holds());
    assert!(keyboard.release());
    assert!(!keyboard.answer(early, true));
    assert!(!keyboard.holds());

    let first = keyboard.ask().expect("it is free");
    let second = keyboard.ask().expect("nobody has answered");
    assert!(!keyboard.answer(first, false));
    assert!(keyboard.answer(second, true));
    assert!(keyboard.holds());
    assert_eq!(keyboard.ask(), None);
    assert!(keyboard.release());

    let refused = keyboard.ask().expect("it is free again");
    assert!(keyboard.answer(refused, false));
    assert!(!keyboard.release());
}

#[test]
fn a_keyboard_that_went_to_another_window_can_be_asked_for_again() {
    let mut keyboard = Keyboard::default();
    keyboard.moved(true);
    assert!(!keyboard.holds());

    let first = keyboard.ask().expect("it is free");
    keyboard.moved(false);
    assert!(keyboard.answer(first, true));
    assert_eq!(keyboard.ask(), None);

    keyboard.moved(false);
    assert!(keyboard.is_away() && keyboard.holds());
    let again = keyboard.ask().expect("another window has it");
    assert!(keyboard.answer(again, true));
    assert!(!keyboard.is_away());

    keyboard.moved(false);
    keyboard.moved(true);
    assert_eq!(keyboard.ask(), None);
    keyboard.moved(false);
    assert!(keyboard.release());
    assert!(!keyboard.is_away() && !keyboard.release());
}
