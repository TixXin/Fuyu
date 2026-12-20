use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

use super::{
    coords::{plan_window_bounds_update, DisplaySpace, PhysicalBounds, PhysicalMonitor},
    hit_test::{resolve_window_position, DisplayWorkArea, InteractiveRect, MAX_INTERACTIVE_RECTS},
    window_url, window_url_with_options, ControlRequest, CreateWindow, PluginWindowOpenSpec,
    WindowDriver, WindowManager, WindowPatch, MAX_PER_PLUGIN, MAX_TOTAL,
};

#[derive(Default)]
struct FakeDriver {
    open_labels: Mutex<BTreeSet<String>>,
    created: Mutex<usize>,
    updated: Mutex<usize>,
}

impl FakeDriver {
    fn is_open(&self, label: &str) -> bool {
        self.open_labels.lock().unwrap_or_else(PoisonError::into_inner).contains(label)
    }

    fn open_count(&self) -> usize {
        self.open_labels.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    fn created_count(&self) -> usize {
        *self.created.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn updated_count(&self) -> usize {
        *self.updated.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl WindowDriver for FakeDriver {
    fn exists(&self, label: &str) -> bool {
        self.is_open(label)
    }

    fn create(&self, spec: &CreateWindow) -> Result<(), String> {
        self.open_labels
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(spec.label.clone());
        *self.created.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Ok(())
    }

    fn update(&self, label: &str, _patch: &WindowPatch) -> Result<(), String> {
        if !self.is_open(label) {
            return Err("missing".into());
        }
        *self.updated.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Ok(())
    }

    fn show(&self, label: &str, _focusable: bool) -> Result<(), String> {
        self.is_open(label).then_some(()).ok_or_else(|| "missing".into())
    }

    fn hide(&self, label: &str) -> Result<(), String> {
        self.is_open(label).then_some(()).ok_or_else(|| "missing".into())
    }

    fn focus(&self, label: &str) -> Result<(), String> {
        self.is_open(label).then_some(()).ok_or_else(|| "missing".into())
    }

    fn close(&self, label: &str) {
        self.open_labels.lock().unwrap_or_else(PoisonError::into_inner).remove(label);
    }
}

fn spec(plugin_id: &str, window_id: &str, kind: &str) -> PluginWindowOpenSpec {
    PluginWindowOpenSpec {
        plugin_id: plugin_id.to_owned(),
        window_id: window_id.to_owned(),
        kind: kind.to_owned(),
        layer: None,
        title: Some(format!("{plugin_id}:{window_id}")),
        width: 320.0,
        height: 200.0,
        x: None,
        y: None,
        always_on_top: None,
        above_fullscreen: None,
        non_activating: None,
        frameless: None,
        content_protected: None,
        opacity: None,
        display_id: None,
        anchor: None,
        interactive_rects: None,
        resizable: None,
        visible: None,
        click_through: None,
        focusable: None,
        owner_widget_instance_id: None,
    }
}

#[test]
fn per_plugin_limit_caps_at_eight_and_reusing_same_id_keeps_its_label() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    for index in 0..MAX_PER_PLUGIN {
        let opened = manager.open(&driver, spec("clock", &format!("w-{index}"), "widget")).unwrap();
        assert!(!opened.focused);
        assert!(opened.visible);
    }
    let ninth = manager.open(&driver, spec("clock", "w-extra", "widget")).unwrap_err();
    assert_eq!(ninth.code, "limit");

    let first_label = manager.list(Some("clock"))[0].label.clone();
    let mut updated_spec = spec("clock", "w-0", "overlay");
    updated_spec.title = Some("Updated Clock".into());
    updated_spec.width = 480.0;
    updated_spec.height = 300.0;
    updated_spec.x = Some(100.0);
    updated_spec.y = Some(140.0);
    updated_spec.always_on_top = Some(true);
    updated_spec.click_through = Some(true);
    let reused = manager.open(&driver, updated_spec).unwrap();
    assert_eq!(reused.label, first_label);
    assert_eq!((reused.title.as_str(), reused.width, reused.height), ("Updated Clock", 480.0, 300.0));
    assert_eq!((reused.x, reused.y, reused.always_on_top, reused.click_through, reused.focused), (Some(100.0), Some(140.0), true, true, true));
    assert_eq!(driver.created_count(), MAX_PER_PLUGIN);
    assert_eq!(driver.updated_count(), 1);
}

#[test]
fn global_limit_caps_at_twenty_four_across_plugins_and_frees_slots_when_closed() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    for plugin_index in 0..3 {
        let plugin_id = format!("plugin-{plugin_index}");
        for win_index in 0..MAX_PER_PLUGIN {
            manager
                .open(&driver, spec(&plugin_id, &format!("win-{win_index}"), "widget"))
                .unwrap();
        }
    }
    assert_eq!(manager.list(None).len(), MAX_TOTAL);
    let overflow = manager.open(&driver, spec("plugin-3", "win-0", "overlay")).unwrap_err();
    assert_eq!(overflow.code, "limit");

    let (_, events) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "plugin-1".into(),
                window_id: Some("win-0".into()),
                action: "close".into(),
                ..ControlRequest::default()
            },
        )
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["type"], "closed");
    assert_eq!(manager.list(None).len(), MAX_TOTAL - 1);

    let after_free = manager.open(&driver, spec("plugin-3", "win-0", "overlay")).unwrap();
    assert_eq!(after_free.plugin_id, "plugin-3");
    assert_eq!(manager.list(None).len(), MAX_TOTAL);
}

