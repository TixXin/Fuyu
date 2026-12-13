use super::{
    hit_test::{point_in_interactive_rects, InteractiveRect},
    WINDOW_PREFIX,
};

#[test]
fn default_capability_covers_plugin_window_labels() {
    let raw = include_str!("../../capabilities/default.json");
    let parsed: serde_json::Value = serde_json::from_str(raw).unwrap();
    let windows = parsed["windows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry.as_str())
        .collect::<Vec<_>>();
    let pattern = format!("{WINDOW_PREFIX}*");
    assert!(windows.contains(&pattern.as_str()));
    assert!(parsed["permissions"].as_array().unwrap().iter().any(|entry| entry.as_str() == Some("core:window:allow-close")));
    assert!(parsed["permissions"].as_array().unwrap().iter().any(|entry| entry.as_str() == Some("core:window:allow-start-dragging")));
}

#[test]
fn interactive_rects_hit_test_handles_scale_and_bounds() {
    let rects = [InteractiveRect { x: 10.0, y: 20.0, width: 100.0, height: 40.0 }];
    assert!(point_in_interactive_rects(200.0, 100.0, 2.0, &rects, 240.0, 160.0));
    assert!(!point_in_interactive_rects(200.0, 100.0, 2.0, &rects, 500.0, 500.0));
    assert!(!point_in_interactive_rects(200.0, 100.0, 2.0, &[], 240.0, 160.0));
    super::hit_test::clear_all();
    assert_eq!(super::hit_test::active_target_count(), 0);
}
