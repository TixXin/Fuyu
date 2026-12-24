use super::super::edges::{TopTuck, bottom_stage_y, bottom_tuck_depth, tucked_top_offset};
use super::super::fit::{resolve_origin, shown_position};
use super::super::*;
use super::stage;

#[test]
fn custom_position_survives_tuck_and_reveal() {
    let mut custom = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    custom.position = Some(Position::at(420, 180));

    assert_eq!(
        resolve_origin(&custom, custom.placed_position(), 100, 12, -48),
        (420, 180)
    );

    custom.tucked = true;
    assert_eq!(
        resolve_origin(&custom, custom.placed_position(), 100, 12, -48),
        (420, -48)
    );

    custom.tucked = false;
    assert_eq!(
        resolve_origin(&custom, custom.placed_position(), 100, 12, -48),
        (420, 180)
    );
}

#[test]
fn a_dragged_island_slides_out_of_its_tuck_at_the_top_edge() {
    let mut custom = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    custom.position = Some(Position::at(420, 180));
    custom.out_at_top = true;
    assert_eq!(shown_position(&custom, 12), Some(Position::at(420, 12)));
    custom.tucked = true;
    assert_eq!(shown_position(&custom, 12), Some(Position::at(420, 180)));
    custom.tucked = false;
    custom.out_at_top = false;
    assert_eq!(shown_position(&custom, 12), Some(Position::at(420, 180)));

    let (collapsed, expanded) = (Mode::Collapsed, Mode::Expanded);
    let after = |out_at_top, tucked, was_expanded, is_tucked, mode| {
        let previous = Stage {
            out_at_top,
            tucked,
            mode: if was_expanded { expanded } else { collapsed },
            ..custom
        };
        out_at_top_after(&previous, is_tucked, mode)
    };
    assert!(after(false, true, false, false, collapsed));
    assert!(after(true, false, false, false, expanded));
    assert!(after(true, false, true, false, expanded));
    assert!(!after(true, false, true, false, collapsed));
    assert!(!after(true, false, false, true, collapsed));
    assert!(!after(false, false, true, false, collapsed));
}

#[test]
fn default_notch_stays_at_top_when_expanding() {
    for mode in [Mode::Collapsed, Mode::Expanded] {
        let state = stage(mode, 1.0, DEFAULT_EXPANDED_HEIGHT);
        assert_eq!(state.margin_y, 0.0);
        assert_eq!(
            resolve_origin(&state, state.placed_position(), 550, 0, -28),
            (550, 0)
        );
    }
}

