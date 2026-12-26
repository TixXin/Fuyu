use crate::{place::Rect, popup::*};

const WORK: Rect = Rect::new(0, 0, 1920, 1032);
const SIZE: (i32, i32) = (380, 559);

#[test]
fn the_popup_stays_on_the_work_area() {
    let area = Rect::new(0, 0, 1920, 1040);
    assert_eq!(by_pointer((100, 100), (380, 480), area, 12), (112, 112));
    assert_eq!(by_pointer((1900, 1000), (380, 480), area, 12), (1508, 508));
    assert_eq!(by_pointer((10, 10), (2000, 480), area, 12), (0, 22));
}

#[test]
fn a_popup_clear_of_the_start_menu_stays_where_it_is() {
    let flyout = Rect::new(0, 160, 880, 872);
    assert_eq!(
        beside_flyout(flyout, (1000, 200), SIZE, WORK, 12),
        (1000, 200)
    );
}

#[test]
fn a_popup_under_the_start_menu_moves_beside_it() {
    let left = Rect::new(0, 160, 880, 872);
    let right = Rect::new(1040, 160, 880, 872);
    let middle = Rect::new(420, 300, 1080, 732);
    let narrow = Rect::new(0, 0, 1800, 1032);
    assert_eq!(beside_flyout(left, (308, 208), SIZE, WORK, 12), (892, 208));
    assert_eq!(
        beside_flyout(right, (1200, 600), SIZE, WORK, 12),
        (648, 473)
    );
    assert_eq!(
        beside_flyout(middle, (600, 500), (380, 200), narrow, 12),
        (28, 500)
    );
}

#[test]
fn a_popup_with_no_room_beside_the_start_menu_goes_above_it_or_stays() {
    let wide = Rect::new(100, 600, 1720, 432);
    assert_eq!(
        beside_flyout(wide, (700, 700), (380, 300), WORK, 12),
        (700, 288)
    );
    assert_eq!(beside_flyout(WORK, (700, 300), SIZE, WORK, 12), (700, 300));
}

#[test]
fn size_and_gap_follow_the_screen_it_opens_on() {
    let second = Spot {
        work: Rect::new(1920, 0, 3840, 2100),
        scale: 1.5,
        pointer: Some((2000, 100)),
        flyout: None,
    };
    assert_eq!(
        place(Anchor::Pointer, (380.0, 559.0), second),
        Rect::new(2018, 118, 570, 839)
    );
}

#[test]
fn without_a_pointer_it_sits_a_third_down_and_a_kept_place_is_kept_on_screen() {
    let spot = Spot {
        work: WORK,
        scale: 1.0,
        pointer: None,
        flyout: None,
    };
    let size = (380.0, 559.0);
    assert_eq!(
        place(Anchor::Pointer, size, spot),
        Rect::new(770, 157, 380, 559)
    );
    assert_eq!(
        place(Anchor::Center, size, spot),
        Rect::new(770, 157, 380, 559)
    );
    assert_eq!(
        place(Anchor::At((40, 60)), size, spot),
        Rect::new(40, 60, 380, 559)
    );
    assert_eq!(
        place(Anchor::At((1800, 900)), size, spot),
        Rect::new(1540, 473, 380, 559)
    );
}