#[test]
fn control_updates_state_and_drain_or_destroy_cleans_up_every_window() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let opened = manager.open(&driver, spec("notes", "pad", "overlay")).unwrap();
    assert!(opened.visible && opened.focused);

    let (hidden, _) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "notes".into(),
                window_id: Some("pad".into()),
                action: "hide".into(),
                ..ControlRequest::default()
            },
        )
        .unwrap();
    let hidden = hidden.unwrap();
    assert!(!hidden.visible && !hidden.focused);

    let (patched, _) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "notes".into(),
                window_id: Some("pad".into()),
                action: "update".into(),
                title: Some("Sticky".into()),
                width: Some(500.0),
                always_on_top: Some(true),
                click_through: Some(true),
                ..ControlRequest::default()
            },
        )
        .unwrap();
    let patched = patched.unwrap();
    assert_eq!((patched.title.as_str(), patched.width, patched.height), ("Sticky", 500.0, 200.0));
    assert!(patched.always_on_top && patched.click_through);

    manager.open(&driver, spec("notes", "second", "widget")).unwrap();
    manager.open(&driver, spec("other", "first", "widget")).unwrap();
    assert_eq!(manager.list(Some("notes")).len(), 2);
    assert_eq!(manager.list(Some("other")).len(), 1);

    let other_label = manager.list(Some("other"))[0].label.clone();
    driver.close(&other_label);
    assert!(manager.on_destroyed("other", "first", &other_label));
    assert_eq!(manager.list(Some("other")).len(), 0);

    let (_, closed_events) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "notes".into(),
                window_id: None,
                action: "closeAll".into(),
                ..ControlRequest::default()
            },
        )
        .unwrap();
    assert_eq!(closed_events.len(), 2);
    assert_eq!(manager.list(None).len(), 0);

    manager.open(&driver, spec("notes", "again", "widget")).unwrap();
    let drained = manager.drain_labels();
    for label in &drained {
        driver.close(label);
    }
    assert_eq!(drained.len(), 1);
    assert_eq!(driver.open_count(), 0);
    assert!(manager.list(None).is_empty());
}

#[test]
fn window_url_percent_encodes_scoped_ids_and_special_title_characters() {
    let url = window_url("@fuyu/pomodoro", "mini&1", "overlay", "专注 25:00 #1?ok=true");
    assert_eq!(
        url,
        "index.html?window=plugin-window&plugin=%40fuyu%2Fpomodoro&windowId=mini%261&kind=overlay&title=%E4%B8%93%E6%B3%A8%2025%3A00%20%231%3Fok%3Dtrue"
    );
}

#[test]
fn desktop_layer_disables_always_on_top_and_rejects_conflicts() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();

    let mut bad = spec("@alice/desk", "w1", "widget");
    bad.layer = Some("desktop".to_owned());
    bad.always_on_top = Some(true);
    assert_eq!(manager.open(&driver, bad).unwrap_err().code, "bad-params");

    let mut ok_spec = spec("@alice/desk", "w1", "widget");
    ok_spec.layer = Some("desktop".to_owned());
    let info = manager.open(&driver, ok_spec).expect("desktop window opens");
    assert_eq!(info.layer, "desktop");
    assert!(!info.always_on_top);
    assert!(!info.focused);

    let err = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/desk".to_owned(),
                window_id: Some("w1".to_owned()),
                action: "update".to_owned(),
                always_on_top: Some(true),
                ..ControlRequest::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.code, "bad-params");
}

