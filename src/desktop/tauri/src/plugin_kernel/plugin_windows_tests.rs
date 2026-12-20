use super::{
    hit_test::{point_in_interactive_rects, InteractiveRect},
    PluginWindowInfo, WINDOW_PREFIX,
};
use crate::plugin_kernel::plugin_windows_driver::{
    effective_desktop_window_visible, plan_desktop_layer_sync, plan_layer_change_visibility,
    LayerVisibilityAction,
};

fn sample_window(label: &str, layer: &str, visible: bool) -> PluginWindowInfo {
    PluginWindowInfo {
        plugin_id: "demo.plugin".into(),
        window_id: label.into(),
        label: label.into(),
        kind: "widget".into(),
        layer: layer.into(),
        title: label.into(),
        width: 320.0,
        height: 200.0,
        x: None,
        y: None,
        visible,
        focused: false,
        always_on_top: false,
        above_fullscreen: false,
        non_activating: layer == "desktop",
        frameless: false,
        content_protected: false,
        opacity: 1.0,
        display_id: None,
        anchor: None,
        interactive_rects: Vec::new(),
        resizable: false,
        click_through: false,
        focusable: layer != "desktop",
        owner_widget_instance_id: None,
    }
}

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

#[test]
fn desktop_layer_master_switch_gates_desktop_windows_only() {
    assert!(effective_desktop_window_visible("normal", true, false));
    assert!(!effective_desktop_window_visible("normal", false, true));
    assert!(effective_desktop_window_visible("desktop", true, true));
    assert!(!effective_desktop_window_visible("desktop", true, false));
    assert!(!effective_desktop_window_visible("desktop", false, true));
}

#[test]
fn desktop_layer_sync_plan_hides_and_restores_only_logical_visible_desktop_windows() {
    let windows = vec![
        sample_window("plugin-window-1", "desktop", true),
        sample_window("plugin-window-2", "desktop", false),
        sample_window("plugin-window-3", "normal", true),
    ];

    let off = plan_desktop_layer_sync(&windows, false);
    assert_eq!(off.hide_labels, vec!["plugin-window-1", "plugin-window-2"]);
    assert!(off.show_labels.is_empty());

    let on = plan_desktop_layer_sync(&windows, true);
    assert!(on.hide_labels.is_empty());
    assert_eq!(on.show_labels, vec!["plugin-window-1"]);
}

#[test]
fn layer_change_visibility_respects_master_switch() {
    assert_eq!(
        plan_layer_change_visibility("normal", "desktop", true, false),
        LayerVisibilityAction::Hide
    );
    assert_eq!(
        plan_layer_change_visibility("desktop", "normal", true, false),
        LayerVisibilityAction::Show
    );
    assert_eq!(
        plan_layer_change_visibility("normal", "desktop", true, true),
        LayerVisibilityAction::NoChange
    );
    assert_eq!(
        plan_layer_change_visibility("normal", "desktop", false, false),
        LayerVisibilityAction::NoChange
    );
    assert_eq!(
        plan_layer_change_visibility("desktop", "desktop", true, false),
        LayerVisibilityAction::NoChange
    );
}
