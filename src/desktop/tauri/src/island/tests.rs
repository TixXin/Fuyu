use tauri::PhysicalPosition;

use super::geometry::*;
use super::state::*;

fn state(mode: IslandMode, scale: f64, expanded_height: f64) -> IslandWindowState {
    IslandWindowState {
        mode,
        collapsed_scale: scale,
        expanded_scale: scale,
        expanded_height,
        ..IslandWindowState::default()
    }
}

#[test]
fn top_docked_taskbar_pushes_island_below_the_work_area() {
    assert_eq!(work_area_top_inset(0, 48), 48);
    assert_eq!(work_area_top_inset(0, 0), 0);
    assert_eq!(work_area_top_inset(-1080, -1080), 0);
    assert_eq!(work_area_top_inset(0, -10), 0);
}

#[test]
fn custom_position_survives_tuck_and_reveal() {
    let mut custom = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    custom.custom_position = Some(IslandPosition::at(420, 180));

    assert_eq!(resolve_stage_position(custom, 100, 12, -48), (420, 180));

    custom.is_tucked = true;
    assert_eq!(resolve_stage_position(custom, 100, 12, -48), (420, -48));

    custom.is_tucked = false;
    assert_eq!(resolve_stage_position(custom, 100, 12, -48), (420, 180));
}

#[test]
fn a_dragged_island_slides_out_of_its_tuck_at_the_top_edge() {
    let mut custom = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    custom.custom_position = Some(IslandPosition::at(420, 180));
    custom.out_at_top = true;
    assert_eq!(shown_custom_position(custom, 12), Some(IslandPosition::at(420, 12)));
    custom.is_tucked = true;
    assert_eq!(shown_custom_position(custom, 12), Some(IslandPosition::at(420, 180)));
    custom.is_tucked = false;
    custom.out_at_top = false;
    assert_eq!(shown_custom_position(custom, 12), Some(IslandPosition::at(420, 180)));

    let (collapsed, expanded) = (IslandMode::Collapsed, IslandMode::Expanded);
    assert!(out_at_top_after(false, true, false, false, collapsed));
    assert!(out_at_top_after(true, false, false, false, expanded));
    assert!(out_at_top_after(true, false, true, false, expanded));
    assert!(!out_at_top_after(true, false, true, false, collapsed));
    assert!(!out_at_top_after(true, false, false, true, collapsed));
    assert!(!out_at_top_after(false, false, true, false, collapsed));
}

#[test]
fn notch_has_flat_top_and_rounded_bottom_at_all_scales() {
    for scale in [0.75, DEFAULT_COLLAPSED_SCALE, 1.0, 1.4, 2.1] {
        for mode in [IslandMode::Collapsed, IslandMode::Expanded] {
            let (width, height) =
                mode.base_size(COLLAPSED_ISLAND_WIDTH, EXPANDED_ISLAND_WIDTH, DEFAULT_EXPANDED_ISLAND_HEIGHT);
            let width = width * scale;
            let height = height * scale;
            let radius = mode.corner_radius() * scale;
            let contains = |x, y| point_in_notch(x, y, 80.0, 0.0, width, height, radius, 0.0, CornerShape::Round);

            assert!(contains(80.0, 0.0));
            assert!(contains(80.0 + width, 0.0));
            assert!(contains(80.0 + width / 2.0, height));
            assert!(!contains(80.0, height));
            assert!(!contains(80.0 + width, height));
            assert!(!contains(79.0, 0.0));
            assert!(!contains(80.0 + width / 2.0, height + 1.0));
        }
    }
}

