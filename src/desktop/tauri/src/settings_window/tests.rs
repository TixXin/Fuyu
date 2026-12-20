use super::bounds::{
    clamp_position, frame_insets, logical_size_from_physical, match_screen,
    normalize_window_position, normalize_work_area, outer_rect_for_inner, parse,
    plan_initial_placement, plan_win32_resize_target, title_bar_on_screen, win32_settled_rect,
    LayoutSizes, SavedBounds, ScreenMetrics, BOUNDS_VERSION, MAX_LAYOUT_SIZES,
};
use super::resolve_size;
use super::sizing::{
    clamp_saved, fit, is_legacy_default, wanted_for, SettingsLayout, Size, CLASSIC_WANTED,
    ISLAND_WANTED,
};

const MIN: Size = Size {
    width: 680.0,
    height: 420.0,
};

fn size(width: f64, height: f64) -> Size {
    Size { width, height }
}

#[test]
fn picks_comfortable_default_sizes_for_island_and_classic_layouts() {
    assert_eq!(SettingsLayout::default(), SettingsLayout::classic());
    assert_eq!(
        wanted_for(&SettingsLayout::island(), None),
        size(1120.0, 760.0)
    );
    assert_eq!(
        wanted_for(&SettingsLayout::classic(), None),
        size(980.0, 720.0)
    );
    let custom = SettingsLayout::parse("@ann/lab:compact").unwrap();
    assert_eq!(wanted_for(&custom, None), CLASSIC_WANTED);
    assert_eq!(
        wanted_for(&custom, Some(size(1040.0, 700.0))),
        size(1040.0, 700.0)
    );
    assert_eq!(wanted_for(&custom, Some(size(-10.0, 700.0))), CLASSIC_WANTED);
}

#[test]
fn validates_layout_ids_and_rejects_unsafe_values() {
    assert!(SettingsLayout::parse("classic").is_some());
    assert!(SettingsLayout::parse("island").is_some());
    assert!(SettingsLayout::parse("@ann/command-layout:grid_1.0").is_some());
    assert_eq!(SettingsLayout::parse(""), None);
    assert_eq!(SettingsLayout::parse("Classic"), None);
    assert_eq!(SettingsLayout::parse("../escape"), None);
    assert_eq!(SettingsLayout::parse("foo..bar"), None);
    assert_eq!(SettingsLayout::parse("has space"), None);
    assert_eq!(SettingsLayout::parse(&"a".repeat(65)), None);
}

#[test]
fn fits_default_size_inside_screen_margins_and_above_minimum() {
    assert_eq!(fit(ISLAND_WANTED, MIN, size(1920.0, 1040.0)), ISLAND_WANTED);
    assert_eq!(fit(CLASSIC_WANTED, MIN, size(1536.0, 824.0)), CLASSIC_WANTED);
    assert_eq!(
        fit(ISLAND_WANTED, MIN, size(1536.0, 824.0)),
        size(1120.0, 728.0)
    );
    assert_eq!(fit(ISLAND_WANTED, MIN, size(853.0, 680.0)), size(757.0, 584.0));
    assert_eq!(fit(ISLAND_WANTED, MIN, size(600.0, 400.0)), MIN);
}

#[test]
fn saved_user_sizes_preserve_full_work_area_without_margin_shrink() {
    let full_height = size(1480.0, 900.0);
    assert_eq!(
        clamp_saved(full_height, MIN, size(1536.0, 900.0)),
        full_height
    );
    assert_eq!(
        clamp_saved(size(2400.0, 1400.0), MIN, size(1920.0, 1040.0)),
        size(1920.0, 1040.0)
    );
    assert_eq!(clamp_saved(size(400.0, 300.0), MIN, size(1920.0, 1040.0)), MIN);
}

#[test]
fn a_saved_place_on_a_screen_is_reused() {
    let screens = [(0, 0, 1920, 1040), (1920, 0, 2560, 1400)];
    assert!(title_bar_on_screen(100, 80, &screens));
    assert!(title_bar_on_screen(2400, 200, &screens));
}

