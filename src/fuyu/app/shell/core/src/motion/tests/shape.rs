use crate::motion::{
    preset::{Direction, MotionSettings, Preset},
    shape::{Frame, Morph, Shape},
};

const SMALL: Shape = Shape {
    width: 240.0,
    height: 36.0,
    radius: 18.0,
};
const LARGE: Shape = Shape {
    width: 460.0,
    height: 306.0,
    radius: 24.0,
};

fn opened(now: f64) -> Morph {
    let mut morph = Morph::still(Frame::collapsed(SMALL));
    let timing = MotionSettings::default().timing(Direction::Open);
    morph.turn(Frame::expanded(LARGE), timing, Direction::Open, now);
    morph
}

#[test]
fn opening_starts_at_the_bar_and_lands_on_the_panel() {
    let morph = opened(1_000.0);
    assert_eq!(morph.at(1_000.0).shape, SMALL);
    assert_eq!(morph.at(1_000.0).collapsed, 1.0);
    assert!(!morph.done(1_100.0));
    let halfway = morph.at(1_100.0);
    assert!(halfway.shape.width > SMALL.width && halfway.collapsed == 0.0);
    assert!(halfway.expanded > 0.0 && halfway.expanded < 1.0);
    assert!(morph.done(1_560.0));
    assert_eq!(morph.at(1_560.0), Frame::expanded(LARGE));
}

#[test]
fn turning_back_half_way_carries_on_from_where_it_is() {
    let mut morph = opened(0.0);
    let before = morph.at(90.0);
    let timing = MotionSettings::default().timing(Direction::Close);
    morph.turn(Frame::collapsed(SMALL), timing, Direction::Close, 90.0);
    assert_eq!(morph.at(90.0), before);
    assert_eq!(morph.at(1_000.0), Frame::collapsed(SMALL));
}

#[test]
fn asking_for_the_same_end_again_does_not_restart() {
    let mut morph = opened(0.0);
    let timing = MotionSettings::default().timing(Direction::Open);
    morph.turn(Frame::expanded(LARGE), timing, Direction::Open, 300.0);
    assert!(morph.done(560.0));
}

#[test]
fn a_size_change_at_rest_is_followed_at_once() {
    let mut morph = Morph::still(Frame::collapsed(SMALL));
    let wider = Shape {
        width: 300.0,
        ..SMALL
    };
    morph.follow(wider, 10.0);
    assert_eq!(morph.at(10.0).shape, wider);
    assert!(morph.done(10.0));
}

#[test]
fn turned_off_motion_jumps_to_the_end() {
    let mut morph = Morph::still(Frame::collapsed(SMALL));
    let settings = MotionSettings {
        preset: Preset::Still,
        ..MotionSettings::default()
    };
    morph.turn(
        Frame::expanded(LARGE),
        settings.timing(Direction::Open),
        Direction::Open,
        5.0,
    );
    assert_eq!(morph.at(5.0), Frame::expanded(LARGE));
    assert!(morph.done(5.0));
}
