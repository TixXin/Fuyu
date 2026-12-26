use super::super::screens::settled;
use super::super::*;
use super::stage;

#[test]
fn ordinary_open_and_close_skip_stage_geometry_until_stage_inputs_change() {
    assert_eq!(DEFAULT_EXPANDED_HEIGHT, 320.0);

    let collapsed = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    assert!(should_place(&collapsed, &collapsed, false));
    assert!(!should_place(&collapsed, &collapsed, true));

    let mut expanded = collapsed;
    expanded.mode = Mode::Expanded;
    expanded.collapsed_width = 312.0;
    expanded.expanded_width = 780.0;
    expanded.dimmed = true;
    expanded.corner_radius = 24.0;
    expanded.corner_shape = CornerShape::Round;
    expanded.expanded_height = 130.0;
    assert!(!placement_inputs_changed(&collapsed, &expanded));
    assert!(!should_place(&collapsed, &expanded, true));

    let mut wider = expanded;
    wider.expanded_width = 800.0;
    assert!(placement_inputs_changed(&collapsed, &wider));

    let mut taller = expanded;
    taller.expanded_height = 490.0;
    assert!(placement_inputs_changed(&collapsed, &taller));
    assert!(placement_inputs_changed(
        &stage(Mode::Collapsed, 1.0, 490.0),
        &taller,
    ));

    let mut tucked = collapsed;
    tucked.tucked = true;
    assert!(placement_inputs_changed(&collapsed, &tucked));

    let mut margined = collapsed;
    margined.margin_y = 12.0;
    assert!(placement_inputs_changed(&collapsed, &margined));

    let mut side_collapsed = collapsed;
    side_collapsed.attached_edge = Some(Edge::Left);
    side_collapsed.position = Some(Position {
        x: 0,
        y: 420,
        edge: Some(Edge::Left),
        along: Some(0.5),
        taskbar: false,
        screen: None,
    });
    let mut side_expanded = side_collapsed;
    side_expanded.mode = Mode::Expanded;
    assert!(placement_inputs_changed(&side_collapsed, &side_expanded));
}

#[test]
fn custom_position_restores_only_before_initial_hydration_or_reset() {
    let initial = Stage::default();
    assert!(initial.should_restore_position());

    let after_reset = Stage {
        position: None,
        position_restored: true,
        ..initial
    };
    assert!(!after_reset.should_restore_position());

    let already_docked = Stage {
        position: Some(Position {
            x: 1000,
            y: 300,
            edge: Some(Edge::Right),
            along: Some(0.5),
            taskbar: false,
            screen: None,
        }),
        position_restored: false,
        ..initial
    };
    assert!(!already_docked.should_restore_position());

    let on_a_sleeping_display = Some(Position::at(4200, 60));
    assert_eq!(
        initial.restored_position(on_a_sleeping_display),
        on_a_sleeping_display
    );
    assert_eq!(after_reset.restored_position(on_a_sleeping_display), None);
    assert_eq!(
        already_docked.restored_position(on_a_sleeping_display),
        already_docked.position
    );
}

#[test]
fn an_island_whose_display_is_gone_fits_the_notch_on_the_home_screen() {
    const HOME: Screen = Screen::new(
        1,
        Rect::new(0, 0, 1920, 1080),
        Rect::new(0, 0, 1920, 1040),
        1.0,
    );
    const AWAY: Screen = Screen::new(
        2,
        Rect::new(1920, 0, 2880, 1080),
        Rect::new(1920, 0, 2880, 1040),
        1.0,
    );

    let dragged = Stage {
        fit_notch: true,
        under_menu_bar: false,
        margin_y: 0.0,
        position: Some(Position::at(2400, 40)),
        attached_edge: None,
        ..Stage::default()
    };
    let beside = Stage {
        position: Some(Position {
            x: 4000,
            y: 300,
            edge: Some(Edge::Right),
            along: Some(0.5),
            taskbar: false,
            screen: None,
        }),
        attached_edge: Some(Edge::Right),
        ..dragged
    };
    for state in [dragged, beside] {
        let gone = settled(&state, &[HOME], STAGE_WIDTH);
        assert!(wants_notch(&gone));
        assert_eq!(
            (gone.placed_position(), gone.position),
            (None, state.position)
        );
        let still_there = settled(&state, &[HOME, AWAY], STAGE_WIDTH);
        assert!(!wants_notch(&still_there));
        assert_eq!(still_there.attached_edge, state.attached_edge);
    }
}
