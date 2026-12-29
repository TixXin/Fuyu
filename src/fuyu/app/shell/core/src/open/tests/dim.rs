use crate::{open::dim::{Fading, Quiet, SeeThrough}, settings::Material};

const LOOK: SeeThrough = SeeThrough {
    material: Material::Clear,
    fade: None,
    ground: 0.8,
    closed: None,
    peek: None,
    island: 0.9,
    idle: Some(Fading {
        after_ms: 30_000.0,
        down_to: 0.35,
    }),
};

#[test]
fn it_is_quiet_long_enough_once_and_any_touch_starts_over() {
    let mut quiet = Quiet::default();
    assert!(!quiet.is_long(1e9) && quiet.due_at(0.0).is_none());
    quiet.watch(Some(30.0), 100.0);
    quiet.watch(Some(30.0), 120.0);
    assert_eq!(quiet.due_at(120.0), Some(130.0));
    assert!(!quiet.is_long(129.0) && quiet.is_long(130.0));
    assert_eq!(quiet.due_at(130.0), None);
    assert!(quiet.touched(140.0));
    assert!(!quiet.is_long(140.0) && !quiet.touched(150.0));
    assert_eq!(quiet.due_at(150.0), Some(180.0));
    quiet.watch(None, 160.0);
    quiet.watch(Some(30.0), 170.0);
    assert_eq!(quiet.due_at(170.0), Some(200.0));
}

#[test]
fn a_dimmed_island_is_never_clearer_than_the_usual_one() {
    assert_eq!((LOOK.opacity(false), LOOK.opacity(true)), (0.9, 0.35));
    let faint = SeeThrough {
        island: 0.2,
        ..LOOK
    };
    assert_eq!(faint.opacity(true), 0.2);
    let never = SeeThrough { idle: None, ..LOOK };
    assert_eq!(never.opacity(true), 0.9);
    let solid = LOOK.solid();
    assert_eq!((solid.ground, solid.opacity(false)), (1.0, 1.0));
    assert_eq!(solid.opacity(true), 0.35);
}
