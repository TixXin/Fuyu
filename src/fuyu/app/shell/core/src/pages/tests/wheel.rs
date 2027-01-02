use crate::pages::{
    keys::Held,
    layout::Step::{self, Back, Forward},
    wheel::{EXTEND_MS, IDLE_MS, LINE_PX, SETTLE_MS, Scroll, TouchPhase, Wheel, WheelModifier},
};

fn down(y: f64) -> Scroll {
    Scroll::Pixels { x: 0.0, y }
}

fn lines(y: f64) -> Scroll {
    Scroll::Lines { x: 0.0, y }
}

fn check(scale: f64, events: &[(f64, f64, Option<Step>)]) {
    let mut wheel = Wheel::default();
    for (delta, at, expected) in events {
        assert_eq!(wheel.feed(down(*delta), scale, *at), *expected, "at {at}");
    }
}

fn stream(delta: f64, scale: f64) -> usize {
    let mut wheel = Wheel::default();
    (0..40)
        .filter_map(|frame| wheel.feed(down(delta), scale, f64::from(frame) * 16.0))
        .count()
}

#[test]
fn a_scroll_turns_lines_into_pixels_and_picks_the_main_axis() {
    assert_eq!(down(120.0).pixels(), 120.0);
    assert_eq!(lines(1.0).pixels(), LINE_PX);
    assert_eq!(Scroll::Pixels { x: -60.0, y: 5.0 }.pixels(), -60.0);
}

#[test]
fn stepping_wraps_at_both_ends_and_a_single_page_stays() {
    assert_eq!(Back.wrap(0, 4), 3);
    assert_eq!(Forward.wrap(0, 4), 1);
    assert_eq!(Forward.wrap(3, 4), 0);
    assert_eq!(Back.wrap(3, 4), 2);
    assert_eq!(Forward.wrap(0, 1), 0);
    assert_eq!(Back.wrap(0, 1), 0);
}

#[test]
fn small_moves_add_up_and_inertia_is_swallowed() {
    let settled = 1_100.0 + SETTLE_MS + 50.0 + EXTEND_MS + 10.0;
    check(
        1.0,
        &[
            (20.0, 1_000.0, None),
            (20.0, 1_050.0, None),
            (15.0, 1_100.0, Some(Forward)),
            (80.0, 1_100.0 + SETTLE_MS - 50.0, None),
            (80.0, 1_100.0 + SETTLE_MS + 50.0, None),
            (30.0, settled, None),
            (30.0, settled + IDLE_MS + 50.0, None),
            (-60.0, settled + IDLE_MS + 80.0, Some(Back)),
        ],
    );
}

#[test]
fn mouse_notches_have_a_shorter_pause() {
    check(
        1.0,
        &[
            (100.0, 1_000.0, Some(Forward)),
            (100.0, 1_120.0, None),
            (100.0, 1_210.0, Some(Forward)),
            (120.0, 1_420.0, Some(Forward)),
        ],
    );
    let mut wheel = Wheel::default();
    assert_eq!(wheel.feed(lines(2.0), 1.0, 2_000.0), Some(Forward));
    assert_eq!(wheel.feed(lines(2.0), 1.0, 2_210.0), Some(Forward));
}

#[test]
fn scrolling_back_unlocks_at_once() {
    check(
        1.0,
        &[
            (120.0, 1_000.0, Some(Forward)),
            (-120.0, 1_080.0, Some(Back)),
            (100.0, 1_150.0, Some(Forward)),
            (25.0, 2_000.0, None),
            (30.0, 2_030.0, Some(Forward)),
            (-25.0, 2_120.0, None),
            (-30.0, 2_150.0, Some(Back)),
        ],
    );
}

#[test]
fn notches_are_recognized_at_every_screen_scale() {
    let single = |value: f64| f64::from(value as f32);
    let jitter = single(100.0 * 1.1) / single(1.1);
    for (scale, notch, wide) in [
        (1.25, 80.0, 96.0),
        (1.5, single(100.0 / 1.5), 160.0 / 1.5),
        (1.75, 100.0 / 1.75, 120.0 / 1.75),
        (2.0, 50.0, 60.0),
        (1.1, jitter, jitter),
    ] {
        check(
            scale,
            &[
                (notch, 1_000.0, Some(Forward)),
                (notch, 1_120.0, None),
                (notch, 1_210.0, Some(Forward)),
                (wide, 1_420.0, Some(Forward)),
            ],
        );
    }
    check(1.25, &[(single(400.0 / 3.0), 1_000.0, Some(Forward))]);
}