#[test]
fn default_notch_stays_at_top_when_expanding() {
    for mode in [IslandMode::Collapsed, IslandMode::Expanded] {
        let state = state(mode, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        assert_eq!(state.margin_y, 0.0);
        assert_eq!(resolve_stage_position(state, 550, 0, -28), (550, 0));
    }
}

#[test]
fn compact_messages_and_mail_reader_keep_the_correct_cursor_boundary() {
    for height in [MIN_EXPANDED_ISLAND_HEIGHT, 244.0, 438.0, 450.0] {
        for scale in [0.75, 1.0, 1.4] {
            let (width, panel_height) =
                IslandMode::Expanded.base_size(COLLAPSED_ISLAND_WIDTH, EXPANDED_ISLAND_WIDTH, height);
            let contains = |y| {
                point_in_notch(
                    width * scale / 2.0,
                    y,
                    0.0,
                    0.0,
                    width * scale,
                    panel_height * scale,
                    EXPANDED_RADIUS * scale,
                    0.0,
                    CornerShape::Round,
                )
            };
            assert!(contains(panel_height * scale));
            assert!(!contains(panel_height * scale + 1.0));
            assert_eq!(
                IslandMode::Collapsed
                    .base_size(COLLAPSED_ISLAND_WIDTH, EXPANDED_ISLAND_WIDTH, height)
                    .1,
                COLLAPSED_ISLAND_HEIGHT
            );
        }
        let mut positioned = state(IslandMode::Expanded, 1.0, height);
        positioned.custom_position = Some(IslandPosition::at(420, 180));
        assert_eq!(resolve_stage_position(positioned, 100, 12, -48), (420, 180));
        positioned.is_tucked = true;
        assert_eq!(resolve_stage_position(positioned, 100, 12, -48), (420, -48));
    }
}

#[test]
fn detached_island_rounds_top_corners() {
    for mode in [IslandMode::Collapsed, IslandMode::Expanded] {
        let mut detached = state(mode, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        assert_eq!(detached.top_corner_radius(), 0.0);
        detached.attached_edge = None;
        assert_eq!(detached.top_corner_radius(), detached.bottom_corner_radius());
        let (width, height) =
            mode.base_size(COLLAPSED_ISLAND_WIDTH, EXPANDED_ISLAND_WIDTH, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        let contains = |x, y| {
            point_in_notch(
                x,
                y,
                80.0,
                0.0,
                width,
                height,
                mode.corner_radius(),
                detached.top_corner_radius(),
                CornerShape::Round,
            )
        };
        assert!(!contains(80.0, 0.0));
        assert!(!contains(80.0 + width, 0.0));
        assert!(contains(80.0 + width / 2.0, 0.0));
        assert!(!contains(79.0, 0.0));
        detached.attached_edge = Some(Edge::Top);
        assert_eq!(detached.top_corner_radius(), 0.0);
    }
}

#[test]
fn docked_island_does_not_capture_cursor_outside_its_sides() {
    for scale in [0.75, DEFAULT_COLLAPSED_SCALE, 1.0, 1.4, 2.1] {
        let width = COLLAPSED_ISLAND_WIDTH * scale;
        let contains = |x, y| {
            point_in_notch(
                x,
                y,
                80.0,
                0.0,
                width,
                COLLAPSED_ISLAND_HEIGHT * scale,
                COLLAPSED_RADIUS * scale,
                0.0,
                CornerShape::Round,
            )
        };
        assert!(contains(80.0, 0.0));
        assert!(contains(80.0 + width, 0.0));
        for y in [0.0, 3.0 * scale, 6.0 * scale] {
            assert!(!contains(79.0, y));
            assert!(!contains(81.0 + width, y));
        }
    }
}

#[test]
fn tuck_and_reveal_move_monotonically_between_physical_positions() {
    for (start, target) in [
        (
            PhysicalPosition::new(665, 0),
            PhysicalPosition::new(665, -32),
        ),
        (
            PhysicalPosition::new(-900, -32),
            PhysicalPosition::new(-900, 270),
        ),
    ] {
        assert_eq!(interpolate_stage_position(start, target, 0.0), start);
        assert_eq!(interpolate_stage_position(start, target, 1.0), target);
        let middle = interpolate_stage_position(start, target, 0.3);
        assert_ne!(middle, start);
        assert_ne!(middle, target);
        let mut last = start;
        for frame in 1..=40 {
            let current = interpolate_stage_position(start, target, frame as f64 / 40.0);
            assert_eq!(current.x, start.x);
            if target.y < start.y {
                assert!(current.y <= last.y && current.y >= target.y);
            } else {
                assert!(current.y >= last.y && current.y <= target.y);
            }
            last = current;
        }
    }
}

#[test]
fn corner_radius_setting_scales_every_hit_test_radius() {
    let mut expanded = state(IslandMode::Expanded, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    let mut collapsed = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    expanded.attached_edge = None;
    collapsed.attached_edge = None;
    assert_eq!(expanded.bottom_corner_radius(), EXPANDED_RADIUS);
    assert_eq!(collapsed.bottom_corner_radius(), COLLAPSED_RADIUS);
    assert_eq!(expanded.top_corner_radius(), EXPANDED_RADIUS);
    assert_eq!(collapsed.top_corner_radius(), COLLAPSED_RADIUS);

    expanded.corner_radius = 20.0;
    collapsed.corner_radius = 20.0;
    assert_eq!(expanded.bottom_corner_radius(), 20.0);
    assert!((collapsed.bottom_corner_radius() - 22.0 * 20.0 / 30.0).abs() < 1e-9);
    assert_eq!(expanded.top_corner_radius(), 20.0);
    assert!((collapsed.top_corner_radius() - 22.0 * 20.0 / 30.0).abs() < 1e-9);
}

#[test]
fn squircle_corners_take_the_area_css_draws_beyond_a_circle() {
    let r = 30.0;
    let along_axis = 1.1 * r * std::f64::consts::FRAC_1_SQRT_2;
    let (x, y) = (r - along_axis, 60.0 - r + along_axis);
    let contains = |shape| point_in_notch(x, y, 0.0, 0.0, 100.0, 60.0, r, 0.0, shape);
    assert!(!contains(CornerShape::Round));
    assert!(contains(CornerShape::Squircle));
    for shape in [CornerShape::Round, CornerShape::Squircle] {
        assert!(!point_in_notch(0.5, 59.5, 0.0, 0.0, 100.0, 60.0, r, 0.0, shape));
        assert!(point_in_notch(50.0, 59.5, 0.0, 0.0, 100.0, 60.0, r, 0.0, shape));
    }
    assert_eq!(CornerShape::from_value("squircle"), Some(CornerShape::Squircle));
    assert_eq!(CornerShape::from_value("round"), Some(CornerShape::Round));
    assert_eq!(CornerShape::from_value("bevel"), None);
}

#[test]
fn an_update_heading_where_the_slide_ends_lets_it_finish() {
    let running = Some((7, (900, 12)));
    assert!(continues_slide(running, 7, (900, 12), false));
    assert!(!continues_slide(running, 7, (900, -24), false));
    assert!(!continues_slide(running, 7, (900, 12), true));
    assert!(!continues_slide(running, 8, (900, 12), false));
    assert!(!continues_slide(None, 7, (900, 12), false));
}

#[cfg(windows)]
#[test]
fn the_island_follows_only_when_asked_and_only_while_collapsed() {
    use super::follow::may_move;
    use super::geometry::contains;
    assert_eq!(MonitorFollow::from_value("cursor"), Some(MonitorFollow::Cursor));
    assert_eq!(MonitorFollow::from_value("foreground"), Some(MonitorFollow::Foreground));
    assert_eq!(MonitorFollow::from_value("primary"), Some(MonitorFollow::Primary));
    assert_eq!(MonitorFollow::from_value("all"), None);
    assert_eq!(IslandWindowState::default().monitor_follow, MonitorFollow::Primary);

    let left = (-1920, 0, 1920, 1080);
    assert!(contains(left, (-1, 0)) && contains(left, (-1920, 1079)));
    assert!(!contains(left, (0, 0)) && !contains(left, (-100, 1080)));

    let mut collapsed = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    assert!(may_move(collapsed));
    collapsed.is_tucked = true;
    assert!(may_move(collapsed), "a tucked island follows too");
    collapsed.is_dragging = true;
    assert!(!may_move(collapsed));
    assert!(!may_move(state(IslandMode::Expanded, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT)), "an open panel stays under the pointer");
}

#[test]
fn banner_rect_takes_its_own_area_only() {
    use super::banner_hit::{banner_rect, set_banner_rect_for_test, set_overflow_rect_for_test, BannerRect};

    let rect = BannerRect { x: 250.0, y: 42.0, width: 320.0, height: 72.0 };
    assert!(rect.contains(250.0, 42.0));
    assert!(rect.contains(410.0, 80.0));
    assert!(rect.contains(570.0, 114.0));
    assert!(!rect.contains(249.0, 80.0));
    assert!(!rect.contains(410.0, 115.0));

    set_banner_rect_for_test(Some(rect));
    assert_eq!(banner_rect(), Some(rect));
    set_banner_rect_for_test(Some(BannerRect { width: 0.0, ..rect }));
    assert_eq!(banner_rect(), None);
    set_banner_rect_for_test(Some(BannerRect { x: f64::NAN, ..rect }));
    assert_eq!(banner_rect(), None);
    set_banner_rect_for_test(Some(rect));
    set_banner_rect_for_test(None);
    assert_eq!(banner_rect(), None);

    let panel = BannerRect { x: 300.0, y: 40.0, width: 140.0, height: 90.0 };
    set_overflow_rect_for_test(Some(panel));
    assert_eq!(banner_rect(), Some(panel));
    set_banner_rect_for_test(Some(rect));
    assert_eq!(banner_rect(), Some(panel));
    set_overflow_rect_for_test(Some(BannerRect { height: 0.0, ..panel }));
    assert_eq!(banner_rect(), Some(rect));
    set_banner_rect_for_test(None);
    set_overflow_rect_for_test(None);
    assert_eq!(banner_rect(), None);
}

#[test]
fn popup_width_narrows_the_expanded_hit_area() {
    let (full, _) = IslandMode::Expanded.base_size(COLLAPSED_ISLAND_WIDTH, EXPANDED_ISLAND_WIDTH, 120.0);
    let (popup, height) = IslandMode::Expanded.base_size(COLLAPSED_ISLAND_WIDTH, 400.0, 120.0);
    assert_eq!((full, popup, height), (EXPANDED_ISLAND_WIDTH, 400.0, 120.0));
    let left = (STAGE_WINDOW_WIDTH - popup) / 2.0;
    let contains = |x: f64, width: f64| {
        point_in_notch(x, 40.0, (STAGE_WINDOW_WIDTH - width) / 2.0, 0.0, width, height, EXPANDED_RADIUS, 0.0, CornerShape::Round)
    };
    assert!(contains(left + 1.0, popup));
    assert!(!contains(left - 1.0, popup));
    assert!(contains(left - 1.0, full));
}

#[test]
fn a_wide_plugin_page_fits_the_island_window_at_any_scale() {
    assert_eq!(max_expanded_width(1.0, STAGE_WINDOW_WIDTH), 792.0);
    assert_eq!(max_expanded_width(0.91, STAGE_WINDOW_WIDTH), 872.0);
    assert_eq!(max_expanded_width(1.4, STAGE_WINDOW_WIDTH), 560.0);
    for scale in [0.91, 1.0, 1.15, 1.4] {
        let side_room = (STAGE_WINDOW_WIDTH - max_expanded_width(scale, STAGE_WINDOW_WIDTH) * scale) / 2.0;
        assert!(side_room >= 12.0 * scale, "scale {scale}: {side_room}");
    }
}

#[test]
fn the_collapsed_bar_widens_up_to_the_monitor_and_its_stage_still_fits() {
    assert_eq!(max_collapsed_width(1.0, STAGE_WINDOW_WIDTH), 792.0);
    assert_eq!(max_collapsed_width(1.4, STAGE_WINDOW_WIDTH), 558.0);
    assert_eq!(max_collapsed_width(0.89, 1920.0), 2128.0);
    assert_eq!(max_collapsed_width(1.0, 2560.0), 2532.0);
    for (scale, room) in [(0.75, 1280.0), (0.89, 1920.0), (1.0, 1366.0), (1.25, 2560.0), (1.4, 3840.0), (1.4, 820.0)] {
        let widest = max_collapsed_width(scale, room);
        assert!(widest >= MAX_ADJUSTED_COLLAPSED_WIDTH, "scale {scale}, room {room}: {widest}");
        let bar = IslandWindowState {
            mode: IslandMode::Collapsed,
            collapsed_scale: scale,
            collapsed_width: widest,
            ..IslandWindowState::default()
        };
        let stage = stage_width_for(bar);
        assert!(stage <= room.max(STAGE_WINDOW_WIDTH), "scale {scale}, room {room}: stage {stage}");
    }
}

#[test]
fn stored_position_without_an_edge_reads_as_before() {
    let old: IslandPosition = serde_json::from_str(r#"{"x":420,"y":180}"#).unwrap();
    assert_eq!(old, IslandPosition::at(420, 180));
    assert_eq!(serde_json::to_string(&old).unwrap(), r#"{"x":420,"y":180}"#);

    let side: IslandPosition = serde_json::from_str(r#"{"x":0,"y":300,"edge":"left","along":0.25}"#).unwrap();
    assert_eq!(side.edge, Some(Edge::Left));
    assert_eq!(side.along, Some(0.25));
}

#[test]
fn a_bottom_docked_island_sits_at_the_bottom_of_its_stage() {
    let mut docked = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    docked.attached_edge = Some(Edge::Bottom);
    let (width, height) = (COLLAPSED_ISLAND_WIDTH, COLLAPSED_ISLAND_HEIGHT);
    let left = (STAGE_WINDOW_WIDTH - width) / 2.0;
    let rect = island_rect(100.0, 500.0, STAGE_WINDOW_WIDTH, 460.0, docked);
    assert_eq!(rect.top, 500.0 + 460.0 - height);
    assert_eq!(island_top_in_stage(None, 460.0, height), 0.0);

    let on = |x: f64, y: f64| cursor_on_island(0.0, 0.0, STAGE_WINDOW_WIDTH, 460.0, x, y, docked);
    assert!(on(left + width / 2.0, 459.0));
    assert!(on(left + 0.5, 459.5));
    assert!(on(left + width - 0.5, 459.5));
    assert!(!on(left + 0.5, 460.0 - height + 0.5));
    assert!(on(left + width / 2.0, 460.0 - height + 0.5));
    assert!(!on(left + width / 2.0, 10.0));
}

#[test]
fn passthrough_polling_slows_down_when_hidden_or_far_from_stage() {
    assert_eq!(passthrough_sleep_duration(false, true), PASSTHROUGH_HIDDEN_TICK);
    assert_eq!(passthrough_sleep_duration(false, false), PASSTHROUGH_HIDDEN_TICK);
    assert_eq!(passthrough_sleep_duration(true, true), PASSTHROUGH_FAST_TICK);
    assert_eq!(passthrough_sleep_duration(true, false), PASSTHROUGH_IDLE_TICK);

    assert!(cursor_near_stage(100.0, 0.0, STAGE_WINDOW_WIDTH, 460.0, 100.0, 0.0));
    assert!(cursor_near_stage(100.0, 0.0, STAGE_WINDOW_WIDTH, 460.0, -20.0, 580.0));
    assert!(!cursor_near_stage(100.0, 0.0, STAGE_WINDOW_WIDTH, 460.0, -21.0, 580.0));
    assert!(!cursor_near_stage(100.0, 0.0, STAGE_WINDOW_WIDTH, 460.0, 100.0, 581.0));

    assert_eq!(gaze_cursor_point((121.4, 38.9), true), (120.0, 40.0));
    assert_eq!(gaze_cursor_point((121.9, 39.8), true), (120.0, 40.0));
    assert_eq!(gaze_cursor_point((950.0, 520.0), false), (960.0, 528.0));
    assert_eq!(gaze_cursor_point((965.0, 534.0), false), (960.0, 528.0));
}

#[test]
fn tuck_styles_position_and_hit_test_across_dpi_scales() {
    assert_eq!(TuckStyle::from_value("edge"), Some(TuckStyle::Edge));
    assert_eq!(TuckStyle::from_value("line"), Some(TuckStyle::Line));
    assert_eq!(TuckStyle::from_value("hidden"), Some(TuckStyle::Hidden));
    assert_eq!(TuckStyle::from_value("custom"), None);
    assert_eq!(IslandWindowState::default().tuck_style, TuckStyle::Edge);

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WINDOW_WIDTH * scale).round();
        let stage_height = (STAGE_WINDOW_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;
        let island_width = COLLAPSED_ISLAND_WIDTH * scale;
        let island_left = (stage_width - island_width) / 2.0;

        let mut top_state = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        top_state.is_tucked = true;
        top_state.attached_edge = Some(Edge::Top);

        top_state.tuck_style = TuckStyle::Edge;
        let top_edge_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Edge, None));
        assert!(cursor_on_island(0.0, top_edge_y, stage_width, stage_height, center_x, 1.0 * scale, top_state));
        assert!(cursor_on_island(0.0, top_edge_y, stage_width, stage_height, center_x, 9.0 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_edge_y, stage_width, stage_height, center_x, 11.0 * scale, top_state));

        top_state.tuck_style = TuckStyle::Line;
        let top_line_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Line, None));
        assert!(cursor_on_island(0.0, top_line_y, stage_width, stage_height, center_x, 1.0 * scale, top_state));
        assert!(cursor_on_island(0.0, top_line_y, stage_width, stage_height, center_x, 3.5 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_line_y, stage_width, stage_height, center_x, 5.0 * scale, top_state));

        top_state.tuck_style = TuckStyle::Hidden;
        let top_hidden_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Hidden, None));
        assert_eq!(top_hidden_y, -(COLLAPSED_ISLAND_HEIGHT * scale).ceil());
        assert!(cursor_on_island(0.0, top_hidden_y, stage_width, stage_height, center_x, 0.0, top_state));
        assert!(cursor_on_island(0.0, top_hidden_y, stage_width, stage_height, island_left + 0.5, 1.5 * scale, top_state));
        assert!(cursor_on_island(0.0, top_hidden_y, stage_width, stage_height, center_x, 2.0 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_hidden_y, stage_width, stage_height, center_x, 2.5 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_hidden_y, stage_width, stage_height, island_left - 1.0, 1.0 * scale, top_state));

        let work_bottom = 1040.0 * scale;
        let mut bottom_state = top_state;
        bottom_state.attached_edge = Some(Edge::Bottom);

        bottom_state.tuck_style = TuckStyle::Edge;
        let bottom_edge_y = work_bottom - stage_height - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Edge, None));
        assert!(cursor_on_island(0.0, bottom_edge_y, stage_width, stage_height, center_x, work_bottom - 1.0 * scale, bottom_state));
        assert!(cursor_on_island(0.0, bottom_edge_y, stage_width, stage_height, center_x, work_bottom - 9.0 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_edge_y, stage_width, stage_height, center_x, work_bottom - 11.0 * scale, bottom_state));

        bottom_state.tuck_style = TuckStyle::Line;
        let bottom_line_y = work_bottom - stage_height - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Line, None));
        assert!(cursor_on_island(0.0, bottom_line_y, stage_width, stage_height, center_x, work_bottom - 1.0 * scale, bottom_state));
        assert!(cursor_on_island(0.0, bottom_line_y, stage_width, stage_height, center_x, work_bottom - 3.5 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_line_y, stage_width, stage_height, center_x, work_bottom - 5.0 * scale, bottom_state));

        bottom_state.tuck_style = TuckStyle::Hidden;
        let bottom_hidden_y = work_bottom - stage_height - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Hidden, None));
        assert!(cursor_on_island(0.0, bottom_hidden_y, stage_width, stage_height, center_x, work_bottom, bottom_state));
        assert!(cursor_on_island(0.0, bottom_hidden_y, stage_width, stage_height, island_left + island_width - 0.5, work_bottom - 1.5 * scale, bottom_state));
        assert!(cursor_on_island(0.0, bottom_hidden_y, stage_width, stage_height, center_x, work_bottom - 2.0 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_hidden_y, stage_width, stage_height, center_x, work_bottom - 2.5 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_hidden_y, stage_width, stage_height, island_left + island_width + 1.0, work_bottom - 1.0 * scale, bottom_state));
    }
}

