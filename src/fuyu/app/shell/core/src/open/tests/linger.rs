use crate::open::linger::{Bounds, Linger};

fn panel(left: f64, width: f64) -> Bounds {
    Bounds {
        left,
        top: 0.0,
        right: left + width,
        bottom: 300.0,
    }
}

const WIDE: (f64, f64) = (100.0, 600.0);
const NARROW: (f64, f64) = (200.0, 400.0);

fn poll(linger: &mut Linger, (left, width): (f64, f64), at: (f64, f64)) -> bool {
    linger.inside(true, panel(left, width), Some(at))
}

#[test]
fn a_panel_that_shrinks_away_from_a_still_pointer_keeps_the_hover() {
    let mut linger = Linger::default();
    assert!(poll(&mut linger, WIDE, (110.0, 20.0)));
    assert!(poll(&mut linger, NARROW, (110.0, 20.0)));
    assert!(poll(&mut linger, NARROW, (110.0, 20.0)));
    assert!(poll(&mut linger, NARROW, (150.0, 40.0)));
    assert_eq!(linger.held(), Some(panel(100.0, 600.0)));
}

#[test]
fn leaving_the_old_bounds_or_entering_the_new_panel_ends_the_hold() {
    let mut linger = Linger::default();
    assert!(poll(&mut linger, WIDE, (110.0, 20.0)));
    assert!(poll(&mut linger, NARROW, (110.0, 20.0)));
    assert!(!poll(&mut linger, NARROW, (90.0, 20.0)));
    assert!(!poll(&mut linger, NARROW, (110.0, 20.0)));

    assert!(poll(&mut linger, WIDE, (110.0, 20.0)));
    assert!(poll(&mut linger, NARROW, (110.0, 20.0)));
    assert!(poll(&mut linger, NARROW, (250.0, 20.0)));
    assert!(!poll(&mut linger, NARROW, (110.0, 20.0)));
}

#[test]
fn moving_out_of_an_unchanged_panel_still_leaves() {
    let mut linger = Linger::default();
    assert!(poll(&mut linger, WIDE, (110.0, 20.0)));
    assert!(!poll(&mut linger, WIDE, (90.0, 20.0)));
}

#[test]
fn a_shrink_while_the_pointer_was_already_outside_does_not_hold() {
    let mut linger = Linger::default();
    assert!(!poll(&mut linger, WIDE, (110.0, 400.0)));
    assert!(!poll(&mut linger, NARROW, (110.0, 20.0)));
}

#[test]
fn collapsing_or_leaving_the_window_drops_the_hold() {
    for gone in [Some((110.0, 20.0)), None] {
        let mut linger = Linger::default();
        assert!(poll(&mut linger, WIDE, (110.0, 20.0)));
        assert!(poll(&mut linger, NARROW, (110.0, 20.0)));
        assert!(!linger.inside(false, panel(200.0, 300.0), gone));
        assert!(!poll(&mut linger, NARROW, (110.0, 20.0)));
    }
}
