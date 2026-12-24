use super::super::edges::{
    bottom_stage_y, bottom_tuck_depth, has_top_inset, is_top_attached, near_bottom, near_home,
    screen_below, top_inset,
};
use super::super::*;
use super::WORK;

#[test]
fn top_docked_taskbar_pushes_island_below_the_work_area() {
    assert_eq!(top_inset(0, 48), 48);
    assert_eq!(top_inset(0, 0), 0);
    assert_eq!(top_inset(-1080, -1080), 0);
    assert_eq!(top_inset(0, -10), 0);
}

#[test]
fn default_position_is_attached_only_without_a_margin() {
    assert!(is_top_attached(None, 0.0, 0));
    assert!(is_top_attached(None, 0.0, 48));
    assert!(!is_top_attached(None, 12.0, 0));
}

#[test]
fn custom_position_is_attached_only_when_flush_with_the_top() {
    let at = |y| Some(Position::at(420, y));
    assert!(is_top_attached(at(0), 0.0, 0));
    assert!(is_top_attached(at(0), 40.0, 0));
    assert!(is_top_attached(at(-1080), 0.0, -1080));
    assert!(is_top_attached(at(48), 0.0, 48));
    assert!(!is_top_attached(at(1), 0.0, 0));
    assert!(!is_top_attached(at(180), 0.0, 0));
    assert!(!is_top_attached(at(0), 0.0, 48));
}

#[test]
fn drops_near_the_top_snap_flush_and_others_stay() {
    let at = |top| TopEdge::new(top, top, true);
    assert_eq!(at(0).snapped(0, 16.0), 0);
    assert_eq!(at(0).snapped(16, 16.0), 0);
    assert_eq!(at(0).snapped(-16, 16.0), 0);
    assert_eq!(at(0).snapped(17, 16.0), 17);
    assert_eq!(at(-1080).snapped(-1070, 24.0), -1080);
    assert_eq!(at(48).snapped(60, 24.0), 48);
    assert_eq!(at(48).snapped(300, 24.0), 300);
}

#[test]
fn the_top_edge_is_the_screen_top_over_the_menu_bar_and_the_work_area_under_it() {
    assert_eq!(TopEdge::new(0, 37, false), TopEdge { y: 0, reach: 37 });
    assert_eq!(TopEdge::new(0, 37, true), TopEdge { y: 37, reach: 37 });
    assert_eq!(TopEdge::new(0, 48, false), TopEdge { y: 0, reach: 48 });
    assert_eq!(TopEdge::new(0, 48, true), TopEdge { y: 48, reach: 48 });
    assert_eq!(
        TopEdge::new(-1080, -1055, false),
        TopEdge {
            y: -1080,
            reach: -1055
        }
    );
    assert_eq!(TopEdge::new(0, 0, false), TopEdge { y: 0, reach: 0 });
    assert_eq!(TopEdge::new(100, 40, true), TopEdge { y: 100, reach: 100 });
    let inset = |top, work_top| {
        has_top_inset(&Screen::new(
            1,
            Rect::new(0, top, 1920, 1080),
            Rect::new(0, work_top, 1920, 1032),
            1.0,
        ))
    };
    assert!(inset(0, 48));
    assert!(inset(-1080, -1044));
    assert!(!inset(0, 0));
    assert!(!inset(-1080, -1080));
    assert!(!inset(0, -10));
}

#[test]
fn over_the_menu_bar_a_drop_at_its_lower_edge_still_snaps_to_the_screen_top() {
    let over = TopEdge::new(0, 37, false);
    assert_eq!(over.snapped(37, 16.0), 0);
    assert_eq!(over.snapped(53, 16.0), 0);
    assert_eq!(over.snapped(54, 16.0), 54);
    assert_eq!(over.snapped(12, 16.0), 0);
    let under = TopEdge::new(0, 37, true);
    assert_eq!(under.snapped(37, 16.0), 37);
    assert_eq!(under.snapped(22, 16.0), 37);
    assert_eq!(under.snapped(54, 16.0), 54);
}

