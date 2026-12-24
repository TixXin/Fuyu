use super::super::*;

#[test]
fn a_press_that_moves_no_more_than_the_slop_stays_a_press() {
    assert!(!starts_drag((100.0, 100.0), (100.0, 100.0)));
    assert!(!starts_drag((100.0, 100.0), (104.0, 100.0)));
    assert!(starts_drag((100.0, 100.0), (104.5, 100.0)));
    assert!(!starts_drag((100.0, 100.0), (102.0, 98.0)));
    assert!(starts_drag((100.0, 100.0), (103.0, 97.0)));
}

#[test]
fn the_grabbed_point_stays_under_the_cursor() {
    let window = Rect::new(300, 0, 820, 460);
    let grab = Grab::of((520.5, 40.0), window, 1.0);
    assert_eq!(grab.origin((520.5, 40.0), 1.0), (300, 0));
    assert_eq!(grab.origin((700.2, 12.0), 1.0), (480, -28));
    assert_eq!(grab.origin((-100.0, 900.0), 1.0), (-321, 860));
}

#[test]
fn on_a_screen_with_another_scale_the_same_part_of_the_island_stays_held() {
    let window = Rect::new(300, 0, 820, 460);
    let grab = Grab::of((500.0, 40.0), window, 1.0);
    assert_eq!(grab.origin((3000.0, 200.0), 1.5), (2700, 140));
}