#[test]
fn custom_tuck_lip_height_and_width_follow_hit_testing_across_dpi_scales() {
    assert_eq!(tuck_lip(0.0, TUCK_LIP_HEIGHT_RANGE), None);
    assert_eq!(tuck_lip(-3.0, TUCK_LIP_HEIGHT_RANGE), None);
    assert_eq!(tuck_lip(f64::NAN, TUCK_LIP_WIDTH_RANGE), None);
    assert_eq!(tuck_lip(1.0, TUCK_LIP_HEIGHT_RANGE), Some(2.0));
    assert_eq!(tuck_lip(30.0, TUCK_LIP_HEIGHT_RANGE), Some(14.0));
    assert_eq!(tuck_lip(500.0, TUCK_LIP_WIDTH_RANGE), Some(340.0));
    assert_eq!(TuckStyle::Hidden.visible_height(Some(8.0)), None);

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WINDOW_WIDTH * scale).round();
        let stage_height = (STAGE_WINDOW_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;
        let lip_width = 120.0;
        let lip_left = (stage_width - lip_width * scale) / 2.0;
        let lip_right = lip_left + lip_width * scale;
        let full_left = (stage_width - COLLAPSED_ISLAND_WIDTH * scale) / 2.0;

        let mut top_state = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        top_state.is_tucked = true;
        top_state.attached_edge = Some(Edge::Top);
        top_state.tuck_style = TuckStyle::Line;
        top_state.tuck_lip_height = Some(7.0);
        top_state.tuck_lip_width = Some(lip_width);

        let top_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Line, Some(7.0)));
        assert_eq!(top_y, -((COLLAPSED_ISLAND_HEIGHT - 7.0) * scale).round());
        assert!(cursor_on_island(0.0, top_y, stage_width, stage_height, center_x, 6.0 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_y, stage_width, stage_height, center_x, 8.0 * scale, top_state));
        assert!(cursor_on_island(0.0, top_y, stage_width, stage_height, lip_left + 25.0 * scale, 1.0 * scale, top_state));
        assert!(cursor_on_island(0.0, top_y, stage_width, stage_height, lip_right - 25.0 * scale, 1.0 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_y, stage_width, stage_height, lip_left - 1.0, 1.0 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_y, stage_width, stage_height, lip_right + 1.0, 1.0 * scale, top_state));
        assert!(!cursor_on_island(0.0, top_y, stage_width, stage_height, full_left + 25.0 * scale, 1.0 * scale, top_state));

        let rect = island_rect(0.0, top_y, stage_width, stage_height, top_state);
        assert!((rect.width - lip_width * scale).abs() < 1e-9);

        let mut wide = top_state;
        wide.tuck_lip_width = Some(COLLAPSED_ISLAND_WIDTH + 40.0);
        assert!(cursor_on_island(0.0, top_y, stage_width, stage_height, full_left + 25.0 * scale, 1.0 * scale, wide));

        let mut shown = top_state;
        shown.is_tucked = false;
        assert!(cursor_on_island(0.0, 0.0, stage_width, stage_height, full_left + 25.0 * scale, 1.0 * scale, shown));

        let work_bottom = 1040.0 * scale;
        let mut bottom_state = top_state;
        bottom_state.attached_edge = Some(Edge::Bottom);
        bottom_state.tuck_style = TuckStyle::Edge;
        bottom_state.tuck_lip_height = Some(13.0);
        let bottom_y = work_bottom - stage_height - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Edge, Some(13.0)));
        assert!(cursor_on_island(0.0, bottom_y, stage_width, stage_height, center_x, work_bottom - 12.0 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_y, stage_width, stage_height, center_x, work_bottom - 14.0 * scale, bottom_state));
        assert!(cursor_on_island(0.0, bottom_y, stage_width, stage_height, lip_left + 25.0 * scale, work_bottom - 1.0 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_y, stage_width, stage_height, lip_left - 1.0, work_bottom - 1.0 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, bottom_y, stage_width, stage_height, lip_right + 1.0, work_bottom - 1.0 * scale, bottom_state));

        bottom_state.tuck_style = TuckStyle::Hidden;
        let hidden_y = work_bottom - stage_height - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Hidden, Some(13.0)));
        assert!(cursor_on_island(0.0, hidden_y, stage_width, stage_height, center_x, work_bottom - 1.0 * scale, bottom_state));
        assert!(!cursor_on_island(0.0, hidden_y, stage_width, stage_height, lip_left - 1.0, work_bottom - 1.0 * scale, bottom_state));
    }
}

