use std::{cell::RefCell, rc::Rc};

use crate::open::blank::{
    BlankClick::{self, ClosedOverlay, Collapses, ConfirmedOpen, SteppedBack},
    HOVER_OPEN_GRACE_MS, Layers, Presses,
};

fn click(presses: &mut Presses, at: f64) -> BlankClick {
    presses.pressed(true, false, at);
    presses.blank_click(true, || false)
}

fn hover_opened(at: f64) -> Presses {
    let mut presses = Presses::default();
    presses.hover_opened(at);
    presses
}

#[test]
fn a_press_right_after_hover_opened_the_island_confirms_the_open() {
    for wait in [0.0, 150.0, HOVER_OPEN_GRACE_MS] {
        assert_eq!(
            click(&mut hover_opened(1_000.0), 1_000.0 + wait),
            ConfirmedOpen
        );
    }
}

#[test]
fn a_press_too_late_too_early_or_without_a_hover_open_collapses_as_usual() {
    let late = 1_001.0 + HOVER_OPEN_GRACE_MS;
    assert_eq!(click(&mut hover_opened(1_000.0), late), Collapses);
    assert_eq!(click(&mut hover_opened(1_000.0), 999.0), Collapses);
    assert_eq!(click(&mut Presses::default(), 1_150.0), Collapses);
}

#[test]
fn only_the_first_click_after_a_hover_open_is_kept_from_collapsing() {
    let mut presses = hover_opened(5_000.0);
    assert_eq!(click(&mut presses, 5_150.0), ConfirmedOpen);
    assert_eq!(click(&mut presses, 5_200.0), Collapses);
    let mut late = hover_opened(5_000.0);
    let after = 5_001.0 + HOVER_OPEN_GRACE_MS;
    assert_eq!(click(&mut late, after), Collapses);
    assert_eq!(click(&mut late, 5_010.0), Collapses);
}

#[test]
fn collapsing_the_island_forgets_the_hover_open() {
    let mut presses = hover_opened(8_000.0);
    presses.reset();
    assert_eq!(click(&mut presses, 8_100.0), Collapses);
}

#[test]
fn a_press_on_a_button_spends_the_hover_open() {
    let mut presses = hover_opened(9_000.0);
    presses.pressed(true, false, 9_100.0);
    assert_eq!(click(&mut presses, 9_300.0), Collapses);
}

#[test]
fn a_right_click_spends_nothing_and_a_reset_drops_a_pending_confirmation() {
    let mut presses = hover_opened(11_000.0);
    presses.pressed(false, false, 11_050.0);
    assert_eq!(click(&mut presses, 11_100.0), ConfirmedOpen);
    let mut presses = hover_opened(11_000.0);
    presses.pressed(true, false, 11_100.0);
    presses.reset();
    assert_eq!(presses.blank_click(true, || false), Collapses);
}

#[test]
fn a_blank_click_over_an_open_menu_closes_only_the_menu() {
    let mut presses = Presses::default();
    presses.pressed(true, true, 0.0);
    assert_eq!(
        presses.blank_click(true, || panic!("the page must not step back")),
        ClosedOverlay
    );
    assert_eq!(click(&mut presses, 10.0), Collapses);
}

#[test]
fn a_click_without_a_press_or_with_another_button_never_counts_as_closing_a_menu() {
    let mut presses = Presses::default();
    presses.pressed(true, true, 0.0);
    presses.reset();
    assert_eq!(presses.blank_click(true, || false), Collapses);
    presses.pressed(false, true, 0.0);
    assert_eq!(presses.blank_click(true, || false), Collapses);
}

#[test]
fn a_blank_click_steps_back_before_it_collapses() {
    let mut presses = Presses::default();
    let mut inside = true;
    presses.pressed(true, false, 0.0);
    let first = presses.blank_click(true, || std::mem::take(&mut inside));
    presses.pressed(true, false, 10.0);
    let second = presses.blank_click(true, || std::mem::take(&mut inside));
    assert_eq!((first, second), (SteppedBack, Collapses));
}

#[test]
fn a_click_from_the_keyboard_is_not_taken_for_the_end_of_an_older_press() {
    let mut presses = Presses::default();
    presses.pressed(true, true, 0.0);
    assert_eq!(presses.blank_click(false, || false), Collapses);
    presses.pressed(true, false, 0.0);
    assert_eq!(presses.blank_click(true, || false), Collapses);
}

type Calls = Rc<RefCell<Vec<&'static str>>>;

fn once(calls: &Calls, name: &'static str) -> impl FnMut() -> bool + 'static {
    let calls = Rc::clone(calls);
    let mut open = true;
    move || {
        let was_open = std::mem::take(&mut open);
        if was_open {
            calls.borrow_mut().push(name);
        }
        was_open
    }
}

#[test]
fn the_innermost_layer_steps_back_first_whichever_was_added_first() {
    for inner_first in [true, false] {
        let calls = Calls::default();
        let mut layers = Layers::default();
        let mut named = [("mail", 1), ("details", 0)];
        if !inner_first {
            named.reverse();
        }
        for (name, depth) in named {
            layers.add(depth, once(&calls, name));
        }
        assert!(layers.step_back());
        assert_eq!(*calls.borrow(), ["mail"]);
        assert!(layers.step_back());
        assert_eq!(*calls.borrow(), ["mail", "details"]);
        assert!(!layers.step_back());
    }
}

#[test]
fn a_layer_with_nothing_to_close_is_passed_over_and_a_removed_one_is_not_asked() {
    let calls = Calls::default();
    let mut layers = Layers::default();
    let outer = layers.add(0, once(&calls, "outer"));
    let removed = layers.add(1, once(&calls, "removed"));
    layers.add(2, || false);
    layers.remove(removed);
    layers.remove(removed);
    assert!(layers.step_back());
    assert_eq!(*calls.borrow(), ["outer"]);
    layers.remove(outer);
    assert!(!layers.step_back());
}
