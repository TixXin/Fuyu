use crate::open::haptic::{GAP_MS, Haptic, Strength};

#[test]
fn only_known_strengths_are_read_and_the_first_is_light() {
    let read = |text: &str| serde_json::from_str::<Strength>(text).ok();
    assert_eq!(read(r#""light""#), Some(Strength::Light));
    assert_eq!(read(r#""medium""#), Some(Strength::Medium));
    assert_eq!(read(r#""strong""#), Some(Strength::Strong));
    assert_eq!(read(r#""heavy""#), None);
    assert_eq!(Strength::default(), Strength::Light);
}

#[test]
fn it_taps_only_on_the_way_into_the_bar_and_only_when_chosen() {
    let mut haptic = Haptic::default();
    assert_eq!(haptic.looked(None, true, true, 20.0), None);
    assert_eq!(haptic.looked(None, true, false, 40.0), None);
    let medium = Some(Strength::Medium);
    assert_eq!(haptic.looked(medium, true, true, 60.0), medium);
    assert_eq!(haptic.looked(medium, true, true, 2_000.0), None);
}

#[test]
fn coming_back_at_once_does_not_tap_again() {
    let strong = Some(Strength::Strong);
    let mut haptic = Haptic::default();
    let mut look = |inside, now| haptic.looked(strong, true, inside, now);
    assert_eq!(look(true, 0.0), strong);
    assert_eq!(look(false, 50.0), None);
    assert_eq!(look(true, 200.0), None);
    assert_eq!(look(false, 300.0), None);
    assert_eq!(look(true, GAP_MS - 1.0), None);
    assert_eq!(look(false, GAP_MS), None);
    assert_eq!(look(true, GAP_MS), strong);
}

#[test]
fn an_open_tucked_or_dragged_island_does_not_tap() {
    let light = Some(Strength::Light);
    let mut haptic = Haptic::default();
    assert_eq!(haptic.looked(light, false, true, 0.0), None);
    assert_eq!(haptic.looked(light, true, true, 1_000.0), None);
    assert_eq!(haptic.looked(light, true, false, 2_000.0), None);
    assert_eq!(haptic.looked(light, false, true, 3_000.0), None);
    haptic.forget_inside();
    assert_eq!(haptic.looked(light, true, true, 6_000.0), light);
}

#[test]
fn a_clock_set_back_does_not_swallow_the_taps() {
    let light = Some(Strength::Light);
    let mut haptic = Haptic::default();
    assert_eq!(haptic.looked(light, true, true, 10_000.0), light);
    assert_eq!(haptic.looked(light, true, false, 10_050.0), None);
    assert_eq!(haptic.looked(light, true, true, 1_000.0), light);
    assert_eq!(haptic.looked(light, true, false, 1_050.0), None);
    assert_eq!(haptic.looked(light, true, true, 1_200.0), None);
}
