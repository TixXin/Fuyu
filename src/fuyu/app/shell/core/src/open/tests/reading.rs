use crate::open::reading::{Reading, View};

fn at(top: f64, whole: f64) -> View {
    View {
        top,
        height: 100.0,
        whole,
    }
}

#[test]
fn what_fits_is_read_once_it_is_drawn_and_not_before() {
    let mut reading = Reading::default();
    assert!(!reading.look(View::default()) && !reading.is_done());
    assert!(reading.look(at(0.0, 80.0)) && reading.is_done());
    assert!(!reading.look(at(0.0, 80.0)));
}

#[test]
fn what_is_longer_is_read_at_its_end_and_stays_read_on_the_way_back() {
    let mut reading = Reading::default();
    for top in [0.0, 60.0, 148.0] {
        assert!(!reading.look(at(top, 250.0)) && !reading.is_done(), "{top}");
    }
    assert!(reading.look(at(149.5, 250.0)) && reading.is_done());
    assert!(!reading.look(at(0.0, 250.0)) && reading.is_done());
}

#[test]
fn more_arriving_later_has_to_be_read_too() {
    let mut reading = Reading::default();
    reading.look(at(0.0, 0.0));
    assert!(reading.is_done());
    assert!(reading.look(at(0.0, 250.0)) && !reading.is_done());
}

#[test]
fn a_page_down_keeps_a_little_of_the_last_page_and_stops_at_the_end() {
    assert_eq!(at(0.0, 250.0).next_page(), Some(90.0));
    assert_eq!(at(90.0, 250.0).next_page(), Some(150.0));
    assert_eq!(at(150.0, 250.0).next_page(), None);
    assert_eq!(at(0.0, 80.0).next_page(), None);
}

#[test]
fn a_new_request_on_the_same_card_is_read_again_unless_its_end_is_in_view() {
    let mut reading = Reading::default();
    reading.look(at(150.0, 250.0));
    reading.again();
    assert!(!reading.look(at(150.0, 250.0)) && reading.is_done());
    reading.again();
    assert!(reading.look(at(20.0, 250.0)) && !reading.is_done());
}
