use super::*;
use crate::place::Rect;

const SCREEN: Rect = Rect::new(0, 0, 3840, 2160);
const AREA: Rect = Rect::new(0, 2100, 3840, 60);

fn flat(start: i32, end: i32) -> Rect {
    Rect::new(start, 2100, end - start, 60)
}

fn bar(area: Rect, parts: Vec<Part>) -> Bar {
    Bar {
        id: 7,
        area,
        screen: SCREEN,
        scale: 1.0,
        primary: true,
        covered: false,
        light: false,
        parts: Some(parts),
    }
}

fn left_aligned() -> Bar {
    bar(
        AREA,
        vec![
            Part::Obstacle(flat(0, 69)),
            Part::Obstacle(flat(69, 179)),
            Part::Obstacle(flat(179, 1236)),
            Part::Tray(flat(3279, 3734)),
            Part::Tray(flat(3734, 3840)),
        ],
    )
}

fn centered() -> Bar {
    bar(
        AREA,
        vec![
            Part::Obstacle(flat(0, 200)),
            Part::Obstacle(flat(1500, 2300)),
            Part::Tray(flat(3279, 3840)),
        ],
    )
}

fn placed(bar: &Bar, sizes: &[i32], gap: i32) -> Vec<Option<Span>> {
    arrange(&free(bar, gap), tray_start(bar), sizes, gap)
}

const fn want(width: f64) -> Want {
    Want {
        width,
        screen: None,
    }
}

#[test]
fn reads_which_edge_the_bar_is_on() {
    let edge = |area| bar(area, Vec::new()).edge();
    assert_eq!(edge(AREA), Edge::Bottom);
    assert_eq!(edge(Rect::new(0, 0, 3840, 60)), Edge::Top);
    assert_eq!(edge(Rect::new(0, 0, 80, 2160)), Edge::Left);
    assert_eq!(edge(Rect::new(3760, 0, 80, 2160)), Edge::Right);
}

#[test]
fn an_auto_hidden_bar_shows_only_a_sliver() {
    assert!(!left_aligned().is_hidden());
    assert!(bar(Rect::new(0, 2158, 3840, 60), Vec::new()).is_hidden());
}

#[test]
fn free_room_skips_buttons_and_tray_with_a_margin() {
    assert_eq!(free(&left_aligned(), 8), [Span::new(1244, 3271)]);
    assert_eq!(
        free(&centered(), 8),
        [Span::new(208, 1492), Span::new(2308, 3271)]
    );
}

#[test]
fn the_first_item_sits_next_to_the_tray() {
    assert_eq!(
        placed(&left_aligned(), &[400, 300], 8),
        [Some(Span::new(2871, 3271)), Some(Span::new(2563, 2863))]
    );
}

#[test]
fn a_centred_bar_falls_back_to_the_wider_left_gap() {
    assert_eq!(
        placed(&centered(), &[900, 1100, 2000], 8),
        [
            Some(Span::new(2371, 3271)),
            Some(Span::new(392, 1492)),
            None
        ]
    );
}

#[test]
fn without_a_tray_the_last_gap_comes_first() {
    let bar = bar(AREA, vec![Part::Obstacle(flat(0, 500))]);
    assert_eq!(placed(&bar, &[100], 0), [Some(Span::new(3740, 3840))]);
}

#[test]
fn an_upright_bar_uses_the_other_axis_but_shows_no_strip() {
    let area = Rect::new(0, 0, 80, 2160);
    let bar = bar(
        area,
        vec![
            Part::Obstacle(Rect::new(0, 0, 80, 600)),
            Part::Tray(Rect::new(0, 1800, 80, 360)),
        ],
    );
    assert_eq!(placed(&bar, &[200], 0), [Some(Span::new(1600, 1800))]);
    assert_eq!(
        bar.place(Span::new(1600, 1800)),
        Rect::new(0, 1600, 80, 200)
    );
    let seat = seat(&[bar], want(100.0));
    assert_eq!((seat.state, seat.at), (State::Upright, None));
}

#[test]
fn the_strip_is_as_wide_as_asked_on_that_screen() {
    let bar = Bar {
        scale: 1.5,
        ..left_aligned()
    };
    let seat = seat(&[bar], want(280.0));
    assert_eq!(seat.state, State::Shown);
    assert_eq!(seat.at, Some(Rect::new(3279 - 10 - 420, 2100, 420, 60)));
    assert_eq!(seat.bar, Some(7));
}

