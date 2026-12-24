use std::collections::BTreeMap;

use crate::pages::hover::{HoverGate, INTENT_MS, SETTLE_MS};

fn spots(tabs: &[(&str, f64)]) -> BTreeMap<String, f64> {
    tabs.iter()
        .map(|(page, left)| ((*page).to_owned(), *left))
        .collect()
}

#[test]
fn a_pointer_that_moves_onto_a_tab_counts_and_a_resting_one_does_not() {
    let mut gate = HoverGate::default();
    assert!(gate.moved(100.0, 12.0));
    assert!(!gate.moved(100.0, 12.0));
    assert!(gate.moved(103.0, 12.0));
}

#[test]
fn a_pointer_passing_over_tabs_must_rest_briefly_even_with_no_delay_set() {
    let gate = HoverGate::default();
    assert_eq!(gate.wait_ms(0.0, 5_000.0), INTENT_MS);
    assert_eq!(gate.wait_ms(400.0, 5_000.0), 400.0);
}

#[test]
fn a_move_while_the_island_still_resizes_waits_for_it_to_settle() {
    let mut gate = HoverGate::default();
    gate.page_changed(1_000.0, BTreeMap::new());
    assert_eq!(gate.wait_ms(0.0, 1_100.0), SETTLE_MS - 100.0 + INTENT_MS);
    assert_eq!(gate.wait_ms(0.0, 1_000.0 + SETTLE_MS + 5.0), INTENT_MS);
}

#[test]
fn a_pointer_sweeping_across_a_tab_on_its_way_to_the_panel_does_not_open_it() {
    let mut gate = HoverGate::default();
    assert!(gate.restarts(100.0, 10.0));
    assert!(!gate.restarts(103.0, 12.0));
    assert!(gate.restarts(106.0, 16.0));
    assert!(!gate.restarts(108.0, 18.0));
    assert!(gate.restarts(112.0, 25.0));
}

#[test]
fn the_tab_that_slid_under_the_pointer_waits_until_the_pointer_leaves_it() {
    let mut gate = HoverGate::default();
    gate.page_changed(
        1_000.0,
        spots(&[("home", 20.0), ("todo", 100.0), ("music", 140.0)]),
    );
    gate.tabs_moved(Some(("home", 98.0)), "todo");
    assert!(gate.is_blocked("home"));
    assert!(!gate.is_blocked("music"));
    gate.left("home");
    assert!(!gate.is_blocked("home"));
}

#[test]
fn pages_of_the_same_width_keep_hover_switching() {
    let mut gate = HoverGate::default();
    gate.page_changed(1_000.0, spots(&[("todo", 100.0), ("music", 140.0)]));
    gate.tabs_moved(Some(("music", 140.0)), "todo");
    assert!(!gate.is_blocked("music"));
    gate.tabs_moved(Some(("todo", 60.0)), "todo");
    assert!(!gate.is_blocked("todo"));
}

#[test]
fn a_new_page_change_forgets_the_tab_blocked_by_the_previous_one() {
    let mut gate = HoverGate::default();
    gate.page_changed(1_000.0, spots(&[("home", 20.0)]));
    gate.tabs_moved(Some(("home", 98.0)), "todo");
    gate.page_changed(3_000.0, spots(&[("home", 98.0)]));
    assert!(!gate.is_blocked("home"));
}
