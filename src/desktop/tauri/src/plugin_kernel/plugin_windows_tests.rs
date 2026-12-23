use super::{
    clickable_area, desktop_window_suppressed, effective_desktop_window_visible,
    hit_test::{point_in_interactive_rects, InteractiveRect},
    plan_after_window_change, plan_desktop_layer_sync, plan_layer_change_visibility,
    plan_reattach_desktop_window, plan_waiting, pointer::pointer_payload, should_allow_driver_focus,
    should_allow_driver_show,
    AfterWindowChangeAction, ClickableArea, LayerVisibilityAction, PluginWindowInfo, ReattachAction, WINDOW_PREFIX,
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
        suppressed: false,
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
fn a_waiting_window_that_lets_clicks_through_can_still_be_closed() {
    let rect = |x: f64| InteractiveRect { x, y: 0.0, width: 40.0, height: 20.0 };
    let close = rect(100.0);
    let plain = sample_window("plain", "normal", true);
    assert_eq!(clickable_area(&plain, Some(close)), ClickableArea::WholeWindow);
    let through = PluginWindowInfo { click_through: true, interactive_rects: vec![rect(0.0)], ..plain.clone() };
    assert_eq!(clickable_area(&through, Some(close)), ClickableArea::Rects(vec![close]));
    assert_eq!(clickable_area(&through, None), ClickableArea::Nothing);
    let partly = PluginWindowInfo { interactive_rects: vec![rect(0.0)], ..plain };
    assert_eq!(clickable_area(&partly, Some(close)), ClickableArea::Rects(vec![rect(0.0), close]));
    assert_eq!(clickable_area(&partly, None), ClickableArea::Rects(vec![rect(0.0)]));
}

#[test]
fn a_window_nobody_can_see_does_not_watch_the_mouse_while_it_waits() {
    let area = Some(InteractiveRect { x: 0.0, y: 0.0, width: 40.0, height: 20.0 });
    let partly = |layer: &str, visible: bool| PluginWindowInfo {
        interactive_rects: vec![InteractiveRect { x: 5.0, y: 5.0, width: 10.0, height: 10.0 }],
        ..sample_window("w", layer, visible)
    };
    for waiting in [area, None] {
        assert_eq!(plan_waiting(&partly("desktop", true), waiting, false).clicks, None);
        assert_eq!(plan_waiting(&partly("normal", false), waiting, true).clicks, None);
        assert!(plan_waiting(&partly("desktop", true), waiting, true).clicks.is_some());
        assert!(plan_waiting(&partly("normal", true), waiting, false).clicks.is_some());
    }
}

#[test]
fn a_see_through_window_is_solid_only_while_it_waits() {
    let area = Some(InteractiveRect { x: 0.0, y: 0.0, width: 40.0, height: 20.0 });
    let faint = |visible: bool| PluginWindowInfo { opacity: 0.15, ..sample_window("w", "normal", visible) };
    assert_eq!(plan_waiting(&faint(true), area, true).opacity, 1.0);
    assert_eq!(plan_waiting(&faint(true), None, true).opacity, 0.15);
    assert_eq!(plan_waiting(&faint(false), None, true).opacity, 0.15, "hidden before the plugin came back");
}

#[test]
fn the_pointer_event_names_its_window_and_says_whether_the_pointer_is_inside() {
    assert_eq!(
        pointer_payload("@a/pad", "main", "plugin-window-1", true),
        serde_json::json!({ "pluginId": "@a/pad", "windowId": "main", "label": "plugin-window-1", "type": "pointer", "inside": true })
    );
}

fn capability(raw: &str) -> (Vec<String>, Vec<String>) {
    let parsed: serde_json::Value = serde_json::from_str(raw).unwrap();
    let strings = |key: &str| {
        parsed[key].as_array().unwrap().iter().filter_map(|entry| entry.as_str().map(str::to_owned)).collect::<Vec<_>>()
    };
    (strings("windows"), strings("permissions"))
}

#[test]
fn plugin_windows_get_their_own_narrow_capability() {
    let pattern = format!("{WINDOW_PREFIX}*");
    let (default_windows, _) = capability(include_str!("../../capabilities/default.json"));
    assert!(!default_windows.contains(&pattern));
    let (windows, permissions) = capability(include_str!("../../capabilities/plugin-window.json"));
    assert_eq!(windows, vec![pattern]);
    for needed in ["core:window:allow-start-dragging", "core:event:allow-listen"] {
        assert!(permissions.contains(&needed.to_owned()), "{needed} is missing");
    }
    for permission in &permissions {
        assert!(permission.starts_with("core:"), "{permission} reaches a plugin beyond core");
        assert!(!permission.starts_with("core:event:allow-emit"), "{permission} lets plugin code forge events");
        assert_ne!(permission, "core:default");
        assert_ne!(permission, "core:window:allow-close", "closing takes a label, so plugin code could close the island");
        assert_ne!(permission, "core:event:default");
    }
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

#[test]
fn driver_show_focus_reattach_and_suppressed_gates_match_desktop_switch() {
    assert!(should_allow_driver_show("normal", false));
    assert!(should_allow_driver_show("desktop", true));
    assert!(!should_allow_driver_show("desktop", false));
    assert!(should_allow_driver_focus("normal", false));
    assert!(should_allow_driver_focus("desktop", true));
    assert!(!should_allow_driver_focus("desktop", false));

    assert!(desktop_window_suppressed("desktop", true, false));
    assert!(!desktop_window_suppressed("desktop", true, true));
    assert!(!desktop_window_suppressed("desktop", false, false));
    assert!(!desktop_window_suppressed("normal", true, false));

    assert_eq!(
        plan_reattach_desktop_window(false, "desktop", true, false, false),
        ReattachAction::Skip
    );
    assert_eq!(
        plan_reattach_desktop_window(true, "normal", true, false, false),
        ReattachAction::Skip
    );
    assert_eq!(
        plan_reattach_desktop_window(true, "desktop", false, false, false),
        ReattachAction::Skip
    );
    assert_eq!(
        plan_reattach_desktop_window(true, "desktop", true, true, false),
        ReattachAction::ReattachOnly
    );
    assert_eq!(
        plan_reattach_desktop_window(true, "desktop", true, false, false),
        ReattachAction::ShowAndReattach
    );
    assert_eq!(
        plan_reattach_desktop_window(true, "desktop", true, true, true),
        ReattachAction::ShowAndReattach
    );
}

#[test]
fn after_window_change_only_wakes_watch_for_desktop_transitions_and_rechecks_visibility() {
    assert_eq!(
        plan_after_window_change(false, Some("normal"), true, true, true),
        AfterWindowChangeAction::None
    );
    assert_eq!(
        plan_after_window_change(false, Some("normal"), false, false, false),
        AfterWindowChangeAction::None
    );
    assert_eq!(
        plan_after_window_change(false, None, false, true, false),
        AfterWindowChangeAction::None
    );
    assert_eq!(
        plan_after_window_change(true, None, false, true, false),
        AfterWindowChangeAction::NotifyWatch
    );
    assert_eq!(
        plan_after_window_change(true, Some("normal"), true, true, true),
        AfterWindowChangeAction::NotifyWatch
    );
    assert_eq!(
        plan_after_window_change(false, Some("desktop"), true, true, true),
        AfterWindowChangeAction::EnsureVisibleAndWatch
    );
    assert_eq!(
        plan_after_window_change(true, Some("desktop"), true, true, false),
        AfterWindowChangeAction::EnsureWatch
    );
    assert_eq!(
        plan_after_window_change(false, Some("desktop"), true, false, true),
        AfterWindowChangeAction::EnforceHidden
    );
    assert_eq!(
        plan_after_window_change(true, Some("desktop"), false, true, false),
        AfterWindowChangeAction::NotifyWatch
    );
}
