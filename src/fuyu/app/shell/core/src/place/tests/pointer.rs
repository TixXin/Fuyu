use super::super::*;
use super::stage;

#[test]
fn passthrough_polling_slows_down_when_hidden_or_far_from_stage() {
    assert_eq!(pointer_tick(false, true), HIDDEN_TICK);
    assert_eq!(pointer_tick(false, false), HIDDEN_TICK);
    assert_eq!(pointer_tick(true, true), NEAR_TICK);
    assert_eq!(pointer_tick(true, false), IDLE_TICK);

    assert!(cursor_near_stage(
        Area::new(100.0, 0.0, STAGE_WIDTH, 460.0),
        (100.0, 0.0),
        &Stage::default()
    ));
    assert!(cursor_near_stage(
        Area::new(100.0, 0.0, STAGE_WIDTH, 460.0),
        (-20.0, 580.0),
        &Stage::default()
    ));
    assert!(!cursor_near_stage(
        Area::new(100.0, 0.0, STAGE_WIDTH, 460.0),
        (-21.0, 580.0),
        &Stage::default()
    ));
    assert!(!cursor_near_stage(
        Area::new(100.0, 0.0, STAGE_WIDTH, 460.0),
        (100.0, 581.0),
        &Stage::default()
    ));

    assert_eq!(gaze_point((121.4, 38.9), true), (120.0, 40.0));
    assert_eq!(gaze_point((121.9, 39.8), true), (120.0, 40.0));
    assert_eq!(gaze_point((950.0, 520.0), false), (960.0, 528.0));
    assert_eq!(gaze_point((965.0, 534.0), false), (960.0, 528.0));
}

#[test]
fn dimmed_passthrough_ignores_island_clicks_only_while_collapsed_and_untucked() {
    let mut current = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    assert!(!current.dimmed_passthrough());
    assert!(!should_ignore_cursor(&current, true, false));
    assert!(should_ignore_cursor(&current, false, false));

    current.dimmed = true;
    assert!(current.dimmed_passthrough());
    assert!(should_ignore_cursor(&current, true, false));
    assert!(should_ignore_cursor(&current, false, false));
    assert!(!should_ignore_cursor(&current, false, true));

    let mut expanded = current;
    expanded.mode = Mode::Expanded;
    assert!(!expanded.dimmed_passthrough());
    assert!(!should_ignore_cursor(&expanded, true, false));

    let mut tucked = current;
    tucked.tucked = true;
    assert!(!tucked.dimmed_passthrough());
    assert!(!should_ignore_cursor(&tucked, true, false));

    let mut dragging = current;
    dragging.dragging = true;
    assert!(!dragging.dimmed_passthrough());
    assert!(!should_ignore_cursor(&dragging, true, false));
}

#[test]
fn game_passthrough_lets_clicks_through_only_the_tucked_strip() {
    let mut strip = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    strip.tucked = true;
    assert!(!should_ignore_cursor(&strip, true, false));
    assert!(hover_inside(&strip, true));

    strip.game_passthrough = true;
    assert!(strip.game_strip_passthrough());
    assert!(should_ignore_cursor(&strip, true, false));
    assert!(should_ignore_cursor(&strip, true, true));
    assert!(!hover_inside(&strip, true));

    let mut untucked = strip;
    untucked.tucked = false;
    assert!(!untucked.game_strip_passthrough());
    assert!(!should_ignore_cursor(&untucked, true, false));
    assert!(hover_inside(&untucked, true));

    let mut expanded = strip;
    expanded.mode = Mode::Expanded;
    assert!(!expanded.game_strip_passthrough());
    assert!(!should_ignore_cursor(&expanded, true, false));
    assert!(hover_inside(&expanded, true));

    let mut dragging = strip;
    dragging.dragging = true;
    assert!(!dragging.game_strip_passthrough());
    assert!(!should_ignore_cursor(&dragging, true, false));

    let mut left_game = strip;
    left_game.game_passthrough = false;
    assert!(!should_ignore_cursor(&left_game, true, false));
    assert!(hover_inside(&left_game, true));
    assert!(should_ignore_cursor(&left_game, false, false));
}

#[test]
fn cursor_near_island_and_dim_wake_tracker_handle_approach_and_parked_cursor() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let stage_width = (STAGE_WIDTH * scale).round();
        let stage_height = (STAGE_HEIGHT * scale).round();
        let center_x = stage_width / 2.0;
        let collapsed = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
        let bottom_y = COLLAPSED_HEIGHT * scale;

        assert!(cursor_near_island(
            Area::new(0.0, 0.0, stage_width, stage_height),
            (center_x, bottom_y + (DIM_WAKE_MARGIN - 1.0) * scale),
            &collapsed
        ));
        assert!(!cursor_near_island(
            Area::new(0.0, 0.0, stage_width, stage_height),
            (center_x, bottom_y + (DIM_WAKE_MARGIN + 2.0) * scale),
            &collapsed
        ));
    }

    let mut tracker = DimWake::default();
    assert!(!tracker.poll(false, false, Some((10.0, 200.0))));
    assert!(!tracker.poll(true, false, Some((10.0, 200.0))));
    assert!(tracker.poll(true, true, Some((400.0, 50.0))));

    let mut parked = DimWake::default();
    assert!(!parked.poll(false, true, Some((410.0, 18.0))));
    assert!(!parked.poll(true, true, Some((410.0, 18.0))));
    assert!(!parked.poll(true, true, Some((411.0, 18.5))));
    assert!(parked.poll(true, true, Some((413.0, 18.0))));

    let mut reenter = DimWake::default();
    assert!(!reenter.poll(false, true, Some((410.0, 18.0))));
    assert!(!reenter.poll(true, true, Some((410.0, 18.0))));
    assert!(!reenter.poll(true, false, Some((410.0, 120.0))));
    assert!(reenter.poll(true, true, Some((410.0, 18.0))));
}
