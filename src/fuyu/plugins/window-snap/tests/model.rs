use fuyu_system_capture::screen::{Display, Rect};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, Window};
use window_snap::model::{
    DisplayMatch, DisplayTarget, NativeDisplay, PROTECTED_APPS, PlanProblem, RectF, SnapCommand, SnapLayout, arrange,
    detect_layout, display_at_point, display_of, is_effectively_maximized, is_eligible, is_eligible_on, is_protected,
    logical_display, native_display, ordered_displays, pick_display, plan_snap, snap_rect, step_display, to_logical,
    to_native, valid_unit,
};

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

fn bounds(x: i32, y: i32, width: i32, height: i32) -> Bounds {
    Bounds { x, y, width, height }
}

fn display(id: &str, whole: Rect, work: Rect, scale: f32, primary: bool) -> Display {
    Display { id: id.to_owned(), bounds: whole, work_area: work, scale, primary }
}

fn mixed_dpi_displays() -> Vec<Display> {
    vec![
        display("\\\\.\\DISPLAY2", rect(2560, 0, 3840, 2160), rect(2560, 0, 3840, 2088), 1.5, false),
        display("\\\\.\\DISPLAY1", rect(0, 0, 2560, 1440), rect(0, 0, 2560, 1392), 1.0, true),
        display("\\\\.\\DISPLAY3", rect(-1920, 0, 1920, 1080), rect(-1920, 0, 1920, 1040), 1.0, false),
    ]
}

fn arranged_mixed_dpi() -> Vec<NativeDisplay> {
    let mut list: Vec<NativeDisplay> = mixed_dpi_displays().iter().map(|d| native_display(d, false)).collect();
    arrange(&mut list);
    list
}

fn window_at(frame: Bounds) -> Window {
    Window {
        id: 42,
        title: "Draft".to_owned(),
        app: Some(App {
            name: "Notes".to_owned(),
            file: "notes.exe".to_owned(),
            path: "C:\\Program Files\\Notes\\notes.exe".to_owned(),
            own: false,
        }),
        pid: 7,
        bounds: frame,
        minimized: false,
        maximized: false,
    }
}

#[test]
fn snap_layouts_split_the_work_area_without_gaps() {
    let work = RectF::new(0.0, 25.0, 1511.0, 957.0);
    let current = RectF::new(100.0, 100.0, 800.0, 600.0);
    let rect_of = |name: &str| snap_rect(&work, SnapLayout::parse(name).expect("layout"), &current);

    assert_eq!(rect_of("left-half"), RectF::new(0.0, 25.0, 755.0, 957.0));
    assert_eq!(rect_of("right-half"), RectF::new(755.0, 25.0, 756.0, 957.0));
    assert_eq!(rect_of("top-half"), RectF::new(0.0, 25.0, 1511.0, 478.0));
    assert_eq!(rect_of("bottom-half"), RectF::new(0.0, 503.0, 1511.0, 479.0));
    assert_eq!(rect_of("top-left"), RectF::new(0.0, 25.0, 755.0, 478.0));
    assert_eq!(rect_of("top-right"), RectF::new(755.0, 25.0, 756.0, 478.0));
    assert_eq!(rect_of("bottom-left"), RectF::new(0.0, 503.0, 755.0, 479.0));
    assert_eq!(rect_of("bottom-right"), RectF::new(755.0, 503.0, 756.0, 479.0));
    assert_eq!(rect_of("maximize"), work);
    assert_eq!(rect_of("center"), RectF::new(356.0, 204.0, 800.0, 600.0));

    let huge = RectF::new(0.0, 0.0, 4000.0, 3000.0);
    assert_eq!(snap_rect(&work, SnapLayout::Center, &huge), work);
    assert_eq!(SnapLayout::parse("diagonal"), None);
    assert_eq!(SnapCommand::parse("unknown"), None);
}

#[test]
fn mixed_dpi_displays_get_non_overlapping_logical_rects() {
    let displays = arranged_mixed_dpi();
    let logical: Vec<_> = displays.iter().map(logical_display).collect();
    assert_eq!(logical[1].rect, RectF::new(0.0, 0.0, 2560.0, 1440.0));
    assert_eq!(logical[0].rect, RectF::new(2560.0, 0.0, 2560.0, 1440.0));
    assert_eq!(logical[0].work_area, RectF::new(2560.0, 0.0, 2560.0, 1392.0));
    assert_eq!(logical[2].rect, RectF::new(-1920.0, 0.0, 1920.0, 1080.0));
    assert!(logical[0].scale > 1.4 && !logical[0].primary && logical[1].primary);
}