#[test]
fn trackpad_bursts_keep_the_long_pause() {
    for (scale, first, second) in [
        (1.0, 110.5, 110.5),
        (2.0, 110.5, 110.5),
        (1.5, 166.0 / 1.5, 73.2),
    ] {
        check(
            scale,
            &[(first, 1_000.0, Some(Forward)), (second, 1_250.0, None)],
        );
    }
    check(
        1.0,
        &[
            (110.0, 2_000.0, Some(Forward)),
            (40.0, 2_020.0, None),
            (60.0, 2_250.0, None),
        ],
    );
}

#[test]
fn a_fast_stream_of_whole_steps_still_turns_one_page() {
    assert_eq!(stream(120.0, 1.0), 1);
    assert_eq!(stream(100.0 / 1.5, 1.5), 1);
    check(
        1.0,
        &[
            (120.0, 1_000.0, Some(Forward)),
            (120.0, 1_016.0, None),
            (120.0, 1_250.0, None),
            (120.0, 1_440.0, None),
            (120.0, 1_550.0, None),
        ],
    );
}

#[test]
fn the_header_wheel_walks_the_visible_pages_and_loops() {
    let pages = ["home", "todo", "agents", "battery", "qq", "translation"];
    let mut wheel = Wheel::default();
    let mut current = "agents";
    let mut visited = Vec::new();
    for event in 0..6 {
        let scroll = Scroll::Pixels { x: 25.0, y: 0.0 };
        let now = 1_000.0 + f64::from(event) * 16.0;
        if let Some(page) = wheel.turn(scroll, 1.0, now, &pages, current) {
            current = page;
            visited.push(page);
        }
    }
    assert_eq!(visited, ["battery"]);
    let mut now = 2_000.0;
    for (delta, expected) in [
        (60.0, "qq"),
        (60.0, "translation"),
        (60.0, "home"),
        (-60.0, "translation"),
        (-60.0, "qq"),
        (-60.0, "battery"),
        (-60.0, "agents"),
        (-60.0, "todo"),
        (-60.0, "home"),
        (-60.0, "translation"),
    ] {
        let page = wheel.turn(down(delta), 1.0, now, &pages, current);
        assert_eq!(page, Some(expected));
        current = expected;
        now += SETTLE_MS + 50.0;
    }
    assert_eq!(wheel.turn(down(60.0), 1.0, now, &["todo"], "todo"), None);
}

#[test]
fn over_the_panel_only_the_chosen_modifier_turns_pages() {
    let none = Held::default();
    let alt = Held { alt: true, ..none };
    let ctrl = Held { ctrl: true, ..none };
    let win = Held { win: true, ..none };
    let shift = Held {
        shift: true,
        ..none
    };
    let both = Held { shift: true, ..alt };
    for (modifier, held, matches) in [
        (WheelModifier::Off, alt, false),
        (WheelModifier::Alt, none, false),
        (WheelModifier::Alt, alt, true),
        (WheelModifier::Alt, both, false),
        (WheelModifier::Ctrl, ctrl, true),
        (WheelModifier::Ctrl, win, true),
        (WheelModifier::Ctrl, alt, false),
        (WheelModifier::Shift, shift, true),
        (WheelModifier::Shift, both, false),
    ] {
        assert_eq!(modifier.matches(held), matches, "{modifier:?} {held:?}");
    }
}

#[test]
fn a_phased_trackpad_gesture_turns_only_once_even_across_jitter_and_long_momentum() {
    let mut wheel = Wheel::default();
    let events = [
        (TouchPhase::Started, 0.0, 0.0),
        (TouchPhase::Started, 100.0, 16.0),
        (TouchPhase::Moved, 80.0, 32.0),
        (TouchPhase::Ended, 0.0, 48.0),
        (TouchPhase::Moved, -2.0, 64.0),
        (TouchPhase::Moved, 60.0, 80.0),
        (TouchPhase::Moved, 60.0, 300.0),
        (TouchPhase::Moved, 60.0, 600.0),
        (TouchPhase::Moved, 60.0, 900.0),
    ];
    let turns: Vec<_> = events
        .into_iter()
        .filter_map(|(phase, delta, at)| {
            wheel.feed_phase(Scroll::Pixels { x: delta, y: 0.0 }, phase, 2.0, at)
        })
        .collect();
    assert_eq!(turns, [Forward]);

    let next = wheel.feed_phase(
        Scroll::Pixels { x: 60.0, y: 0.0 },
        TouchPhase::Started,
        2.0,
        920.0,
    );
    assert_eq!(next, Some(Forward));
}