#[test]
fn shortcut_focus_survives_hover_release_and_restores_on_collapse() {
    use super::focus_slots::FocusSlots;

    let slots = FocusSlots::new();
    slots.note_hover(0);
    slots.note_expanded(0);
    assert_eq!(slots.take_hover(), None);
    assert_eq!(slots.take_expanded(), None);

    slots.note_expanded(41);
    assert_eq!(slots.take_hover(), None);
    assert_eq!(slots.take_hover(), None);
    slots.note_expanded(0);
    assert_eq!(slots.take_expanded(), Some(41));
    assert_eq!(slots.take_expanded(), None);

    slots.note_hover(52);
    assert_eq!(slots.take_hover(), Some(52));
    assert_eq!(slots.take_hover(), None);
    assert_eq!(slots.take_expanded(), None);

    slots.note_hover(63);
    slots.note_expanded(0);
    assert_eq!(slots.take_hover(), None);
    assert_eq!(slots.take_expanded(), Some(63));

    slots.note_hover(63);
    slots.note_expanded(74);
    assert_eq!(slots.take_hover(), None);
    assert_eq!(slots.take_expanded(), Some(74));
}

#[test]
fn foreground_goes_back_only_to_a_visible_window_that_is_not_minimized() {
    use super::focus_slots::hands_foreground_back;

    assert!(hands_foreground_back(true, true, false));
    assert!(!hands_foreground_back(true, true, true));
    assert!(!hands_foreground_back(true, false, false));
    assert!(!hands_foreground_back(false, true, false));
}

#[test]
fn dimmed_passthrough_ignores_island_clicks_only_while_collapsed_and_untucked() {
    let mut current = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    assert!(!current.dimmed_passthrough());
    assert!(!should_ignore_cursor(current, true, false));
    assert!(should_ignore_cursor(current, false, false));

    current.is_dimmed = true;
    assert!(current.dimmed_passthrough());
    assert!(should_ignore_cursor(current, true, false));
    assert!(should_ignore_cursor(current, false, false));
    assert!(!should_ignore_cursor(current, false, true));

    let mut expanded = current;
    expanded.mode = IslandMode::Expanded;
    assert!(!expanded.dimmed_passthrough());
    assert!(!should_ignore_cursor(expanded, true, false));

    let mut tucked = current;
    tucked.is_tucked = true;
    assert!(!tucked.dimmed_passthrough());
    assert!(!should_ignore_cursor(tucked, true, false));

    let mut dragging = current;
    dragging.is_dragging = true;
    assert!(!dragging.dimmed_passthrough());
    assert!(!should_ignore_cursor(dragging, true, false));
}

#[test]
fn game_passthrough_lets_clicks_through_only_the_tucked_strip() {
    let mut strip = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    strip.is_tucked = true;
    assert!(!should_ignore_cursor(strip, true, false));
    assert!(hover_inside(strip, true));

    strip.game_passthrough = true;
    assert!(strip.game_strip_passthrough());
    assert!(should_ignore_cursor(strip, true, false));
    assert!(should_ignore_cursor(strip, true, true));
    assert!(!hover_inside(strip, true));

    let mut untucked = strip;
    untucked.is_tucked = false;
    assert!(!untucked.game_strip_passthrough());
    assert!(!should_ignore_cursor(untucked, true, false));
    assert!(hover_inside(untucked, true));

    let mut expanded = strip;
    expanded.mode = IslandMode::Expanded;
    assert!(!expanded.game_strip_passthrough());
    assert!(!should_ignore_cursor(expanded, true, false));
    assert!(hover_inside(expanded, true));

    let mut dragging = strip;
    dragging.is_dragging = true;
    assert!(!dragging.game_strip_passthrough());
    assert!(!should_ignore_cursor(dragging, true, false));

    let mut left_game = strip;
    left_game.game_passthrough = false;
    assert!(!should_ignore_cursor(left_game, true, false));
    assert!(hover_inside(left_game, true));
    assert!(should_ignore_cursor(left_game, false, false));
}

#[test]
fn cursor_near_island_and_dim_wake_tracker_handle_approach_and_parked_cursor() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WINDOW_WIDTH * scale).round();
        let stage_height = (STAGE_WINDOW_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;
        let collapsed = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        let bottom_y = COLLAPSED_ISLAND_HEIGHT * scale;

        assert!(cursor_near_island(0.0, 0.0, stage_width, stage_height, center_x, bottom_y + (DIM_WAKE_MARGIN - 1.0) * scale, collapsed));
        assert!(!cursor_near_island(0.0, 0.0, stage_width, stage_height, center_x, bottom_y + (DIM_WAKE_MARGIN + 2.0) * scale, collapsed));
    }

    let mut tracker = DimWakeTracker::default();
    assert!(!tracker.poll(false, false, Some((10.0, 200.0))));
    assert!(!tracker.poll(true, false, Some((10.0, 200.0))));
    assert!(tracker.poll(true, true, Some((400.0, 50.0))));

    let mut parked = DimWakeTracker::default();
    assert!(!parked.poll(false, true, Some((410.0, 18.0))));
    assert!(!parked.poll(true, true, Some((410.0, 18.0))));
    assert!(!parked.poll(true, true, Some((411.0, 18.5))));
    assert!(parked.poll(true, true, Some((413.0, 18.0))));

    let mut reenter = DimWakeTracker::default();
    assert!(!reenter.poll(false, true, Some((410.0, 18.0))));
    assert!(!reenter.poll(true, true, Some((410.0, 18.0))));
    assert!(!reenter.poll(true, false, Some((410.0, 120.0))));
    assert!(reenter.poll(true, true, Some((410.0, 18.0))));
}

#[test]
fn ordinary_open_and_close_skip_stage_geometry_until_stage_inputs_change() {
    assert_eq!(DEFAULT_EXPANDED_ISLAND_HEIGHT, 320.0);

    let collapsed = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    assert!(should_apply_stage_geometry(&collapsed, &collapsed, false));
    assert!(!should_apply_stage_geometry(&collapsed, &collapsed, true));

    let mut expanded = collapsed;
    expanded.mode = IslandMode::Expanded;
    expanded.collapsed_width = 312.0;
    expanded.expanded_width = 780.0;
    expanded.is_dimmed = true;
    expanded.corner_radius = 24.0;
    expanded.corner_shape = CornerShape::Round;
    expanded.top_fillet_radius = 4.0;
    expanded.glass_enabled = true;
    expanded.glass_native = true;
    expanded.glass_intensity = 45.0;
    expanded.glass_tint_rgb = (18, 22, 30);
    expanded.expanded_height = 130.0;
    assert!(!stage_geometry_inputs_changed(&collapsed, &expanded));
    assert!(!should_apply_stage_geometry(&collapsed, &expanded, true));

    let mut wider = expanded;
    wider.expanded_width = 800.0;
    assert!(stage_geometry_inputs_changed(&collapsed, &wider));

    let mut taller = expanded;
    taller.expanded_height = 490.0;
    assert!(stage_geometry_inputs_changed(&collapsed, &taller));
    assert!(stage_geometry_inputs_changed(
        &state(IslandMode::Collapsed, 1.0, 490.0),
        &taller,
    ));

    let mut tucked = collapsed;
    tucked.is_tucked = true;
    assert!(stage_geometry_inputs_changed(&collapsed, &tucked));

    let mut margined = collapsed;
    margined.margin_y = 12.0;
    assert!(stage_geometry_inputs_changed(&collapsed, &margined));

    let mut side_collapsed = collapsed;
    side_collapsed.attached_edge = Some(Edge::Left);
    side_collapsed.custom_position = Some(IslandPosition {
        x: 0,
        y: 420,
        edge: Some(Edge::Left),
        along: Some(0.5),
        taskbar: false,
        screen: None,
    });
    let mut side_expanded = side_collapsed;
    side_expanded.mode = IslandMode::Expanded;
    assert!(stage_geometry_inputs_changed(&side_collapsed, &side_expanded));
}

#[test]
fn a_hidden_side_handle_only_catches_the_edge_strip() {
    for scale in [1.0, 1.5, 2.0] {
        let stage_width = (STAGE_WINDOW_WIDTH * scale).round();
        let stage_height = (STAGE_WINDOW_HEIGHT * scale).round();
        let handle_height = SIDE_HANDLE_HEIGHT * scale;
        let middle = handle_height / 2.0;
        for edge in [Edge::Left, Edge::Right] {
            let mut side = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
            side.attached_edge = Some(edge);
            side.is_tucked = true;
            let x_at = |depth: f64| if edge == Edge::Left { depth } else { stage_width - depth };
            let on = |state: IslandWindowState, depth: f64, y: f64| cursor_on_island(0.0, 0.0, stage_width, stage_height, x_at(depth), y, state);

            side.tuck_style = TuckStyle::Edge;
            assert!(on(side, 8.0 * scale, middle));

            side.tuck_style = TuckStyle::Hidden;
            assert!(on(side, 0.5, middle));
            assert!(on(side, 2.0 * scale, middle));
            assert!(!on(side, 3.0 * scale, middle));
            assert!(!on(side, 8.0 * scale, middle));
            assert!(!on(side, 1.0, handle_height + 1.0));
        }
    }
}

#[test]
fn a_grown_message_preview_takes_clicks_on_its_whole_height() {
    let mut grown = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
    grown.collapsed_width = 480.0;
    grown.collapsed_height = 96.0;
    let center_x = STAGE_WINDOW_WIDTH / 2.0;
    let on = |state: IslandWindowState, x: f64, y: f64| cursor_on_island(0.0, 0.0, STAGE_WINDOW_WIDTH, 460.0, x, y, state);
    assert_eq!(grown.base_size(), (480.0, 96.0));
    assert!(on(grown, center_x, 90.0));
    assert!(!on(grown, center_x, 100.0));
    assert!(on(grown, center_x - 230.0, 40.0));
    assert!(!on(grown, center_x - 250.0, 40.0));

    let mut bottom = grown;
    bottom.attached_edge = Some(Edge::Bottom);
    assert!(on(bottom, center_x, 460.0 - 90.0));
    assert!(!on(bottom, center_x, 460.0 - 100.0));

    let mut tucked = grown;
    tucked.is_tucked = true;
    assert_eq!(tucked.base_size().1, COLLAPSED_ISLAND_HEIGHT);
    let mut expanded = grown;
    expanded.mode = IslandMode::Expanded;
    assert_eq!(expanded.base_size().1, DEFAULT_EXPANDED_ISLAND_HEIGHT);
}

