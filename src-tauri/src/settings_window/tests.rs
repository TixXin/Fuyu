use super::bounds::{clamp_position, parse, title_bar_on_screen, LayoutSizes, SavedBounds};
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
    assert_eq!(SettingsLayout::default(), SettingsLayout::Classic);
    assert_eq!(wanted_for(SettingsLayout::Island), size(1120.0, 760.0));
    assert_eq!(wanted_for(SettingsLayout::Classic), size(980.0, 720.0));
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
    assert_eq!(legacy_island.layout, Some(SettingsLayout::Island));
    assert_eq!(legacy_island.size_for(SettingsLayout::Island), None);

    let legacy_classic =
        parse(r#"{"x":100,"y":80,"width":1080.0,"height":860.0,"layout":"classic"}"#).unwrap();
    assert_eq!(legacy_classic.layout, Some(SettingsLayout::Classic));
    assert_eq!(legacy_classic.size_for(SettingsLayout::Classic), None);
}

#[test]
fn legacy_custom_user_size_migrates_into_per_layout_sizes() {
    let custom =
        parse(r#"{"x":100,"y":80,"width":1420.0,"height":880.0,"layout":"classic"}"#).unwrap();
    assert_eq!(
        custom.size_for(SettingsLayout::Classic),
        Some(size(1420.0, 880.0))
    );
    assert_eq!(custom.size_for(SettingsLayout::Island), None);

    let without_layout =
        parse(r#"{"x":100,"y":80,"width":1320.0,"height":840.0}"#).unwrap();
    assert_eq!(
        without_layout.size_for(SettingsLayout::Classic),
        Some(size(1320.0, 840.0))
    );
    assert_eq!(without_layout.size_for(SettingsLayout::Island), None);
}

#[test]
fn v2_bounds_keep_maximized_flag_and_independent_layout_sizes() {
    let raw = r#"{"version":2,"x":120,"y":90,"width":1380.0,"height":820.0,"maximized":true,"layout":"island","sizes":{"island":{"width":1380.0,"height":820.0},"classic":{"width":920.0,"height":700.0}}}"#;
    let parsed = parse(raw).unwrap();
    assert!(parsed.maximized);
    assert_eq!(parsed.layout, Some(SettingsLayout::Island));
    assert_eq!(
        parsed.size_for(SettingsLayout::Island),
        Some(size(1380.0, 820.0))
    );
    assert_eq!(
        parsed.size_for(SettingsLayout::Classic),
        Some(size(920.0, 700.0))
    );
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
        r#"{"version":2,"x":10,"y":20,"width":1100.0,"height":760.0,"sizes":{"island":{"width":-5.0,"height":760.0},"classic":{"width":960.0,"height":710.0}}}"#,
    )
    .unwrap();
    assert_eq!(partial.size_for(SettingsLayout::Island), None);
    assert_eq!(
        partial.size_for(SettingsLayout::Classic),
        Some(size(960.0, 710.0))
    );
}

#[test]
fn resolve_size_prefers_saved_size_and_falls_back_to_fitted_default() {
    let screen = Some(size(1920.0, 1040.0));
    assert_eq!(
        resolve_size(Some(size(1600.0, 960.0)), SettingsLayout::Island, MIN, screen),
        size(1600.0, 960.0)
    );
    assert_eq!(
        resolve_size(None, SettingsLayout::Island, MIN, screen),
        ISLAND_WANTED
    );
    assert_eq!(
        resolve_size(None, SettingsLayout::Classic, MIN, screen),
        CLASSIC_WANTED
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
        layout: Some(SettingsLayout::Island),
        sizes: LayoutSizes::default(),
    };
    let json = serde_json::to_string(&bounds).unwrap();
    assert!(!json.contains("\"sizes\""));
    assert_eq!(parse(&json), Some(bounds));
}
