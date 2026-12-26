use crate::{place::Area, tray::neighbours};

fn tiles() -> Vec<Area> {
    let tile = |left, top| Area::new(left, top, 80.0, 60.0);
    let wide = |top| Area::new(0.0, top, 320.0, 30.0);
    vec![
        tile(0.0, 0.0),
        tile(100.0, 0.0),
        tile(200.0, 0.0),
        wide(80.0),
        wide(120.0),
        tile(10.0, 170.0),
        tile(220.0, 170.0),
    ]
}

#[test]
fn down_and_up_go_to_the_closest_row() {
    let next = |from, down| neighbours(&tiles(), from, down).first().copied();
    assert_eq!(next(0, true), Some(3));
    assert_eq!(next(2, true), Some(3));
    assert_eq!(next(3, true), Some(4));
    assert_eq!(next(3, false), Some(1));
    assert_eq!(next(6, false), Some(4));
}

#[test]
fn the_same_row_is_never_the_next_one() {
    assert!(!neighbours(&tiles(), 0, true).contains(&1));
}

#[test]
fn past_the_last_row_it_goes_round() {
    assert_eq!(neighbours(&tiles(), 6, true), [0]);
    assert_eq!(neighbours(&tiles(), 1, false), [6]);
    assert!(neighbours(&[], 0, true).is_empty());
}