#[test]
fn the_collapsed_height_stays_between_the_bar_and_its_ceiling() {
    assert_eq!(grown_collapsed_height(10.0), MIN_COLLAPSED_ISLAND_HEIGHT);
    assert_eq!(grown_collapsed_height(30.0), 30.0);
    assert_eq!(grown_collapsed_height(96.0), 96.0);
    assert_eq!(grown_collapsed_height(1000.0), MAX_GROWN_COLLAPSED_HEIGHT);
    assert_eq!(grown_collapsed_height(f64::NAN), COLLAPSED_ISLAND_HEIGHT);
}

#[test]
fn the_stage_keeps_one_width_across_pages_of_different_widths() {
    let page = |expanded_width: f64, widest_width: f64| IslandWindowState { mode: IslandMode::Expanded, expanded_width, widest_width, expanded_scale: 1.0, ..IslandWindowState::default() };
    assert_ne!(stage_width_for(page(820.0, 0.0)), stage_width_for(page(800.0, 0.0)), "without the widest page the stage follows each page");
    assert_eq!(stage_width_for(page(820.0, 820.0)), stage_width_for(page(800.0, 820.0)), "leaving the widest page keeps the window width");
    assert_eq!(stage_width_for(page(400.0, 820.0)), stage_width_for(page(820.0, 820.0)), "a narrow popup keeps it too");
    let collapsed = IslandWindowState { mode: IslandMode::Collapsed, ..page(800.0, 820.0) };
    assert_eq!(stage_width_for(collapsed), stage_width_for(page(820.0, 820.0)), "and so does closing the panel");
}

#[test]
fn resize_reach_grows_the_stage_until_it_is_cleared() {
    let mut panel = IslandWindowState { mode: IslandMode::Expanded, expanded_width: 480.0, expanded_height: 240.0, expanded_scale: 1.0, ..IslandWindowState::default() };
    let normal = (stage_width_for(panel), stage_height_for(panel));
    panel.resize_reach = (1040.0, 560.0);
    assert!(stage_width_for(panel) >= 1040.0, "the widest preset fits in the stage");
    assert!(stage_height_for(panel) >= 560.0, "the tallest preset fits in the stage");
    assert!(stage_geometry_inputs_changed(&IslandWindowState { resize_reach: (0.0, 0.0), ..panel }, &panel));
    panel.resize_reach = (0.0, 0.0);
    assert_eq!((stage_width_for(panel), stage_height_for(panel)), normal, "clearing the reach gives the stage back its own size");
}

#[test]
fn collapsed_stage_height_shrinks_safely_and_expands_for_popups() {
    use super::stage_height::stage_height_for_with_popup;

    let collapsed = IslandWindowState {
        mode: IslandMode::Collapsed,
        expanded_height: 680.0,
        expanded_scale: 1.0,
        collapsed_height: COLLAPSED_ISLAND_HEIGHT,
        collapsed_scale: 1.0,
        ..IslandWindowState::default()
    };
    assert_eq!(stage_height_for_with_popup(collapsed, false), STAGE_WINDOW_HEIGHT);

    let tucked = IslandWindowState { is_tucked: true, ..collapsed };
    assert_eq!(stage_height_for_with_popup(tucked, false), 120.0);
    assert_eq!(stage_height_for_with_popup(tucked, true), STAGE_WINDOW_HEIGHT);

    let tucked_grown = IslandWindowState { collapsed_height: 120.0, ..tucked };
    assert_eq!(stage_height_for_with_popup(tucked_grown, false), 168.0);

    let expanded = IslandWindowState { mode: IslandMode::Expanded, ..collapsed };
    assert_eq!(stage_height_for_with_popup(expanded, false), 704.0);

    let bottom = IslandWindowState { attached_edge: Some(Edge::Bottom), ..tucked };
    assert_eq!(stage_height_for_with_popup(bottom, false), STAGE_WINDOW_HEIGHT);

    let dragging = IslandWindowState { is_dragging: true, ..tucked };
    assert_eq!(stage_height_for_with_popup(dragging, false), STAGE_WINDOW_HEIGHT);
}

#[test]
fn preview_mode_uses_preview_dimensions_radius_and_hit_tests_cleanly() {
    assert!(matches!(IslandMode::from_value("preview"), Ok(IslandMode::Preview)));
    let preview = IslandWindowState {
        mode: IslandMode::Preview,
        preview_width: 420.0,
        preview_height: 86.0,
        collapsed_scale: 1.0,
        attached_edge: Some(Edge::Top),
        ..IslandWindowState::default()
    };
    assert_eq!(preview.base_size(), (420.0, 86.0));
    assert_eq!(preview.active_scale(), 1.0);
    assert!(cursor_on_island(0.0, 0.0, STAGE_WINDOW_WIDTH, STAGE_WINDOW_HEIGHT, STAGE_WINDOW_WIDTH / 2.0, 70.0, preview));
    assert!(!cursor_on_island(0.0, 0.0, STAGE_WINDOW_WIDTH, STAGE_WINDOW_HEIGHT, STAGE_WINDOW_WIDTH / 2.0, 100.0, preview));
    let rect = island_rect(0.0, 0.0, STAGE_WINDOW_WIDTH, STAGE_WINDOW_HEIGHT, preview);
    assert!(!rect.expanded);
    assert_eq!((rect.width, rect.height), (420.0, 86.0));
    let bottom_preview = IslandWindowState { attached_edge: Some(Edge::Bottom), ..preview };
    assert!(cursor_on_island(0.0, 0.0, STAGE_WINDOW_WIDTH, STAGE_WINDOW_HEIGHT, STAGE_WINDOW_WIDTH / 2.0, STAGE_WINDOW_HEIGHT - 60.0, bottom_preview));
}

#[test]
fn stacked_monitors_clip_lower_top_tuck_without_entering_upper_screen() {
    use super::notch::Notch;
    use super::side::is_outer;
    use super::top_edge::tuck_y;

    let upper = (0, -1080, 1920, 1080);
    let lower = (0, 0, 1920, 1080);
    let offset_upper = (-320, 0, 2560, 1440);
    let offset_lower = (0, 1440, 1920, 1080);

    assert!(!is_outer(Edge::Top, lower, &[upper, lower]));
    assert!(is_outer(Edge::Top, upper, &[upper, lower]));
    assert!(!is_outer(Edge::Top, offset_lower, &[offset_upper, offset_lower]));

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WINDOW_WIDTH * scale).round();
        let stage_height = (STAGE_WINDOW_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;

        for (monitor_top, top_inset) in [(0, 0), (1440, 0), (1440, 40)] {
            let edge_y = monitor_top + top_inset;
            let normal_y = edge_y;
            let edge_offset = tucked_top_offset(1.0, scale, TuckStyle::Edge, None);
            let line_offset = tucked_top_offset(1.0, scale, TuckStyle::Line, None);
            let hidden_offset = tucked_top_offset(1.0, scale, TuckStyle::Hidden, None);
            let sim_notch = Some(Notch::simulated(1.0));

            assert!(tuck_y(monitor_top, top_inset, normal_y, edge_offset, None, scale, true) < edge_y);
            assert_eq!(tuck_y(monitor_top, top_inset, normal_y, edge_offset, None, scale, false), edge_y);
            assert_eq!(tuck_y(monitor_top, top_inset, normal_y, line_offset, None, scale, false), edge_y);
            assert_eq!(tuck_y(monitor_top, top_inset, normal_y, hidden_offset, None, scale, false), edge_y);
            assert_eq!(tuck_y(monitor_top, top_inset, normal_y, edge_offset, sim_notch, scale, false), edge_y);
            assert!(tuck_y(monitor_top, top_inset, normal_y, edge_offset, sim_notch, scale, true) < edge_y);
        }

        let lower_top = 1440.0;
        let mut clipped = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        clipped.is_tucked = true;
        clipped.attached_edge = Some(Edge::Top);
        clipped.top_tuck_clipped = true;

        clipped.tuck_style = TuckStyle::Edge;
        let edge_rect = island_rect(0.0, lower_top, stage_width, stage_height, clipped);
        assert!((edge_rect.top - lower_top).abs() < 1e-9);
        assert!((edge_rect.height - TUCKED_VISIBLE_EDGE_HEIGHT * scale).abs() < 1e-9);
        assert!(!cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top - 1.0, clipped));
        assert!(cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 1.0 * scale, clipped));
        assert!(cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 9.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 11.0 * scale, clipped));

        clipped.tuck_style = TuckStyle::Line;
        clipped.tuck_lip_height = Some(7.0);
        clipped.tuck_lip_width = Some(120.0);
        let custom_rect = island_rect(0.0, lower_top, stage_width, stage_height, clipped);
        assert!((custom_rect.width - 120.0 * scale).abs() < 1e-9);
        assert!((custom_rect.height - 7.0 * scale).abs() < 1e-9);
        assert!(cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 6.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 8.0 * scale, clipped));

        clipped.tuck_style = TuckStyle::Hidden;
        clipped.tuck_lip_height = None;
        clipped.tuck_lip_width = None;
        assert!(!cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top - 1.0, clipped));
        assert!(cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top, clipped));
        assert!(cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 2.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 2.5 * scale, clipped));

        clipped.tuck_style = TuckStyle::Edge;
        clipped.notch = Some(Notch::simulated(1.0));
        let notch_rect = island_rect(0.0, lower_top, stage_width, stage_height, clipped);
        assert!((notch_rect.height - 6.0 * scale).abs() < 1e-9);
        assert!(cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 5.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, lower_top, stage_width, stage_height, center_x, lower_top + 7.0 * scale, clipped));

        let mut revealed = clipped;
        revealed.is_tucked = false;
        revealed.notch = None;
        let shown_rect = island_rect(0.0, lower_top, stage_width, stage_height, revealed);
        assert!((shown_rect.height - COLLAPSED_ISLAND_HEIGHT * scale).abs() < 1e-9);
    }
}