#[test]
fn non_focusable_overlay_and_owner_widget_instance_cleanup() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();

    let mut attached = spec("@alice/hover", "pop-1", "overlay");
    attached.visible = Some(false);
    attached.focusable = Some(false);
    attached.owner_widget_instance_id = Some("clock#1".to_owned());
    let opened = manager.open(&driver, attached).expect("attached overlay opens");
    assert!(!opened.visible);
    assert!(!opened.focusable);
    assert!(!opened.focused);
    assert_eq!(opened.owner_widget_instance_id.as_deref(), Some("clock#1"));

    let mut standalone = spec("@alice/hover", "free-1", "overlay");
    standalone.focusable = Some(true);
    let free = manager.open(&driver, standalone).expect("standalone opens");
    assert!(free.focusable);
    assert!(free.focused);

    let closed = manager.close_for_widget_instance(&driver, Some("clock#1"));
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0]["windowId"], "pop-1");
    assert_eq!(manager.list(Some("@alice/hover")).len(), 1);
    assert_eq!(manager.list(Some("@alice/hover"))[0].window_id, "free-1");
}

#[test]
fn invalid_opacity_anchor_rects_and_desktop_above_fullscreen_are_rejected() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();

    for bad_opacity in [0.0, 0.14, 1.01, f64::NAN, f64::INFINITY] {
        let mut s = spec("@alice/hud", "bad-op", "overlay");
        s.opacity = Some(bad_opacity);
        assert_eq!(manager.open(&driver, s).unwrap_err().code, "bad-params");
    }

    let mut desktop_above = spec("@alice/hud", "bad-desk", "widget");
    desktop_above.layer = Some("desktop".to_owned());
    desktop_above.above_fullscreen = Some(true);
    assert_eq!(manager.open(&driver, desktop_above).unwrap_err().code, "bad-params");

    let mut bad_anchor = spec("@alice/hud", "bad-anchor", "overlay");
    bad_anchor.anchor = Some("top-left".to_owned());
    assert_eq!(manager.open(&driver, bad_anchor).unwrap_err().code, "bad-params");

    let mut zero_rect = spec("@alice/hud", "bad-rect", "overlay");
    zero_rect.interactive_rects = Some(vec![InteractiveRect { x: 0.0, y: 0.0, width: 0.0, height: 10.0 }]);
    assert_eq!(manager.open(&driver, zero_rect).unwrap_err().code, "bad-params");

    let mut too_many = spec("@alice/hud", "many-rects", "overlay");
    too_many.interactive_rects = Some(vec![
        InteractiveRect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 };
        MAX_INTERACTIVE_RECTS + 1
    ]);
    assert_eq!(manager.open(&driver, too_many).unwrap_err().code, "bad-params");
}

#[test]
fn advanced_overlay_properties_open_update_and_url_encode_correctly() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let rect = InteractiveRect { x: 8.0, y: 12.0, width: 120.0, height: 40.0 };

    let mut s = spec("@alice/prompter", "bar", "overlay");
    s.non_activating = Some(true);
    s.above_fullscreen = Some(true);
    s.frameless = Some(true);
    s.content_protected = Some(true);
    s.opacity = Some(0.75);
    s.display_id = Some("primary".to_owned());
    s.anchor = Some("cursor".to_owned());
    s.interactive_rects = Some(vec![rect]);

    let opened = manager.open(&driver, s).expect("advanced overlay opens");
    assert!(opened.non_activating);
    assert!(opened.above_fullscreen);
    assert!(opened.always_on_top);
    assert!(opened.frameless);
    assert!(opened.content_protected);
    assert!(!opened.focused);
    assert!((opened.opacity - 0.75).abs() < 1e-9);
    assert_eq!(opened.display_id.as_deref(), Some("primary"));
    assert_eq!(opened.anchor.as_deref(), Some("cursor"));
    assert_eq!(opened.interactive_rects, vec![rect]);

    let (updated, _) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/prompter".to_owned(),
                window_id: Some("bar".to_owned()),
                action: "update".to_owned(),
                opacity: Some(0.5),
                frameless: Some(false),
                content_protected: Some(false),
                interactive_rects: Some(Vec::new()),
                ..ControlRequest::default()
            },
        )
        .expect("update succeeds");
    let updated = updated.unwrap();
    assert!(!updated.frameless);
    assert!(!updated.content_protected);
    assert!((updated.opacity - 0.5).abs() < 1e-9);
    assert!(updated.interactive_rects.is_empty());

    assert_eq!(
        window_url_with_options("@fuyu/p", "w1", "overlay", "Hi", false, 1.0),
        window_url("@fuyu/p", "w1", "overlay", "Hi")
    );
    let url = window_url_with_options("@fuyu/p", "w1", "overlay", "Hi", true, 0.6);
    assert!(url.contains("&frameless=1"));
    assert!(url.contains("&opacity=0.600"));
}