#[test]
fn macos_displays_keep_logical_point_coordinates_even_on_retina() {
    let displays = [
        display("1", rect(0, 0, 1512, 982), rect(0, 25, 1512, 957), 2.0, true),
        display("2", rect(1512, 0, 1920, 1080), rect(1512, 0, 1920, 1040), 1.0, false),
    ];
    let window = window_at(bounds(100, 100, 800, 600));
    let plan = plan_snap(Some(&window), &displays, "macos", SnapCommand::Layout(SnapLayout::RightHalf)).expect("plan");
    assert_eq!(plan.logical_frame, RectF::new(756.0, 25.0, 756.0, 957.0));
    assert_eq!(plan.native_frame, bounds(756, 25, 756, 957));
}

#[test]
fn window_rects_round_trip_between_native_and_logical_pixels() {
    let displays = arranged_mixed_dpi();
    let native = RectF::new(2560.0 + 300.0, 150.0, 1500.0, 900.0);
    let idx = display_of(&displays, &native).expect("display");
    assert_eq!(displays[idx].id, "\\\\.\\DISPLAY2");
    let logical = to_logical(&displays[idx], &native);
    assert_eq!(logical, RectF::new(2760.0, 100.0, 1000.0, 600.0));
    assert_eq!(to_native(&displays[idx], &logical), native);

    let primary_work = logical_display(&displays[1]).work_area;
    let near_full = window_at(bounds(2, -1, 2558, 1393));
    let near_full_logical = to_logical(&displays[1], &RectF::from_bounds(near_full.bounds));
    assert!(is_effectively_maximized(&near_full, &near_full_logical, &primary_work));

    let mut minimized_full = window_at(bounds(0, 0, 2560, 1392));
    minimized_full.minimized = true;
    let min_logical = to_logical(&displays[1], &RectF::from_bounds(minimized_full.bounds));
    assert!(!is_effectively_maximized(&minimized_full, &min_logical, &primary_work));
}

#[test]
fn next_and_previous_displays_cycle_left_to_right_and_match_ordered_displays() {
    let displays = arranged_mixed_dpi();
    let order = ordered_displays(&displays);
    assert_eq!(order, vec![2, 1, 0]);
    let primary = 1;
    assert_eq!(pick_display(&displays, primary, DisplayTarget::Current), Some(primary));
    assert_eq!(pick_display(&displays, primary, DisplayTarget::Id("")), Some(primary));
    assert_eq!(pick_display(&displays, primary, DisplayTarget::Next), Some(0));
    assert_eq!(pick_display(&displays, 0, DisplayTarget::Next), Some(2));
    assert_eq!(pick_display(&displays, primary, DisplayTarget::Previous), Some(2));
    assert_eq!(pick_display(&displays, 2, DisplayTarget::Previous), Some(0));
    assert_eq!(pick_display(&displays, primary, DisplayTarget::Id("\\\\.\\DISPLAY3")), Some(2));
    assert_eq!(pick_display(&displays, primary, DisplayTarget::Id("missing")), None);
}

#[test]
fn vertical_stack_and_mirrored_displays_order_deterministically() {
    let raw = [
        display("bottom", rect(0, 1080, 1920, 1080), rect(0, 1080, 1920, 1040), 1.0, false),
        display("top", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true),
    ];
    let mut arranged: Vec<NativeDisplay> = raw.iter().map(|d| native_display(d, false)).collect();
    arrange(&mut arranged);
    assert_eq!(ordered_displays(&arranged), vec![1, 0]);
    assert_eq!(step_display(&arranged, 1, true), Some(0));
    assert_eq!(step_display(&arranged, 0, true), Some(1));
    assert_eq!(step_display(&arranged, 1, false), Some(0));

    let mirrored_raw = [
        display("mirror-a", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true),
        display("mirror-b", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, false),
    ];
    let mut mirrored: Vec<NativeDisplay> = mirrored_raw.iter().map(|d| native_display(d, false)).collect();
    arrange(&mut mirrored);
    assert_eq!(ordered_displays(&mirrored), vec![0, 1]);
    assert_eq!(step_display(&mirrored, 0, true), Some(1));
    assert_eq!(step_display(&mirrored, 1, true), Some(0));
    assert_eq!(step_display(&mirrored, 0, false), Some(1));
}

