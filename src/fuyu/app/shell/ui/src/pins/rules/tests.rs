use super::*;

fn screen(left: i32, width: i32, height: i32, scale: f32) -> Screen {
    let area = Pixels::new(left, 0, width, height);
    let work = Pixels::new(left, 0, width, height - 40);
    Screen {
        id: left.to_string(),
        area,
        work,
        scale,
        primary: left == 0,
        notch: None,
    }
}

fn two() -> [Screen; 2] {
    [screen(0, 1920, 1080, 1.0), screen(1920, 2560, 1440, 1.5)]
}

fn after(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn at(x: i32, y: i32) -> Point {
    Point { x, y }
}

#[test]
fn a_notch_of_the_wheel_is_a_tenth_more_or_less_and_stops_at_the_ends() {
    assert!((next_zoom(1.0, true) - 1.1).abs() < 1e-6);
    assert_eq!(next_zoom(next_zoom(1.0, true), false), 1.0);
    assert_eq!(next_zoom(0.91, true), 1.0);
    assert_eq!(next_zoom(7.9, true), 8.0);
    assert_eq!(next_zoom(0.1, false), 0.1);
    assert_eq!(next_opacity(1.0, false), 0.9);
    assert_eq!(next_opacity(0.9, true), 1.0);
    assert_eq!(next_opacity(0.2, false), 0.2);
    assert_eq!(
        (
            zoom(f32::NAN),
            zoom(20.0),
            opacity(f32::INFINITY),
            opacity(-1.0)
        ),
        (1.0, 8.0, 1.0, 0.2)
    );
}

#[test]
fn a_picture_is_shown_in_screen_pixels_and_folds_no_bigger_than_it_is() {
    assert_eq!(sized((400, 200), 0.5, 1.0), (200, 100));
    assert_eq!(sized((400, 200), 1.0, 2.0), (200, 100));
    assert_eq!(sized((100, 100), 0.1, 1.0), (16, 16));
    assert_eq!(folded((200, 100), 1.0), (56, 56));
    assert_eq!(folded((200, 100), 2.0), (100, 100));
    assert_eq!(folded((30, 80), 1.0), (30, 30));
}

#[test]
fn neither_side_takes_more_than_four_fifths_of_the_screen() {
    let [one, _] = two();
    assert_eq!(most_zoom(&one, (384, 100), 1.0), 4.0);
    assert_eq!(most_zoom(&one, (100, 1728), 1.0), 0.5);
    assert_eq!(most_zoom(&one, (3072, 100), 2.0), 1.0);
    let zoom = most_zoom(&one, (30_720, 100), 1.0);
    assert_eq!(sized((30_720, 100), zoom, 1.0), (1536, 16));
}

#[test]
fn zooming_keeps_what_is_under_the_pointer_and_a_new_zoom_keeps_the_centre() {
    let shown = Pixels::new(100, 100, 200, 100);
    assert_eq!(zoomed(shown, at(150, 150), (400, 200)), at(50, 50));
    assert_eq!(zoomed(shown, at(100, 100), (400, 200)), at(100, 100));
    assert_eq!(zoomed(shown, at(9999, 9999), (100, 50)), at(200, 150));
    assert_eq!(centred(shown, (400, 200)), at(0, 50));
}

#[test]
fn a_window_with_less_than_forty_pixels_showing_comes_back_onto_the_nearest_screen() {
    let screens = two();
    let back = |x, y| reached(Pixels::new(x, y, 200, 100), &screens);
    assert_eq!(back(-160, 10), at(-160, 10));
    assert_eq!(back(-161, 10), at(0, 10));
    assert_eq!(back(500, 1041), at(500, 940));
    assert_eq!(back(6000, 3000), at(4280, 1300));
    assert_eq!(
        reached(Pixels::new(4421, 10, 200, 100), &screens),
        at(4280, 10)
    );
    assert_eq!(
        reached(Pixels::new(4420, 10, 200, 100), &screens),
        at(4420, 10)
    );
    assert_eq!(reached(Pixels::new(-10, 10, 20, 20), &screens), at(0, 10));
    assert_eq!(reached(Pixels::new(9000, 10, 20, 20), &[]), at(9000, 10));
}

#[test]
fn a_new_window_appears_by_the_pointer_inside_that_screen() {
    let screens = two();
    assert_eq!(
        by_pointer(Some(at(300, 300)), (200, 100), &screens),
        at(300, 300)
    );
    assert_eq!(
        by_pointer(Some(at(1900, 1070)), (200, 100), &screens),
        at(1720, 940)
    );
    assert_eq!(by_pointer(None, (200, 100), &screens), at(860, 470));
}

#[test]
fn two_presses_close_in_time_and_place_are_a_double_click() {
    let first = (after(1000), at(10, 10));
    assert!(is_twice(first, (after(1350), at(14, 14)), 1.0));
    assert!(!is_twice(first, (after(1351), at(10, 10)), 1.0));
    assert!(!is_twice(first, (after(1100), at(17, 10)), 1.0));
    assert!(is_twice(first, (after(1100), at(19, 10)), 1.5));
}

#[test]
fn room_for_a_menu_or_a_toolbar_goes_the_way_that_has_it() {
    let screens = two();
    assert_eq!(
        menu_room(at(100, 100), (300, 300), &screens),
        Pixels::new(100, 100, 300, 300)
    );
    assert_eq!(
        menu_room(at(1800, 1000), (300, 300), &screens),
        Pixels::new(1500, 700, 300, 300)
    );
    let below = around(Pixels::new(100, 100, 200, 100), (460, 120), 10, &screens);
    assert_eq!(
        (below.window, below.above, below.leftward),
        (Pixels::new(90, 90, 480, 240), false, false)
    );
    let above = around(Pixels::new(1700, 900, 200, 100), (460, 120), 10, &screens);
    assert_eq!(
        (above.window, above.above, above.leftward),
        (Pixels::new(1430, 770, 480, 240), true, true)
    );
}

#[test]
fn only_as_many_pixels_are_decoded_as_are_shown() {
    assert_eq!(decoded((4000, 2000), 0.5, None), (2000, 1000));
    assert_eq!(decoded((4000, 2000), 3.0, None), (4000, 2000));
    assert_eq!(decoded((400, 200), 1.0, Some(56.0)), (112, 56));
    assert_eq!(decoded((40, 20), 1.0, Some(56.0)), (40, 20));
}
