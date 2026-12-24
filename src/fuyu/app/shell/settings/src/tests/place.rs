use crate::place::{Area, LEAST, Place, USUAL, fit};

const MAIN: Area = Area {
    x: 0.0,
    y: 0.0,
    width: 1_920.0,
    height: 1_040.0,
};

const SECOND: Area = Area {
    x: 1_920.0,
    y: 0.0,
    width: 1_280.0,
    height: 680.0,
};

fn at(x: f32, y: f32, width: f32, height: f32) -> Place {
    Place {
        x,
        y,
        width,
        height,
        maximized: false,
    }
}

#[test]
fn the_first_time_it_opens_in_the_middle_of_the_main_screen() {
    let place = fit(None, &[MAIN, SECOND]);
    assert_eq!((place.width, place.height), USUAL);
    assert_eq!((place.x, place.y), (470.0, 160.0));
    let small = fit(None, &[SECOND]);
    assert_eq!((small.y, small.height), (0.0, 680.0));
}

#[test]
fn it_comes_back_where_it_was_and_no_smaller() {
    let kept = at(2_000.0, 20.0, 1_100.0, 900.0);
    assert_eq!(fit(Some(kept), &[MAIN, SECOND]), kept);
    let half_out = at(-800.0, 100.0, 980.0, 720.0);
    assert_eq!(fit(Some(half_out), &[MAIN]), half_out);
}

#[test]
fn a_title_bar_nobody_could_reach_is_brought_back() {
    let gone = [
        at(2_000.0, 20.0, 1_100.0, 700.0),
        at(-900.0, 100.0, 980.0, 700.0),
        at(100.0, -40.0, 980.0, 700.0),
        at(100.0, 1_030.0, 980.0, 700.0),
    ];
    for kept in gone {
        let place = fit(Some(kept), &[MAIN]);
        assert_eq!((place.width, place.height), (kept.width, kept.height));
        assert!(place.x >= 0.0 && place.y >= 0.0, "{place:?}");
        assert!(place.x + place.width <= MAIN.width, "{place:?}");
    }
}

#[test]
fn sizes_that_make_no_sense_are_not_used() {
    let place = fit(Some(at(f32::NAN, 0.0, 980.0, 720.0)), &[MAIN]);
    assert_eq!((place.width, place.height), USUAL);
    let tiny = fit(Some(at(10.0, 10.0, 5.0, 5.0)), &[MAIN]);
    assert_eq!((tiny.width, tiny.height), LEAST);
}
