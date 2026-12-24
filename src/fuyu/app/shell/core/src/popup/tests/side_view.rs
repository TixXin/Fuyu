use crate::{place::Rect, popup::*};

const WORK: Rect = Rect::new(0, 0, 1920, 1040);

fn popup(left: i32, top: i32) -> Rect {
    Rect::new(left, top, 380, 559)
}

#[test]
fn the_preview_goes_right_when_it_fits_and_left_otherwise() {
    let size = (420, 559);
    assert_eq!(
        beside(popup(100, 100), size, WORK, 8),
        (Rect::new(488, 100, 420, 559), Side::Right)
    );
    assert_eq!(
        beside(popup(1500, 100), size, WORK, 8),
        (Rect::new(1072, 100, 420, 559), Side::Left)
    );
}

#[test]
fn the_preview_stays_on_the_work_area() {
    let size = (420, 559);
    let narrow = Rect::new(0, 0, 900, 1040);
    let at = |popup, area| {
        let (frame, side) = beside(popup, size, area, 8);
        (frame.left, frame.top, side)
    };
    assert_eq!(at(popup(100, 700), WORK), (488, 481, Side::Right));
    assert_eq!(at(popup(200, 0), narrow), (480, 0, Side::Right));
    assert_eq!(at(popup(320, 0), narrow), (0, 0, Side::Left));
}

#[test]
fn standard_keeps_the_old_size_beside_the_popup() {
    let standard = |left, scale| view_frame(ViewSize::Standard, popup(left, 100), WORK, scale);
    assert_eq!(
        standard(100, 1.0),
        (Rect::new(488, 100, 420, 559), Side::Right)
    );
    assert_eq!(
        standard(100, 1.5),
        (Rect::new(492, 100, 630, 559), Side::Right)
    );
    assert_eq!(
        standard(1500, 1.0),
        (Rect::new(1072, 100, 420, 559), Side::Left)
    );
}

#[test]
fn medium_takes_a_share_of_the_work_area_and_flips_sides() {
    let medium = |left, top| view_frame(ViewSize::Medium, popup(left, top), WORK, 1.0);
    assert_eq!(
        medium(100, 100),
        (Rect::new(488, 100, 1152, 780), Side::Right)
    );
    assert_eq!(
        medium(1400, 100),
        (Rect::new(240, 100, 1152, 780), Side::Left)
    );
    assert_eq!(
        medium(1400, 600),
        (Rect::new(240, 260, 1152, 780), Side::Left)
    );
}

#[test]
fn full_covers_the_work_area_of_the_popup_screen() {
    let second = Rect::new(1920, 0, 1920, 1080);
    assert_eq!(
        view_frame(ViewSize::Full, popup(2000, 100), second, 1.0),
        (second, Side::Right)
    );
    assert_eq!(
        view_frame(ViewSize::Full, popup(1500, 100), WORK, 1.0),
        (WORK, Side::Left)
    );
}

#[test]
fn custom_sizes_are_scaled_and_kept_on_the_work_area() {
    let custom = |width, height, scale| {
        view_frame(
            ViewSize::Custom { width, height },
            popup(100, 100),
            WORK,
            scale,
        )
    };
    assert_eq!(
        custom(600, 500, 1.0),
        (Rect::new(488, 100, 600, 500), Side::Right)
    );
    assert_eq!(
        custom(600, 500, 2.0),
        (Rect::new(496, 40, 1200, 1000), Side::Right)
    );
    assert_eq!(custom(4000, 3000, 1.0), (WORK, Side::Right));
}

#[test]
fn the_size_key_cycles_three_steps_and_double_click_toggles_full() {
    let own = ViewSize::Custom {
        width: 600,
        height: 500,
    };
    let next = |size| step(size, ViewStep::Next, ViewSize::Standard);
    assert_eq!(next(ViewSize::Standard), ViewSize::Medium);
    assert_eq!(next(ViewSize::Medium), ViewSize::Full);
    assert_eq!(next(ViewSize::Full), ViewSize::Standard);
    assert_eq!(next(own), ViewSize::Medium);
    assert_eq!(
        step(own, ViewStep::ToggleFull, ViewSize::Standard),
        ViewSize::Full
    );
    assert_eq!(step(ViewSize::Full, ViewStep::ToggleFull, own), own);
}

#[test]
fn dragging_an_edge_respects_the_minimum_and_the_work_area() {
    let start = Rect::new(500, 100, 420, 559);
    let drag = |grip, by| resized(start, grip, by, 1.0, WORK);
    let none = Grip::default();
    let (east, west) = (Grip { east: true, ..none }, Grip { west: true, ..none });
    let north = Grip {
        north: true,
        ..none
    };
    let north_west = Grip {
        west: true,
        ..north
    };
    let south_east = Grip {
        south: true,
        ..east
    };
    assert_eq!(drag(east, (100, 50)), Rect::new(500, 100, 520, 559));
    assert_eq!(drag(north_west, (-60, -40)), Rect::new(440, 60, 480, 599));
    assert_eq!(drag(west, (300, 0)), Rect::new(600, 100, 320, 559));
    assert_eq!(
        drag(south_east, (5000, 5000)),
        Rect::new(500, 100, 1420, 940)
    );
    assert_eq!(drag(north, (0, -500)), Rect::new(500, 0, 420, 659));
}
