use crate::motion::{
    bounce::Bounce,
    hover::{HoverEffect, HoverShape, HoverSpring},
};

fn shape(effect: HoverEffect, bounce: Bounce) -> HoverShape {
    effect.shape(bounce).expect("this effect moves")
}

fn run(shape: &HoverShape, frames: usize) -> (f64, HoverSpring) {
    let mut spring = HoverSpring::default();
    let mut peak = 0.0_f64;
    for _ in 0..frames {
        spring.advance(1.0, 1.0 / 60.0, shape);
        peak = peak.max(spring.value);
    }
    (peak, spring)
}

#[test]
fn the_hover_effect_defaults_to_bouncing_on_touch() {
    assert_eq!(HoverEffect::default(), HoverEffect::Bounce);
    assert_eq!(HoverEffect::from_name("wobble"), HoverEffect::Bounce);
    assert_eq!(HoverEffect::from_name("near"), HoverEffect::Near);
    assert_eq!(HoverEffect::from_name("bold"), HoverEffect::Bold);
    assert_eq!(HoverEffect::from_name("touch"), HoverEffect::Touch);
    assert_eq!(HoverEffect::from_name("none"), HoverEffect::Still);
}

#[test]
fn swell_nearby_grows_as_the_pointer_approaches_and_on_touch_only_on_the_island() {
    let near = shape(HoverEffect::Near, Bounce::Regular);
    let touch = shape(HoverEffect::Touch, Bounce::Regular);
    assert_eq!(HoverEffect::Still.shape(Bounce::Regular), None);
    assert_eq!(near.nearness(0.0), 1.0);
    assert!(near.nearness(near.range / 2.0) > 0.0);
    assert_eq!(near.nearness(near.range), 0.0);
    assert_eq!(touch.nearness(0.0), 1.0);
    assert_eq!(touch.nearness(1.0), 0.0);
}

#[test]
fn bounce_on_touch_overshoots_a_little_and_settles_within_half_a_second() {
    let bounce = shape(HoverEffect::Bounce, Bounce::Regular);
    assert_eq!(bounce.nearness(1.0), 0.0);
    let (peak, spring) = run(&bounce, 30);
    assert!(peak > 1.05 && peak < 1.25, "{peak}");
    assert!((spring.value - 1.0).abs() < 0.03, "{}", spring.value);
    let (_, rested) = run(&bounce, 240);
    assert!(rested.settled(1.0));
}

#[test]
fn bounce_strength_only_changes_bounce_on_touch() {
    let peak = |bounce| run(&shape(HoverEffect::Bounce, bounce), 60).0;
    let (subtle, regular, bouncy) = (
        peak(Bounce::Subtle),
        peak(Bounce::Regular),
        peak(Bounce::Bouncy),
    );
    assert!(subtle > 1.0 && subtle < regular && regular < bouncy && bouncy < 1.35);
    for effect in HoverEffect::ALL {
        if effect != HoverEffect::Bounce {
            assert_eq!(effect.shape(Bounce::Bouncy), effect.shape(Bounce::Regular));
        }
    }
}

#[test]
fn the_critically_damped_hover_never_overshoots() {
    let near = shape(HoverEffect::Near, Bounce::Regular);
    let mut spring = HoverSpring::default();
    for _ in 0..120 {
        spring.advance(1.0, 1.0 / 60.0, &near);
        assert!(spring.value <= 1.0001);
    }
}

#[test]
fn non_finite_or_huge_steps_never_hang_or_corrupt_the_spring() {
    let near = shape(HoverEffect::Near, Bounce::Regular);
    let mut spring = HoverSpring::default();
    for bad in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -1.0] {
        spring.advance(1.0, bad, &near);
        assert_eq!(spring, HoverSpring::default());
    }
    let broken = HoverShape {
        response: 0.0,
        ..near
    };
    spring.advance(1.0, 0.5, &broken);
    assert_eq!(spring, HoverSpring::default());
    spring.advance(1.0, 1.0e9, &near);
    assert!(spring.settled(1.0));
}
