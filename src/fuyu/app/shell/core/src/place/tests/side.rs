use super::super::side::{along_for, near_side, side_origin};
use super::super::*;
use super::WORK;

#[test]
fn only_drops_near_a_side_snap() {
    assert_eq!(near_side(10.0, 300.0, WORK, 16.0), Some(Edge::Left));
    assert_eq!(near_side(-40.0, 300.0, WORK, 16.0), Some(Edge::Left));
    assert_eq!(near_side(1610.0, 300.0, WORK, 16.0), Some(Edge::Right));
    assert_eq!(near_side(1700.0, 300.0, WORK, 16.0), Some(Edge::Right));
    assert_eq!(near_side(17.0, 300.0, WORK, 16.0), None);
    assert_eq!(near_side(800.0, 300.0, WORK, 16.0), None);
}

#[test]
fn a_side_shared_with_another_monitor_is_not_outer() {
    let main = Rect::new(0, 0, 1920, 1080);
    let left = Rect::new(-1920, 0, 1920, 1080);
    let above = Rect::new(0, -1080, 1920, 1080);
    assert!(!is_outer(Edge::Left, main, [main, left]));
    assert!(is_outer(Edge::Right, main, [main, left]));
    assert!(is_outer(Edge::Left, main, [main, above]));
    assert!(!is_outer(Edge::Right, left, [main, left]));
    let below = Rect::new(480, 1080, 1920, 1080);
    assert!(!is_outer(Edge::Bottom, main, [main, below]));
    assert!(is_outer(Edge::Bottom, below, [main, below]));
    assert!(is_outer(Edge::Bottom, main, [main, left, above]));
    assert!(!is_outer(Edge::Top, main, [main, above]));
    assert!(is_outer(Edge::Top, above, [main, above]));
    assert!(is_outer(Edge::Top, main, [main, left, below]));
    let offset_above = Rect::new(-400, -1440, 2560, 1440);
    assert!(!is_outer(Edge::Top, main, [main, offset_above]));
    let diagonal_above = Rect::new(1920, -1080, 1920, 1080);
    assert!(is_outer(Edge::Top, main, [main, diagonal_above]));
}

#[test]
fn the_column_panel_and_handle_share_a_center_line_and_stay_on_screen() {
    assert_eq!(side_origin(Edge::Left, 0.0, WORK, 820, 120.0), (0, 0));
    assert_eq!(side_origin(Edge::Right, 1.0, WORK, 820, 120.0), (1100, 920));
    assert_eq!(side_origin(Edge::Left, 0.5, WORK, 820, 120.0), (0, 460));
    assert_eq!(side_origin(Edge::Left, 0.5, WORK, 820, 400.0), (0, 320));
    assert_eq!(side_origin(Edge::Left, 0.5, WORK, 820, 72.0), (0, 484));
    assert_eq!(side_origin(Edge::Right, 0.9, WORK, 820, 400.0), (1100, 640));
    assert_eq!(
        side_origin(Edge::Left, 0.5, Rect::new(0, 48, 1920, 1032), 820, 72.0),
        (0, 528)
    );
    assert_eq!(along_for(520.0, WORK), 0.5);
    assert_eq!(along_for(-20.0, WORK), 0.0);
    assert_eq!(along_for(2000.0, WORK), 1.0);
    assert_eq!(along_for(10.0, Rect::new(0, 0, 0, 0)), 0.5);
}

#[test]
fn a_collapsed_side_island_is_a_column_and_tucks_into_the_handle() {
    let mut state = Stage {
        attached_edge: Some(Edge::Left),
        side_column_height: 152.0,
        ..Default::default()
    };
    assert_eq!(state.base_size(), (44.0, 152.0));
    assert_eq!(state.bottom_corner_radius(), 22.0);
    state.tucked = true;
    assert_eq!(state.base_size(), (12.0, 72.0));
    state.tucked = false;
    state.mode = Mode::Expanded;
    assert_eq!(
        state.base_size(),
        (state.expanded_width, state.expanded_height)
    );
}

#[test]
fn a_tall_side_column_grows_the_stage() {
    let mut state = Stage {
        attached_edge: Some(Edge::Left),
        side_column_height: 700.0,
        collapsed_scale: 1.0,
        ..Default::default()
    };
    assert_eq!(stage_height_for(&state), 724.0);
    state.attached_edge = None;
    assert!(stage_height_for(&state) < 724.0);
}

#[test]
fn only_left_and_right_are_stored_sides() {
    let mut position = Position::at(0, 300);
    assert_eq!(position.side(), None);
    position.edge = Some(Edge::Top);
    assert_eq!(position.side(), None);
    position.edge = Some(Edge::Left);
    assert_eq!(position.side(), Some((Edge::Left, 0.5)));
    position.along = Some(1.4);
    assert_eq!(position.side(), Some((Edge::Left, 1.0)));
}
