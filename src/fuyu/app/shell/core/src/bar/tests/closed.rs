use crate::bar::closed::{ClosedBar, Content, MOST_ITEMS};

fn fixed(items: &[&str]) -> ClosedBar {
    ClosedBar {
        content: Content::Fixed,
        items: items.iter().map(|id| (*id).to_owned()).collect(),
        ..ClosedBar::default()
    }
}

#[test]
fn everything_shows_until_the_user_fixes_the_bar() {
    let usual = ClosedBar::default();
    assert!(!usual.is_fixed() && usual.shows("a#new"));
    let bar = fixed(&["a#clock"]);
    assert!(bar.shows("a#clock") && !bar.shows("a#new"));
    let borrowing = ClosedBar { content: Content::Borrow, ..bar };
    assert!(borrowing.is_fixed() && !borrowing.shows("a#new"));
}

#[test]
fn a_fixed_bar_nobody_has_picked_for_yet_shows_what_it_always_did() {
    let bar = fixed(&[]);
    assert!(!bar.is_fixed() && bar.shows("a#new"));
    assert_eq!((bar.content, bar.acts_as()), (Content::Fixed, Content::Auto));
}

#[test]
fn picks_stop_at_the_most_and_can_be_taken_back() {
    let mut bar = fixed(&["1", "2", "3"]);
    assert!(bar.pick("4", true) && !bar.pick("5", true));
    assert_eq!(bar.items.len(), MOST_ITEMS);
    assert!(bar.pick("4", true));
    assert!(bar.pick("1", false) && bar.pick("5", true));
    assert_eq!(bar.items, ["2", "3", "4", "5"]);
}

#[test]
fn odd_values_are_put_right_and_unknown_items_are_kept() {
    let bar = ClosedBar { borrow_seconds: 90, ..fixed(&["a", "", "a", "b", "c", "d", "e"]) }.cleaned();
    assert_eq!(bar.items, ["a", "b", "c", "d"]);
    assert_eq!(bar.borrow_seconds, 5);
    let old: ClosedBar = serde_json::from_str("{}").unwrap();
    assert_eq!(old, ClosedBar::default());
}