#[test]
fn tuck_styles_position_and_hit_test_across_dpi_scales() {
    assert_eq!(TuckStyle::from_name("edge"), Some(TuckStyle::Edge));
    assert_eq!(TuckStyle::from_name("line"), Some(TuckStyle::Line));
    assert_eq!(TuckStyle::from_name("hidden"), Some(TuckStyle::Hidden));
    assert_eq!(TuckStyle::from_name("custom"), None);
    assert_eq!(Stage::default().tuck_style, TuckStyle::Edge);

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WIDTH * scale).round();
        let stage_height = (STAGE_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;
        let island_width = COLLAPSED_WIDTH * scale;
        let island_left = (stage_width - island_width) / 2.0;

        let mut top_state = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
        top_state.tucked = true;
        top_state.attached_edge = Some(Edge::Top);

        top_state.tuck_style = TuckStyle::Edge;
        let top_edge_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Edge, None));
        assert!(cursor_on_island(
            Area::new(0.0, top_edge_y, stage_width, stage_height),
            (center_x, 1.0 * scale),
            &top_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, top_edge_y, stage_width, stage_height),
            (center_x, 9.0 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_edge_y, stage_width, stage_height),
            (center_x, 11.0 * scale),
            &top_state
        ));

        top_state.tuck_style = TuckStyle::Line;
        let top_line_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Line, None));
        assert!(cursor_on_island(
            Area::new(0.0, top_line_y, stage_width, stage_height),
            (center_x, 1.0 * scale),
            &top_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, top_line_y, stage_width, stage_height),
            (center_x, 3.5 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_line_y, stage_width, stage_height),
            (center_x, 5.0 * scale),
            &top_state
        ));

        top_state.tuck_style = TuckStyle::Hidden;
        let top_hidden_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Hidden, None));
        assert_eq!(top_hidden_y, -(COLLAPSED_HEIGHT * scale).ceil());
        assert!(cursor_on_island(
            Area::new(0.0, top_hidden_y, stage_width, stage_height),
            (center_x, 0.0),
            &top_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, top_hidden_y, stage_width, stage_height),
            (island_left + 0.5, 1.5 * scale),
            &top_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, top_hidden_y, stage_width, stage_height),
            (center_x, 2.0 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_hidden_y, stage_width, stage_height),
            (center_x, 2.5 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_hidden_y, stage_width, stage_height),
            (island_left - 1.0, 1.0 * scale),
            &top_state
        ));

        let work_bottom = 1040.0 * scale;
        let mut bottom_state = top_state;
        bottom_state.attached_edge = Some(Edge::Bottom);

        bottom_state.tuck_style = TuckStyle::Edge;
        let bottom_edge_y = work_bottom
            - stage_height
            - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Edge, None));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_edge_y, stage_width, stage_height),
            (center_x, work_bottom - 1.0 * scale),
            &bottom_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_edge_y, stage_width, stage_height),
            (center_x, work_bottom - 9.0 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_edge_y, stage_width, stage_height),
            (center_x, work_bottom - 11.0 * scale),
            &bottom_state
        ));

        bottom_state.tuck_style = TuckStyle::Line;
        let bottom_line_y = work_bottom
            - stage_height
            - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Line, None));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_line_y, stage_width, stage_height),
            (center_x, work_bottom - 1.0 * scale),
            &bottom_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_line_y, stage_width, stage_height),
            (center_x, work_bottom - 3.5 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_line_y, stage_width, stage_height),
            (center_x, work_bottom - 5.0 * scale),
            &bottom_state
        ));

        bottom_state.tuck_style = TuckStyle::Hidden;
        let bottom_hidden_y = work_bottom
            - stage_height
            - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Hidden, None));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_hidden_y, stage_width, stage_height),
            (center_x, work_bottom),
            &bottom_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_hidden_y, stage_width, stage_height),
            (island_left + island_width - 0.5, work_bottom - 1.5 * scale),
            &bottom_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_hidden_y, stage_width, stage_height),
            (center_x, work_bottom - 2.0 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_hidden_y, stage_width, stage_height),
            (center_x, work_bottom - 2.5 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_hidden_y, stage_width, stage_height),
            (island_left + island_width + 1.0, work_bottom - 1.0 * scale),
            &bottom_state
        ));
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
        let stage_width = (STAGE_WIDTH * scale).round();
        let stage_height = (STAGE_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;
        let lip_width = 120.0;
        let lip_left = (stage_width - lip_width * scale) / 2.0;
        let lip_right = lip_left + lip_width * scale;
        let full_left = (stage_width - COLLAPSED_WIDTH * scale) / 2.0;

        let mut top_state = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
        top_state.tucked = true;
        top_state.attached_edge = Some(Edge::Top);
        top_state.tuck_style = TuckStyle::Line;
        top_state.tuck_lip_height = Some(7.0);
        top_state.tuck_lip_width = Some(lip_width);

        let top_y = f64::from(tucked_top_offset(1.0, scale, TuckStyle::Line, Some(7.0)));
        assert_eq!(top_y, -((COLLAPSED_HEIGHT - 7.0) * scale).round());
        assert!(cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (center_x, 6.0 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (center_x, 8.0 * scale),
            &top_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (lip_left + 25.0 * scale, 1.0 * scale),
            &top_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (lip_right - 25.0 * scale, 1.0 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (lip_left - 1.0, 1.0 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (lip_right + 1.0, 1.0 * scale),
            &top_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (full_left + 25.0 * scale, 1.0 * scale),
            &top_state
        ));

        let rect = island_area(Area::new(0.0, top_y, stage_width, stage_height), &top_state);
        assert!((rect.width - lip_width * scale).abs() < 1e-9);

        let mut wide = top_state;
        wide.tuck_lip_width = Some(COLLAPSED_WIDTH + 40.0);
        assert!(cursor_on_island(
            Area::new(0.0, top_y, stage_width, stage_height),
            (full_left + 25.0 * scale, 1.0 * scale),
            &wide
        ));

        let mut shown = top_state;
        shown.tucked = false;
        assert!(cursor_on_island(
            Area::new(0.0, 0.0, stage_width, stage_height),
            (full_left + 25.0 * scale, 1.0 * scale),
            &shown
        ));

        let work_bottom = 1040.0 * scale;
        let mut bottom_state = top_state;
        bottom_state.attached_edge = Some(Edge::Bottom);
        bottom_state.tuck_style = TuckStyle::Edge;
        bottom_state.tuck_lip_height = Some(13.0);
        let bottom_y = work_bottom
            - stage_height
            - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Edge, Some(13.0)));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_y, stage_width, stage_height),
            (center_x, work_bottom - 12.0 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_y, stage_width, stage_height),
            (center_x, work_bottom - 14.0 * scale),
            &bottom_state
        ));
        assert!(cursor_on_island(
            Area::new(0.0, bottom_y, stage_width, stage_height),
            (lip_left + 25.0 * scale, work_bottom - 1.0 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_y, stage_width, stage_height),
            (lip_left - 1.0, work_bottom - 1.0 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, bottom_y, stage_width, stage_height),
            (lip_right + 1.0, work_bottom - 1.0 * scale),
            &bottom_state
        ));

        bottom_state.tuck_style = TuckStyle::Hidden;
        let hidden_y = work_bottom
            - stage_height
            - f64::from(tucked_top_offset(1.0, scale, TuckStyle::Hidden, Some(13.0)));
        assert!(cursor_on_island(
            Area::new(0.0, hidden_y, stage_width, stage_height),
            (center_x, work_bottom - 1.0 * scale),
            &bottom_state
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, hidden_y, stage_width, stage_height),
            (lip_left - 1.0, work_bottom - 1.0 * scale),
            &bottom_state
        ));
    }
}