#[test]
fn equal_overlap_ties_match_between_direct_and_chunked_matching() {
    let displays = arranged_mixed_dpi();
    let straddling = RectF::new(2360.0, 100.0, 400.0, 500.0);
    let direct = display_of(&displays, &straddling);

    let mut chunked = DisplayMatch::default();
    for (index, item) in displays.iter().enumerate() {
        chunked.observe(index, item, &straddling);
    }
    assert_eq!(direct, Some(1));
    assert_eq!(chunked.finish(), direct);
}

#[test]
fn snapping_onto_a_scaled_display_lands_in_its_native_work_area() {
    let displays = mixed_dpi_displays();
    let snapped_right = window_at(bounds(1280, 0, 1280, 1392));
    let plan = plan_snap(Some(&snapped_right), &displays, "windows", SnapCommand::NextDisplay).expect("plan");
    assert_eq!(plan.source_display_id, "\\\\.\\DISPLAY1");
    assert_eq!(plan.target_display_id, "\\\\.\\DISPLAY2");
    assert_eq!(plan.layout, SnapLayout::RightHalf);
    assert_eq!(plan.native_frame, bounds(2560 + 1920, 0, 1920, 2088));
}

#[test]
fn moving_displays_preserves_snapped_or_maximized_layout_and_centers_loose_windows() {
    let displays = [
        display("1", rect(0, 0, 1511, 982), rect(0, 25, 1511, 957), 2.0, true),
        display("2", rect(1511, 0, 1920, 1080), rect(1511, 0, 1920, 1040), 1.0, false),
    ];
    let work = RectF::new(0.0, 25.0, 1511.0, 957.0);
    let top_right = snap_rect(&work, SnapLayout::TopRight, &work);
    let near_top_right = window_at(bounds(
        (top_right.x + 2.0) as i32,
        (top_right.y - 1.0) as i32,
        (top_right.width - 2.0) as i32,
        (top_right.height + 1.0) as i32,
    ));
    let plan = plan_snap(Some(&near_top_right), &displays, "macos", SnapCommand::NextDisplay).expect("plan");
    assert_eq!(plan.layout, SnapLayout::TopRight);
    assert_eq!(plan.target_display_id, "2");
    assert_eq!(plan.native_frame, bounds(1511 + 960, 0, 960, 520));

    let loose = window_at(bounds(40, 80, 500, 400));
    let loose_plan = plan_snap(Some(&loose), &displays, "macos", SnapCommand::PreviousDisplay).expect("plan");
    assert_eq!(loose_plan.layout, SnapLayout::Center);
    assert_eq!(loose_plan.target_display_id, "2");
    assert_eq!(loose_plan.native_frame, bounds(1511 + 710, 320, 500, 400));

    let mut max_win = window_at(bounds(40, 80, 500, 400));
    max_win.maximized = true;
    let max_plan = plan_snap(Some(&max_win), &displays, "macos", SnapCommand::NextDisplay).expect("plan");
    assert_eq!(max_plan.layout, SnapLayout::Maximize);
    assert_eq!(max_plan.native_frame, bounds(1511, 0, 1920, 1040));

    let visually_full = window_at(bounds(1, 24, 1509, 958));
    let visual_plan = plan_snap(Some(&visually_full), &displays, "macos", SnapCommand::NextDisplay).expect("plan");
    assert_eq!(visual_plan.layout, SnapLayout::Maximize);
    assert_eq!(visual_plan.native_frame, bounds(1511, 0, 1920, 1040));
    assert_eq!(detect_layout(&RectF::new(40.0, 80.0, 500.0, 400.0), true, &work), Some(SnapLayout::Maximize));
}

#[test]
fn points_map_to_the_display_that_contains_them_preferring_the_current_one() {
    let displays = arranged_mixed_dpi();
    assert_eq!(display_at_point(&displays, 1, 3000.0, 10.0), Some(0));
    assert_eq!(display_at_point(&displays, 0, 10.0, 10.0), Some(1));
    assert_eq!(display_at_point(&displays, 1, -10.0, 10.0), Some(2));
    assert_eq!(display_at_point(&displays, 1, 99_999.0, 10.0), None);
    assert_eq!(display_of(&displays, &RectF::new(9000.0, 9000.0, 10.0, 10.0)), Some(0));
}

