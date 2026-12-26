use super::super::fit::resolve_origin;
use super::super::hit::island_top;
use super::super::*;
use super::{rounded, stage};

#[test]
fn notch_has_flat_top_and_rounded_bottom_at_all_scales() {
    for scale in [0.75, DEFAULT_COLLAPSED_SCALE, 1.0, 1.4, 2.1] {
        for mode in [Mode::Collapsed, Mode::Expanded] {
            let (width, height) =
                mode.base_size(COLLAPSED_WIDTH, EXPANDED_WIDTH, DEFAULT_EXPANDED_HEIGHT);
            let width = width * scale;
            let height = height * scale;
            let radius = mode.corner_radius() * scale;
            let contains = |x, y| {
                rounded(
                    Area::new(80.0, 0.0, width, height),
                    radius,
                    0.0,
                    CornerShape::Round,
                )
                .contains((x, y))
            };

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
fn compact_messages_and_mail_reader_keep_the_correct_cursor_boundary() {
    for height in [MIN_EXPANDED_HEIGHT, 244.0, 438.0, 450.0] {
        for scale in [0.75, 1.0, 1.4] {
            let (width, panel_height) =
                Mode::Expanded.base_size(COLLAPSED_WIDTH, EXPANDED_WIDTH, height);
            let contains = |y| {
                rounded(
                    Area::new(0.0, 0.0, width * scale, panel_height * scale),
                    EXPANDED_RADIUS * scale,
                    0.0,
                    CornerShape::Round,
                )
                .contains((width * scale / 2.0, y))
            };
            assert!(contains(panel_height * scale));
            assert!(!contains(panel_height * scale + 1.0));
            assert_eq!(
                Mode::Collapsed
                    .base_size(COLLAPSED_WIDTH, EXPANDED_WIDTH, height)
                    .1,
                COLLAPSED_HEIGHT
            );
        }
        let mut positioned = stage(Mode::Expanded, 1.0, height);
        positioned.position = Some(Position::at(420, 180));
        assert_eq!(
            resolve_origin(&positioned, positioned.placed_position(), 100, 12, -48),
            (420, 180)
        );
        positioned.tucked = true;
        assert_eq!(
            resolve_origin(&positioned, positioned.placed_position(), 100, 12, -48),
            (420, -48)
        );
    }
}

#[test]
fn detached_island_rounds_top_corners() {
    for mode in [Mode::Collapsed, Mode::Expanded] {
        let mut detached = stage(mode, 1.0, DEFAULT_EXPANDED_HEIGHT);
        assert_eq!(detached.top_corner_radius(), 0.0);
        detached.attached_edge = None;
        assert_eq!(
            detached.top_corner_radius(),
            detached.bottom_corner_radius()
        );
        let (width, height) =
            mode.base_size(COLLAPSED_WIDTH, EXPANDED_WIDTH, DEFAULT_EXPANDED_HEIGHT);
        let contains = |x, y| {
            rounded(
                Area::new(80.0, 0.0, width, height),
                mode.corner_radius(),
                detached.top_corner_radius(),
                CornerShape::Round,
            )
            .contains((x, y))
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
        let width = COLLAPSED_WIDTH * scale;
        let contains = |x, y| {
            rounded(
                Area::new(80.0, 0.0, width, COLLAPSED_HEIGHT * scale),
                COLLAPSED_RADIUS * scale,
                0.0,
                CornerShape::Round,
            )
            .contains((x, y))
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
fn corner_radius_setting_scales_every_hit_test_radius() {
    let mut expanded = stage(Mode::Expanded, 1.0, DEFAULT_EXPANDED_HEIGHT);
    let mut collapsed = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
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
    let contains =
        |shape| rounded(Area::new(0.0, 0.0, 100.0, 60.0), r, 0.0, shape).contains((x, y));
    assert!(!contains(CornerShape::Round));
    assert!(contains(CornerShape::Squircle));
    for shape in [CornerShape::Round, CornerShape::Squircle] {
        assert!(!rounded(Area::new(0.0, 0.0, 100.0, 60.0), r, 0.0, shape).contains((0.5, 59.5)));
        assert!(rounded(Area::new(0.0, 0.0, 100.0, 60.0), r, 0.0, shape).contains((50.0, 59.5)));
    }
    assert_eq!(
        CornerShape::from_name("squircle"),
        Some(CornerShape::Squircle)
    );
    assert_eq!(CornerShape::from_name("round"), Some(CornerShape::Round));
    assert_eq!(CornerShape::from_name("bevel"), None);
}

#[test]
fn banner_rect_takes_its_own_area_only() {
    let banner = Area::new(250.0, 42.0, 320.0, 72.0);
    assert!(banner.contains((250.0, 42.0)));
    assert!(banner.contains((410.0, 80.0)));
    assert!(banner.contains((570.0, 114.0)));
    assert!(!banner.contains((249.0, 80.0)));
    assert!(!banner.contains((410.0, 115.0)));

    let overflow = Area::new(300.0, 40.0, 140.0, 90.0);
    let taken = |banner, overflow| {
        Popups {
            banner,
            overflow,
            side_bubble: None,
        }
        .hit_area()
    };
    assert_eq!(taken(Some(banner), None), Some(banner));
    assert_eq!(
        taken(
            Some(Area {
                width: 0.0,
                ..banner
            }),
            None
        ),
        None
    );
    assert_eq!(
        taken(
            Some(Area {
                left: f64::NAN,
                ..banner
            }),
            None
        ),
        None
    );
    assert_eq!(taken(None, None), None);
    assert_eq!(taken(None, Some(overflow)), Some(overflow));
    assert_eq!(taken(Some(banner), Some(overflow)), Some(overflow));
    assert_eq!(
        taken(
            Some(banner),
            Some(Area {
                height: 0.0,
                ..overflow
            })
        ),
        Some(banner)
    );
}

#[test]
fn popup_width_narrows_the_expanded_hit_area() {
    let (full, _) = Mode::Expanded.base_size(COLLAPSED_WIDTH, EXPANDED_WIDTH, 120.0);
    let (popup, height) = Mode::Expanded.base_size(COLLAPSED_WIDTH, 400.0, 120.0);
    assert_eq!((full, popup, height), (EXPANDED_WIDTH, 400.0, 120.0));
    let left = (STAGE_WIDTH - popup) / 2.0;
    let contains = |x: f64, width: f64| {
        rounded(
            Area::new((STAGE_WIDTH - width) / 2.0, 0.0, width, height),
            EXPANDED_RADIUS,
            0.0,
            CornerShape::Round,
        )
        .contains((x, 40.0))
    };
    assert!(contains(left + 1.0, popup));
    assert!(!contains(left - 1.0, popup));
    assert!(contains(left - 1.0, full));
}

#[test]
fn a_bottom_docked_island_sits_at_the_bottom_of_its_stage() {
    let mut docked = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    docked.attached_edge = Some(Edge::Bottom);
    let (width, height) = (COLLAPSED_WIDTH, COLLAPSED_HEIGHT);
    let left = (STAGE_WIDTH - width) / 2.0;
    let rect = island_area(Area::new(100.0, 500.0, STAGE_WIDTH, 460.0), &docked);
    assert_eq!(rect.top, 500.0 + 460.0 - height);
    assert_eq!(island_top(None, 460.0, height), 0.0);

    let on =
        |x: f64, y: f64| cursor_on_island(Area::new(0.0, 0.0, STAGE_WIDTH, 460.0), (x, y), &docked);
    assert!(on(left + width / 2.0, 459.0));
    assert!(on(left + 0.5, 459.5));
    assert!(on(left + width - 0.5, 459.5));
    assert!(!on(left + 0.5, 460.0 - height + 0.5));
    assert!(on(left + width / 2.0, 460.0 - height + 0.5));
    assert!(!on(left + width / 2.0, 10.0));
}

#[test]
fn a_hidden_side_handle_only_catches_the_edge_strip() {
    for scale in [1.0, 1.5, 2.0] {
        let stage_width = (STAGE_WIDTH * scale).round();
        let stage_height = (STAGE_HEIGHT * scale).round();
        let handle_height = SIDE_HANDLE_HEIGHT * scale;
        let middle = handle_height / 2.0;
        for edge in [Edge::Left, Edge::Right] {
            let mut side = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
            side.attached_edge = Some(edge);
            side.tucked = true;
            let x_at = |depth: f64| {
                if edge == Edge::Left {
                    depth
                } else {
                    stage_width - depth
                }
            };
            let on = |state: Stage, depth: f64, y: f64| {
                cursor_on_island(
                    Area::new(0.0, 0.0, stage_width, stage_height),
                    (x_at(depth), y),
                    &state,
                )
            };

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
    let mut grown = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    grown.collapsed_width = 480.0;
    grown.collapsed_height = 96.0;
    let center_x = STAGE_WIDTH / 2.0;
    let on = |state: Stage, x: f64, y: f64| {
        cursor_on_island(Area::new(0.0, 0.0, STAGE_WIDTH, 460.0), (x, y), &state)
    };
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
    tucked.tucked = true;
    assert_eq!(tucked.base_size().1, COLLAPSED_HEIGHT);
    let mut expanded = grown;
    expanded.mode = Mode::Expanded;
    assert_eq!(expanded.base_size().1, DEFAULT_EXPANDED_HEIGHT);
}

#[test]
fn preview_mode_uses_preview_dimensions_radius_and_hit_tests_cleanly() {
    assert!(Mode::from_name("preview") == Some(Mode::Preview));
    let preview = Stage {
        mode: Mode::Preview,
        preview_width: 420.0,
        preview_height: 86.0,
        collapsed_scale: 1.0,
        attached_edge: Some(Edge::Top),
        ..Stage::default()
    };
    assert_eq!(preview.base_size(), (420.0, 86.0));
    assert_eq!(preview.active_scale(), 1.0);
    assert!(cursor_on_island(
        Area::new(0.0, 0.0, STAGE_WIDTH, STAGE_HEIGHT),
        (STAGE_WIDTH / 2.0, 70.0),
        &preview
    ));
    assert!(!cursor_on_island(
        Area::new(0.0, 0.0, STAGE_WIDTH, STAGE_HEIGHT),
        (STAGE_WIDTH / 2.0, 100.0),
        &preview
    ));
    let rect = island_area(Area::new(0.0, 0.0, STAGE_WIDTH, STAGE_HEIGHT), &preview);
    assert!(!preview.is_expanded());
    assert_eq!((rect.width, rect.height), (420.0, 86.0));
    let bottom_preview = Stage {
        attached_edge: Some(Edge::Bottom),
        ..preview
    };
    assert!(cursor_on_island(
        Area::new(0.0, 0.0, STAGE_WIDTH, STAGE_HEIGHT),
        (STAGE_WIDTH / 2.0, STAGE_HEIGHT - 60.0),
        &bottom_preview
    ));
}

#[test]
fn point_in_notch_handles_rounding_inverted_top_radius_bounds_without_panicking() {
    let _ = rounded(
        Area::new(137.0, 0.0, 0.1, 20.0),
        4.0,
        10.0,
        CornerShape::Squircle,
    )
    .contains((137.02, 0.01));
    let _ = rounded(
        Area::new(137.0, 0.0, 0.1, 20.0),
        4.0,
        10.0,
        CornerShape::Round,
    )
    .contains((137.08, 0.01));
}