#[test]
fn resolve_window_position_anchors_to_cursor_and_clamps_within_work_area() {
    let displays = vec![
        DisplayWorkArea {
            id: "0:1920x1080@0,0".to_owned(),
            monitor_key: "0,0:1920x1080".to_owned(),
            name: Some("Built-in".to_owned()),
            primary: true,
            bounds_x: 0.0,
            bounds_y: 0.0,
            bounds_width: 1920.0,
            bounds_height: 1080.0,
            work_x: 0.0,
            work_y: 32.0,
            work_width: 1920.0,
            work_height: 1000.0,
        },
        DisplayWorkArea {
            id: "1:1440x900@-1440,0".to_owned(),
            monitor_key: "-1440,0:1440x900".to_owned(),
            name: Some("External".to_owned()),
            primary: false,
            bounds_x: -1440.0,
            bounds_y: 0.0,
            bounds_width: 1440.0,
            bounds_height: 900.0,
            work_x: -1440.0,
            work_y: 0.0,
            work_width: 1440.0,
            work_height: 860.0,
        },
    ];

    let clamped = resolve_window_position(None, Some("cursor"), None, (400.0, 300.0), Some((1900.0, 1020.0)), &displays);
    assert_eq!(clamped, Some((1520.0, 732.0)));

    let secondary_cursor = resolve_window_position(None, Some("cursor"), None, (300.0, 200.0), Some((-100.0, 100.0)), &displays);
    assert_eq!(secondary_cursor, Some((-300.0, 112.0)));

    let centered_secondary = resolve_window_position(None, None, Some("display-2"), (440.0, 260.0), None, &displays);
    assert_eq!(centered_secondary, Some((-940.0, 300.0)));

    let by_name = resolve_window_position(Some((20.0, 20.0)), None, Some("external"), (300.0, 200.0), None, &displays);
    assert_eq!(by_name, Some((-1420.0, 20.0)));

    let by_id = resolve_window_position(None, None, Some("0:1920x1080@0,0"), (320.0, 200.0), None, &displays);
    assert_eq!(by_id, Some((800.0, 432.0)));
}

#[test]
fn hide_clears_logical_visibility_before_calling_driver_and_rolls_back_on_error() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    struct InspectHideDriver {
        manager: Arc<WindowManager>,
        visible_during_hide: AtomicBool,
        fail_hide: AtomicBool,
    }

    impl WindowDriver for InspectHideDriver {
        fn exists(&self, _label: &str) -> bool {
            true
        }
        fn create(&self, _spec: &CreateWindow) -> Result<(), String> {
            Ok(())
        }
        fn update(&self, _label: &str, _patch: &WindowPatch) -> Result<(), String> {
            Ok(())
        }
        fn show(&self, _label: &str, _focusable: bool) -> Result<(), String> {
            Ok(())
        }
        fn hide(&self, label: &str) -> Result<(), String> {
            let visible = self
                .manager
                .info_by_label(label)
                .map(|info| info.visible)
                .unwrap_or(false);
            self.visible_during_hide.store(visible, Ordering::SeqCst);
            if self.fail_hide.load(Ordering::SeqCst) {
                Err("hide failed".to_owned())
            } else {
                Ok(())
            }
        }
        fn focus(&self, _label: &str) -> Result<(), String> {
            Ok(())
        }
        fn close(&self, _label: &str) {}
    }

    let manager = Arc::new(WindowManager::new());
    let driver = InspectHideDriver {
        manager: Arc::clone(&manager),
        visible_during_hide: AtomicBool::new(true),
        fail_hide: AtomicBool::new(false),
    };
    let mut s = spec("@alice/desk", "w1", "widget");
    s.layer = Some("desktop".to_owned());
    let opened = manager.open(&driver, s).expect("desktop window opens");
    assert!(opened.visible);

    let (hidden, _) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/desk".to_owned(),
                window_id: Some("w1".to_owned()),
                action: "hide".to_owned(),
                ..ControlRequest::default()
            },
        )
        .expect("hide succeeds");
    assert!(!driver.visible_during_hide.load(Ordering::SeqCst));
    assert!(!hidden.unwrap().visible);

    let _ = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/desk".to_owned(),
                window_id: Some("w1".to_owned()),
                action: "show".to_owned(),
                ..ControlRequest::default()
            },
        )
        .expect("show succeeds");
    driver.fail_hide.store(true, Ordering::SeqCst);
    let err = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/desk".to_owned(),
                window_id: Some("w1".to_owned()),
                action: "hide".to_owned(),
                ..ControlRequest::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.code, "failed");
    assert!(manager.info_by_label(&opened.label).unwrap().visible);
}

