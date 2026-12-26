use crate::pages::{
    layout::Step::{self, Back, Forward},
    swipe::{QUIET_MS, Swipe},
};

const SWIPE: [f64; 7] = [2.0, 6.0, 12.0, 20.0, 26.0, 22.0, 16.0];
const MOMENTUM: [f64; 12] = [12.0, 10.0, 8.0, 6.0, 5.0, 4.0, 3.0, 2.0, 2.0, 1.0, 1.0, 1.0];

fn replay(parts: &[&[f64]]) -> Vec<Step> {
    let mut swipe = Swipe::default();
    parts
        .concat()
        .into_iter()
        .enumerate()
        .filter_map(|(index, dx)| swipe.feed(dx, 0.0, index as f64 * 16.0))
        .collect()
}

#[test]
fn a_sideways_swipe_turns_one_page_and_the_rest_of_it_does_nothing() {
    let mut swipe = Swipe::default();
    let turns: Vec<_> = (0..25)
        .filter_map(|event| swipe.feed(12.0, 1.0, f64::from(event) * 16.0))
        .collect();
    assert_eq!(turns, [Forward]);
    assert_eq!(swipe.feed(-120.0, 0.0, 400.0 + QUIET_MS + 1.0), Some(Back));
}

#[test]
fn a_second_swipe_turns_again_while_the_first_ones_momentum_dies_out() {
    let back = SWIPE.map(|dx| -dx);
    assert_eq!(replay(&[&SWIPE, &MOMENTUM]), [Forward]);
    assert_eq!(
        replay(&[&SWIPE, &MOMENTUM, &SWIPE, &MOMENTUM]),
        [Forward, Forward]
    );
    assert_eq!(replay(&[&SWIPE, &MOMENTUM[..4], &back]), [Forward, Back]);
    let uneven = [
        2.0, 6.0, 12.0, 20.0, 26.0, 14.0, 9.0, 7.0, 12.0, 18.0, 22.0, 20.0, 16.0, 12.0, 8.0,
    ];
    assert_eq!(replay(&[&uneven]), [Forward]);
}

#[test]
fn a_mostly_vertical_scroll_never_turns_the_page() {
    let mut swipe = Swipe::default();
    for event in 0..25 {
        assert_eq!(swipe.feed(10.0, 40.0, f64::from(event) * 16.0), None);
    }
}
