use super::{CANVAS, frame};
use crate::desktop::{
    GAP,
    arrange::{carried, cleared, landed},
};

#[test]
fn a_carried_card_is_pulled_to_edges_nearby_and_follows_the_pointer_elsewhere() {
    let other = [frame(400.0, 200.0, 208.0, 144.0)];
    let near = carried(frame(406.0, 366.0, 208.0, 144.0), &other, CANVAS);
    assert_eq!((near.left, near.top), (400.0, 360.0));
    let beside = carried(frame(621.0, 207.0, 208.0, 144.0), &other, CANVAS);
    assert_eq!((beside.left, beside.top), (624.0, 200.0));
    let free = carried(frame(833.0, 501.0, 208.0, 144.0), &other, CANVAS);
    assert_eq!((free.left, free.top), (833.0, 501.0));
}

#[test]
fn a_dropped_card_lands_on_the_grid_inside_the_screen() {
    let landed = |left, top| {
        let made = landed(frame(left, top, 208.0, 144.0), &[], CANVAS).unwrap();
        (made.left, made.top)
    };
    assert_eq!(landed(833.0, 501.0), (832.0, 496.0));
    assert_eq!(landed(-300.0, -20.0), (16.0, 16.0));
    assert_eq!(landed(5000.0, 5000.0), (1056.0, 640.0));
}

#[test]
fn cards_never_lie_on_each_other() {
    let other = [frame(400.0, 208.0, 208.0, 144.0)];
    let made = landed(frame(420.0, 220.0, 208.0, 144.0), &other, CANVAS).unwrap();
    assert!(!made.meets(&other[0], GAP));
    let far = (made.left - 420.0).hypot(made.top - 220.0);
    assert!(far < 260.0, "{made:?}");
}

#[test]
fn a_full_screen_refuses_the_card() {
    let mut all = Vec::new();
    for left in 0..9 {
        for top in 0..7 {
            all.push(frame(
                16.0 + 144.0 * f64::from(left),
                16.0 + 112.0 * f64::from(top),
                128.0,
                96.0,
            ));
        }
    }
    let wanted = frame(400.0, 208.0, 320.0, 272.0);
    assert_eq!(landed(wanted, &all, CANVAS), None);
}

#[test]
fn cards_that_touch_stay_when_the_layout_is_only_shown() {
    let other = [frame(16.0, 16.0, 208.0, 144.0)];
    let touching = frame(224.0, 16.0, 208.0, 144.0);
    assert_eq!(cleared(touching, &other, CANVAS, 0.0), Some(touching));
}
