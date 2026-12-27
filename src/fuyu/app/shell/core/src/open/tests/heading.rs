use crate::open::{
    heading::{Heading, Intent, PROBE_MS, Sample, is_on, is_within, open_delay},
    linger::Bounds,
};

const BUTTONS: [Bounds; 2] = [
    Bounds {
        left: 260.0,
        top: 8.0,
        right: 310.0,
        bottom: 30.0,
    },
    Bounds {
        left: 318.0,
        top: 8.0,
        right: 368.0,
        bottom: 30.0,
    },
];

fn at(x: f64, y: f64, at: f64) -> Sample {
    Sample { x, y, at }
}

fn moved(samples: &[Sample]) -> Heading {
    let mut heading = Heading::default();
    for sample in samples {
        heading.moved(*sample);
    }
    heading
}

#[test]
fn a_button_reaches_a_little_past_its_edge_and_over_the_gap_to_the_next() {
    for (x, on) in [(280.0, true), (314.0, true), (252.0, true), (120.0, false)] {
        assert_eq!(is_on(&BUTTONS, x, 18.0), on, "{x}");
    }
}

#[test]
fn the_reach_around_a_button_can_be_given() {
    let within = |x, y| is_within(&BUTTONS, (x, y), (5.0, 6.0));
    assert!(within(314.0, 18.0) && within(280.0, 35.0));
    assert!(!within(254.0, 18.0) && !within(280.0, 37.0));
}

#[test]
fn sweeping_toward_a_button_counts_until_it_stops_or_turns_away() {
    let toward = |samples: &[Sample]| moved(samples).is_toward(&BUTTONS, 1_000.0);
    assert!(toward(&[at(110.0, 18.0, 920.0), at(150.0, 18.0, 970.0)]));
    assert!(!toward(&[at(150.0, 18.0, 920.0), at(110.0, 18.0, 970.0)]));
    assert!(!toward(&[at(110.0, 18.0, 600.0), at(150.0, 18.0, 650.0)]));
    assert!(!toward(&[at(120.0, 18.0, 950.0), at(120.5, 18.0, 980.0)]));
}

#[test]
fn sweeping_down_toward_a_banner_counts_and_up_does_not() {
    let banner = [Bounds {
        left: 40.0,
        top: 52.0,
        right: 360.0,
        bottom: 116.0,
    }];
    let down = moved(&[at(160.0, 20.0, 940.0), at(160.0, 34.0, 980.0)]);
    let up = moved(&[at(160.0, 34.0, 940.0), at(160.0, 18.0, 980.0)]);
    assert!(down.is_toward(&banner, 1_000.0));
    assert!(!up.is_toward(&banner, 1_000.0));
}

#[test]
fn the_button_the_way_to_it_and_the_rest_are_told_apart() {
    let now = 2_000.0;
    let intent = |samples: &[Sample]| moved(samples).intent(&BUTTONS, None, now);
    assert_eq!(intent(&[at(314.0, 18.0, 1_990.0)]), Intent::OnButton);
    assert_eq!(
        intent(&[at(140.0, 18.0, 1_940.0), at(180.0, 18.0, 1_980.0)]),
        Intent::Heading
    );
    assert_eq!(
        intent(&[at(110.0, 18.0, 1_550.0), at(120.0, 18.0, 1_600.0)]),
        Intent::Body
    );
}

#[test]
fn a_bar_with_buttons_waits_a_moment_and_one_without_keeps_its_delay() {
    assert!((150.0..=300.0).contains(&PROBE_MS));
    for (delay, has_buttons, waited, expected) in [
        (0.0, false, 0.0, 0.0),
        (300.0, false, 0.0, 300.0),
        (0.0, true, 0.0, PROBE_MS),
        (300.0, true, 0.0, 300.0),
        (0.0, true, 120.0, PROBE_MS - 120.0),
        (0.0, true, PROBE_MS + 40.0, 0.0),
    ] {
        assert_eq!(open_delay(delay, has_buttons, waited), expected);
    }
}

#[test]
fn it_watches_first_when_there_are_buttons_and_not_when_there_are_none() {
    let entered = 1_000.0;
    let intent = |samples: &[Sample], buttons: &[Bounds], now: f64| {
        moved(samples).intent(buttons, Some(entered), now)
    };
    assert_eq!(intent(&[], &BUTTONS, entered), Intent::Probing);
    let far = at(20.0, 18.0, entered + 40.0);
    assert_eq!(intent(&[far], &BUTTONS, entered + 40.0), Intent::Probing);
    assert_eq!(intent(&[], &[], entered), Intent::Body);
    let settled = entered + PROBE_MS;
    let beside = at(120.0, 18.0, entered + 40.0);
    assert_eq!(intent(&[beside], &BUTTONS, settled), Intent::Body);
    let under = at(270.0, 35.0, entered + 60.0);
    assert_eq!(intent(&[under], &BUTTONS, settled), Intent::OnButton);
}

#[test]
fn small_quick_steps_add_up_and_turning_or_resting_starts_over() {
    let first = at(100.0, 18.0, 1_000.0);
    let steps = [
        first,
        at(101.0, 18.0, 1_008.0),
        at(102.0, 18.0, 1_016.0),
        at(103.0, 18.0, 1_024.0),
    ];
    let start = moved(&steps[..1]);
    assert_eq!((start.previous(), start.current()), (None, Some(first)));
    let heading = moved(&steps);
    assert_eq!(heading.previous(), Some(first));
    assert_eq!(heading.current(), Some(steps[3]));
    assert!(heading.is_toward(&BUTTONS, 1_030.0));

    let mut same = heading;
    same.moved(at(103.0, 18.0, 1_100.0));
    assert_eq!(same.current(), Some(steps[3]));

    let mut turned = heading;
    turned.moved(at(101.0, 18.0, 1_040.0));
    assert_eq!(turned.previous(), Some(steps[3]));
    assert!(!turned.is_toward(&BUTTONS, 1_050.0));

    let mut rested = heading;
    let late = at(105.0, 18.0, 1_400.0);
    rested.moved(late);
    assert_eq!((rested.previous(), rested.current()), (None, Some(late)));
}