fn phys_mon(
    id: &str,
    primary: bool,
    bounds: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
    scale: f64,
) -> PhysicalMonitor {
    PhysicalMonitor {
        id: id.to_owned(),
        monitor_key: format!("{},{}:{}x{}", bounds.0, bounds.1, bounds.2, bounds.3),
        name: Some(id.to_owned()),
        primary,
        bounds,
        work,
        scale,
    }
}

#[test]
fn mixed_dpi_100_primary_with_150_right_secondary_keeps_drag_continuous_without_overlap() {
    let monitors = vec![
        phys_mon("primary-100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
        phys_mon("right-150", false, (1920, 0, 2560, 1600), (1920, 0, 2560, 1540), 1.5),
    ];
    let space = DisplaySpace::from_monitors(&monitors);
    let areas = space.work_areas();
    assert_eq!(areas.len(), 2);
    assert!((areas[0].bounds_x - 0.0).abs() < 1e-6);
    assert!((areas[0].bounds_width - 1920.0).abs() < 1e-6);
    assert!((areas[1].bounds_x - 1920.0).abs() < 1e-6);
    assert!((areas[1].bounds_width - 2560.0 / 1.5).abs() < 1e-6);

    let cursor_on_secondary = space.physical_to_logical(2220.0, 150.0);
    assert!((cursor_on_secondary.0 - 2120.0).abs() < 1e-6);
    assert!((cursor_on_secondary.1 - 100.0).abs() < 1e-6);
    let anchored = resolve_window_position(
        None,
        Some("cursor"),
        None,
        (300.0, 200.0),
        Some(cursor_on_secondary),
        &areas,
    )
    .unwrap();
    assert!(anchored.0 >= 1920.0);

    let before_edge = space.physical_to_logical(1919.0, 0.0);
    let after_edge = space.physical_to_logical(1921.0, 0.0);
    assert!((before_edge.0 - 1919.0).abs() < 1e-6);
    assert!((after_edge.0 - (1920.0 + 1.0 / 1.5)).abs() < 1e-6);
    assert!(after_edge.0 > before_edge.0);
    assert!((after_edge.0 - before_edge.0) < 3.0);

    let entering_secondary = plan_window_bounds_update(
        &space,
        PhysicalBounds { x: 1800, y: 100, width: 320, height: 200 },
        1.0,
        Some((1950.0, 100.0)),
        None,
        (320.0, 200.0),
    )
    .unwrap();
    assert_eq!(
        entering_secondary,
        PhysicalBounds {
            x: 1920 + ((30.0f64) * 1.5).round() as i32,
            y: 150,
            width: 480,
            height: 300,
        }
    );

    let moved_in_secondary = plan_window_bounds_update(
        &space,
        entering_secondary,
        1.5,
        Some((1951.0, 100.0)),
        None,
        (320.0, 200.0),
    )
    .unwrap();
    assert_eq!(moved_in_secondary.x, 1920 + ((31.0f64) * 1.5).round() as i32);
    assert_eq!(moved_in_secondary.y, 150);
    assert_eq!((moved_in_secondary.width, moved_in_secondary.height), (480, 300));

    let back_to_primary = plan_window_bounds_update(
        &space,
        moved_in_secondary,
        1.5,
        Some((1500.0, 100.0)),
        None,
        (320.0, 200.0),
    )
    .unwrap();
    assert_eq!(back_to_primary, PhysicalBounds { x: 1500, y: 100, width: 320, height: 200 });
}

#[test]
fn mixed_dpi_150_primary_with_100_right_secondary_has_no_gap_and_round_trips() {
    let monitors = vec![
        phys_mon("primary-150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
        phys_mon("right-100", false, (2560, 0, 1920, 1080), (2560, 0, 1920, 1040), 1.0),
    ];
    let space = DisplaySpace::from_monitors(&monitors);
    let areas = space.work_areas();
    let expected_right_x = 2560.0 / 1.5;
    assert!((areas[1].bounds_x - expected_right_x).abs() < 1e-6);

    let before_edge = space.physical_to_logical(2559.0, 0.0);
    let after_edge = space.physical_to_logical(2561.0, 0.0);
    assert!(after_edge.0 > before_edge.0);
    assert!((after_edge.0 - before_edge.0) < 3.0);

    for &(px, py) in &[(150, 300), (2550, 150), (2560, 0), (2860, 240), (4400, 900)] {
        let (lx, ly) = space.physical_to_logical(f64::from(px), f64::from(py));
        let (back_x, back_y, _) = space.logical_to_physical(lx, ly);
        assert!((back_x - px).abs() <= 1, "px mismatch for ({px},{py}): got {back_x}");
        assert!((back_y - py).abs() <= 1, "py mismatch for ({px},{py}): got {back_y}");
    }
}

#[test]
fn mixed_dpi_left_and_top_negative_origin_secondaries_round_trip_and_drag_smoothly() {
    let left_monitors = vec![
        phys_mon("primary-150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
        phys_mon("left-100", false, (-1920, 0, 1920, 1080), (-1920, 0, 1920, 1040), 1.0),
    ];
    let left_space = DisplaySpace::from_monitors(&left_monitors);
    let left_areas = left_space.work_areas();
    assert!((left_areas[1].bounds_x - (-1920.0)).abs() < 1e-6);
    assert!((left_areas[1].bounds_x + left_areas[1].bounds_width - 0.0).abs() < 1e-6);
    let (px, py, scale) = left_space.logical_to_physical(-400.0, 120.0);
    assert_eq!((px, py), (-400, 120));
    assert!((scale - 1.0).abs() < 1e-6);

    let left_scaled_monitors = vec![
        phys_mon("primary-100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
        phys_mon("left-150", false, (-2560, 0, 2560, 1600), (-2560, 0, 2560, 1540), 1.5),
    ];
    let left_scaled_space = DisplaySpace::from_monitors(&left_scaled_monitors);
    let left_scaled_areas = left_scaled_space.work_areas();
    assert!((left_scaled_areas[1].bounds_x - (-2560.0 / 1.5)).abs() < 1e-6);
    let (lpx, lpy, lscale) = left_scaled_space.logical_to_physical(-100.0, 200.0);
    assert_eq!((lpx, lpy), (-150, 300));
    assert!((lscale - 1.5).abs() < 1e-6);
    let back = left_scaled_space.physical_to_logical(-150.0, 300.0);
    assert!((back.0 - (-100.0)).abs() < 1e-6);
    assert!((back.1 - 200.0).abs() < 1e-6);

    let top_monitors = vec![
        phys_mon("primary-150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
        phys_mon("top-100", false, (320, -1080, 1920, 1080), (320, -1080, 1920, 1040), 1.0),
    ];
    let top_space = DisplaySpace::from_monitors(&top_monitors);
    let top_areas = top_space.work_areas();
    assert!((top_areas[1].bounds_y - (-1080.0)).abs() < 1e-6);
    assert!((top_areas[1].bounds_y + top_areas[1].bounds_height - 0.0).abs() < 1e-6);
    let (tpx, tpy, tscale) = top_space.logical_to_physical(top_areas[1].bounds_x + 200.0, -300.0);
    assert_eq!((tpx, tpy), (520, -300));
    assert!((tscale - 1.0).abs() < 1e-6);
    let top_back = top_space.physical_to_logical(520.0, -300.0);
    assert!((top_back.0 - (top_areas[1].bounds_x + 200.0)).abs() < 1e-6);
    assert!((top_back.1 - (-300.0)).abs() < 1e-6);

    let cross_to_top = plan_window_bounds_update(
        &top_space,
        PhysicalBounds { x: 450, y: 150, width: 480, height: 300 },
        1.5,
        Some((top_areas[1].bounds_x + 100.0, -400.0)),
        None,
        (320.0, 200.0),
    )
    .unwrap();
    assert_eq!(cross_to_top, PhysicalBounds { x: 420, y: -400, width: 320, height: 200 });
}
