use crate::place::{CARD_OFFSET, Span, card_left, card_top, card_top_inside};

const fn span(from: f64, to: f64) -> Span {
    Span { from, to }
}

const WINDOW: Span = span(0.0, 600.0);

fn covers(left: f64, pointer: f64) -> bool {
    left < pointer + 22.0 && left + 200.0 > pointer - 8.0
}

#[test]
fn the_card_stays_centred_when_the_cursor_is_clear_of_it_or_there_is_none() {
    for pointer in [None, Some(120.0), Some(420.0)] {
        assert_eq!(card_left(300.0, 200.0, WINDOW, pointer), 200.0);
    }
}

#[test]
fn a_card_the_cursor_would_cover_moves_to_its_left() {
    let left = card_left(300.0, 200.0, WINDOW, Some(330.0));
    assert_eq!(left, 122.0);
    assert!(!covers(left, 330.0));
}

#[test]
fn without_room_on_the_left_it_goes_to_the_right_inside_the_window() {
    let left = card_left(150.0, 200.0, WINDOW, Some(100.0));
    assert_eq!(left, 122.0);
    assert!(!covers(left, 100.0));
    let narrow = span(0.0, 230.0);
    assert_eq!(card_left(150.0, 200.0, narrow, Some(100.0)), 22.0);
}

#[test]
fn it_goes_below_while_there_is_room_and_above_near_the_bottom() {
    let top = |from, to, window| card_top(span(from, to), 70.0, window);
    assert_eq!(top(40.0, 62.0, 240.0), 62.0 + CARD_OFFSET);
    assert_eq!(top(200.0, 222.0, 240.0), 200.0 - CARD_OFFSET - 70.0);
    assert_eq!(top(30.0, 52.0, 80.0), 52.0 + CARD_OFFSET);
}

#[test]
fn inside_the_panel_it_never_leaves_the_panel() {
    let panel = span(8.0, 352.0);
    let top = |from, to| card_top_inside(span(from, to), 80.0, panel);
    assert_eq!(top(60.0, 96.0), 96.0 + CARD_OFFSET);
    assert_eq!(top(290.0, 326.0), 290.0 - CARD_OFFSET - 80.0);
    let tall = card_top_inside(span(120.0, 156.0), 160.0, span(8.0, 252.0));
    assert!(tall >= 8.0 && tall + 160.0 <= 252.0);
}

#[test]
fn it_stays_between_the_sides_of_the_island() {
    let island = span(40.0, 560.0);
    for (center, pointer) in [(540.0, 500.0), (50.0, 60.0)] {
        let left = card_left(center, 220.0, island, Some(pointer));
        assert!(left >= 48.0 && left + 220.0 <= 552.0, "{left}");
    }
}
