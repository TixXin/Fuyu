use super::geometry::{
    canvas_url_for_monitor, clamp_frame, frame_payload, frame_to_physical, CanvasFrame, DesktopCursorTarget,
    desktop_window_level, encode_query_component, is_desktop_widgets_label, normalize_requested_keys,
    pick_monitor_index, point_in_widget_rects, rect_occludes_work_area, resolve_active_monitor_keys,
    resolve_cursor_target, suspend_due, window_label_for_slot, MonitorSample, WidgetRect,
};
use super::reattach::{
    collect_plugin_patrol_states, desktop_layer_enabled_from_settings, needs_desktop_owner_lookup,
    needs_reattach, plan_canvas_round, select_reattach_targets, should_keep_worker_running,
    should_probe_plugin_window, should_restart_worker_on_exit, CanvasPatrolState, CanvasRoundInput,
    CanvasRoundStep, PluginDesktopPatrolState,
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

#[test]
fn frame_is_clamped_into_the_work_area_with_a_minimum_size() {
    let full = clamp_frame(CanvasFrame { x: -40.0, y: 10.4, width: 5000.0, height: 20.0 }, 1920.0, 1040.0);
    assert_eq!(full, CanvasFrame { x: 0.0, y: 10.0, width: 1920.0, height: 64.0 });
    let edge = clamp_frame(CanvasFrame { x: 1900.0, y: 1030.0, width: 300.0, height: 300.0 }, 1920.0, 1040.0);
    assert_eq!(edge, CanvasFrame { x: 1856.0, y: 976.0, width: 64.0, height: 64.0 });
    let bad = clamp_frame(CanvasFrame { x: f64::NAN, y: 0.0, width: f64::NAN, height: 100.0 }, 800.0, 600.0);
    assert_eq!(bad, CanvasFrame { x: 0.0, y: 0.0, width: 800.0, height: 100.0 });
}

#[test]
fn cursor_target_maps_physical_cursor_across_mixed_dpi_monitors() {
    let monitors = vec![
        MonitorSample { key: "0,0:1920x1080".to_string(), bounds: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), scale: 1.0 },
        MonitorSample { key: "1920,0:2560x1600".to_string(), bounds: (1920, 0, 2560, 1600), work: (1920, 0, 2560, 1540), scale: 1.5 },
    ];
    let on_secondary = resolve_cursor_target((2220.0, 150.0), &monitors).unwrap();
    assert_eq!(
        on_secondary,
        DesktopCursorTarget {
            monitor_key: "1920,0:2560x1600".to_string(),
            logical_x: 200.0,
            logical_y: 100.0,
            work_width: 2560.0 / 1.5,
            work_height: 1540.0 / 1.5,
        }
    );
    let on_primary = resolve_cursor_target((480.0, 320.0), &monitors).unwrap();
    assert_eq!(on_primary.monitor_key, "0,0:1920x1080");
    assert_eq!((on_primary.logical_x, on_primary.logical_y), (480.0, 320.0));
    let on_taskbar = resolve_cursor_target((2070.0, 1580.0), &monitors).unwrap();
    assert_eq!(on_taskbar.monitor_key, "1920,0:2560x1600");
    assert_eq!(resolve_cursor_target((f64::NAN, 0.0), &monitors), None);
}

#[test]
fn cursor_target_handles_negative_left_and_top_monitors_and_taskbar_boundaries() {
    let stacked = vec![
        MonitorSample { key: "0,-1080:1920x1080".to_string(), bounds: (0, -1080, 1920, 1080), work: (0, -1080, 1920, 1040), scale: 1.0 },
        MonitorSample { key: "0,0:2560x1600".to_string(), bounds: (0, 0, 2560, 1600), work: (0, 0, 2560, 1540), scale: 1.5 },
    ];
    let on_top_taskbar = resolve_cursor_target((500.0, -10.0), &stacked).unwrap();
    assert_eq!(on_top_taskbar.monitor_key, "0,-1080:1920x1080");
    assert_eq!((on_top_taskbar.logical_x, on_top_taskbar.logical_y), (500.0, 1070.0));

    let left_neg = vec![
        MonitorSample { key: "-2560,0:2560x1600".to_string(), bounds: (-2560, 0, 2560, 1600), work: (-2560, 0, 2560, 1540), scale: 1.5 },
        MonitorSample { key: "0,0:1920x1080".to_string(), bounds: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), scale: 1.0 },
    ];
    let on_left = resolve_cursor_target((-2260.0, 300.0), &left_neg).unwrap();
    assert_eq!(on_left.monitor_key, "-2560,0:2560x1600");
    assert!((on_left.logical_x - 200.0).abs() < 1e-6);
    assert!((on_left.logical_y - 200.0).abs() < 1e-6);
}

