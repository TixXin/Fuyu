use std::time::Duration;

use super::super::*;

fn with_popup(stage: Stage, open: bool) -> Stage {
    let banner = open.then_some(Area::new(250.0, 42.0, 320.0, 72.0));
    Stage {
        popups: Popups {
            banner,
            ..Popups::default()
        },
        ..stage
    }
}

#[test]
fn a_wide_plugin_page_fits_the_island_window_at_any_scale() {
    assert_eq!(max_expanded_width(1.0, STAGE_WIDTH), 792.0);
    assert_eq!(max_expanded_width(0.91, STAGE_WIDTH), 872.0);
    assert_eq!(max_expanded_width(1.4, STAGE_WIDTH), 560.0);
    for scale in [0.91, 1.0, 1.15, 1.4] {
        let side_room = (STAGE_WIDTH - max_expanded_width(scale, STAGE_WIDTH) * scale) / 2.0;
        assert!(side_room >= 12.0 * scale, "scale {scale}: {side_room}");
    }
}

#[test]
fn the_collapsed_bar_widens_up_to_the_monitor_and_its_stage_still_fits() {
    assert_eq!(max_collapsed_width(1.0, STAGE_WIDTH), 792.0);
    assert_eq!(max_collapsed_width(1.4, STAGE_WIDTH), 558.0);
    assert_eq!(max_collapsed_width(0.89, 1920.0), 2128.0);
    assert_eq!(max_collapsed_width(1.0, 2560.0), 2532.0);
    for (scale, room) in [
        (0.75, 1280.0),
        (0.89, 1920.0),
        (1.0, 1366.0),
        (1.25, 2560.0),
        (1.4, 3840.0),
        (1.4, 820.0),
    ] {
        let widest = max_collapsed_width(scale, room);
        assert!(
            widest >= MAX_ADJUSTED_COLLAPSED_WIDTH,
            "scale {scale}, room {room}: {widest}"
        );
        let bar = Stage {
            mode: Mode::Collapsed,
            collapsed_scale: scale,
            collapsed_width: widest,
            ..Stage::default()
        };
        let stage = stage_width_for(&bar);
        assert!(
            stage <= room.max(STAGE_WIDTH),
            "scale {scale}, room {room}: stage {stage}"
        );
    }
}

#[test]
fn the_collapsed_height_stays_between_the_bar_and_its_ceiling() {
    assert_eq!(grown_collapsed_height(10.0), MIN_COLLAPSED_HEIGHT);
    assert_eq!(grown_collapsed_height(30.0), 30.0);
    assert_eq!(grown_collapsed_height(96.0), 96.0);
    assert_eq!(grown_collapsed_height(1000.0), MAX_GROWN_COLLAPSED_HEIGHT);
    assert_eq!(grown_collapsed_height(f64::NAN), COLLAPSED_HEIGHT);
}

#[test]
fn the_stage_keeps_one_width_across_pages_of_different_widths() {
    let page = |expanded_width: f64, widest_width: f64| Stage {
        mode: Mode::Expanded,
        expanded_width,
        widest_width,
        expanded_scale: 1.0,
        ..Stage::default()
    };
    assert_ne!(
        stage_width_for(&page(820.0, 0.0)),
        stage_width_for(&page(800.0, 0.0)),
        "without the widest page the stage follows each page"
    );
    assert_eq!(
        stage_width_for(&page(820.0, 820.0)),
        stage_width_for(&page(800.0, 820.0)),
        "leaving the widest page keeps the window width"
    );
    assert_eq!(
        stage_width_for(&page(400.0, 820.0)),
        stage_width_for(&page(820.0, 820.0)),
        "a narrow popup keeps it too"
    );
    let collapsed = Stage {
        mode: Mode::Collapsed,
        ..page(800.0, 820.0)
    };
    assert_eq!(
        stage_width_for(&collapsed),
        stage_width_for(&page(820.0, 820.0)),
        "and so does closing the panel"
    );
}

#[test]
fn resize_reach_grows_the_stage_until_it_is_cleared() {
    let mut panel = Stage {
        mode: Mode::Expanded,
        expanded_width: 480.0,
        expanded_height: 240.0,
        expanded_scale: 1.0,
        ..Stage::default()
    };
    let normal = (stage_width_for(&panel), stage_height_for(&panel));
    panel.resize_reach = (1040.0, 560.0);
    assert!(
        stage_width_for(&panel) >= 1040.0,
        "the widest preset fits in the stage"
    );
    assert!(
        stage_height_for(&panel) >= 560.0,
        "the tallest preset fits in the stage"
    );
    assert!(placement_inputs_changed(
        &Stage {
            resize_reach: (0.0, 0.0),
            ..panel
        },
        &panel
    ));
    panel.resize_reach = (0.0, 0.0);
    assert_eq!(
        (stage_width_for(&panel), stage_height_for(&panel)),
        normal,
        "clearing the reach gives the stage back its own size"
    );
}

#[test]
fn collapsed_stage_height_shrinks_safely_and_expands_for_popups() {
    let collapsed = Stage {
        mode: Mode::Collapsed,
        expanded_height: 680.0,
        expanded_scale: 1.0,
        collapsed_height: COLLAPSED_HEIGHT,
        collapsed_scale: 1.0,
        ..Stage::default()
    };
    assert_eq!(
        stage_height_for(&with_popup(collapsed, false)),
        STAGE_HEIGHT
    );

    let tucked = Stage {
        tucked: true,
        ..collapsed
    };
    assert_eq!(stage_height_for(&with_popup(tucked, false)), 120.0);
    assert_eq!(stage_height_for(&with_popup(tucked, true)), STAGE_HEIGHT);

    let tucked_grown = Stage {
        collapsed_height: 120.0,
        ..tucked
    };
    assert_eq!(stage_height_for(&with_popup(tucked_grown, false)), 168.0);

    let expanded = Stage {
        mode: Mode::Expanded,
        ..collapsed
    };
    assert_eq!(stage_height_for(&with_popup(expanded, false)), 704.0);

    let bottom = Stage {
        attached_edge: Some(Edge::Bottom),
        ..tucked
    };
    assert_eq!(stage_height_for(&with_popup(bottom, false)), STAGE_HEIGHT);

    let dragging = Stage {
        dragging: true,
        ..tucked
    };
    assert_eq!(stage_height_for(&with_popup(dragging, false)), STAGE_HEIGHT);
}

#[test]
fn stage_shrink_delay_scales_with_motion_speed_and_clamps_out_of_range_values() {
    assert_eq!(stage_shrink_delay(1.0), Duration::from_millis(600));
    assert_eq!(stage_shrink_delay(0.5), Duration::from_millis(1200));
    assert_eq!(stage_shrink_delay(2.0), Duration::from_millis(300));
    assert_eq!(stage_shrink_delay(0.75), Duration::from_millis(800));
    assert_eq!(stage_shrink_delay(0.1), Duration::from_millis(1200));
    assert_eq!(stage_shrink_delay(4.0), Duration::from_millis(300));
    assert_eq!(stage_shrink_delay(f64::NAN), Duration::from_millis(600));
    assert_eq!(
        stage_shrink_delay(f64::INFINITY),
        Duration::from_millis(600)
    );
    assert_eq!(Stage::default().shrink_delay(), Duration::from_millis(600));
}