#[test]
fn stacked_monitors_clip_lower_top_tuck_without_entering_upper_screen() {
    let upper = Rect::new(0, -1080, 1920, 1080);
    let lower = Rect::new(0, 0, 1920, 1080);
    let offset_upper = Rect::new(-320, 0, 2560, 1440);
    let offset_lower = Rect::new(0, 1440, 1920, 1080);

    assert!(!is_outer(Edge::Top, lower, [upper, lower]));
    assert!(is_outer(Edge::Top, upper, [upper, lower]));
    assert!(!is_outer(
        Edge::Top,
        offset_lower,
        [offset_upper, offset_lower]
    ));

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WIDTH * scale).round();
        let stage_height = (STAGE_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;

        for (monitor_top, top_inset) in [(0, 0), (1440, 0), (1440, 40)] {
            let edge_y = monitor_top + top_inset;
            let normal_y = edge_y;
            let edge_offset = tucked_top_offset(1.0, scale, TuckStyle::Edge, None);
            let line_offset = tucked_top_offset(1.0, scale, TuckStyle::Line, None);
            let hidden_offset = tucked_top_offset(1.0, scale, TuckStyle::Hidden, None);
            let tucked_y = |offset, notch, is_outer| {
                TopTuck {
                    edge_y,
                    normal_y,
                    offset,
                    notch,
                    scale,
                    is_outer,
                }
                .y()
            };
            let sim_notch = Some(Notch::simulated(1.0));

            assert!(tucked_y(edge_offset, None, true) < edge_y);
            assert_eq!(tucked_y(edge_offset, None, false), edge_y);
            assert_eq!(tucked_y(line_offset, None, false), edge_y);
            assert_eq!(tucked_y(hidden_offset, None, false), edge_y);
            assert_eq!(tucked_y(edge_offset, sim_notch, false), edge_y);
            assert!(tucked_y(edge_offset, sim_notch, true) < edge_y);
        }

        let lower_top = 1440.0;
        let mut clipped = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
        clipped.tucked = true;
        clipped.attached_edge = Some(Edge::Top);
        clipped.top_tuck_clipped = true;

        clipped.tuck_style = TuckStyle::Edge;
        let edge_rect = island_area(
            Area::new(0.0, lower_top, stage_width, stage_height),
            &clipped,
        );
        assert!((edge_rect.top - lower_top).abs() < 1e-9);
        assert!((edge_rect.height - TUCKED_EDGE_HEIGHT * scale).abs() < 1e-9);
        assert!(!cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top - 1.0),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 1.0 * scale),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 9.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 11.0 * scale),
            &clipped
        ));

        clipped.tuck_style = TuckStyle::Line;
        clipped.tuck_lip_height = Some(7.0);
        clipped.tuck_lip_width = Some(120.0);
        let custom_rect = island_area(
            Area::new(0.0, lower_top, stage_width, stage_height),
            &clipped,
        );
        assert!((custom_rect.width - 120.0 * scale).abs() < 1e-9);
        assert!((custom_rect.height - 7.0 * scale).abs() < 1e-9);
        assert!(cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 6.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 8.0 * scale),
            &clipped
        ));

        clipped.tuck_style = TuckStyle::Hidden;
        clipped.tuck_lip_height = None;
        clipped.tuck_lip_width = None;
        assert!(!cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top - 1.0),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 2.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 2.5 * scale),
            &clipped
        ));

        clipped.tuck_style = TuckStyle::Edge;
        clipped.notch = Some(Notch::simulated(1.0));
        let notch_rect = island_area(
            Area::new(0.0, lower_top, stage_width, stage_height),
            &clipped,
        );
        assert!((notch_rect.height - 6.0 * scale).abs() < 1e-9);
        assert!(cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 5.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, lower_top, stage_width, stage_height),
            (center_x, lower_top + 7.0 * scale),
            &clipped
        ));

        let mut revealed = clipped;
        revealed.tucked = false;
        revealed.notch = None;
        let shown_rect = island_area(
            Area::new(0.0, lower_top, stage_width, stage_height),
            &revealed,
        );
        assert!((shown_rect.height - COLLAPSED_HEIGHT * scale).abs() < 1e-9);
    }
}