#[test]
fn a_drop_anywhere_above_the_top_edge_snaps_back_to_it() {
    let flat = TopEdge::new(0, 0, true);
    assert_eq!(flat.snapped(-17, 16.0), 0);
    assert_eq!(flat.snapped(-400, 16.0), 0);
    let under = TopEdge::new(0, 37, true);
    assert_eq!(under.snapped(0, 16.0), 37);
    assert_eq!(under.snapped(-30, 16.0), 37);
    assert_eq!(TopEdge::new(0, 37, false).snapped(-30, 16.0), 0);
    assert_eq!(TopEdge::new(0, 48, true).snapped(10, 16.0), 48);
    let upper = TopEdge::new(-1080, -1080, true);
    assert_eq!(upper.snapped(-1200, 16.0), -1080);
    assert_eq!(upper.snapped(-1063, 16.0), -1063);
}

#[test]
fn an_island_dropped_off_the_top_belongs_to_the_nearest_screen_under_it() {
    let stacked: [Rect; 2] = [Rect::new(0, 0, 1920, 1080), Rect::new(0, -1080, 1920, 1080)];
    assert_eq!(screen_below((960.0, -1200.0), stacked), Some(1));
    assert_eq!(screen_below((960.0, -20.0), stacked), Some(0));
    assert_eq!(screen_below((960.0, 500.0), stacked), None);
    let side_by_side: [Rect; 2] = [
        Rect::new(0, 0, 1710, 1112),
        Rect::new(1710, -200, 2560, 1440),
    ];
    assert_eq!(screen_below((800.0, -50.0), side_by_side), Some(0));
    assert_eq!(screen_below((2000.0, -250.0), side_by_side), Some(1));
    assert_eq!(screen_below((5000.0, -50.0), side_by_side), None);
}

#[test]
fn a_drop_within_forty_points_of_the_centre_goes_home() {
    let screen = Rect::new(0, 0, 1710, 1112);
    assert!(near_home(445, 820.0, screen, 40.0));
    assert!(near_home(485, 820.0, screen, 40.0));
    assert!(near_home(405, 820.0, screen, 40.0));
    assert!(!near_home(486, 820.0, screen, 40.0));
    assert!(!near_home(404, 820.0, screen, 40.0));
    assert!(!near_home(0, 820.0, screen, 40.0));
    assert!(near_home(
        -1920 + 550,
        820.0,
        Rect::new(-1920, 0, 1920, 1080),
        40.0
    ));
    assert!(!near_home(
        445,
        820.0,
        Rect::new(-1920, 0, 1920, 1080),
        40.0
    ));
    assert!(near_home(
        1890,
        1640.0,
        Rect::new(1000, 0, 3420, 2224),
        80.0
    ));
}

#[test]
fn the_stage_sits_on_the_bottom_of_the_work_area_and_tucks_below_it() {
    assert_eq!(bottom_stage_y(WORK, 460, 0), 580);
    assert_eq!(bottom_stage_y(Rect::new(0, 48, 1920, 1032), 460, 0), 620);
    assert_eq!(bottom_stage_y(WORK, 460, 24), 604);
    assert_eq!(
        bottom_stage_y(Rect::new(-1920, -1080, 1920, 1032), 920, 0),
        -968
    );
    assert_eq!(bottom_tuck_depth(true, -28, true), 28);
    assert_eq!(bottom_tuck_depth(true, -28, false), 0);
    assert_eq!(bottom_tuck_depth(false, -28, true), 0);
}

#[test]
fn only_drops_near_or_below_the_bottom_snap() {
    assert!(near_bottom(1040.0, WORK, 16.0));
    assert!(near_bottom(1024.0, WORK, 16.0));
    assert!(near_bottom(1080.0, WORK, 16.0));
    assert!(!near_bottom(1023.0, WORK, 16.0));
    assert!(!near_bottom(600.0, WORK, 16.0));
}