#[test]
fn own_system_minimized_tiny_and_windows_untitled_windows_are_not_eligible() {
    let mut window = window_at(bounds(10, 10, 800, 600));
    assert!(!is_protected(&window));
    assert!(is_eligible(&window));
    assert!(is_eligible_on(&window, "windows"));

    window.pid = 0;
    assert!(is_protected(&window));
    assert!(!is_eligible(&window));

    window.pid = 7;
    window.app.as_mut().expect("app").own = true;
    assert!(is_protected(&window));
    assert!(!is_eligible(&window));

    window.app.as_mut().expect("app").own = false;
    window.minimized = true;
    assert!(!is_eligible(&window));

    window.minimized = false;
    window.bounds = bounds(10, 10, 7, 600);
    assert!(!is_eligible(&window));

    window.bounds = bounds(10, 10, 800, 600);
    window.title = " ".repeat(200_000);
    assert!(!is_eligible_on(&window, "windows"));
    assert!(is_eligible_on(&window, "macos"));
    window.title = "Draft".to_owned();

    for blocked in PROTECTED_APPS {
        let mut candidate = window.clone();
        candidate.app = Some(App {
            name: (*blocked).to_uppercase(),
            file: format!("{blocked}.exe"),
            path: format!("C:\\Windows\\System32\\{blocked}.exe"),
            own: false,
        });
        assert!(is_protected(&candidate), "{blocked} must be protected");
    }

    let nested_bundle_helper = Window {
        app: Some(App {
            name: String::new(),
            file: String::new(),
            path: "/System/Library/CoreServices/Control Center.app/Contents/MacOS/helper".to_owned(),
            own: false,
        }),
        ..window.clone()
    };
    assert!(is_protected(&nested_bundle_helper));

    let no_app = Window { app: None, ..window };
    assert!(!is_protected(&no_app));
    assert!(is_eligible_on(&no_app, "windows"));
}

#[test]
fn invalid_scales_degenerate_displays_and_empty_work_areas_are_sanitized() {
    for bad in [0.0, -1.5, f64::NAN, f64::INFINITY, 1e-30, 1e30] {
        assert_eq!(valid_unit(bad), 1.0, "bad={bad}");
    }
    assert_eq!(valid_unit(1.5), 1.5);
    assert_eq!(RectF::new(f64::NAN, 5.0, 0.0, -3.0).to_bounds(), bounds(0, 5, 1, 1));

    let broken = display("bad", rect(0, 0, 0, 0), rect(0, 0, 0, 0), 1.0, false);
    let fallback_work = display("good", rect(0, 0, 1920, 1080), rect(0, 0, 0, 0), f32::INFINITY, true);
    let win = window_at(bounds(100, 100, 800, 600));

    assert_eq!(
        plan_snap(Some(&win), std::slice::from_ref(&broken), "windows", SnapCommand::Layout(SnapLayout::LeftHalf)),
        Err(PlanProblem::NoDisplay)
    );
    assert_eq!(
        plan_snap(Some(&win), &[fallback_work.clone(), broken], "windows", SnapCommand::NextDisplay),
        Err(PlanProblem::OneDisplay)
    );
    let plan = plan_snap(
        Some(&win),
        std::slice::from_ref(&fallback_work),
        "windows",
        SnapCommand::Layout(SnapLayout::LeftHalf),
    )
    .expect("plan");
    assert_eq!(plan.native_frame, bounds(0, 0, 960, 1080));
}

#[test]
fn plan_snap_reports_missing_window_single_display_and_empty_displays() {
    let one = [display("1", rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040), 1.0, true)];
    let win = window_at(bounds(100, 100, 800, 600));

    assert_eq!(plan_snap(None, &one, "windows", SnapCommand::Layout(SnapLayout::LeftHalf)), Err(PlanProblem::NoWindow));
    assert_eq!(plan_snap(Some(&win), &[], "windows", SnapCommand::Layout(SnapLayout::LeftHalf)), Err(PlanProblem::NoDisplay));
    assert_eq!(plan_snap(Some(&win), &one, "windows", SnapCommand::NextDisplay), Err(PlanProblem::OneDisplay));
    assert_eq!(plan_snap(Some(&win), &one, "windows", SnapCommand::PreviousDisplay), Err(PlanProblem::OneDisplay));
}
