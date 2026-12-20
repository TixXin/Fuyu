use super::{
    area_shares_display, covers, display_for_area, display_is_fullscreen_space, display_of_front, fullscreen_display,
    pick_front_window, Area, DisplayInfo, WindowInfo,
};

fn win(pid: i64, x: f64, y: f64, width: f64, height: f64) -> WindowInfo {
    WindowInfo { pid, bounds: Area { x, y, width, height }, alpha: 1.0 }
}

#[test]
fn a_window_covers_a_display_only_when_its_edges_match() {
    let display = Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 };
    assert!(covers(Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 }, display));
    assert!(covers(Area { x: 0.5, y: 0.0, width: 1709.5, height: 1107.0 }, display));
    assert!(!covers(Area { x: 0.0, y: 33.0, width: 1710.0, height: 1074.0 }, display));
    let right = Area { x: 1710.0, y: 0.0, width: 1920.0, height: 1080.0 };
    assert!(!covers(Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 }, right));
    assert!(right.contains(2000.0, 10.0) && !right.contains(100.0, 10.0));
}

#[test]
fn external_native_fullscreen_skips_hidden_and_revealed_titlebar_windows() {
    let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [DisplayInfo { area: external, fullscreen_space: true }];

    let hidden_titlebar = [
        win(500, 0.0, -32.0, 3008.0, 32.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(pick_front_window(&hidden_titlebar, &displays), Some(external));
    assert_eq!(display_of_front(&hidden_titlebar, &displays), Some(external));
    assert_eq!(fullscreen_display(&hidden_titlebar, &displays), Some(external));

    let revealed_titlebar = [
        win(500, 0.0, 24.0, 3008.0, 32.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(pick_front_window(&revealed_titlebar, &displays), Some(external));
    assert_eq!(fullscreen_display(&revealed_titlebar, &displays), Some(external));
}

#[test]
fn hidden_titlebar_intruding_into_display_above_still_detects_fullscreen_below() {
    let upper = Area { x: 0.0, y: -1440.0, width: 2560.0, height: 1440.0 };
    let lower = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [
        DisplayInfo { area: upper, fullscreen_space: false },
        DisplayInfo { area: lower, fullscreen_space: true },
    ];
    let windows = [
        win(500, 0.0, -32.0, 3008.0, 32.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(pick_front_window(&windows, &displays), Some(lower));
    assert_eq!(fullscreen_display(&windows, &displays), Some(lower));
}

#[test]
fn notched_builtin_display_distinguishes_native_fullscreen_from_zoomed_window() {
    let builtin = Area { x: 0.0, y: 0.0, width: 1512.0, height: 982.0 };
    let below_notch = Area { x: 0.0, y: 38.0, width: 1512.0, height: 944.0 };

    let fullscreen_displays = [DisplayInfo { area: builtin, fullscreen_space: true }];
    let fullscreen_windows = [
        win(600, 0.0, -32.0, 1512.0, 32.0),
        WindowInfo { pid: 600, bounds: below_notch, alpha: 1.0 },
    ];
    assert_eq!(fullscreen_display(&fullscreen_windows, &fullscreen_displays), Some(builtin));

    let desktop_displays = [DisplayInfo { area: builtin, fullscreen_space: false }];
    let zoomed_windows = [WindowInfo { pid: 600, bounds: below_notch, alpha: 1.0 }];
    assert_eq!(fullscreen_display(&zoomed_windows, &desktop_displays), None);
}

#[test]
fn borderless_fullscreen_on_regular_space_is_detected_while_zoomed_external_is_not() {
    let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [DisplayInfo { area: external, fullscreen_space: false }];

    let borderless = [win(700, 0.0, 0.0, 3008.0, 1692.0)];
    assert_eq!(fullscreen_display(&borderless, &displays), Some(external));

    let zoomed = [win(700, 0.0, 30.0, 3008.0, 1662.0)];
    assert_eq!(fullscreen_display(&zoomed, &displays), None);
}

#[test]
fn normal_window_in_front_does_not_pick_same_app_fullscreen_on_other_display() {
    let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let side = Area { x: -2560.0, y: 0.0, width: 2560.0, height: 1440.0 };
    let displays = [
        DisplayInfo { area: main, fullscreen_space: false },
        DisplayInfo { area: side, fullscreen_space: true },
    ];
    let windows = [
        win(800, 200.0, 120.0, 1200.0, 800.0),
        win(800, -2560.0, 0.0, 2560.0, 1440.0),
    ];
    assert_eq!(
        pick_front_window(&windows, &displays),
        Some(Area { x: 200.0, y: 120.0, width: 1200.0, height: 800.0 })
    );
    assert_eq!(fullscreen_display(&windows, &displays), None);
}

#[test]
fn transparent_and_tiny_sentinel_windows_are_skipped() {
    let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [DisplayInfo { area: external, fullscreen_space: false }];
    let windows = [
        WindowInfo { pid: 100, bounds: Area { x: 100.0, y: 100.0, width: 400.0, height: 300.0 }, alpha: 0.0 },
        win(101, 10.0, 10.0, 1.0, 1.0),
        win(500, 0.0, 0.0, 3008.0, 1692.0),
    ];
    assert_eq!(fullscreen_display(&windows, &displays), Some(external));
}

#[test]
fn display_space_lookup_matches_by_id_or_single_shared_space() {
    let multi = vec![("A".to_string(), false), ("B".to_string(), true)];
    assert!(!display_is_fullscreen_space(&multi, Some("A")));
    assert!(display_is_fullscreen_space(&multi, Some("B")));
    assert!(!display_is_fullscreen_space(&multi, Some("C")));
    assert!(!display_is_fullscreen_space(&multi, None));

    let shared = vec![("Main".to_string(), true)];
    assert!(display_is_fullscreen_space(&shared, Some("UUID-1")));
    assert!(display_is_fullscreen_space(&shared, None));
    assert!(!display_is_fullscreen_space(&[], Some("A")));
}

#[test]
fn top_tucked_island_above_screen_top_still_belongs_to_its_display() {
    let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let side = Area { x: 3008.0, y: 0.0, width: 2560.0, height: 1440.0 };
    let displays = [main, side];

    let top_tucked_edge = Area { x: 1353.0, y: -27.0, width: 302.0, height: 34.0 };
    assert_eq!(display_for_area(top_tucked_edge, &displays), Some(main));
    assert!(area_shares_display(top_tucked_edge, main, &displays));
    assert!(!area_shares_display(top_tucked_edge, side, &displays));

    let top_tucked_hidden = Area { x: 1353.0, y: -34.0, width: 302.0, height: 33.8 };
    assert_eq!(display_for_area(top_tucked_hidden, &displays), Some(main));
    assert!(area_shares_display(top_tucked_hidden, main, &displays));
    assert!(!area_shares_display(top_tucked_hidden, side, &displays));

    let side_top_tucked = Area { x: 4137.0, y: -27.0, width: 302.0, height: 34.0 };
    assert_eq!(display_for_area(side_top_tucked, &displays), Some(side));
    assert!(area_shares_display(side_top_tucked, side, &displays));
    assert!(!area_shares_display(side_top_tucked, main, &displays));
}

#[test]
fn top_corner_hidden_tuck_stays_on_its_own_display_next_to_taller_neighbor() {
    let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let taller_right = Area { x: 3008.0, y: -200.0, width: 2560.0, height: 1440.0 };
    let displays = [main, taller_right];

    let top_right_hidden = Area { x: 2706.0, y: -34.0, width: 302.0, height: 33.8 };
    assert_eq!(display_for_area(top_right_hidden, &displays), Some(main));
    assert!(area_shares_display(top_right_hidden, main, &displays));
    assert!(!area_shares_display(top_right_hidden, taller_right, &displays));
}

#[test]
fn side_and_bottom_tucked_islands_stay_on_their_display_even_off_edge() {
    let left_display = Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
    let right_display = Area { x: 1920.0, y: 0.0, width: 1920.0, height: 1080.0 };
    let displays = [left_display, right_display];

    let left_tucked_in = Area { x: 0.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(left_tucked_in, left_display, &displays));
    assert!(!area_shares_display(left_tucked_in, right_display, &displays));

    let left_tucked_off = Area { x: -16.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(left_tucked_off, left_display, &displays));
    assert!(!area_shares_display(left_tucked_off, right_display, &displays));

    let right_tucked_in = Area { x: 3828.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(right_tucked_in, right_display, &displays));
    assert!(!area_shares_display(right_tucked_in, left_display, &displays));

    let right_tucked_off = Area { x: 3844.0, y: 500.0, width: 12.0, height: 72.0 };
    assert!(area_shares_display(right_tucked_off, right_display, &displays));
    assert!(!area_shares_display(right_tucked_off, left_display, &displays));

    let bottom_tucked_edge = Area { x: 809.0, y: 1074.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(bottom_tucked_edge, left_display, &displays));
    assert!(!area_shares_display(bottom_tucked_edge, right_display, &displays));

    let bottom_tucked_hidden = Area { x: 809.0, y: 1081.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(bottom_tucked_hidden, left_display, &displays));
    assert!(!area_shares_display(bottom_tucked_hidden, right_display, &displays));
}

#[test]
fn stacked_displays_assign_clipped_and_overlapping_islands_to_the_owning_display() {
    let upper = Area { x: 0.0, y: -1440.0, width: 2560.0, height: 1440.0 };
    let lower = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
    let displays = [upper, lower];

    let lower_top_clipped = Area { x: 1353.0, y: 0.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(lower_top_clipped, lower, &displays));
    assert!(!area_shares_display(lower_top_clipped, upper, &displays));

    let upper_bottom_clipped = Area { x: 1129.0, y: -34.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(upper_bottom_clipped, upper, &displays));
    assert!(!area_shares_display(upper_bottom_clipped, lower, &displays));

    let upper_top_tucked = Area { x: 1129.0, y: -1467.0, width: 302.0, height: 34.0 };
    assert!(area_shares_display(upper_top_tucked, upper, &displays));
    assert!(!area_shares_display(upper_top_tucked, lower, &displays));
}
