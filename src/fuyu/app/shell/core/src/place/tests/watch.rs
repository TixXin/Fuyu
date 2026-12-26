use std::time::{Duration, Instant};

use super::super::watch::{FIRST_LOOK, SECOND_LOOK};
use super::super::*;

const BUILT_IN: Screen = Screen::new(
    1,
    Rect::new(0, 0, 3420, 2214),
    Rect::new(0, 74, 3420, 2140),
    2.0,
);
const EXTERNAL: Screen = Screen::new(
    2,
    Rect::new(3420, 0, 2560, 1440),
    Rect::new(3420, 50, 2560, 1390),
    1.0,
);
const NOTCH: Notch = Notch::real(200.0, 37.0);

#[test]
fn listing_order_alone_is_not_a_change() {
    assert_eq!(
        ScreenLayout::of(&[BUILT_IN, EXTERNAL]),
        ScreenLayout::of(&[EXTERNAL, BUILT_IN])
    );
}

#[test]
fn plugging_a_display_in_or_out_is_a_change() {
    assert_ne!(
        ScreenLayout::of(&[BUILT_IN]),
        ScreenLayout::of(&[BUILT_IN, EXTERNAL])
    );
}

#[test]
fn moving_the_dock_or_changing_resolution_is_a_change() {
    let dock_left = Screen {
        work: Rect::new(160, 74, 3260, 2214 - 74),
        ..BUILT_IN
    };
    assert_ne!(
        ScreenLayout::of(&[BUILT_IN]),
        ScreenLayout::of(&[dock_left])
    );
    let scaled = Screen {
        frame: Rect::new(0, 0, 2940, 1912),
        work: Rect::new(0, 74, 2940, 1838),
        ..BUILT_IN
    };
    assert_ne!(ScreenLayout::of(&[BUILT_IN]), ScreenLayout::of(&[scaled]));
    let rearranged = Screen {
        frame: Rect::new(-2560, 0, 2560, 1440),
        work: Rect::new(-2560, 50, 2560, 1390),
        ..EXTERNAL
    };
    assert_ne!(
        ScreenLayout::of(&[BUILT_IN, EXTERNAL]),
        ScreenLayout::of(&[BUILT_IN, rearranged])
    );
}

#[test]
fn a_notch_appearing_alone_is_a_change() {
    let notched = Screen {
        notch: Some(NOTCH),
        ..BUILT_IN
    };
    assert_ne!(ScreenLayout::of(&[BUILT_IN]), ScreenLayout::of(&[notched]));
}

#[test]
fn a_placement_that_failed_is_tried_again_on_the_next_look() {
    let before = [BUILT_IN];
    let after = [BUILT_IN, EXTERNAL];
    let mut watcher = ScreenWatcher::new(&before);
    let mut tries = 0;
    for outcome in [Err("not yet".to_string()), Ok(()), Ok(())] {
        let expected = outcome.clone();
        let looked = watcher.look(&after, false, || {
            tries += 1;
            outcome
        });
        assert_eq!(looked, expected);
    }
    assert_eq!(tries, 2);
}

#[test]
fn a_layout_change_is_looked_at_twice_and_then_the_thread_rests() {
    let start = Instant::now();
    let mut recheck = ScreenRecheck::default();
    assert_eq!(
        (recheck.remaining(start), recheck.take_due(start)),
        (None, None)
    );

    recheck.note(start, true);
    assert_eq!(recheck.remaining(start), Some(FIRST_LOOK));
    assert_eq!(recheck.take_due(start), None);
    assert_eq!(recheck.take_due(start + FIRST_LOOK), Some(true));
    assert_eq!(recheck.take_due(start + FIRST_LOOK), None);
    assert_eq!(
        recheck.remaining(start + FIRST_LOOK),
        Some(SECOND_LOOK - FIRST_LOOK)
    );
    assert_eq!(recheck.take_due(start + SECOND_LOOK), Some(true));
    assert_eq!(
        (
            recheck.remaining(start + SECOND_LOOK),
            recheck.take_due(start + SECOND_LOOK)
        ),
        (None, None)
    );
}

#[test]
fn a_burst_of_changes_waits_for_the_last_one() {
    let start = Instant::now();
    let later = start + Duration::from_millis(300);
    let mut recheck = ScreenRecheck::default();
    recheck.note(start, true);
    recheck.note(later, true);
    assert_eq!(recheck.take_due(start + FIRST_LOOK), None);
    assert_eq!(recheck.take_due(later + FIRST_LOOK), Some(true));
}

#[test]
fn a_scale_message_places_again_once_after_a_layout_change_and_then_only_compares() {
    let start = Instant::now();
    let mut recheck = ScreenRecheck::default();
    recheck.note(start, false);
    assert_eq!(recheck.take_due(start + FIRST_LOOK), Some(false));

    recheck.note(start, true);
    recheck.note(start, false);
    assert_eq!(recheck.take_due(start + SECOND_LOOK), Some(true));
    assert_eq!(recheck.take_due(start + SECOND_LOOK), Some(true));

    let moved = start + SECOND_LOOK;
    recheck.note(moved, false);
    assert_eq!(recheck.take_due(moved + FIRST_LOOK), Some(true));
    assert_eq!(recheck.take_due(moved + SECOND_LOOK), Some(true));

    recheck.note(moved + SECOND_LOOK, false);
    assert_eq!(
        recheck.take_due(moved + SECOND_LOOK + FIRST_LOOK),
        Some(false)
    );
}