#[test]
fn stacked_monitors_clip_upper_bottom_tuck_without_entering_lower_screen() {
    use super::bottom_edge::{stage_y, tuck_depth};
    use super::side::is_outer;

    let upper = (0, -1080, 1920, 1080);
    let lower = (0, 0, 1920, 1080);
    let offset_upper = (-320, -1440, 2560, 1440);
    let offset_lower = (0, 0, 1920, 1080);

    assert!(!is_outer(Edge::Bottom, upper, &[upper, lower]));
    assert!(is_outer(Edge::Bottom, lower, &[upper, lower]));
    assert!(!is_outer(Edge::Bottom, offset_upper, &[offset_upper, offset_lower]));

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WINDOW_WIDTH * scale).round();
        let stage_height = (STAGE_WINDOW_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;

        for work in [(0, -1080, 1920, 1032), (0, -1080, 1920, 1080)] {
            let work_bottom = work.1 + work.3;
            let edge_offset = tucked_top_offset(1.0, scale, TuckStyle::Edge, None);
            assert!(stage_y(work, stage_height as i32, tuck_depth(true, edge_offset, true)) + stage_height as i32 > work_bottom);
            assert_eq!(stage_y(work, stage_height as i32, tuck_depth(true, edge_offset, false)) + stage_height as i32, work_bottom);
        }

        let work_bottom = -48.0;
        let window_top = work_bottom - stage_height;
        let mut clipped = state(IslandMode::Collapsed, 1.0, DEFAULT_EXPANDED_ISLAND_HEIGHT);
        clipped.is_tucked = true;
        clipped.attached_edge = Some(Edge::Bottom);
        clipped.bottom_tuck_clipped = true;

        clipped.tuck_style = TuckStyle::Edge;
        let edge_rect = island_rect(0.0, window_top, stage_width, stage_height, clipped);
        assert!((edge_rect.top + edge_rect.height - work_bottom).abs() < 1e-9);
        assert!((edge_rect.height - TUCKED_VISIBLE_EDGE_HEIGHT * scale).abs() < 1e-9);
        assert!(!cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom + 1.0, clipped));
        assert!(cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 1.0 * scale, clipped));
        assert!(cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 9.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 11.0 * scale, clipped));

        clipped.tuck_style = TuckStyle::Line;
        clipped.tuck_lip_height = Some(7.0);
        clipped.tuck_lip_width = Some(120.0);
        let custom_rect = island_rect(0.0, window_top, stage_width, stage_height, clipped);
        assert!((custom_rect.width - 120.0 * scale).abs() < 1e-9);
        assert!((custom_rect.height - 7.0 * scale).abs() < 1e-9);
        assert!((custom_rect.top + custom_rect.height - work_bottom).abs() < 1e-9);
        assert!(cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 6.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 8.0 * scale, clipped));

        clipped.tuck_style = TuckStyle::Hidden;
        clipped.tuck_lip_height = None;
        clipped.tuck_lip_width = None;
        assert!(!cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom + 1.0, clipped));
        assert!(cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom, clipped));
        assert!(cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 2.0 * scale, clipped));
        assert!(!cursor_on_island(0.0, window_top, stage_width, stage_height, center_x, work_bottom - 2.5 * scale, clipped));

        let mut revealed = clipped;
        revealed.is_tucked = false;
        let shown_rect = island_rect(0.0, window_top, stage_width, stage_height, revealed);
        assert!((shown_rect.height - COLLAPSED_ISLAND_HEIGHT * scale).abs() < 1e-9);
        assert!((shown_rect.top + shown_rect.height - work_bottom).abs() < 1e-9);
    }
}

#[test]
fn bottom_position_center_stays_on_upper_monitor_at_high_scale() {
    use super::bottom_edge::stage_y;

    let upper_work = (0, -1080, 1920, 1020);
    for scale in [1.0, 1.5, 2.0, 2.5] {
        let stage_h = (STAGE_WINDOW_HEIGHT * scale).round() as i32;
        let y = stage_y(upper_work, stage_h, 0);
        let position = IslandPosition { x: 100, y, edge: Some(Edge::Bottom), along: None, taskbar: false, screen: None };
        let (_, center_y) = position.center(STAGE_WINDOW_WIDTH, scale);
        assert!((-1080.0..0.0).contains(&center_y), "scale={scale}, y={y}, center_y={center_y}");
    }
}

#[test]
fn point_in_notch_handles_rounding_inverted_top_radius_bounds_without_panicking() {
    let _ = point_in_notch(137.02, 0.01, 137.0, 0.0, 0.1, 20.0, 4.0, 10.0, CornerShape::Squircle);
    let _ = point_in_notch(137.08, 0.01, 137.0, 0.0, 0.1, 20.0, 4.0, 10.0, CornerShape::Round);
}

#[test]
fn stage_shrink_delay_scales_with_motion_speed_and_clamps_out_of_range_values() {
    use super::state::stage_shrink_delay;
    use std::time::Duration;

    assert_eq!(stage_shrink_delay(1.0), Duration::from_millis(600));
    assert_eq!(stage_shrink_delay(0.5), Duration::from_millis(1200));
    assert_eq!(stage_shrink_delay(2.0), Duration::from_millis(300));
    assert_eq!(stage_shrink_delay(0.75), Duration::from_millis(800));
    assert_eq!(stage_shrink_delay(0.1), Duration::from_millis(1200));
    assert_eq!(stage_shrink_delay(4.0), Duration::from_millis(300));
    assert_eq!(stage_shrink_delay(f64::NAN), Duration::from_millis(600));
    assert_eq!(stage_shrink_delay(f64::INFINITY), Duration::from_millis(600));
    assert_eq!(IslandWindowState::default().stage_shrink_delay(), Duration::from_millis(600));
}

#[test]
fn custom_position_restores_only_before_initial_hydration_or_reset() {
    let initial = IslandWindowState::default();
    assert!(initial.should_restore_custom_position());

    let after_reset = IslandWindowState { custom_position: None, position_hydrated: true, ..initial };
    assert!(!after_reset.should_restore_custom_position());

    let already_docked = IslandWindowState {
        custom_position: Some(IslandPosition { x: 1000, y: 300, edge: Some(Edge::Right), along: Some(0.5), taskbar: false, screen: None }),
        position_hydrated: false,
        ..initial
    };
    assert!(!already_docked.should_restore_custom_position());

    let on_a_sleeping_display = Some(IslandPosition::at(4200, 60));
    assert_eq!(initial.restored_position(on_a_sleeping_display), on_a_sleeping_display);
    assert_eq!(after_reset.restored_position(on_a_sleeping_display), None);
    assert_eq!(already_docked.restored_position(on_a_sleeping_display), already_docked.custom_position);
}

#[test]
fn an_island_whose_display_is_gone_fits_the_notch_on_the_home_screen() {
    use super::{notch::wants_notch, position_screen::{settled, Screen}};

    const HOME: Screen = Screen { id: 1, frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), scale: 1.0 };
    const AWAY: Screen = Screen { id: 2, frame: (1920, 0, 2880, 1080), work: (1920, 0, 2880, 1040), scale: 1.0 };

    let dragged = IslandWindowState {
        fit_notch: true,
        under_menu_bar: false,
        margin_y: 0.0,
        custom_position: Some(IslandPosition::at(2400, 40)),
        attached_edge: None,
        ..IslandWindowState::default()
    };
    let beside = IslandWindowState {
        custom_position: Some(IslandPosition { x: 4000, y: 300, edge: Some(Edge::Right), along: Some(0.5), taskbar: false, screen: None }),
        attached_edge: Some(Edge::Right),
        ..dragged
    };
    for state in [dragged, beside] {
        let gone = settled(state, &[HOME], STAGE_WINDOW_WIDTH);
        assert!(wants_notch(gone));
        assert_eq!((gone.placed_position(), gone.custom_position), (None, state.custom_position));
        let still_there = settled(state, &[HOME, AWAY], STAGE_WINDOW_WIDTH);
        assert!(!wants_notch(still_there));
        assert_eq!(still_there.attached_edge, state.attached_edge);
    }
}

mod stage_fit_tests {
    use super::*;
    use crate::island::geometry::IslandOnScreen;
    use crate::island::side::Rect;
    use crate::island::stage_fit::{place_stage, ScreenPlacementInput};

    #[derive(Clone, Copy, Debug)]
    struct FakeDisplay {
        name: &'static str,
        origin: (i32, i32),
        size: (u32, u32),
        work: Rect,
        scale: f64,
    }

    impl FakeDisplay {
        fn centered_x(self, stage_logical_w: f64) -> i32 {
            let stage_pw = (stage_logical_w * self.scale).round() as i32;
            self.origin.0 + (self.size.0 as i32 - stage_pw) / 2
        }

        fn input(self, state: IslandWindowState) -> ScreenPlacementInput {
            let logical_w = stage_width_for(state);
            let logical_h = stage_height_for(state);
            ScreenPlacementInput {
                monitor_origin: self.origin,
                monitor_size: self.size,
                work: self.work,
                scale: self.scale,
                under_menu_bar: state.under_menu_bar,
                notch: None,
                top_is_outer: true,
                bottom_is_outer: true,
                centered_x: self.centered_x(logical_w),
                stage_logical_size: (logical_w, logical_h),
                on_taskbar: None,
            }
        }

