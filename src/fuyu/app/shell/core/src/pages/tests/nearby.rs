use crate::{
    open::linger::Bounds,
    pages::nearby::{Near, near},
};

const fn arrow(left: f64) -> Bounds {
    Bounds { left, top: 140.0, right: left + 20.0, bottom: 196.0 }
}

const ARROWS: [Bounds; 2] = [arrow(0.0), arrow(780.0)];

fn seen(forward: bool, over: bool) -> Option<Near> {
    Some(Near { forward, over })
}

#[test]
fn an_arrow_comes_only_when_the_pointer_is_close_to_it() {
    assert_eq!(near((400.0, 168.0), &ARROWS, None), None);
    assert_eq!(near((740.0, 168.0), &ARROWS, None), seen(true, false));
    assert_eq!(near((60.0, 168.0), &ARROWS, None), seen(false, false));
    assert_eq!(near((790.0, 168.0), &ARROWS, None), seen(true, true));
}

#[test]
fn the_buttons_in_the_corners_do_not_bring_an_arrow() {
    for y in [24.0, 296.0] {
        assert_eq!(near((776.0, y), &ARROWS, None), None);
        assert_eq!(near((776.0, y), &ARROWS, seen(true, false)), None);
    }
}

#[test]
fn an_arrow_goes_a_little_further_away_than_it_came() {
    let between = (720.0, 168.0);
    assert_eq!(near(between, &ARROWS, None), None);
    assert_eq!(near(between, &ARROWS, seen(true, true)), seen(true, false));
    assert_eq!(near(between, &ARROWS, seen(false, false)), None);
    assert_eq!(near((700.0, 168.0), &ARROWS, seen(true, false)), None);
}