#[test]
fn a_saved_place_off_every_screen_is_dropped() {
    let screens = [(0, 0, 1920, 1040)];
    assert!(!title_bar_on_screen(2400, 200, &screens));
    assert!(!title_bar_on_screen(1850, 200, &screens));
    assert!(!title_bar_on_screen(100, 1030, &screens));
    assert!(!title_bar_on_screen(-32000, -32000, &screens));
}

#[test]
fn clamps_position_inside_target_work_area() {
    let area = (0, 0, 1920, 1040);
    assert_eq!(clamp_position(200, 100, 1120, 760, area), (200, 100));
    assert_eq!(clamp_position(1400, 600, 1120, 760, area), (800, 280));
    assert_eq!(clamp_position(-80, -40, 1120, 760, area), (0, 0));
    assert_eq!(clamp_position(300, 300, 2000, 1200, area), (0, 0));
}

#[test]
fn legacy_default_files_do_not_lock_in_oversized_dimensions() {
    assert!(is_legacy_default(size(1255.0, 1193.0)));
    assert!(is_legacy_default(size(1080.0, 860.0)));
    let legacy_island =
        parse(r#"{"x":226,"y":440,"width":1255.0,"height":1193.0,"layout":"island"}"#).unwrap();
    assert_eq!(legacy_island.layout, Some(SettingsLayout::island()));
    assert_eq!(legacy_island.size_for(&SettingsLayout::island()), None);

    let legacy_classic =
        parse(r#"{"x":100,"y":80,"width":1080.0,"height":860.0,"layout":"classic"}"#).unwrap();
    assert_eq!(legacy_classic.layout, Some(SettingsLayout::classic()));
    assert_eq!(legacy_classic.size_for(&SettingsLayout::classic()), None);
}

#[test]
fn legacy_custom_user_size_migrates_into_per_layout_sizes() {
    let custom =
        parse(r#"{"x":100,"y":80,"width":1420.0,"height":880.0,"layout":"classic"}"#).unwrap();
    assert_eq!(
        custom.size_for(&SettingsLayout::classic()),
        Some(size(1420.0, 880.0))
    );
    assert_eq!(custom.size_for(&SettingsLayout::island()), None);

    let without_layout =
        parse(r#"{"x":100,"y":80,"width":1320.0,"height":840.0}"#).unwrap();
    assert_eq!(
        without_layout.size_for(&SettingsLayout::classic()),
        Some(size(1320.0, 840.0))
    );
    assert_eq!(without_layout.size_for(&SettingsLayout::island()), None);
}

#[test]
fn v2_bounds_keep_maximized_flag_and_independent_layout_sizes() {
    let raw = r#"{"version":2,"x":120,"y":90,"width":1380.0,"height":820.0,"maximized":true,"layout":"@ann/lab:compact","sizes":{"island":{"width":1380.0,"height":820.0},"classic":{"width":920.0,"height":700.0},"@ann/lab:compact":{"width":1050.0,"height":740.0}}}"#;
    let parsed = parse(raw).unwrap();
    let custom = SettingsLayout::parse("@ann/lab:compact").unwrap();
    assert!(parsed.maximized);
    assert_eq!(parsed.layout, Some(custom.clone()));
    assert_eq!(
        parsed.size_for(&SettingsLayout::island()),
        Some(size(1380.0, 820.0))
    );
    assert_eq!(
        parsed.size_for(&SettingsLayout::classic()),
        Some(size(920.0, 700.0))
    );
    assert_eq!(parsed.size_for(&custom), Some(size(1050.0, 740.0)));
}

#[test]
fn invalid_bounds_values_are_rejected_or_sanitized() {
    assert_eq!(
        parse(r#"{"x":0,"y":0,"width":0.0,"height":700.0}"#),
        None
    );
    assert_eq!(
        parse(r#"{"x":0,"y":0,"width":-100.0,"height":700.0}"#),
        None
    );
    let partial = parse(
        r#"{"version":2,"x":10,"y":20,"width":1100.0,"height":760.0,"layout":"../bad","sizes":{"island":{"width":-5.0,"height":760.0},"classic":{"width":960.0,"height":710.0},"../bad":{"width":800.0,"height":600.0}}}"#,
    )
    .unwrap();
    assert_eq!(partial.layout, None);
    assert_eq!(partial.size_for(&SettingsLayout::island()), None);
    assert_eq!(
        partial.size_for(&SettingsLayout::classic()),
        Some(size(960.0, 710.0))
    );
    assert_eq!(partial.sizes.len(), 1);
}

#[test]
fn layout_sizes_caps_entries_while_keeping_builtin_layouts() {
    let mut sizes = LayoutSizes::default();
    sizes.set(&SettingsLayout::classic(), size(980.0, 720.0));
    sizes.set(&SettingsLayout::island(), size(1120.0, 760.0));
    for index in 0..24 {
        let id = SettingsLayout::parse(&format!("@ann/plug:layout-{index}")).unwrap();
        sizes.set(&id, size(900.0 + f64::from(index), 700.0));
    }
    assert_eq!(sizes.len(), MAX_LAYOUT_SIZES);
    assert_eq!(sizes.get(&SettingsLayout::classic()), Some(size(980.0, 720.0)));
    assert_eq!(sizes.get(&SettingsLayout::island()), Some(size(1120.0, 760.0)));
}

#[test]
fn resolve_size_prefers_saved_size_and_falls_back_to_fitted_default() {
    let screen = Some(size(1920.0, 1040.0));
    let custom = SettingsLayout::parse("@ann/lab:compact").unwrap();
    assert_eq!(
        resolve_size(
            Some(size(1600.0, 960.0)),
            &SettingsLayout::island(),
            None,
            MIN,
            screen
        ),
        size(1600.0, 960.0)
    );
    assert_eq!(
        resolve_size(None, &SettingsLayout::island(), None, MIN, screen),
        ISLAND_WANTED
    );
    assert_eq!(
        resolve_size(None, &SettingsLayout::classic(), None, MIN, screen),
        CLASSIC_WANTED
    );
    assert_eq!(
        resolve_size(
            None,
            &custom,
            Some(size(1040.0, 700.0)),
            MIN,
            screen
        ),
        size(1040.0, 700.0)
    );
}

#[test]
fn layout_sizes_round_trip_without_empty_fields() {
    let bounds = SavedBounds {
        version: 2,
        x: 50,
        y: 60,
        width: 1120.0,
        height: 760.0,
        maximized: false,
        layout: Some(SettingsLayout::island()),
        sizes: LayoutSizes::default(),
    };
    let json = serde_json::to_string(&bounds).unwrap();
    assert!(!json.contains("\"sizes\""));
    assert_eq!(parse(&json), Some(bounds));
}

#[test]
fn macos_mixed_scale_places_settings_in_target_screen_points_without_shrinking_or_doubling() {
    let side_1x = ScreenMetrics {
        work_area: (-2560, 248, 2560, 1410),
        scale: 1.0,
    };
    let placed_1x = plan_initial_placement(None, CLASSIC_WANTED, side_1x, true);
    assert_eq!(placed_1x.logical_width, 980.0);
    assert_eq!(placed_1x.logical_height, 720.0);
    assert_eq!(placed_1x.logical_x, -1770.0);
    assert_eq!(placed_1x.logical_y, 593.0);

    let min_reopen_1x = plan_initial_placement(Some((-1770, 593)), MIN, side_1x, true);
    assert_eq!(min_reopen_1x.logical_width, 680.0);
    assert_eq!(min_reopen_1x.logical_height, 420.0);
    assert_eq!(min_reopen_1x.logical_x, -1770.0);
    assert_eq!(min_reopen_1x.logical_y, 593.0);

    let side_2x = ScreenMetrics {
        work_area: (5120, 60, 6016, 3324),
        scale: 2.0,
    };
    let placed_2x = plan_initial_placement(None, CLASSIC_WANTED, side_2x, true);
    assert_eq!(placed_2x.logical_width, 980.0);
    assert_eq!(placed_2x.logical_height, 720.0);
    assert_eq!(placed_2x.logical_x, 3574.0);
    assert_eq!(placed_2x.logical_y, 501.0);
}

#[test]
fn macos_mixed_scale_screen_matching_avoids_physical_range_overlap_on_right_display() {
    let screens = [
        ScreenMetrics {
            work_area: (0, 60, 6016, 3324),
            scale: 2.0,
        },
        ScreenMetrics {
            work_area: (3008, 30, 2560, 1410),
            scale: 1.0,
        },
    ];
    let (saved_x, saved_y) = normalize_window_position(3798, 375, 1.0, true);
    let saved_on_right = SavedBounds {
        version: 2,
        x: saved_x,
        y: saved_y,
        width: 980.0,
        height: 720.0,
        maximized: false,
        layout: Some(SettingsLayout::classic()),
        sizes: LayoutSizes::default(),
    };
    assert_eq!(match_screen(&saved_on_right, &screens, true), Some(1));

    let (main_x, main_y) = normalize_window_position(2028, 942, 2.0, true);
    assert_eq!((main_x, main_y), (1014, 471));
    let saved_on_main = SavedBounds {
        x: main_x,
        y: main_y,
        ..saved_on_right
    };
    assert_eq!(match_screen(&saved_on_main, &screens, true), Some(0));
}

#[test]
fn windows_mixed_scale_keeps_physical_pixel_coordinates_and_sizes() {
    let hi_dpi = ScreenMetrics {
        work_area: (0, 0, 3840, 2080),
        scale: 2.0,
    };
    assert_eq!(normalize_work_area(hi_dpi.work_area, hi_dpi.scale, false), (hi_dpi.work_area, 2.0));
    assert_eq!(normalize_window_position(1200, 400, 2.0, false), (1200, 400));
    let placed = plan_initial_placement(None, CLASSIC_WANTED, hi_dpi, false);
    assert_eq!(placed.width, 1960);
    assert_eq!(placed.height, 1440);
    assert_eq!(placed.x, 940);
    assert_eq!(placed.y, 320);
}

fn simulate_win32_reopen_cycle(
    saved: Option<SavedBounds>,
    layout: &SettingsLayout,
    screen: ScreenMetrics,
    insets: (i32, i32),
) -> (SavedBounds, (i32, i32, i32, i32), (i32, i32)) {
    let screen_logical = size(
        f64::from(screen.work_area.2) / screen.scale,
        f64::from(screen.work_area.3) / screen.scale,
    );
    let mut sizes = saved
        .as_ref()
        .map(|entry| entry.sizes.clone())
        .unwrap_or_default()
        .repaired_for_min(MIN);
    let saved_layout_size = sizes.get(layout);
    let resolved = resolve_size(saved_layout_size, layout, None, MIN, Some(screen_logical));
    let placement = plan_initial_placement(
        saved.as_ref().map(|entry| (entry.x, entry.y)),
        resolved,
        screen,
        false,
    );
    let outer = outer_rect_for_inner(
        (placement.x, placement.y, placement.width, placement.height),
        insets,
    );
    let actual_inner_w = (outer.2 - insets.0).max(1);
    let actual_inner_h = (outer.3 - insets.1).max(1);
    let sampled = logical_size_from_physical(
        u32::try_from(actual_inner_w).unwrap(),
        u32::try_from(actual_inner_h).unwrap(),
        screen.scale,
    )
    .unwrap();
    if !resolved.approx_eq(sampled) {
        sizes.set(layout, sampled);
    }
    let (saved_x, saved_y) = normalize_window_position(outer.0, outer.1, screen.scale, false);
    let next_saved = SavedBounds {
        version: BOUNDS_VERSION,
        x: saved_x,
        y: saved_y,
        width: sampled.width,
        height: sampled.height,
        maximized: false,
        layout: Some(layout.clone()),
        sizes,
    };
    (next_saved, outer, (actual_inner_w, actual_inner_h))
}

#[test]
fn windows_repeated_close_and_reopen_preserves_size_at_100_percent_scale() {
    let screen = ScreenMetrics {
        work_area: (0, 0, 1920, 1040),
        scale: 1.0,
    };
    let insets = frame_insets((996, 729), (980, 720));
    assert_eq!(insets, (16, 9));

    let layout = SettingsLayout::classic();
    let mut saved = None;
    let mut expected_outer = None;
    for _ in 0..5 {
        let (next_saved, outer, inner) =
            simulate_win32_reopen_cycle(saved, &layout, screen, insets);
        assert_eq!(inner, (980, 720));
        assert_eq!((outer.2, outer.3), (996, 729));
        assert_eq!(next_saved.width, 980.0);
        assert_eq!(next_saved.height, 720.0);
        assert_eq!(next_saved.size_for(&layout), None);
        if let Some(first_outer) = expected_outer {
            assert_eq!(outer, first_outer);
        } else {
            expected_outer = Some(outer);
        }
        saved = Some(next_saved);
    }

    let mut custom_sizes = LayoutSizes::default();
    custom_sizes.set(&layout, size(1140.0, 810.0));
    let mut custom_saved = Some(SavedBounds {
        version: BOUNDS_VERSION,
        x: 180,
        y: 90,
        width: 1140.0,
        height: 810.0,
        maximized: false,
        layout: Some(layout.clone()),
        sizes: custom_sizes,
    });
    for _ in 0..3 {
        let (next_saved, outer, inner) =
            simulate_win32_reopen_cycle(custom_saved, &layout, screen, insets);
        assert_eq!(inner, (1140, 810));
        assert_eq!(outer, (180, 90, 1156, 819));
        assert_eq!(next_saved.size_for(&layout), Some(size(1140.0, 810.0)));
        custom_saved = Some(next_saved);
    }
}

#[test]
fn windows_repeated_close_and_reopen_preserves_size_at_fractional_and_high_dpi() {
    let cases = [
        (
            ScreenMetrics {
                work_area: (0, 0, 2560, 1400),
                scale: 1.25,
            },
            (20, 11),
            size(980.8, 720.8),
            (1226, 901),
        ),
        (
            ScreenMetrics {
                work_area: (0, 0, 2880, 1560),
                scale: 1.5,
            },
            (24, 13),
            CLASSIC_WANTED,
            (1470, 1080),
        ),
        (
            ScreenMetrics {
                work_area: (0, 0, 3840, 2080),
                scale: 2.0,
            },
            (32, 18),
            ISLAND_WANTED,
            (2240, 1520),
        ),
    ];

    for (screen, insets, target_size, expected_inner) in cases {
        let layout = SettingsLayout::classic();
        let mut sizes = LayoutSizes::default();
        sizes.set(&layout, target_size);
        let mut saved = Some(SavedBounds {
            version: BOUNDS_VERSION,
            x: 120,
            y: 80,
            width: target_size.width,
            height: target_size.height,
            maximized: false,
            layout: Some(layout.clone()),
            sizes,
        });
        for _ in 0..3 {
            let (next_saved, outer, inner) =
                simulate_win32_reopen_cycle(saved, &layout, screen, insets);
            assert_eq!(inner, expected_inner);
            assert_eq!(
                (outer.2, outer.3),
                (expected_inner.0 + insets.0, expected_inner.1 + insets.1)
            );
            assert!((next_saved.width - target_size.width).abs() < 1e-6);
            assert!((next_saved.height - target_size.height).abs() < 1e-6);
            saved = Some(next_saved);
        }
    }
}

#[test]
fn windows_layout_resize_accounts_for_frame_insets_without_shrinking() {
    let screen_100 = ScreenMetrics {
        work_area: (0, 0, 1920, 1040),
        scale: 1.0,
    };
    let insets_100 = (16, 9);
    let current_classic = (470, 160, 996, 729);
    let target_island = plan_win32_resize_target(
        current_classic,
        insets_100,
        ISLAND_WANTED,
        MIN,
        0.0,
        Some(screen_100),
        1.0,
    );
    assert_eq!(target_island, (470, 160, 1136, 769));
    let same_classic = plan_win32_resize_target(
        current_classic,
        insets_100,
        CLASSIC_WANTED,
        MIN,
        0.0,
        Some(screen_100),
        1.0,
    );
    assert_eq!(same_classic, current_classic);

    let screen_150 = ScreenMetrics {
        work_area: (0, 0, 2880, 1560),
        scale: 1.5,
    };
    let insets_150 = (24, 13);
    let target_150 = plan_win32_resize_target(
        (200, 100, 1494, 1093),
        insets_150,
        ISLAND_WANTED,
        MIN,
        0.0,
        Some(screen_150),
        1.5,
    );
    assert_eq!(target_150, (200, 100, 1680 + 24, 1140 + 13));
}

#[test]
fn previously_shrunk_saved_bounds_below_minimum_recover_and_persist_cleanly() {
    let screen = ScreenMetrics {
        work_area: (0, 0, 1920, 1040),
        scale: 1.0,
    };
    let insets = (16, 9);
    let layout = SettingsLayout::classic();

    let shrunk_v2 = parse(
        r#"{"version":2,"x":200,"y":120,"width":640.0,"height":390.0,"layout":"classic","sizes":{"classic":{"width":640.0,"height":390.0},"island":{"width":500.0,"height":300.0}}}"#,
    )
    .unwrap();
    let mut saved = Some(shrunk_v2);
    for _ in 0..3 {
        let (next_saved, outer, inner) =
            simulate_win32_reopen_cycle(saved, &layout, screen, insets);
        assert_eq!(inner, (680, 420));
        assert_eq!((outer.2, outer.3), (696, 429));
        assert_eq!(next_saved.size_for(&layout), Some(MIN));
        assert_eq!(next_saved.size_for(&SettingsLayout::island()), Some(MIN));
        saved = Some(next_saved);
    }

    let shrunk_v1 =
        parse(r#"{"x":150,"y":90,"width":610.0,"height":405.0,"layout":"classic"}"#).unwrap();
    let (repaired_v1, _, inner_v1) =
        simulate_win32_reopen_cycle(Some(shrunk_v1), &layout, screen, insets);
    assert_eq!(inner_v1, (680, 420));
    assert_eq!(repaired_v1.size_for(&layout), Some(MIN));
}

#[test]
fn frame_insets_ignores_invalid_or_minimized_dimensions() {
    assert_eq!(frame_insets((996, 729), (980, 720)), (16, 9));
    assert_eq!(frame_insets((980, 720), (980, 720)), (0, 0));
    assert_eq!(frame_insets((160, 28), (0, 0)), (0, 0));
    assert_eq!(frame_insets((0, 0), (980, 720)), (0, 0));
    assert_eq!(frame_insets((900, 700), (980, 720)), (0, 0));
}

#[test]
fn win32_settled_rect_skips_same_dpi_and_corrects_cross_dpi_insets() {
    let target_inner = (2465, 160, 1470, 1080);
    assert_eq!(
        win32_settled_rect(target_inner, Some((2465, 160, 1494, 1093)), (24, 13)),
        None
    );
    assert_eq!(
        win32_settled_rect(target_inner, Some((2465, 160, 1486, 1089)), (24, 13)),
        Some((2465, 160, 1494, 1093))
    );
    assert_eq!(
        win32_settled_rect(target_inner, None, (24, 13)),
        Some((2465, 160, 1494, 1093))
    );
}

#[test]
fn macos_repeated_close_and_reopen_remains_unchanged_in_points() {
    let side_1x = ScreenMetrics {
        work_area: (-2560, 248, 2560, 1410),
        scale: 1.0,
    };
    let layout = SettingsLayout::classic();
    let mut saved_xy = None;
    let mut saved_size = None;
    for _ in 0..3 {
        let resolved = resolve_size(saved_size, &layout, None, MIN, Some(size(2560.0, 1410.0)));
        let placed = plan_initial_placement(saved_xy, resolved, side_1x, true);
        assert_eq!(placed.logical_width, 980.0);
        assert_eq!(placed.logical_height, 720.0);
        assert_eq!(placed.logical_x, -1770.0);
        assert_eq!(placed.logical_y, 593.0);
        saved_xy = Some(normalize_window_position(
            placed.logical_x.round() as i32,
            placed.logical_y.round() as i32,
            side_1x.scale,
            true,
        ));
        saved_size = Some(size(placed.logical_width, placed.logical_height));
    }
}