        fn room_logical(self) -> (f64, f64) {
            (f64::from(self.work.2) / self.scale, f64::from(self.work.3) / self.scale)
        }
    }

    fn assert_inside_work(rect: IslandOnScreen, work: Rect, context: &str) {
        let (wl, wt, ww, wh) = (
            f64::from(work.0),
            f64::from(work.1),
            f64::from(work.2),
            f64::from(work.3),
        );
        let eps = 0.5;
        assert!(
            rect.left >= wl - eps
                && rect.left + rect.width <= wl + ww + eps
                && rect.top >= wt - eps
                && rect.top + rect.height <= wt + wh + eps,
            "{context}: rect=({:.1}, {:.1}, {:.1}x{:.1}) right={:.1} bottom={:.1} outside work=({}, {}, {}x{}) right={} bottom={}",
            rect.left,
            rect.top,
            rect.width,
            rect.height,
            rect.left + rect.width,
            rect.top + rect.height,
            work.0,
            work.1,
            work.2,
            work.3,
            work.0 + work.2,
            work.1 + work.3,
        );
    }

    fn assert_rect_near(a: IslandOnScreen, b: IslandOnScreen, context: &str) {
        assert!(
            (a.left - b.left).abs() <= 1.0
                && (a.top - b.top).abs() <= 1.0
                && (a.width - b.width).abs() <= 1.0
                && (a.height - b.height).abs() <= 1.0,
            "{context}: before={a:?} after={b:?}",
        );
    }

    fn standard_displays() -> Vec<FakeDisplay> {
        let mut out = Vec::new();
        for (res_name, w, h) in [
            ("1920x1080", 1920u32, 1080u32),
            ("2560x1440", 2560u32, 1440u32),
            ("3840x2160", 3840u32, 2160u32),
        ] {
            for scale in [1.0_f64, 1.25, 1.5, 1.75, 2.0] {
                let bar = (48.0 * scale).round() as i32;
                out.push(FakeDisplay {
                    name: res_name,
                    origin: (0, 0),
                    size: (w, h),
                    work: (0, 0, w as i32, h as i32 - bar),
                    scale,
                });
            }
        }
        out.extend([
            FakeDisplay {
                name: "left-negative-1080p-100%",
                origin: (-1920, 0),
                size: (1920, 1080),
                work: (-1920, 0, 1920, 1032),
                scale: 1.0,
            },
            FakeDisplay {
                name: "upper-negative-1440p-125%-top-bar",
                origin: (-320, -1440),
                size: (2560, 1440),
                work: (-320, -1380, 2560, 1380),
                scale: 1.25,
            },
            FakeDisplay {
                name: "right-mixed-4k-150%-side-taskbar",
                origin: (1920, -200),
                size: (3840, 2160),
                work: (1992, -200, 3768, 2160),
                scale: 1.5,
            },
        ]);
        out
    }

    fn base_state(expanded_w: f64, expanded_h: f64, island_scale: f64) -> IslandWindowState {
        IslandWindowState {
            mode: IslandMode::Collapsed,
            collapsed_scale: island_scale,
            expanded_scale: island_scale,
            collapsed_width: COLLAPSED_ISLAND_WIDTH,
            collapsed_height: COLLAPSED_ISLAND_HEIGHT,
            expanded_width: expanded_w,
            widest_width: expanded_w,
            expanded_height: expanded_h,
            under_menu_bar: true,
            ..IslandWindowState::default()
        }
    }

