use super::*;
use crate::settings::FadePreset;

#[test]
fn a_side_keeps_only_what_differs_and_follows_again_when_picked_the_same() {
    let mut look = LookSettings::default();
    look.change(Side::Closed, |own| own.put_on(Material::Liquid));
    assert_eq!(look.material(), Material::Solid);
    assert_eq!(look.on(Side::Closed).material(), Material::Liquid);
    look.change(Side::Closed, |own| own.put_on(Material::Solid));
    look.change(Side::Closed, |own| own.opacity = 1.0);
    look.change(Side::Open, |own| own.fade_like(FadePreset::Medium));
    assert!(look.on(Side::Closed).fades_like(FadePreset::Medium));
}

#[test]
fn a_closed_island_that_was_told_not_to_fade_stays_so() {
    let mut look = LookSettings { fade: true, fade_bar: false, ..LookSettings::default() };
    assert!(!look.on(Side::Closed).fade);
    look.change(Side::Closed, |own| own.fade = true);
    assert!(look.on(Side::Closed).fade && look.fade_bar);
}
