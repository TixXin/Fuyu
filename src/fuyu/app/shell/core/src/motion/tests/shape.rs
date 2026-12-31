use crate::motion::{
    preset::{Direction, MotionSettings, Preset},
    shape::{Frame, Morph, Shape},
};

use super::lengths::timed;

const SMALL: Shape = Shape {
    width: 240.0,
    height: 36.0,
    radii: [18.0; 4],
};
const LARGE: Shape = Shape {
    width: 460.0,
    height: 306.0,
    radii: [24.0; 4],
};

fn unified() -> MotionSettings {
    MotionSettings {
        preset: Preset::Unified,
        speed: 1.0,
        ..MotionSettings::default()
    }
}

fn opened(now: f64) -> Morph {
    let mut morph = Morph::still(Frame::collapsed(SMALL));
    let timing = timed(unified(), Direction::Open);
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
    let timing = timed(unified(), Direction::Close);
    morph.turn(Frame::collapsed(SMALL), timing, Direction::Close, 90.0);
    assert_eq!(morph.at(90.0), before);
    assert_eq!(morph.at(1_000.0), Frame::collapsed(SMALL));
}

#[test]
fn asking_for_the_same_end_again_does_not_restart() {
    let mut morph = opened(0.0);
    let timing = timed(unified(), Direction::Open);
    morph.turn(Frame::expanded(LARGE), timing, Direction::Open, 300.0);
    assert!(morph.done(560.0));
}

#[test]
fn a_new_size_on_the_way_carries_on_and_leaves_the_words_alone() {
    let mut morph = opened(0.0);
    let timing = timed(unified(), Direction::Open);
    let before = morph.at(100.0);
    let taller = Shape {
        height: 412.0,
        ..LARGE
    };
    let undisturbed = morph.at(200.0).expanded;
    morph.turn(Frame::expanded(taller), timing, Direction::Open, 100.0);
    assert_eq!(morph.at(100.0), before);
    assert_eq!(morph.at(200.0).expanded, undisturbed);
    assert_eq!(morph.at(1_000.0), Frame::expanded(taller));
}

#[test]
fn other_words_on_an_open_island_fade_in_from_nothing() {
    let mut morph = Morph::still(Frame::expanded(LARGE));
    let timing = timed(unified(), Direction::Open);
    morph.swap_expanded(timing, 0.0);
    assert_eq!(morph.at(0.0).expanded, 0.0);
    assert_eq!(morph.at(0.0).shape, LARGE);
    assert_eq!(morph.at(1_000.0), Frame::expanded(LARGE));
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
        timed(settings, Direction::Open),
        Direction::Open,
        5.0,
    );
    assert_eq!(morph.at(5.0), Frame::expanded(LARGE));
    assert!(morph.done(5.0));
}
