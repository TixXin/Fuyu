use crate::pages::{
    layout::Step::{self, Back, Forward},
    swipe::{QUIET_MS, Swipe},
    wheel::TouchPhase,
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

#[test]
fn a_phased_trackpad_swipe_turns_only_once_across_lift_and_momentum() {
    let mut swipe = Swipe::default();
    let events = [
        (TouchPhase::Started, 0.0),
        (TouchPhase::Started, 12.0),
        (TouchPhase::Moved, 28.0),
        (TouchPhase::Moved, 46.0),
        (TouchPhase::Moved, 38.0),
        (TouchPhase::Ended, 0.0),
        (TouchPhase::Moved, 6.0),
        (TouchPhase::Moved, 18.0),
        (TouchPhase::Moved, 32.0),
        (TouchPhase::Moved, 28.0),
        (TouchPhase::Moved, 20.0),
        (TouchPhase::Moved, -4.0),
        (TouchPhase::Moved, 16.0),
        (TouchPhase::Moved, 24.0),
        (TouchPhase::Moved, 40.0),
        (TouchPhase::Moved, 30.0),
    ];
    let turns: Vec<_> = events
        .into_iter()
        .enumerate()
        .filter_map(|(index, (phase, dx))| {
            swipe.feed_phase(dx, 0.0, phase, f64::from(index as u32) * 16.0)
        })
        .collect();
    assert_eq!(turns, [Forward]);

    let second = [
        (TouchPhase::Started, 0.0),
        (TouchPhase::Started, 20.0),
        (TouchPhase::Moved, 35.0),
        (TouchPhase::Moved, 35.0),
        (TouchPhase::Ended, 0.0),
    ];
    let again: Vec<_> = second
        .into_iter()
        .enumerate()
        .filter_map(|(index, (phase, dx))| {
            swipe.feed_phase(dx, 0.0, phase, 260.0 + f64::from(index as u32) * 16.0)
        })
        .collect();
    assert_eq!(again, [Forward]);
}

#[test]
fn a_zero_horizontal_frame_does_not_rearm_an_unphased_swipe() {
    let mut swipe = Swipe::default();
    let frames = [
        (20.0, 0.0),
        (30.0, 0.0),
        (40.0, 0.0),
        (20.0, 0.0),
        (0.0, 0.0),
        (0.0, 2.0),
        (12.0, 0.0),
        (16.0, 0.0),
        (24.0, 0.0),
        (30.0, 0.0),
        (30.0, 0.0),
        (30.0, 0.0),
    ];
    let turns: Vec<_> = frames
        .into_iter()
        .enumerate()
        .filter_map(|(index, (dx, dy))| swipe.feed(dx, dy, f64::from(index as u32) * 16.0))
        .collect();
    assert_eq!(turns, [Forward]);
}