#[test]
fn a_strip_that_cannot_be_seen_has_no_place() {
    let hidden = Bar {
        area: Rect::new(0, 2158, 3840, 60),
        ..left_aligned()
    };
    let covered = Bar {
        covered: true,
        ..left_aligned()
    };
    let unread = Bar {
        parts: None,
        ..left_aligned()
    };
    let full = bar(AREA, vec![Part::Obstacle(flat(0, 3700))]);
    for (bar, state) in [
        (hidden, State::BarHidden),
        (covered, State::Covered),
        (unread, State::NoRoom),
        (full, State::NoRoom),
    ] {
        let seat = seat(&[bar], want(280.0));
        assert_eq!((seat.state, seat.at), (state, None));
    }
    assert_eq!(seat(&[], want(280.0)), Seat::default());
}

#[test]
fn a_named_screen_never_falls_back_to_the_main_one() {
    let upper = Rect::new(0, -2160, 3840, 2160);
    let second = Bar {
        id: 8,
        screen: upper,
        area: Rect::new(0, -60, 3840, 60),
        primary: false,
        parts: Some(Vec::new()),
        ..left_aligned()
    };
    let there = |bars: &[Bar], screen| {
        seat(
            bars,
            Want {
                width: 280.0,
                screen,
            },
        )
        .bar
    };
    let one = [left_aligned()];
    assert_eq!(there(&one, Some(upper)), None);
    assert_eq!(there(&one, None), Some(7));
    let both = [second, left_aligned()];
    assert_eq!(there(&both, Some(upper)), Some(8));
    assert_eq!(there(&both, None), Some(7));
}

#[test]
fn only_the_picked_plugin_gets_the_slot() {
    let offered = ["lyrics/strip", "stocks/strip"];
    let settings = |picked: Option<&str>| TaskbarSettings {
        off: false,
        picked: picked.map(str::to_owned),
    };
    assert_eq!(settings(None).chosen(&offered), Some("lyrics/strip"));
    assert_eq!(
        settings(Some("stocks/strip")).chosen(&offered),
        Some("stocks/strip")
    );
    assert_eq!(settings(Some("gone/strip")).chosen(&offered), None);
    let off = TaskbarSettings {
        off: true,
        ..settings(None)
    };
    assert_eq!(off.chosen(&offered), None);
}

#[test]
fn settings_from_anywhere_can_be_read() {
    let read = |text: &str| {
        serde_json::from_str::<TaskbarSettings>(text)
            .unwrap()
            .cleaned()
    };
    assert_eq!(read("{}"), TaskbarSettings::default());
    assert_eq!(read(r#"{"picked":""}"#), TaskbarSettings::default());
    assert_eq!(read(r#"{"picked":"a/b"}"#).picked.as_deref(), Some("a/b"));
}

#[test]
fn non_finite_width_or_broken_scale_is_never_reported_as_shown() {
    for bad_width in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let result = seat(&[left_aligned()], want(bad_width));
        assert_eq!((result.state, result.at, result.logical), (State::NoRoom, None, None));
    }
    for bad_scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let bar = Bar {
            scale: bad_scale,
            ..left_aligned()
        };
        let result = seat(&[bar], want(200.0));
        assert_eq!((result.state, result.at, result.logical), (State::NoRoom, None, None));
    }
}

#[test]
fn select_bars_handles_primary_all_named_and_missing() {
    let second_screen = Rect::new(-1920, 0, 1920, 1080);
    let second = Bar {
        id: 8,
        screen: second_screen,
        area: Rect::new(-1920, 1032, 1920, 48),
        primary: false,
        parts: Some(Vec::new()),
        ..left_aligned()
    };
    let bars = [second, left_aligned()];
    let ids = |target| select_bars(&bars, target).into_iter().map(|bar| bar.id).collect::<Vec<_>>();
    assert_eq!(ids(Target::Primary), [7]);
    assert_eq!(ids(Target::All), [7, 8]);
    assert_eq!(ids(Target::Screen(second_screen)), [8]);
    assert_eq!(ids(Target::Screen(Rect::new(9999, 0, 100, 100))), Vec::<isize>::new());
    assert_eq!(ids(Target::Missing), Vec::<isize>::new());
}

#[test]
fn slots_are_exclusive_per_screen_and_released_when_unplugged_or_closed() {
    let a = SCREEN;
    let b = Rect::new(3840, 0, 1920, 1080);
    let mut slots = Slots::default();
    assert_eq!(slots.claim("one", &[a]), [a]);
    assert_eq!(slots.claim("two", &[a]), Vec::<Rect>::new());
    assert!(slots.taken_by_other("two", a));
    assert_eq!(slots.claim("two", &[a, b]), [b]);
    assert_eq!(slots.owned_by("two"), [b]);
    assert_eq!(slots.claim("two", &[a]), Vec::<Rect>::new());
    assert_eq!(slots.owned_by("two"), Vec::<Rect>::new());
    assert_eq!(slots.claim("three", &[b]), [b]);
    slots.release("one");
    assert_eq!(slots.claim("two", &[a, b]), [a]);
}
