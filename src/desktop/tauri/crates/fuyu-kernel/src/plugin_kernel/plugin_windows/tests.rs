use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use plugin_base::Timing;
use serde_json::{json, Value};

use super::{
    carry::{host_wait, CLAIM_WAIT},
    coords::{
        classify_window_resize, logical_size_from_physical, physical_size_for_scale,
        plan_window_bounds_for_scale, plan_window_bounds_update, plan_window_move_preserving_size,
        resolve_resized_logical_size, DisplaySpace, ExpectedPhysicalSizes, PhysicalBounds,
        PhysicalMonitor,
    },
    hit_test::{resolve_window_position, DisplayWorkArea, InteractiveRect, MAX_INTERACTIVE_RECTS},
    window_url, window_url_with_options, ControlRequest, CreateWindow, PluginWindowInfo, PluginWindowOpenSpec,
    WindowDriver, WindowManager, WindowPatch, MAX_PER_PLUGIN, MAX_TOTAL,
};

#[derive(Default)]
struct FakeDriver {
    open_labels: Mutex<BTreeSet<String>>,
    created: Mutex<usize>,
    updated: Mutex<usize>,
    never_activates: Mutex<BTreeSet<String>>,
    brought_forward: Mutex<Vec<String>>,
    watched: Mutex<Vec<String>>,
    repeated: Mutex<Vec<String>>,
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

    fn takes_focus_when_clicked(&self, label: &str) -> bool {
        !self.never_activates.lock().unwrap_or_else(PoisonError::into_inner).contains(label)
    }

