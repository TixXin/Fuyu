use super::super::edge::{DWELL_MS, EdgeFlip, REPEAT_MS, Seen};
use crate::pages::layout::Step;

fn at(x: f64) -> Seen {
    Seen {
        x,
        width: 760.0,
        inside: true,
        back: true,
        forward: true,
    }
}

#[test]
fn resting_at_the_edge_turns_the_page_and_staying_turns_it_again_more_slowly() {
    let mut flip = EdgeFlip::default();
    assert_eq!(flip.feed(at(400.0), 0.0), None);
    assert_eq!(flip.feed(at(740.0), 2000.0), None);
    assert_eq!(flip.wait(2000.0), Some(DWELL_MS));
    assert_eq!(flip.feed(at(740.0), 2000.0 + DWELL_MS - 1.0), None);
    let turned = 2000.0 + DWELL_MS;
    assert_eq!(flip.feed(at(741.0), turned), Some(Step::Forward));
    assert_eq!(flip.feed(at(741.0), turned + DWELL_MS), None);
    assert_eq!(
        flip.feed(at(741.0), turned + REPEAT_MS),
        Some(Step::Forward)
    );
}

#[test]
fn a_quick_flick_into_the_edge_turns_at_once() {
    let mut flip = EdgeFlip::default();
    flip.feed(at(200.0), 0.0);
    flip.feed(at(120.0), 40.0);
    assert_eq!(flip.feed(at(20.0), 80.0), Some(Step::Back));
}

#[test]
fn leaving_the_edge_starts_the_wait_over() {
    let mut flip = EdgeFlip::default();
    flip.feed(at(740.0), 0.0);
    flip.feed(at(400.0), 400.0);
    assert_eq!(flip.wait(400.0), None);
    flip.feed(at(740.0), 1000.0);
    assert_eq!(flip.feed(at(740.0), 1200.0), None);
    assert_eq!(flip.feed(at(740.0), 1450.0), Some(Step::Forward));
}

#[test]
fn an_edge_with_no_page_behind_it_never_turns() {
    let mut flip = EdgeFlip::default();
    let last = Seen {
        forward: false,
        ..at(750.0)
    };
    assert_eq!(flip.feed(last, 0.0), None);
    assert_eq!(flip.feed(last, 5000.0), None);
    assert_eq!((flip.zone(), flip.wait(5000.0)), (None, None));
}

#[test]
fn far_above_or_below_the_board_is_not_its_edge() {
    let mut flip = EdgeFlip::default();
    let away = Seen {
        inside: false,
        ..at(750.0)
    };
    flip.feed(away, 0.0);
    assert_eq!(flip.feed(away, 5000.0), None);
}