#[test]
fn stacked_monitors_clip_upper_bottom_tuck_without_entering_lower_screen() {
    let upper = Rect::new(0, -1080, 1920, 1080);
    let lower = Rect::new(0, 0, 1920, 1080);
    let offset_upper = Rect::new(-320, -1440, 2560, 1440);
    let offset_lower = Rect::new(0, 0, 1920, 1080);

    assert!(!is_outer(Edge::Bottom, upper, [upper, lower]));
    assert!(is_outer(Edge::Bottom, lower, [upper, lower]));
    assert!(!is_outer(
        Edge::Bottom,
        offset_upper,
        [offset_upper, offset_lower]
    ));

    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WIDTH * scale).round();
        let stage_height = (STAGE_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;

        for work in [
            Rect::new(0, -1080, 1920, 1032),
            Rect::new(0, -1080, 1920, 1080),
        ] {
            let work_bottom = work.bottom();
            let edge_offset = tucked_top_offset(1.0, scale, TuckStyle::Edge, None);
            assert!(
                bottom_stage_y(
                    work,
                    stage_height as i32,
                    bottom_tuck_depth(true, edge_offset, true)
                ) + stage_height as i32
                    > work_bottom
            );
            assert_eq!(
                bottom_stage_y(
                    work,
                    stage_height as i32,
                    bottom_tuck_depth(true, edge_offset, false)
                ) + stage_height as i32,
                work_bottom
            );
        }

        let work_bottom = -48.0;
        let window_top = work_bottom - stage_height;
        let mut clipped = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
        clipped.tucked = true;
        clipped.attached_edge = Some(Edge::Bottom);
        clipped.bottom_tuck_clipped = true;

        clipped.tuck_style = TuckStyle::Edge;
        let edge_rect = island_area(
            Area::new(0.0, window_top, stage_width, stage_height),
            &clipped,
        );
        assert!((edge_rect.top + edge_rect.height - work_bottom).abs() < 1e-9);
        assert!((edge_rect.height - TUCKED_EDGE_HEIGHT * scale).abs() < 1e-9);
        assert!(!cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom + 1.0),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 1.0 * scale),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 9.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 11.0 * scale),
            &clipped
        ));

        clipped.tuck_style = TuckStyle::Line;
        clipped.tuck_lip_height = Some(7.0);
        clipped.tuck_lip_width = Some(120.0);
        let custom_rect = island_area(
            Area::new(0.0, window_top, stage_width, stage_height),
            &clipped,
        );
        assert!((custom_rect.width - 120.0 * scale).abs() < 1e-9);
        assert!((custom_rect.height - 7.0 * scale).abs() < 1e-9);
        assert!((custom_rect.top + custom_rect.height - work_bottom).abs() < 1e-9);
        assert!(cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 6.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 8.0 * scale),
            &clipped
        ));

        clipped.tuck_style = TuckStyle::Hidden;
        clipped.tuck_lip_height = None;
        clipped.tuck_lip_width = None;
        assert!(!cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom + 1.0),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom),
            &clipped
        ));
        assert!(cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 2.0 * scale),
            &clipped
        ));
        assert!(!cursor_on_island(
            Area::new(0.0, window_top, stage_width, stage_height),
            (center_x, work_bottom - 2.5 * scale),
            &clipped
        ));

        let mut revealed = clipped;
        revealed.tucked = false;
        let shown_rect = island_area(
            Area::new(0.0, window_top, stage_width, stage_height),
            &revealed,
        );
        assert!((shown_rect.height - COLLAPSED_HEIGHT * scale).abs() < 1e-9);
        assert!((shown_rect.top + shown_rect.height - work_bottom).abs() < 1e-9);
    }
}

#[test]
fn bottom_position_center_stays_on_upper_monitor_at_high_scale() {
    let upper_work = Rect::new(0, -1080, 1920, 1020);
    for scale in [1.0, 1.5, 2.0, 2.5] {
        let stage_h = (STAGE_HEIGHT * scale).round() as i32;
        let y = bottom_stage_y(upper_work, stage_h, 0);
        let position = Position {
            x: 100,
            y,
            edge: Some(Edge::Bottom),
            along: None,
            taskbar: false,
            screen: None,
        };
        let (_, center_y) = position.center(STAGE_WIDTH, scale);
        assert!(
            (-1080.0..0.0).contains(&center_y),
            "scale={scale}, y={y}, center_y={center_y}"
        );
    }
}
