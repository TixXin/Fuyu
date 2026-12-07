use super::geometry::{
    canvas_url_for_monitor, desktop_window_level, encode_query_component, is_desktop_widgets_label,
    normalize_requested_keys, pick_monitor_index, point_in_widget_rects, rect_occludes_work_area,
    resolve_active_monitor_keys, suspend_due, window_label_for_slot, WidgetRect,
};

#[test]
fn hit_test_handles_dpi_scaling_and_negative_monitor_origins() {
    let rects = [
        WidgetRect { x: 100.0, y: 40.0, width: 320.0, height: 176.0 },
        WidgetRect { x: 100.0, y: 240.0, width: 208.0, height: 144.0 },
    ];
    assert!(point_in_widget_rects(0.0, 0.0, 1.5, &rects, 150.0, 60.0));
    assert!(point_in_widget_rects(0.0, 0.0, 1.5, &rects, 630.0, 324.0));
    assert!(!point_in_widget_rects(0.0, 0.0, 1.5, &rects, 10.0, 10.0));
    assert!(!point_in_widget_rects(0.0, 0.0, 1.5, &rects, 300.0, 345.0));
    assert!(point_in_widget_rects(-1920.0, 0.0, 1.0, &rects, -1800.0, 80.0));
    assert!(!point_in_widget_rects(-1920.0, 0.0, 1.0, &rects, -1910.0, 80.0));
}

#[test]
fn hit_test_ignores_empty_or_invalid_rects() {
    let bad = [
        WidgetRect { x: 0.0, y: 0.0, width: 0.0, height: 100.0 },
        WidgetRect { x: f64::NAN, y: 0.0, width: 100.0, height: 100.0 },
    ];
    assert!(!point_in_widget_rects(0.0, 0.0, 1.0, &bad, 10.0, 10.0));
    assert!(!point_in_widget_rects(0.0, 0.0, 1.0, &[], 10.0, 10.0));
}

#[test]
fn occlusion_detects_maximized_and_fullscreen_windows_only() {
    let work = (0, 0, 1920, 1040);
    assert!(rect_occludes_work_area((0, 0, 1920, 1040), work));
    assert!(rect_occludes_work_area((-8, -8, 1928, 1048), work));
    assert!(rect_occludes_work_area((10, 10, 1910, 1030), work));
    assert!(!rect_occludes_work_area((0, 0, 960, 1040), work));
    assert!(!rect_occludes_work_area((1920, 0, 3840, 1040), work));
}

#[test]
fn suspend_due_respects_threshold() {
    assert!(!suspend_due(None, 60_000, 30_000));
    assert!(!suspend_due(Some(10_000), 39_999, 30_000));
    assert!(suspend_due(Some(10_000), 40_000, 30_000));
    assert!(!suspend_due(Some(50_000), 40_000, 30_000));
}

#[test]
fn pick_monitor_index_prefers_saved_key_then_primary_then_first() {
    let keys = vec!["0,0:1920x1080".to_string(), "1920,0:2560x1440".to_string()];
    assert_eq!(pick_monitor_index(Some("1920,0:2560x1440"), &keys, Some(0)), Some(1));
    assert_eq!(pick_monitor_index(Some("missing"), &keys, Some(1)), Some(1));
    assert_eq!(pick_monitor_index(None, &keys, Some(0)), Some(0));
    assert_eq!(pick_monitor_index(None, &keys, None), Some(0));
    assert_eq!(pick_monitor_index(None, &[], Some(0)), None);
}

#[test]
fn multi_monitor_resolution_falls_back_on_unplug_and_restores_on_replug() {
    let primary = "0,0:1920x1080".to_string();
    let secondary = "1920,0:2560x1440".to_string();
    let requested = normalize_requested_keys(
        None,
        Some(vec![primary.clone(), secondary.clone(), secondary.clone()]),
    );
    assert_eq!(requested, vec![primary.clone(), secondary.clone()]);

    let both_connected = vec![primary.clone(), secondary.clone()];
    assert_eq!(
        resolve_active_monitor_keys(&requested, &both_connected, Some(&primary)),
        vec![primary.clone(), secondary.clone()]
    );

    let unplugged = vec![primary.clone()];
    assert_eq!(
        resolve_active_monitor_keys(&requested, &unplugged, Some(&primary)),
        vec![primary.clone()]
    );

    assert_eq!(
        resolve_active_monitor_keys(&requested, &both_connected, Some(&primary)),
        vec![primary.clone(), secondary.clone()]
    );

    let secondary_only_req = vec![secondary.clone()];
    assert_eq!(
        resolve_active_monitor_keys(&secondary_only_req, &unplugged, Some(&primary)),
        vec![primary.clone()]
    );
    assert_eq!(
        resolve_active_monitor_keys(&[String::new(), secondary.clone()], &both_connected, Some(&primary)),
        vec![primary, secondary]
    );
    assert!(resolve_active_monitor_keys(&requested, &[], None).is_empty());
}

#[test]
fn canvas_labels_urls_and_macos_desktop_level_are_well_formed() {
    assert_eq!(window_label_for_slot(0), "desktop-widgets-0");
    assert_eq!(window_label_for_slot(2), "desktop-widgets-2");
    assert!(is_desktop_widgets_label("desktop-widgets"));
    assert!(is_desktop_widgets_label("desktop-widgets-0"));
    assert!(!is_desktop_widgets_label("main"));
    assert_eq!(encode_query_component("0,0:1920x1080"), "0%2C0%3A1920x1080");
    assert_eq!(
        canvas_url_for_monitor("-1920,0:1920x1080"),
        "index.html?window=desktop-widgets&monitor=-1920%2C0%3A1920x1080"
    );
    assert_eq!(desktop_window_level(-2_147_483_623), -2_147_483_622);
}