    #[test]
    fn right_and_left_near_edge_top_and_bottom_islands_expand_inside_work_area_and_collapse_back() {
        for display in standard_displays() {
            let (room_w, room_h) = display.room_logical();
            for island_scale in [0.91_f64, 1.0, 1.4] {
                let max_w = max_expanded_width(island_scale, room_w);
                let max_h = max_expanded_height(island_scale, room_h);
                for (panel_label, panel_w, panel_h) in [
                    ("default-800x320", 800.0, 320.0),
                    ("tall-560x490", 560.0, 490.0),
                    ("max-panel", max_w, max_h),
                ] {
                    let template = base_state(panel_w, panel_h, island_scale);
                    let stage_w = stage_width_for(template);
                    let stage_pw = (stage_w * display.scale).round();
                    let collapsed_pw = COLLAPSED_ISLAND_WIDTH * island_scale * display.scale;
                    if collapsed_pw > f64::from(display.work.2) {
                        continue;
                    }
                    let margin_px = (20.0 * display.scale).round();
                    let near_left_cx = f64::from(display.work.0) + collapsed_pw / 2.0 + margin_px;
                    let near_right_cx = f64::from(display.work.0 + display.work.2) - collapsed_pw / 2.0 - margin_px;
                    let flush_right_cx = f64::from(display.work.0 + display.work.2) - collapsed_pw / 2.0;
                    let flush_left_cx = f64::from(display.work.0) + collapsed_pw / 2.0;

                    for (x_label, cx) in [
                        ("flush-left", flush_left_cx),
                        ("near-left", near_left_cx),
                        ("near-right", near_right_cx),
                        ("flush-right", flush_right_cx),
                    ] {
                        let nominal_x = (cx - stage_pw / 2.0).round() as i32;
                        for (edge_label, pos) in [
                            ("top", IslandPosition::at(nominal_x, display.work.1)),
                            (
                                "bottom",
                                IslandPosition {
                                    x: nominal_x,
                                    y: display.work.1 + display.work.3 - (460.0 * display.scale).round() as i32,
                                    edge: Some(Edge::Bottom),
                                    along: None,
                                    taskbar: false,
                                    screen: None,
                                },
                            ),
                        ] {
                            let ctx = format!(
                                "{}@{} scale={island_scale} {panel_label} {edge_label}-{x_label}",
                                display.name, display.scale
                            );
                            let mut collapsed = template;
                            collapsed.custom_position = Some(pos);
                            collapsed.attached_edge = Some(if edge_label == "bottom" { Edge::Bottom } else { Edge::Top });

                            let p_collapsed = place_stage(collapsed, display.input(collapsed));
                            let rect_before = p_collapsed.island_on_screen(collapsed, None);
                            assert_inside_work(rect_before, display.work, &format!("{ctx} (collapsed before)"));

                            let mut expanded = collapsed;
                            expanded.mode = IslandMode::Expanded;
                            let p_expanded = place_stage(expanded, display.input(expanded));
                            let rect_expanded = p_expanded.island_on_screen(expanded, None);
                            assert_inside_work(rect_expanded, display.work, &format!("{ctx} (expanded)"));
                            assert_eq!(
                                p_collapsed.position.0, p_expanded.position.0,
                                "{ctx}: stage_x must not jump on expand"
                            );

                            let positioned_exp = p_expanded.positioned_state(expanded, None);
                            let win_w = f64::from(p_expanded.stage_size.0);
                            let win_h = f64::from(p_expanded.stage_size.1);
                            let hit = |x: f64, y: f64| {
                                cursor_on_island(
                                    f64::from(p_expanded.position.0),
                                    f64::from(p_expanded.position.1),
                                    win_w,
                                    win_h,
                                    x,
                                    y,
                                    positioned_exp,
                                )
                            };
                            let mid_y = rect_expanded.top + rect_expanded.height / 2.0;
                            assert!(hit(rect_expanded.left + 2.0, mid_y), "{ctx}: hit inside left edge");
                            assert!(hit(rect_expanded.left + rect_expanded.width - 2.0, mid_y), "{ctx}: hit inside right edge");
                            assert!(!hit(rect_expanded.left - 2.0, mid_y), "{ctx}: miss outside left edge");
                            assert!(!hit(rect_expanded.left + rect_expanded.width + 2.0, mid_y), "{ctx}: miss outside right edge");

                            let p_after = place_stage(collapsed, display.input(collapsed));
                            let rect_after = p_after.island_on_screen(collapsed, None);
                            assert_rect_near(rect_before, rect_after, &format!("{ctx} (collapse back)"));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn left_and_right_docked_side_islands_expand_inside_work_area_across_resolutions_and_scales() {
        for display in standard_displays() {
            let (room_w, room_h) = display.room_logical();
            for island_scale in [0.91_f64, 1.0, 1.4] {
                let max_w = max_expanded_width(island_scale, room_w);
                let max_h = max_expanded_height(island_scale, room_h);
                for (panel_label, panel_w, panel_h) in [
                    ("default-800x320", 800.0, 320.0),
                    ("max-panel", max_w, max_h),
                    ("oversized-from-4k", 3200.0, 1800.0),
                ] {
                    for edge in [Edge::Left, Edge::Right] {
                        for along in [0.0_f64, 0.5, 1.0] {
                            let ctx = format!(
                                "{}@{} scale={island_scale} {panel_label} side={edge:?} along={along}",
                                display.name, display.scale
                            );
                            let mut collapsed = base_state(panel_w, panel_h, island_scale);
                            collapsed.attached_edge = Some(edge);
                            collapsed.side_column_height = 240.0;
                            collapsed.custom_position = Some(IslandPosition {
                                x: display.work.0,
                                y: display.work.1,
                                edge: Some(edge),
                                along: Some(along),
                                taskbar: false,
                                screen: None,
                            });
                            let p_col = place_stage(collapsed, display.input(collapsed));
                            let rect_col = p_col.island_on_screen(collapsed, None);
                            assert_inside_work(rect_col, display.work, &format!("{ctx} (collapsed)"));

                            let mut expanded = collapsed;
                            expanded.mode = IslandMode::Expanded;
                            let p_exp = place_stage(expanded, display.input(expanded));
                            let rect_exp = p_exp.island_on_screen(expanded, None);
                            assert_inside_work(rect_exp, display.work, &format!("{ctx} (expanded)"));

                            let p_back = place_stage(collapsed, display.input(collapsed));
                            assert_rect_near(rect_col, p_back.island_on_screen(collapsed, None), &format!("{ctx} (back)"));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn free_floating_island_near_any_corner_expands_inside_work_area_and_preserves_roomy_positions() {
        for display in standard_displays() {
            let template = base_state(800.0, 490.0, 1.0);
            let stage_w = stage_width_for(template);
            let stage_pw = (stage_w * display.scale).round();
            let collapsed_pw = COLLAPSED_ISLAND_WIDTH * display.scale;
            let collapsed_ph = COLLAPSED_ISLAND_HEIGHT * display.scale;
            let pad = (24.0 * display.scale).round();

            let corners = [
                ("top-left", f64::from(display.work.0) + collapsed_pw / 2.0 + pad, f64::from(display.work.1) + pad),
                ("top-right", f64::from(display.work.0 + display.work.2) - collapsed_pw / 2.0 - pad, f64::from(display.work.1) + pad),
                ("bottom-left", f64::from(display.work.0) + collapsed_pw / 2.0 + pad, f64::from(display.work.1 + display.work.3) - collapsed_ph - pad),
                ("bottom-right", f64::from(display.work.0 + display.work.2) - collapsed_pw / 2.0 - pad, f64::from(display.work.1 + display.work.3) - collapsed_ph - pad),
            ];

            for (corner, cx, top_y) in corners {
                let ctx = format!("{}@{} free-{corner}", display.name, display.scale);
                let mut collapsed = template;
                collapsed.attached_edge = None;
                collapsed.custom_position = Some(IslandPosition::at((cx - stage_pw / 2.0).round() as i32, top_y.round() as i32));

                let p_col = place_stage(collapsed, display.input(collapsed));
                let rect_before = p_col.island_on_screen(collapsed, None);

                let mut expanded = collapsed;
                expanded.mode = IslandMode::Expanded;
                let p_exp = place_stage(expanded, display.input(expanded));
                let rect_exp = p_exp.island_on_screen(expanded, None);
                assert_inside_work(rect_exp, display.work, &ctx);

                let p_back = place_stage(collapsed, display.input(collapsed));
                assert_rect_near(rect_before, p_back.island_on_screen(collapsed, None), &ctx);
            }

            if f64::from(display.work.2) >= 900.0 * display.scale && f64::from(display.work.3) >= 600.0 * display.scale {
                let roomy = base_state(560.0, 320.0, 1.0);
                let roomy_stage_pw = (stage_width_for(roomy) * display.scale).round() as i32;
                let center_stage_x = display.work.0 + (display.work.2 - roomy_stage_pw) / 2;
                let top_y = display.work.1 + (40.0 * display.scale).round() as i32;
                let mut free_center = roomy;
                free_center.attached_edge = None;
                free_center.custom_position = Some(IslandPosition::at(center_stage_x, top_y));
                let placed = place_stage(IslandWindowState { mode: IslandMode::Expanded, ..free_center }, display.input(IslandWindowState { mode: IslandMode::Expanded, ..free_center }));
                assert_eq!(placed.position, (center_stage_x, top_y), "{}@{}: roomy position must stay unchanged", display.name, display.scale);
                assert_eq!(placed.align.anchor_x, 0.0);
                assert_eq!(placed.align.anchor_y, 0.0);
            }
        }
    }

    #[test]
    fn tucked_island_on_any_edge_remains_assigned_to_its_display_across_multi_monitor_layouts() {
        use fuyu_platform::fullscreen_match::{area_shares_display, Area};

        let to_area = |display: FakeDisplay| Area {
            x: f64::from(display.origin.0),
            y: f64::from(display.origin.1),
            width: f64::from(display.size.0),
            height: f64::from(display.size.1),
        };
        let bounds_area = |placement: crate::island::stage_fit::StagePlacement, state: IslandWindowState| {
            let positioned = placement.positioned_state(state, None);
            let rect = island_bounds_for_state(
                f64::from(placement.position.0),
                f64::from(placement.position.1),
                f64::from(placement.stage_size.0),
                f64::from(placement.stage_size.1),
                positioned,
            );
            Area { x: rect.left, y: rect.top, width: rect.width, height: rect.height }
        };

        let main = FakeDisplay {
            name: "main-2x-points",
            origin: (0, 0),
            size: (3008, 1692),
            work: (0, 25, 3008, 1600),
            scale: 1.0,
        };
        let side = FakeDisplay {
            name: "side-1x-points",
            origin: (3008, 0),
            size: (2560, 1440),
            work: (3008, 25, 2560, 1415),
            scale: 1.0,
        };
        let side_by_side = [to_area(main), to_area(side)];

        for (own, other) in [(main, side), (side, main)] {
            for tuck_style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
                let mut top_state = base_state(560.0, 320.0, 1.0);
                top_state.under_menu_bar = false;
                top_state.is_tucked = true;
                top_state.tuck_style = tuck_style;
                let placed = place_stage(top_state, own.input(top_state));
                let area = bounds_area(placed, top_state);
                assert!(area_shares_display(area, to_area(own), &side_by_side), "top {tuck_style:?} on {}", own.name);
                assert!(!area_shares_display(area, to_area(other), &side_by_side), "top {tuck_style:?} not on {}", other.name);

                let mut bottom_state = top_state;
                bottom_state.attached_edge = Some(Edge::Bottom);
                bottom_state.custom_position = Some(IslandPosition {
                    x: own.centered_x(STAGE_WINDOW_WIDTH),
                    y: own.work.1 + own.work.3 - STAGE_WINDOW_HEIGHT as i32,
                    edge: Some(Edge::Bottom),
                    along: None,
                    taskbar: false,
                    screen: None,
                });
                let placed = place_stage(bottom_state, own.input(bottom_state));
                let area = bounds_area(placed, bottom_state);
                assert!(area_shares_display(area, to_area(own), &side_by_side), "bottom {tuck_style:?} on {}", own.name);
                assert!(!area_shares_display(area, to_area(other), &side_by_side), "bottom {tuck_style:?} not on {}", other.name);
            }
        }

        for (own, other, edge) in [(main, side, Edge::Left), (side, main, Edge::Right)] {
            for tuck_style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
                for along in [0.0, 0.5, 1.0] {
                    let mut side_state = base_state(560.0, 320.0, 1.0);
                    side_state.is_tucked = true;
                    side_state.tuck_style = tuck_style;
                    side_state.attached_edge = Some(edge);
                    side_state.custom_position = Some(IslandPosition {
                        x: own.work.0,
                        y: own.work.1,
                        edge: Some(edge),
                        along: Some(along),
                        taskbar: false,
                        screen: None,
                    });
                    let placed = place_stage(side_state, own.input(side_state));
                    let area = bounds_area(placed, side_state);
                    assert!(area_shares_display(area, to_area(own), &side_by_side), "{edge:?} {tuck_style:?} along={along}");
                    assert!(!area_shares_display(area, to_area(other), &side_by_side), "{edge:?} {tuck_style:?} along={along} other");
                }
            }
        }

        let upper = FakeDisplay {
            name: "upper",
            origin: (0, -1440),
            size: (2560, 1440),
            work: (0, -1415, 2560, 1415),
            scale: 1.0,
        };
        let lower = FakeDisplay {
            name: "lower",
            origin: (0, 0),
            size: (3008, 1692),
            work: (0, 0, 3008, 1692),
            scale: 1.0,
        };
        let stacked = [to_area(upper), to_area(lower)];

        for tuck_style in [TuckStyle::Edge, TuckStyle::Line, TuckStyle::Hidden] {
            let mut lower_top = base_state(560.0, 320.0, 1.0);
            lower_top.under_menu_bar = false;
            lower_top.is_tucked = true;
            lower_top.tuck_style = tuck_style;
            let mut input = lower.input(lower_top);
            input.top_is_outer = false;
            let placed = place_stage(lower_top, input);
            let area = bounds_area(placed, lower_top);
            assert!(area_shares_display(area, to_area(lower), &stacked), "stacked lower top {tuck_style:?}");
            assert!(!area_shares_display(area, to_area(upper), &stacked), "stacked lower top {tuck_style:?} not upper");

            let mut upper_bottom = lower_top;
            upper_bottom.attached_edge = Some(Edge::Bottom);
            upper_bottom.custom_position = Some(IslandPosition {
                x: upper.centered_x(STAGE_WINDOW_WIDTH),
                y: upper.work.1 + upper.work.3 - STAGE_WINDOW_HEIGHT as i32,
                edge: Some(Edge::Bottom),
                along: None,
                taskbar: false,
                screen: None,
            });
            let mut input = upper.input(upper_bottom);
            input.bottom_is_outer = false;
            let placed = place_stage(upper_bottom, input);
            let area = bounds_area(placed, upper_bottom);
            assert!(area_shares_display(area, to_area(upper), &stacked), "stacked upper bottom {tuck_style:?}");
            assert!(!area_shares_display(area, to_area(lower), &stacked), "stacked upper bottom {tuck_style:?} not lower");

            let mut upper_left_low = lower_top;
            upper_left_low.attached_edge = Some(Edge::Left);
            upper_left_low.custom_position = Some(IslandPosition {
                x: upper.work.0,
                y: upper.work.1,
                edge: Some(Edge::Left),
                along: Some(1.0),
                taskbar: false,
                screen: None,
            });
            let placed = place_stage(upper_left_low, upper.input(upper_left_low));
            let area = bounds_area(placed, upper_left_low);
            assert!(area_shares_display(area, to_area(upper), &stacked), "stacked upper left along=1 {tuck_style:?}");
            assert!(!area_shares_display(area, to_area(lower), &stacked), "stacked upper left along=1 {tuck_style:?} not lower");
        }
    }
}