#[test]
fn frame_round_trips_through_physical_pixels_on_a_scaled_negative_origin_monitor() {
    let work = (-3072, 0, 3072, 1680);
    let frame = CanvasFrame { x: 100.0, y: 40.0, width: 400.0, height: 300.0 };
    let physical = frame_to_physical(work, 1.5, frame);
    assert_eq!(physical, (-3072 + 150, 60, 600, 450));
    let payload = frame_payload(work, 1.5, physical);
    assert_eq!((payload.x, payload.y, payload.width, payload.height), (100.0, 40.0, 400.0, 300.0));
    assert_eq!((payload.work_width, payload.work_height), (2048.0, 1120.0));
    assert_eq!((payload.work_x, payload.work_y), (-2048.0, 0.0));
}

#[test]
fn desktop_widgets_declares_windows_background_in_builtins_catalog() {
    let catalog = fuyu_kernel::builtins::catalog();
    let plugin = catalog
        .iter()
        .find(|plugin| plugin.id == super::PLUGIN_ID)
        .expect("desktop-widgets is a built-in plugin");
    assert_eq!(plugin.background.as_deref(), Some(&[super::WINDOWS_BACKGROUND.to_owned()][..]));
}

#[test]
fn desktop_layer_enabled_stays_on_when_key_missing_and_hides_only_when_disabled() {
    assert!(!desktop_layer_enabled_from_settings(false, None));
    assert!(!desktop_layer_enabled_from_settings(false, Some(r#"{"enabled":true}"#)));
    assert!(desktop_layer_enabled_from_settings(true, None));
    assert!(desktop_layer_enabled_from_settings(true, Some("not-json")));
    assert!(desktop_layer_enabled_from_settings(true, Some("{}")));
    assert!(!desktop_layer_enabled_from_settings(true, Some(r#"{"enabled":false}"#)));
    assert!(desktop_layer_enabled_from_settings(true, Some(r#"{"enabled":true,"widgets":[]}"#)));
    assert!(desktop_layer_enabled_from_settings(
        true,
        Some(r#"{"enabled":true,"widgets":[{"id":"clock"}]}"#),
    ));
}

#[test]
fn reattach_patrol_reattaches_hidden_minimized_and_drifted_desktop_plugin_windows() {
    assert!(!needs_reattach(true, false, true));
    assert!(needs_reattach(false, false, true));
    assert!(needs_reattach(true, true, true));
    assert!(needs_reattach(true, false, false));

    let canvases = vec![
        CanvasPatrolState {
            label: "desktop-widgets-0".into(),
            occluded: false,
            suspended: false,
            visible: true,
            minimized: false,
            owner_matches: true,
        },
        CanvasPatrolState {
            label: "desktop-widgets-1".into(),
            occluded: true,
            suspended: false,
            visible: true,
            minimized: false,
            owner_matches: false,
        },
        CanvasPatrolState {
            label: "desktop-widgets-2".into(),
            occluded: true,
            suspended: true,
            visible: false,
            minimized: true,
            owner_matches: false,
        },
    ];
    let plugins = vec![
        PluginDesktopPatrolState {
            label: "plugin-window-ok".into(),
            layer_is_desktop: true,
            logical_visible: true,
            native_visible: true,
            minimized: false,
            owner_matches: true,
        },
        PluginDesktopPatrolState {
            label: "plugin-window-win-d".into(),
            layer_is_desktop: true,
            logical_visible: true,
            native_visible: false,
            minimized: false,
            owner_matches: true,
        },
        PluginDesktopPatrolState {
            label: "plugin-window-win-m".into(),
            layer_is_desktop: true,
            logical_visible: true,
            native_visible: true,
            minimized: true,
            owner_matches: true,
        },
        PluginDesktopPatrolState {
            label: "plugin-window-owner-drift".into(),
            layer_is_desktop: true,
            logical_visible: true,
            native_visible: true,
            minimized: false,
            owner_matches: false,
        },
        PluginDesktopPatrolState {
            label: "plugin-window-hidden-by-plugin".into(),
            layer_is_desktop: true,
            logical_visible: false,
            native_visible: false,
            minimized: true,
            owner_matches: false,
        },
        PluginDesktopPatrolState {
            label: "plugin-window-normal".into(),
            layer_is_desktop: false,
            logical_visible: true,
            native_visible: false,
            minimized: true,
            owner_matches: false,
        },
    ];

    let enabled_actions = select_reattach_targets(true, &canvases, &plugins);
    assert_eq!(enabled_actions.canvas_reattach, vec!["desktop-widgets-1"]);
    assert_eq!(
        enabled_actions.plugin_reattach,
        vec![
            "plugin-window-win-d",
            "plugin-window-win-m",
            "plugin-window-owner-drift",
        ]
    );

    let disabled_actions = select_reattach_targets(false, &canvases, &plugins);
    assert_eq!(disabled_actions.canvas_reattach, vec!["desktop-widgets-1"]);
    assert!(disabled_actions.plugin_reattach.is_empty());
}

#[test]
fn worker_keeps_running_for_visible_plugin_desktop_windows_even_without_canvas_slots() {
    assert!(!should_keep_worker_running(false, 0, false, 0));
    assert!(!should_keep_worker_running(true, 0, false, 2));
    assert!(!should_keep_worker_running(false, 0, true, 0));
    assert!(should_keep_worker_running(false, 0, true, 1));
    assert!(should_keep_worker_running(true, 1, false, 0));
    assert!(should_keep_worker_running(true, 1, true, 2));
}

#[test]
fn worker_exit_recheck_skips_restart_when_state_lock_is_poisoned_or_stopped() {
    assert!(!should_restart_worker_on_exit(true, Some((true, 1)), true, 2));
    assert!(!should_restart_worker_on_exit(false, None, true, 2));
    assert!(!should_restart_worker_on_exit(false, None, false, 0));
    assert!(!should_restart_worker_on_exit(false, Some((false, 0)), true, 0));
    assert!(should_restart_worker_on_exit(false, Some((false, 0)), true, 1));
    assert!(should_restart_worker_on_exit(false, Some((true, 1)), false, 0));
}

#[test]
fn patrol_filters_before_probing_and_resolves_desktop_owner_only_when_needed() {
    assert!(should_probe_plugin_window(true, true, true));
    assert!(!should_probe_plugin_window(false, true, true));
    assert!(!should_probe_plugin_window(true, false, true));
    assert!(!should_probe_plugin_window(true, true, false));

    let mut candidates = vec![
        ("plugin-desktop-visible".to_string(), true, true),
        ("plugin-desktop-hidden".to_string(), true, false),
    ];
    for index in 0..20 {
        candidates.push((format!("plugin-normal-{index}"), false, true));
    }

    assert!(needs_desktop_owner_lookup(false, true, &candidates));
    assert!(!needs_desktop_owner_lookup(false, false, &candidates));
    assert!(needs_desktop_owner_lookup(true, false, &candidates));
    let normal_only = vec![("plugin-normal-0".to_string(), false, true)];
    assert!(!needs_desktop_owner_lookup(false, true, &normal_only));

    let mut probed = Vec::new();
    let states = collect_plugin_patrol_states(true, &candidates, Some(42isize), |label, owner| {
        probed.push((label.to_string(), owner));
        Some((false, false, true))
    });
    assert_eq!(probed, vec![("plugin-desktop-visible".to_string(), Some(42isize))]);
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].label, "plugin-desktop-visible");

    let mut probed_when_off = 0usize;
    let states_off = collect_plugin_patrol_states(false, &candidates, Some(42isize), |_, _| {
        probed_when_off += 1;
        Some((false, false, true))
    });
    assert_eq!(probed_when_off, 0);
    assert!(states_off.is_empty());
}

#[test]
fn canvas_round_orders_keep_bottom_before_suspend_and_skips_reattach_when_already_suspended() {
    let inputs = vec![
        CanvasRoundInput {
            label: "desktop-widgets-0".into(),
            prev_occluded: true,
            occluded: true,
            suspended: false,
            occluded_since_ms: Some(10_000),
            probe: Some((false, false, true)),
        },
        CanvasRoundInput {
            label: "desktop-widgets-1".into(),
            prev_occluded: true,
            occluded: true,
            suspended: true,
            occluded_since_ms: Some(10_000),
            probe: Some((false, true, false)),
        },
        CanvasRoundInput {
            label: "desktop-widgets-2".into(),
            prev_occluded: true,
            occluded: false,
            suspended: true,
            occluded_since_ms: Some(10_000),
            probe: Some((false, false, true)),
        },
    ];
    let (steps, updates) = plan_canvas_round(&inputs, 40_000, 30_000);
    assert_eq!(
        steps,
        vec![
            CanvasRoundStep::KeepBottom("desktop-widgets-0".into()),
            CanvasRoundStep::Suspend("desktop-widgets-0".into()),
            CanvasRoundStep::KeepBottom("desktop-widgets-2".into()),
            CanvasRoundStep::Resume("desktop-widgets-2".into()),
        ]
    );
    assert!(updates[0].next_suspended);
    assert!(updates[0].visibility_changed);
    assert!(updates[1].next_suspended);
    assert!(!updates[1].visibility_changed);
    assert!(!updates[2].next_suspended);
    assert!(updates[2].visibility_changed);
}