    fn watched(&self) -> Vec<String> {
        self.watched.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn take_repeated(&self) -> Vec<String> {
        std::mem::take(&mut self.repeated.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn brought_forward(&self) -> Vec<String> {
        self.brought_forward.lock().unwrap_or_else(PoisonError::into_inner).clone()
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

    fn update(&self, label: &str, patch: &WindowPatch) -> Result<(), String> {
        if !self.is_open(label) {
            return Err("missing".into());
        }
        if patch.focusable.is_some() || patch.non_activating.is_some() {
            let mut never = self.never_activates.lock().unwrap_or_else(PoisonError::into_inner);
            if patch.effective_focusable && !patch.effective_non_activating {
                never.remove(label);
            } else {
                never.insert(label.to_owned());
            }
        }
        *self.updated.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Ok(())
    }

    fn show(&self, label: &str, focusable: bool) -> Result<(), String> {
        if !focusable {
            self.never_activates.lock().unwrap_or_else(PoisonError::into_inner).insert(label.to_owned());
        }
        self.is_open(label).then_some(()).ok_or_else(|| "missing".into())
    }

    fn hide(&self, label: &str) -> Result<(), String> {
        self.is_open(label).then_some(()).ok_or_else(|| "missing".into())
    }

    fn focus(&self, label: &str) -> Result<(), String> {
        self.brought_forward.lock().unwrap_or_else(PoisonError::into_inner).push(label.to_owned());
        self.is_open(label).then_some(()).ok_or_else(|| "missing".into())
    }

    fn close(&self, label: &str) {
        self.open_labels.lock().unwrap_or_else(PoisonError::into_inner).remove(label);
    }

    fn watch_pointer(&self, spec: &CreateWindow) {
        self.watched.lock().unwrap_or_else(PoisonError::into_inner).push(spec.label.clone());
    }

    fn repeat_state(&self, info: &PluginWindowInfo) {
        self.repeated.lock().unwrap_or_else(PoisonError::into_inner).push(info.label.clone());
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
        revision: None,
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
        fn watch_pointer(&self, _spec: &CreateWindow) {}
        fn repeat_state(&self, _info: &PluginWindowInfo) {}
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

    let entering_secondary_step1 = plan_window_bounds_update(
        &space,
        PhysicalBounds { x: 1800, y: 100, width: 320, height: 200 },
        1.0,
        Some((1950.0, 100.0)),
        None,
        (320.0, 200.0),
    )
    .unwrap();
    assert_eq!(
        entering_secondary_step1,
        PhysicalBounds {
            x: 1920 + ((30.0f64) * 1.5).round() as i32,
            y: 150,
            width: 320,
            height: 200,
        }
    );

    let entering_secondary = plan_window_bounds_update(
        &space,
        entering_secondary_step1,
        1.5,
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
        1.0,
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
        1.0,
        Some((top_areas[1].bounds_x + 100.0, -400.0)),
        None,
        (320.0, 200.0),
    )
    .unwrap();
    assert_eq!(cross_to_top, PhysicalBounds { x: 420, y: -400, width: 320, height: 200 });
    assert_eq!(
        plan_window_bounds_for_scale(&top_space, (top_areas[1].bounds_x + 100.0, -400.0), (320.0, 200.0), 1.5),
        PhysicalBounds { x: 420, y: -400, width: 480, height: 300 }
    );
}

fn monitor_scale_for_phys_rect(monitors: &[PhysicalMonitor], rect: PhysicalBounds) -> f64 {
    let r_left = i64::from(rect.x);
    let r_top = i64::from(rect.y);
    let r_right = r_left + i64::from(rect.width.max(1));
    let r_bottom = r_top + i64::from(rect.height.max(1));
    let mut best_area = 0i64;
    let mut best_scale = None;
    for m in monitors {
        let m_left = i64::from(m.bounds.0);
        let m_top = i64::from(m.bounds.1);
        let m_right = m_left + i64::from(m.bounds.2.max(1));
        let m_bottom = m_top + i64::from(m.bounds.3.max(1));
        let ox = (r_right.min(m_right) - r_left.max(m_left)).max(0);
        let oy = (r_bottom.min(m_bottom) - r_top.max(m_top)).max(0);
        let area = ox * oy;
        if area > best_area {
            best_area = area;
            best_scale = Some(m.scale);
        }
    }
    best_scale.unwrap_or_else(|| {
        let space = DisplaySpace::from_monitors(monitors);
        space.scale_at_physical(
            f64::from(rect.x) + f64::from(rect.width) * 0.5,
            f64::from(rect.y) + f64::from(rect.height) * 0.5,
        )
    })
}

fn assert_displays_non_overlapping(space: &DisplaySpace) {
    let displays = space.displays();
    for i in 0..displays.len() {
        for j in (i + 1)..displays.len() {
            let a = &displays[i];
            let b = &displays[j];
            let ox = (a.logical_x + a.logical_width).min(b.logical_x + b.logical_width)
                - a.logical_x.max(b.logical_x);
            let oy = (a.logical_y + a.logical_height).min(b.logical_y + b.logical_height)
                - a.logical_y.max(b.logical_y);
            assert!(
                ox <= 1e-6 || oy <= 1e-6,
                "displays {} and {} overlap: ox={ox}, oy={oy}, a=({}, {}, {}, {}), b=({}, {}, {}, {})",
                a.id,
                b.id,
                a.logical_x,
                a.logical_y,
                a.logical_width,
                a.logical_height,
                b.logical_x,
                b.logical_y,
                b.logical_width,
                b.logical_height,
            );
        }
    }
}

struct CrossSeamLayout {
    name: &'static str,
    monitors: Vec<PhysicalMonitor>,
    horizontal: bool,
    start: f64,
    end: f64,
    fixed_other: f64,
}

#[test]
fn mixed_dpi_cross_seam_drag_ten_round_trips_keeps_logical_size_and_monotonic_coords() {
    let layouts = vec![
        CrossSeamLayout {
            name: "primary-150-right-100",
            monitors: vec![
                phys_mon("p150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
                phys_mon("r100", false, (2560, 0, 1920, 1080), (2560, 0, 1920, 1040), 1.0),
            ],
            horizontal: true,
            start: 1200.0,
            end: 2100.0,
            fixed_other: 120.0,
        },
        CrossSeamLayout {
            name: "primary-100-right-150",
            monitors: vec![
                phys_mon("p100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
                phys_mon("r150", false, (1920, 0, 2560, 1600), (1920, 0, 2560, 1540), 1.5),
            ],
            horizontal: true,
            start: 1400.0,
            end: 2300.0,
            fixed_other: 120.0,
        },
        CrossSeamLayout {
            name: "left-150-primary-100",
            monitors: vec![
                phys_mon("p100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
                phys_mon("l150", false, (-2560, 0, 2560, 1600), (-2560, 0, 2560, 1540), 1.5),
            ],
            horizontal: true,
            start: -500.0,
            end: 400.0,
            fixed_other: 120.0,
        },
        CrossSeamLayout {
            name: "top-150-primary-100",
            monitors: vec![
                phys_mon("p100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
                phys_mon("t150", false, (0, -1600, 2560, 1600), (0, -1600, 2560, 1540), 1.5),
            ],
            horizontal: false,
            start: -400.0,
            end: 300.0,
            fixed_other: 200.0,
        },
    ];

    let initial_size = (400.0, 240.0);
    let step = 8.0;

    for resizable in [false, true] {
        for layout in &layouts {
            let name = layout.name;
            let monitors = &layout.monitors;
            let horizontal = layout.horizontal;
            let start = layout.start;
            let end = layout.end;
            let fixed_other = layout.fixed_other;
            let space = DisplaySpace::from_monitors(monitors);
            let init_pos = if horizontal { (start, fixed_other) } else { (fixed_other, start) };
            let (ix, iy, init_scale) = space.logical_to_physical(init_pos.0, init_pos.1);
            let mut phys = PhysicalBounds {
                x: ix,
                y: iy,
                width: physical_size_for_scale(initial_size, init_scale).0,
                height: physical_size_for_scale(initial_size, init_scale).1,
            };
            let mut window_scale = monitor_scale_for_phys_rect(monitors, phys);
            let mut stored_logical_size = initial_size;

            let apply_step = |phys: &mut PhysicalBounds,
                              window_scale: &mut f64,
                              stored: &mut (f64, f64),
                              target: PhysicalBounds,
                              programmatic: bool| {
                let next_scale = monitor_scale_for_phys_rect(monitors, target);
                let old_size = (phys.width, phys.height);
                let dpi_changed = (next_scale - *window_scale).abs() > 1e-6;
                if dpi_changed {
                    let ratio = next_scale / *window_scale;
                    *window_scale = next_scale;
                    *phys = PhysicalBounds {
                        x: target.x,
                        y: target.y,
                        width: (f64::from(target.width) * ratio).round().max(1.0) as u32,
                        height: (f64::from(target.height) * ratio).round().max(1.0) as u32,
                    };
                    if let Some(updated) = resolve_resized_logical_size(
                        resizable,
                        programmatic || dpi_changed,
                        *stored,
                        phys.width,
                        phys.height,
                        *window_scale,
                    ) {
                        *stored = updated;
                    }
                } else {
                    *phys = target;
                    if (phys.width, phys.height) != old_size {
                        if let Some(updated) = resolve_resized_logical_size(
                            resizable,
                            programmatic,
                            *stored,
                            phys.width,
                            phys.height,
                            *window_scale,
                        ) {
                            *stored = updated;
                        }
                    }
                }
            };

            for round in 0..10 {
                for forward in [true, false] {
                    let mut prev_axis: Option<f64> = None;
                    let steps = ((end - start) / step).round() as i32;
                    for s in 0..=steps {
                        let axis = if forward {
                            start + f64::from(s) * step
                        } else {
                            end - f64::from(s) * step
                        };
                        let next_pos = if horizontal { (axis, fixed_other) } else { (fixed_other, axis) };
                        let planned_1 = plan_window_bounds_update(
                            &space,
                            phys,
                            window_scale,
                            Some(next_pos),
                            None,
                            stored_logical_size,
                        )
                        .unwrap();
                        apply_step(&mut phys, &mut window_scale, &mut stored_logical_size, planned_1, true);

                        let planned_2 = plan_window_bounds_update(
                            &space,
                            phys,
                            window_scale,
                            Some(next_pos),
                            None,
                            stored_logical_size,
                        )
                        .unwrap();
                        if phys != planned_2 {
                            apply_step(&mut phys, &mut window_scale, &mut stored_logical_size, planned_2, true);
                        }

                        assert!(
                            (stored_logical_size.0 - initial_size.0).abs() < 1e-6
                                && (stored_logical_size.1 - initial_size.1).abs() < 1e-6,
                            "{name} resizable={resizable} round {round} forward={forward} axis={axis}: logical size drifted to {stored_logical_size:?}"
                        );
                        let expected_phys = physical_size_for_scale(initial_size, window_scale);
                        assert_eq!(
                            (phys.width, phys.height),
                            expected_phys,
                            "{name} resizable={resizable} round {round} forward={forward} axis={axis}: physical size mismatch at scale {window_scale}"
                        );

                        let reported = space.physical_to_logical(f64::from(phys.x), f64::from(phys.y));
                        let reported_axis = if horizontal { reported.0 } else { reported.1 };
                        if let Some(prev) = prev_axis {
                            if forward {
                                assert!(
                                    reported_axis >= prev - 1e-6 && reported_axis - prev <= step + 2.0,
                                    "{name} resizable={resizable} round {round} forward jump: {prev} -> {reported_axis}"
                                );
                            } else {
                                assert!(
                                    reported_axis <= prev + 1e-6 && prev - reported_axis <= step + 2.0,
                                    "{name} resizable={resizable} round {round} backward jump: {prev} -> {reported_axis}"
                                );
                            }
                        }
                        prev_axis = Some(reported_axis);
                    }
                }
            }
        }
    }

    assert_eq!(resolve_resized_logical_size(false, false, (400.0, 240.0), 500, 300, 1.5), None);
    assert_eq!(resolve_resized_logical_size(true, true, (400.0, 240.0), 500, 300, 1.5), None);
    assert_eq!(resolve_resized_logical_size(true, false, (400.0, 240.0), 600, 360, 1.5), None);
    assert_eq!(resolve_resized_logical_size(true, false, (400.0, 240.0), 601, 359, 1.5), None);
    let user_resized = resolve_resized_logical_size(true, false, (400.0, 240.0), 750, 450, 1.5).unwrap();
    assert_eq!(user_resized, logical_size_from_physical(750, 450, 1.5));
    assert!((user_resized.0 - 500.0).abs() < 1e-9 && (user_resized.1 - 300.0).abs() < 1e-9);
}

#[test]
fn three_and_four_mixed_dpi_displays_never_overlap_and_round_trip_without_drift() {
    let cases: Vec<(&str, Vec<PhysicalMonitor>)> = vec![
        (
            "three-in-row-left-primary",
            vec![
                phys_mon("a-100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
                phys_mon("b-150", false, (1920, 0, 2560, 1600), (1920, 0, 2560, 1540), 1.5),
                phys_mon("c-200", false, (4480, 0, 3840, 2160), (4480, 0, 3840, 2080), 2.0),
            ],
        ),
        (
            "three-in-row-center-primary",
            vec![
                phys_mon("left-100", false, (-1920, 0, 1920, 1080), (-1920, 0, 1920, 1040), 1.0),
                phys_mon("center-150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
                phys_mon("right-200", false, (2560, 0, 3840, 2160), (2560, 0, 3840, 2080), 2.0),
            ],
        ),
        (
            "l-shape-mixed-dpi",
            vec![
                phys_mon("primary-150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
                phys_mon("top-100", false, (0, -1080, 2560, 1080), (0, -1080, 2560, 1040), 1.0),
                phys_mon("right-100", false, (2560, -400, 1920, 2000), (2560, -400, 1920, 1960), 1.0),
            ],
        ),
        (
            "four-displays-two-below-hidpi",
            vec![
                phys_mon("a-100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
                phys_mon("b-200", false, (1920, 0, 3840, 2160), (1920, 0, 3840, 2080), 2.0),
                phys_mon("c-100", false, (1920, 2160, 1920, 1080), (1920, 2160, 1920, 1040), 1.0),
                phys_mon("e-100", false, (3840, 2160, 1920, 1080), (3840, 2160, 1920, 1040), 1.0),
            ],
        ),
    ];

    for (name, monitors) in cases {
        let space = DisplaySpace::from_monitors(&monitors);
        assert_displays_non_overlapping(&space);
        for d in space.displays() {
            let (bx, by, bw, bh) = d.phys_bounds;
            let phys_samples = [
                (bx + 1, by + 1),
                (bx + bw / 2, by + bh / 2),
                (bx + bw - 2, by + bh - 2),
            ];
            for (px0, py0) in phys_samples {
                let mut cur_x = px0;
                let mut cur_y = py0;
                for _ in 0..10 {
                    let (lx, ly) = space.physical_to_logical(f64::from(cur_x), f64::from(cur_y));
                    let (nx, ny, _) = space.logical_to_physical(lx, ly);
                    assert!(
                        (nx - px0).abs() <= 1 && (ny - py0).abs() <= 1,
                        "{name} display {}: P->L->P drifted from ({px0},{py0}) to ({nx},{ny})",
                        d.id
                    );
                    cur_x = nx;
                    cur_y = ny;
                }
            }
            let logical_samples = [
                (d.logical_x + 1.0, d.logical_y + 1.0),
                (d.logical_x + d.logical_width * 0.5, d.logical_y + d.logical_height * 0.5),
                (d.logical_x + d.logical_width - 0.25, d.logical_y + d.logical_height - 0.25),
            ];
            for (lx0, ly0) in logical_samples {
                let (mut px, mut py, _) = space.logical_to_physical(lx0, ly0);
                for _ in 0..10 {
                    let (nlx, nly) = space.physical_to_logical(f64::from(px), f64::from(py));
                    assert!(
                        (nlx - lx0).abs() * d.scale <= 1.0 + 1e-6
                            && (nly - ly0).abs() * d.scale <= 1.0 + 1e-6,
                        "{name} display {}: L->P->L drifted from ({lx0},{ly0}) to ({nlx},{nly})",
                        d.id
                    );
                    let next = space.logical_to_physical(nlx, nly);
                    px = next.0;
                    py = next.1;
                }
            }
        }
    }
}

#[test]
fn single_and_uniform_scale_displays_match_legacy_pixel_for_pixel() {
    let cases: Vec<(&str, f64, Vec<PhysicalMonitor>)> = vec![
        (
            "single-100",
            1.0,
            vec![phys_mon("p", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0)],
        ),
        (
            "single-150",
            1.5,
            vec![phys_mon("p", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5)],
        ),
        (
            "dual-100-with-1px-offset",
            1.0,
            vec![
                phys_mon("p", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
                phys_mon("r", false, (1920, 2, 1920, 1080), (1920, 2, 1920, 1040), 1.0),
            ],
        ),
        (
            "triple-125-with-negative",
            1.25,
            vec![
                phys_mon("l", false, (-2560, 0, 2560, 1440), (-2560, 0, 2560, 1390), 1.25),
                phys_mon("p", true, (0, 0, 2560, 1440), (0, 0, 2560, 1390), 1.25),
                phys_mon("t", false, (0, -1440, 2560, 1440), (0, -1440, 2560, 1390), 1.25),
            ],
        ),
    ];

    for (name, scale, monitors) in cases {
        let space = DisplaySpace::from_monitors(&monitors);
        let areas = space.work_areas();
        for (m, area) in monitors.iter().zip(areas.iter()) {
            assert!((area.bounds_x - f64::from(m.bounds.0) / scale).abs() < 1e-9, "{name}");
            assert!((area.bounds_y - f64::from(m.bounds.1) / scale).abs() < 1e-9, "{name}");
            assert!((area.bounds_width - f64::from(m.bounds.2) / scale).abs() < 1e-9, "{name}");
            assert!((area.bounds_height - f64::from(m.bounds.3) / scale).abs() < 1e-9, "{name}");
            assert!((area.work_x - f64::from(m.work.0) / scale).abs() < 1e-9, "{name}");
            assert!((area.work_y - f64::from(m.work.1) / scale).abs() < 1e-9, "{name}");
            assert!((area.work_width - f64::from(m.work.2) / scale).abs() < 1e-9, "{name}");
            assert!((area.work_height - f64::from(m.work.3) / scale).abs() < 1e-9, "{name}");

            for &(dx, dy) in &[(0, 0), (17, 29), (m.bounds.2 / 2, m.bounds.3 / 2), (m.bounds.2 - 1, m.bounds.3 - 1)] {
                let px = m.bounds.0 + dx;
                let py = m.bounds.1 + dy;
                let (lx, ly) = space.physical_to_logical(f64::from(px), f64::from(py));
                assert!((lx - f64::from(px) / scale).abs() < 1e-9, "{name}");
                assert!((ly - f64::from(py) / scale).abs() < 1e-9, "{name}");
                let (back_x, back_y, out_scale) = space.logical_to_physical(lx, ly);
                assert_eq!((back_x, back_y), ((lx * scale).round() as i32, (ly * scale).round() as i32), "{name}");
                assert!((out_scale - scale).abs() < 1e-9, "{name}");
            }
        }
    }
}

#[test]
fn update_commits_new_logical_size_before_driver_update_and_rolls_back_on_error() {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    struct InspectUpdateDriver {
        manager: Arc<WindowManager>,
        seen_size_during_update: Mutex<Option<(f64, f64)>>,
        fail_update: AtomicBool,
    }

    impl WindowDriver for InspectUpdateDriver {
        fn exists(&self, _label: &str) -> bool {
            true
        }
        fn create(&self, _spec: &CreateWindow) -> Result<(), String> {
            Ok(())
        }
        fn update(&self, label: &str, _patch: &WindowPatch) -> Result<(), String> {
            if let Some(info) = self.manager.info_by_label(label) {
                *self.seen_size_during_update.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((info.width, info.height));
            }
            if self.fail_update.load(Ordering::SeqCst) {
                Err("update failed".to_owned())
            } else {
                Ok(())
            }
        }
        fn show(&self, _label: &str, _focusable: bool) -> Result<(), String> {
            Ok(())
        }
        fn hide(&self, _label: &str) -> Result<(), String> {
            Ok(())
        }
        fn focus(&self, _label: &str) -> Result<(), String> {
            Ok(())
        }
        fn close(&self, _label: &str) {}
        fn watch_pointer(&self, _spec: &CreateWindow) {}
        fn repeat_state(&self, _info: &PluginWindowInfo) {}
    }

    let manager = Arc::new(WindowManager::new());
    let driver = InspectUpdateDriver {
        manager: Arc::clone(&manager),
        seen_size_during_update: Mutex::new(None),
        fail_update: AtomicBool::new(false),
    };
    let mut s = spec("@alice/resize", "w1", "overlay");
    s.width = 400.0;
    s.height = 240.0;
    s.resizable = Some(true);
    let opened = manager.open(&driver, s).unwrap();

    let (updated, _) = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/resize".into(),
                window_id: Some("w1".into()),
                action: "update".into(),
                x: Some(1800.0),
                y: Some(100.0),
                width: Some(500.0),
                height: Some(300.0),
                ..ControlRequest::default()
            },
        )
        .unwrap();
    assert_eq!(
        *driver.seen_size_during_update.lock().unwrap_or_else(PoisonError::into_inner),
        Some((500.0, 300.0))
    );
    let updated = updated.unwrap();
    assert_eq!((updated.width, updated.height), (500.0, 300.0));

    driver.fail_update.store(true, Ordering::SeqCst);
    let err = manager
        .control(
            &driver,
            ControlRequest {
                plugin_id: "@alice/resize".into(),
                window_id: Some("w1".into()),
                action: "update".into(),
                width: Some(640.0),
                height: Some(360.0),
                ..ControlRequest::default()
            },
        )
        .unwrap_err();
    assert_eq!(err.code, "failed");
    let rolled_back = manager.info_by_label(&opened.label).unwrap();
    assert_eq!((rolled_back.width, rolled_back.height), (500.0, 300.0));
}

#[test]
fn resizable_window_move_and_resize_across_150_to_100_seam_keeps_target_size_when_events_are_buffered() {
    let monitors = vec![
        phys_mon("p150", true, (0, 0, 2560, 1600), (0, 0, 2560, 1540), 1.5),
        phys_mon("r100", false, (2560, 0, 1920, 1080), (2560, 0, 1920, 1040), 1.0),
    ];
    let space = DisplaySpace::from_monitors(&monitors);

    let mut phys = PhysicalBounds { x: 1800, y: 150, width: 600, height: 360 };
    let mut window_scale = 1.5;
    let target_pos = (1800.0, 100.0);
    let target_size = (500.0, 300.0);
    let mut stored_logical_size = target_size;
    let mut expected = ExpectedPhysicalSizes::default();
    let mut buffered_resized: Vec<(u32, u32)> = Vec::new();
    let mut buffered_sfc: Vec<(u32, u32)> = Vec::new();

    let move_target = plan_window_move_preserving_size(&space, phys, target_pos);
    assert_eq!((move_target.width, move_target.height), (600, 360));
    let next_scale_1 = monitor_scale_for_phys_rect(&monitors, move_target);
    if (next_scale_1 - window_scale).abs() > 1e-6 {
        let ratio = next_scale_1 / window_scale;
        window_scale = next_scale_1;
        phys = PhysicalBounds {
            x: move_target.x,
            y: move_target.y,
            width: (f64::from(move_target.width) * ratio).round().max(1.0) as u32,
            height: (f64::from(move_target.height) * ratio).round().max(1.0) as u32,
        };
        buffered_sfc.push((phys.width, phys.height));
        buffered_resized.push((phys.width, phys.height));
        expected.record(phys.width, phys.height);
    } else {
        phys = move_target;
    }

    let target_2 = plan_window_bounds_update(
        &space,
        phys,
        window_scale,
        Some(target_pos),
        Some(target_size),
        stored_logical_size,
    )
    .unwrap();
    assert_eq!((target_2.width, target_2.height), (500, 300));
    expected.record(target_2.width, target_2.height);
    if (target_2.width, target_2.height) != (phys.width, phys.height) {
        buffered_resized.push((target_2.width, target_2.height));
    }
    phys = target_2;

    assert!(!buffered_resized.contains(&(750, 450)));

    for (ev_w, ev_h) in buffered_resized {
        if let Some(updated) = classify_window_resize(
            &mut expected,
            true,
            stored_logical_size,
            ev_w,
            ev_h,
            window_scale,
        ) {
            stored_logical_size = updated;
        }
        assert!(
            (stored_logical_size.0 - 500.0).abs() < 1e-6 && (stored_logical_size.1 - 300.0).abs() < 1e-6,
            "buffered Resized({ev_w}, {ev_h}) corrupted logical size to {stored_logical_size:?}"
        );
    }
    for (sfc_w, sfc_h) in buffered_sfc {
        expected.record(sfc_w, sfc_h);
    }

    assert_eq!(window_scale, 1.0);
    assert_eq!((phys.width, phys.height), (500, 300));

    expected.record(500, 300);
    let user_drag = classify_window_resize(
        &mut expected,
        true,
        stored_logical_size,
        620,
        380,
        window_scale,
    );
    assert_eq!(user_drag, Some((620.0, 380.0)));
}

#[test]
fn non_aligned_multi_display_gap_clamps_to_selected_display_and_shared_edges_stay_continuous() {
    let monitors = vec![
        phys_mon("a-100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
        phys_mon("b-200", false, (1920, 0, 3840, 2160), (1920, 0, 3840, 2080), 2.0),
        phys_mon("c-100", false, (1920, 2160, 1920, 1080), (1920, 2160, 1920, 1040), 1.0),
        phys_mon("e-100", false, (3840, 2160, 1920, 1080), (3840, 2160, 1920, 1040), 1.0),
    ];
    let space = DisplaySpace::from_monitors(&monitors);

    let in_any_monitor = |px: i32, py: i32| {
        monitors.iter().any(|m| {
            px >= m.bounds.0
                && px < m.bounds.0 + m.bounds.2
                && py >= m.bounds.1
                && py < m.bounds.1 + m.bounds.3
        })
    };

    let (gx, gy, _) = space.logical_to_physical(4000.0, 900.0);
    assert!(
        in_any_monitor(gx, gy),
        "gap point (4000, 900) mapped outside all physical monitors: ({gx}, {gy})"
    );
    assert_eq!((gx, gy), (5759, 1800));

    for step in 0..=40 {
        let ly = 1200.0 - f64::from(step) * 10.0;
        let (px, py, _) = space.logical_to_physical(4000.0, ly);
        assert!(
            in_any_monitor(px, py),
            "drag from E into gap at y={ly} mapped outside all monitors: ({px}, {py})"
        );
    }

    let mut prev_y: Option<f64> = None;
    for step in 0..=40 {
        let ly = 1240.0 - f64::from(step) * 8.0;
        let (px, py, _) = space.logical_to_physical(2400.0, ly);
        assert!(in_any_monitor(px, py));
        let (_, back_y) = space.physical_to_logical(f64::from(px), f64::from(py));
        if let Some(prev) = prev_y {
            assert!(back_y <= prev + 1e-6 && prev - back_y <= 10.0, "C->B seam jump: {prev} -> {back_y}");
        }
        prev_y = Some(back_y);
    }

    let mut prev_x: Option<f64> = None;
    for step in 0..=40 {
        let lx = 3680.0 + f64::from(step) * 8.0;
        let (px, py, _) = space.logical_to_physical(lx, 1500.0);
        assert!(in_any_monitor(px, py));
        let (back_x, _) = space.physical_to_logical(f64::from(px), f64::from(py));
        if let Some(prev) = prev_x {
            assert!(back_x >= prev - 1e-6 && back_x - prev <= 10.0, "C->E seam jump: {prev} -> {back_x}");
        }
        prev_x = Some(back_x);
    }

    let (gap2_x, gap2_y, _) = space.logical_to_physical(500.0, 1500.0);
    assert!(
        in_any_monitor(gap2_x, gap2_y),
        "interior gap point (500, 1500) must clamp into nearest display: ({gap2_x}, {gap2_y})"
    );
}

#[test]
fn off_screen_coordinates_extrapolate_and_round_trip_while_interior_gaps_clamp() {
    let single = DisplaySpace::from_monitors(&[phys_mon(
        "p150",
        true,
        (0, 0, 2560, 1600),
        (0, 0, 2560, 1540),
        1.5,
    )]);
    let (px, py, scale) = single.logical_to_physical(-100.0, 50.0);
    assert_eq!((px, py), (-150, 75));
    assert!((scale - 1.5).abs() < 1e-9);

    for &(lx, ly) in &[(-100.0, 50.0), (50.0, -80.0), (1850.0, 200.0), (400.0, 1200.0)] {
        let (ox, oy, _) = single.logical_to_physical(lx, ly);
        let (back_x, back_y) = single.physical_to_logical(f64::from(ox), f64::from(oy));
        assert!(
            (back_x - lx).abs() * 1.5 <= 1.0 && (back_y - ly).abs() * 1.5 <= 1.0,
            "single-display off-screen L->P->L mismatch for ({lx}, {ly}): phys=({ox}, {oy}), back=({back_x}, {back_y})"
        );
        let (back_px, back_py, _) = single.logical_to_physical(back_x, back_y);
        assert_eq!((back_px, back_py), (ox, oy));
    }

    let multi = DisplaySpace::from_monitors(&[
        phys_mon("a-100", true, (0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0),
        phys_mon("b-200", false, (1920, 0, 3840, 2160), (1920, 0, 3840, 2080), 2.0),
        phys_mon("c-100", false, (1920, 2160, 1920, 1080), (1920, 2160, 1920, 1040), 1.0),
        phys_mon("e-100", false, (3840, 2160, 1920, 1080), (3840, 2160, 1920, 1040), 1.0),
    ]);

    for &(lx, ly) in &[(-120.0, 50.0), (6000.0, 1500.0), (2400.0, -90.0), (3000.0, 2300.0)] {
        let (ox, oy, s) = multi.logical_to_physical(lx, ly);
        let (back_x, back_y) = multi.physical_to_logical(f64::from(ox), f64::from(oy));
        assert!(
            (back_x - lx).abs() * s <= 1.0 && (back_y - ly).abs() * s <= 1.0,
            "multi-display off-screen L->P->L mismatch for ({lx}, {ly}): phys=({ox}, {oy}), back=({back_x}, {back_y})"
        );
        let (back_px, back_py, _) = multi.logical_to_physical(back_x, back_y);
        assert_eq!((back_px, back_py), (ox, oy));
    }

    let (gap_x, gap_y, _) = multi.logical_to_physical(4000.0, 900.0);
    assert_eq!((gap_x, gap_y), (5759, 1800));
}

fn owned(plugin_id: &str, window_id: &str, revision: &str) -> PluginWindowOpenSpec {
    PluginWindowOpenSpec { revision: Some(revision.to_owned()), ..spec(plugin_id, window_id, "overlay") }
}

fn running(ids: &[&str]) -> serde_json::Value {
    ids.iter().map(|id| json!({ "id": id, "state": "loading" })).collect()
}

fn settled(ids: &[&str]) -> serde_json::Value {
    ids.iter().map(|id| json!({ "id": id, "state": "running" })).collect()
}

fn parked_pad(now: Instant) -> (WindowManager, FakeDriver) {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap();
    manager.park(now);
    (manager, driver)
}

#[test]
fn a_window_waits_as_long_as_the_supervisor_may_take_to_bring_the_host_back() {
    let now = Instant::now();
    let (manager, _driver) = parked_pad(now);
    let timing = Timing::default();
    let slowest_restart = timing.stall_backoff(u32::MAX) + timing.busy_patience;
    assert!(manager.expire(now + slowest_restart, &Value::Null).is_empty());
    assert_eq!(manager.expire(now + slowest_restart + Duration::from_secs(60), &Value::Null).len(), 1);
}

#[test]
fn a_host_that_was_ready_and_goes_down_again_gives_its_windows_a_new_wait() {
    let now = Instant::now();
    let (manager, _driver) = parked_pad(now);
    let ready = now + Duration::from_secs(25);
    let down_again = now + Duration::from_secs(35);
    manager.host_ready(ready, &running(&["@ann/notes"]));
    manager.park(down_again);
    assert!(manager.expire(down_again + host_wait() - Duration::from_secs(1), &Value::Null).is_empty());
    manager.park(down_again + Duration::from_secs(5));
    assert_eq!(manager.expire(down_again + host_wait(), &Value::Null).len(), 1);
}

#[test]
fn a_window_waits_for_a_plugin_that_is_still_starting_and_not_for_one_that_settled_without_it() {
    let now = Instant::now();
    let loading = running(&["@ann/notes"]);
    let started = || {
        let (manager, driver) = parked_pad(now);
        manager.host_ready(now, &loading);
        (manager, driver)
    };
    let step = Duration::from_secs(1);

    let (manager, driver) = started();
    assert!(!manager.needs_plugin_states(now + CLAIM_WAIT - step));
    assert!(manager.needs_plugin_states(now + CLAIM_WAIT));
    assert!(manager.expire(now + CLAIM_WAIT, &loading).is_empty());
    assert!(!manager.needs_plugin_states(now + CLAIM_WAIT + step));
    assert!(manager.expire(now + 2 * CLAIM_WAIT, &Value::Null).is_empty(), "a host too busy to answer closes nothing");
    assert_eq!(manager.claim(&driver, "@ann/notes", "1", now + 3 * CLAIM_WAIT).0.len(), 1);

    for state in ["running", "failed", "disabled"] {
        let (manager, _driver) = started();
        assert!(manager.expire(now + CLAIM_WAIT, &loading).is_empty());
        let plugins = json!([{ "id": "@ann/notes", "state": state }]);
        assert!(manager.expire(now + CLAIM_WAIT + step, &plugins).is_empty(), "{state}: the window may be claimed right now");
        assert_eq!(manager.expire(now + 2 * CLAIM_WAIT, &plugins).len(), 1, "{state}");
    }

    let (manager, _driver) = started();
    let waiting = json!([{ "id": "@ann/notes", "state": "waiting" }, { "id": "@bob/clock", "state": "loading" }]);
    assert!(manager.expire(now + CLAIM_WAIT, &waiting).is_empty(), "the service it waits for may still come");
    let stuck = json!([{ "id": "@ann/notes", "state": "waiting" }, { "id": "@bob/clock", "state": "running" }]);
    assert_eq!(manager.expire(now + 2 * CLAIM_WAIT, &stuck).len(), 1);

    let (manager, _driver) = started();
    let mut at = now;
    while at < now + host_wait() - CLAIM_WAIT {
        at += CLAIM_WAIT;
        assert!(manager.expire(at, &loading).is_empty());
    }
    assert_eq!(manager.expire(now + host_wait(), &loading).len(), 1, "but not forever");
}

#[test]
fn a_window_survives_a_host_restart_and_the_plugin_gets_it_back_where_the_user_left_it() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    let first = manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap();
    manager.on_moved("@ann/notes", "pad", &first.label, 640.0, 90.0);
    manager.on_resized("@ann/notes", "pad", &first.label, 500.0, 410.0);

    assert!(manager.park(now).is_empty());
    assert!(manager.park(now + Duration::from_secs(1)).is_empty());
    assert!(driver.is_open(&first.label));
    assert!(manager.host_ready(now + Duration::from_secs(2), &running(&["@ann/notes"])).is_empty());

    let back = manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap();
    assert_eq!(back.label, first.label);
    assert_eq!((back.width, back.height, back.x, back.y), (500.0, 410.0, Some(640.0), Some(90.0)));
    assert!(!back.focused);
    assert_eq!((driver.created_count(), driver.updated_count()), (1, 0));
    assert!(manager.expire(now + 2 * host_wait(), &running(&[])).is_empty());
}

#[test]
fn a_window_the_plugin_does_not_reopen_is_handed_over_when_the_plugin_runs_again() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    let pad = manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap();
    manager.open(&driver, owned("@bob/clock", "face", "2.0.0")).unwrap();
    manager.park(now);
    manager.host_ready(now, &running(&["@ann/notes", "@bob/clock"]));

    let (kept, outdated) = manager.claim(&driver, "@ann/notes", "1.0.0", now);
    assert_eq!(kept.iter().map(|info| info.label.as_str()).collect::<Vec<_>>(), [pad.label.as_str()]);
    assert!(outdated.is_empty());
    let left: Vec<String> = manager.expire(now + CLAIM_WAIT, &settled(&["@ann/notes", "@bob/clock"])).into_iter().map(|info| info.plugin_id).collect();
    assert_eq!(left, ["@bob/clock"]);
    assert_eq!(manager.list(None).len(), 1);
}

#[test]
fn a_window_waiting_for_the_next_host_belongs_to_nobody_until_its_plugin_takes_it_back() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    let label = manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap().label;
    let owner = Some(("@ann/notes".to_owned(), "pad".to_owned()));
    assert_eq!(manager.owner_of(&label), owner);

    manager.park(now);
    assert_eq!(manager.owner_of(&label), None);
    manager.host_ready(now, &running(&["@ann/notes"]));
    assert_eq!(manager.owner_of(&label), None);
    manager.claim(&driver, "@bob/clock", "1.0.0", now);
    assert_eq!(manager.owner_of(&label), None);
    manager.claim(&driver, "@ann/notes", "1.0.0", now);
    assert_eq!(manager.owner_of(&label), owner);
}

#[test]
fn a_changed_plugin_never_takes_over_the_page_of_its_old_version() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    let old = manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap().label;
    manager.park(now);
    let (kept, outdated) = manager.claim(&driver, "@ann/notes", "1.1.0", now);
    assert!(kept.is_empty());
    assert_eq!(outdated.iter().map(|info| info.label.as_str()).collect::<Vec<_>>(), [old.as_str()]);
    assert_eq!(manager.owner_of(&old), None);

    let next = manager.open(&driver, owned("@ann/notes", "pad", "1.1.0")).unwrap().label;
    manager.park(now);
    let newest = manager.open(&driver, owned("@ann/notes", "pad", "1.2.0")).unwrap().label;
    assert_ne!(newest, next);
    assert!(!driver.is_open(&next));
    assert!(driver.is_open(&newest));
}

#[test]
fn windows_whose_plugin_is_gone_or_whose_host_never_comes_back_are_dropped() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    for plugin in ["@ann/removed", "@ann/disabled", "@ann/waits"] {
        manager.open(&driver, owned(plugin, "w", "1")).unwrap();
    }
    manager.open(&driver, spec("local", "no-revision", "widget")).unwrap();
    let names = |infos: Vec<super::PluginWindowInfo>| infos.into_iter().map(|info| info.plugin_id).collect::<Vec<_>>();
    assert_eq!(names(manager.park(now)), ["local"]);
    let plugins = json!([{ "id": "@ann/disabled", "state": "disabled" }, { "id": "@ann/waits", "state": "waiting" }]);
    assert_eq!(names(manager.host_ready(now, &plugins)), ["@ann/disabled", "@ann/removed"]);
    assert!(manager.has_parked());

    manager.park(now);
    assert!(manager.expire(now + host_wait() - Duration::from_secs(1), &Value::Null).is_empty());
    assert_eq!(names(manager.expire(now + host_wait(), &Value::Null)), ["@ann/waits"]);
    assert!(!manager.has_parked());
}

#[test]
fn windows_waiting_for_their_plugin_do_not_use_up_its_limit() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    for index in 0..MAX_PER_PLUGIN {
        manager.open(&driver, owned("@ann/notes", &format!("old-{index}"), "1")).unwrap();
    }
    manager.park(Instant::now());
    for index in 0..MAX_PER_PLUGIN {
        manager.open(&driver, owned("@ann/notes", &format!("new-{index}"), "1")).unwrap();
    }
    assert_eq!(driver.open_count(), MAX_PER_PLUGIN);
    assert_eq!(manager.open(&driver, owned("@ann/notes", "one-more", "1")).unwrap_err().code, "limit");
}

#[test]
fn an_open_window_does_not_pass_to_another_version_of_its_plugin() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    let old = manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap().label;
    assert_eq!(manager.open(&driver, owned("@ann/notes", "pad", "1.0.0")).unwrap().label, old);
    let next = manager.open(&driver, owned("@ann/notes", "pad", "1.1.0")).unwrap().label;
    assert_ne!(next, old);
    assert!(!driver.is_open(&old));
    assert!(driver.is_open(&next));

    manager.open(&driver, owned("@bob/clock", "face", "1.1.0")).unwrap();
    assert!(manager.claim(&driver, "@ann/notes", "1.1.0", now).1.is_empty());
    let (kept, outdated) = manager.claim(&driver, "@ann/notes", "1.2.0", now);
    assert!(kept.is_empty());
    assert_eq!(outdated.iter().map(|info| info.label.as_str()).collect::<Vec<_>>(), [next.as_str()]);
    assert_eq!(manager.owner_of(&next), None);
    assert_eq!(manager.list(Some("@bob/clock")).len(), 1);
}

#[test]
fn a_window_hidden_before_a_host_restart_can_be_typed_in_once_it_shows_again() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    let label = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap().label;
    let hide = || {
        let request = ControlRequest { plugin_id: "@ann/notes".into(), window_id: Some("pad".into()), action: "hide".into(), ..ControlRequest::default() };
        manager.control(&driver, request).unwrap();
    };
    hide();
    manager.park(now);
    let shown = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap();
    assert!(shown.visible && !shown.focused);
    assert!(driver.brought_forward().is_empty());
    assert!(driver.takes_focus_when_clicked(&label));

    hide();
    manager.park(now);
    assert_eq!(manager.claim(&driver, "@ann/notes", "1", now).0.len(), 1);
    let asked_for = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap();
    assert_eq!(asked_for.label, label);
    assert!(asked_for.focused);
    assert_eq!(driver.brought_forward(), [label.as_str()]);
    assert!(driver.takes_focus_when_clicked(&label));

    let quiet = PluginWindowOpenSpec { non_activating: Some(true), visible: Some(false), ..owned("@ann/notes", "quiet", "1") };
    let quiet_label = manager.open(&driver, quiet.clone()).unwrap().label;
    manager.park(now);
    manager.open(&driver, PluginWindowOpenSpec { visible: Some(true), ..quiet }).unwrap();
    assert!(!driver.takes_focus_when_clicked(&quiet_label));
}

#[test]
fn windows_of_a_plugin_that_sleeps_or_lost_its_trust_close_as_soon_as_the_next_host_is_ready() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let now = Instant::now();
    for plugin in ["@ann/asleep", "@ann/distrusted", "@ann/held", "@ann/worker"] {
        manager.open(&driver, owned(plugin, "w", "1")).unwrap();
    }
    manager.park(now);
    let plugins = json!([
        { "id": "@ann/asleep", "state": "dormant" },
        { "id": "@ann/distrusted", "state": "loading", "tier": "restricted" },
        { "id": "@ann/held", "state": "running", "heldClients": ["plugin-window"] },
        { "id": "@ann/worker", "state": "loading", "tier": "worker" },
    ]);
    let closed: Vec<String> = manager.host_ready(now, &plugins).into_iter().map(|info| info.plugin_id).collect();
    assert_eq!(closed, ["@ann/asleep", "@ann/distrusted", "@ann/held"]);
    assert!(manager.has_parked());
}

fn release(manager: &WindowManager, driver: &dyn WindowDriver, plugin_id: &str) {
    let request = ControlRequest { plugin_id: plugin_id.into(), action: "release".into(), ..ControlRequest::default() };
    let (info, events) = manager.control(driver, request).unwrap();
    assert!(info.is_none() && events.is_empty(), "the plugin is gone, so nobody is told");
}

#[test]
fn windows_of_a_plugin_that_starts_again_on_its_own_wait_for_it_and_then_go_back_to_it() {
    let now = Instant::now();
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    manager.host_ready(now, &settled(&["@ann/notes", "@bob/clock"]));
    let pad = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap();
    let clock = manager.open(&driver, owned("@bob/clock", "face", "1")).unwrap();
    let unmarked = manager.open(&driver, spec("@ann/notes", "loose", "overlay")).unwrap();
    release(&manager, &driver, "@ann/notes");
    assert!(driver.is_open(&pad.label));
    assert!(!driver.is_open(&unmarked.label), "a window nobody can match to a version closes");
    assert!(manager.owner_of(&pad.label).is_none());
    assert!(manager.owner_of(&clock.label).is_some(), "other plugins keep theirs");

    let later = Instant::now() + CLAIM_WAIT;
    assert!(manager.expire(later, &running(&["@ann/notes"])).is_empty(), "it is still starting");
    let (kept, outdated) = manager.claim(&driver, "@ann/notes", "1", later);
    assert_eq!(kept.iter().map(|info| info.label.as_str()).collect::<Vec<_>>(), [pad.label.as_str()]);
    assert!(outdated.is_empty());
    assert!(manager.owner_of(&pad.label).is_some());

    release(&manager, &driver, "@ann/notes");
    assert_eq!(manager.expire(Instant::now() + CLAIM_WAIT, &settled(&["@ann/notes"])).len(), 1, "nobody took it back");
}

#[test]
fn every_new_window_has_its_pointer_watched_once() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let pad = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap().label;
    let desk = manager.open(&driver, PluginWindowOpenSpec { layer: Some("desktop".into()), ..owned("@ann/notes", "desk", "1") }).unwrap().label;
    assert_eq!(driver.watched(), [pad.clone(), desk.clone()]);
    manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap();
    release(&manager, &driver, "@ann/notes");
    manager.claim(&driver, "@ann/notes", "1", Instant::now());
    assert_eq!(driver.watched(), [pad, desk], "a window that stays is still watched");
}

#[test]
fn a_plugin_that_gets_a_window_back_is_told_its_focus_and_pointer_again() {
    let manager = WindowManager::new();
    let driver = FakeDriver::default();
    let pad = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap().label;
    let clock = manager.open(&driver, owned("@bob/clock", "face", "1")).unwrap().label;
    assert!(driver.take_repeated().is_empty(), "a new window reports for itself");

    release(&manager, &driver, "@ann/notes");
    manager.claim(&driver, "@ann/notes", "1", Instant::now());
    assert_eq!(driver.take_repeated(), [pad], "only the windows handed back");

    release(&manager, &driver, "@bob/clock");
    assert_eq!(manager.open(&driver, owned("@bob/clock", "face", "1")).unwrap().label, clock);
    assert_eq!(driver.take_repeated(), [clock], "opening it again takes it back as well");
}

struct ReleasesWhileOpening<'a> {
    manager: &'a WindowManager,
    inner: FakeDriver,
}

impl WindowDriver for ReleasesWhileOpening<'_> {
    fn exists(&self, label: &str) -> bool {
        self.inner.exists(label)
    }
    fn create(&self, spec: &CreateWindow) -> Result<(), String> {
        release(self.manager, &self.inner, &spec.plugin_id);
        let handed_out = self.manager.claim(self, &spec.plugin_id, "1", Instant::now()).0;
        assert!(handed_out.iter().all(|info| info.label != spec.label), "it is not ready to be handed out");
        self.inner.create(spec)
    }
    fn update(&self, label: &str, patch: &WindowPatch) -> Result<(), String> {
        self.inner.update(label, patch)
    }
    fn show(&self, label: &str, focusable: bool) -> Result<(), String> {
        self.inner.show(label, focusable)
    }
    fn hide(&self, label: &str) -> Result<(), String> {
        self.inner.hide(label)
    }
    fn focus(&self, label: &str) -> Result<(), String> {
        self.inner.focus(label)
    }
    fn close(&self, label: &str) {
        self.inner.close(label);
    }
    fn watch_pointer(&self, spec: &CreateWindow) {
        self.inner.watch_pointer(spec);
    }
    fn repeat_state(&self, info: &PluginWindowInfo) {
        self.inner.repeat_state(info);
    }
}

#[test]
fn a_window_that_was_still_opening_when_its_plugin_crashed_waits_for_it_as_well() {
    let manager = WindowManager::new();
    let driver = ReleasesWhileOpening { manager: &manager, inner: FakeDriver::default() };
    let pad = manager.open(&driver, owned("@ann/notes", "pad", "1")).unwrap();
    assert!(manager.owner_of(&pad.label).is_none());
    assert_eq!(manager.claim(&driver, "@ann/notes", "1", Instant::now()).0.len(), 1);

    assert_eq!(manager.open(&driver, spec("@ann/notes", "loose", "overlay")).unwrap_err().code, "peer-gone");
    assert_eq!(driver.inner.open_count(), 1);
}
