use super::*;

fn display(id: &str, bounds: ManagedRect, work: ManagedRect, scale: f64, unit: f64, primary: bool) -> NativeDisplay {
    NativeDisplay { id: id.to_owned(), bounds, work, scale, unit, primary, origin: (0.0, 0.0) }
}

fn mixed_dpi() -> Vec<NativeDisplay> {
    let mut list = vec![
        display(
            "\\\\.\\DISPLAY2",
            ManagedRect::new(2560.0, 0.0, 3840.0, 2160.0),
            ManagedRect::new(2560.0, 0.0, 3840.0, 2088.0),
            1.5,
            1.5,
            false,
        ),
        display(
            "\\\\.\\DISPLAY1",
            ManagedRect::new(0.0, 0.0, 2560.0, 1440.0),
            ManagedRect::new(0.0, 0.0, 2560.0, 1392.0),
            1.0,
            1.0,
            true,
        ),
        display(
            "\\\\.\\DISPLAY3",
            ManagedRect::new(-1920.0, 0.0, 1920.0, 1080.0),
            ManagedRect::new(-1920.0, 0.0, 1920.0, 1040.0),
            1.0,
            1.0,
            false,
        ),
    ];
    arrange(&mut list);
    list
}

fn window_at(frame: ManagedRect) -> NativeWindowInfo {
    NativeWindowInfo {
        id: 42,
        pid: 7,
        app: "Notes".to_owned(),
        exe: "C:\\Program Files\\Notes\\notes.exe".to_owned(),
        title: "Draft".to_owned(),
        frame,
        focused: true,
        minimized: false,
        maximized: false,
    }
}

#[test]
fn snap_layouts_split_the_work_area_without_gaps() {
    let work = ManagedRect::new(0.0, 25.0, 1511.0, 957.0);
    let current = ManagedRect::new(100.0, 100.0, 800.0, 600.0);
    let rect = |layout: &str| snap_rect(&work, SnapLayout::parse(layout).expect("layout"), &current);
    assert_eq!(rect("left-half"), ManagedRect::new(0.0, 25.0, 755.0, 957.0));
    assert_eq!(rect("right-half"), ManagedRect::new(755.0, 25.0, 756.0, 957.0));
    assert_eq!(rect("top-half"), ManagedRect::new(0.0, 25.0, 1511.0, 478.0));
    assert_eq!(rect("bottom-half"), ManagedRect::new(0.0, 503.0, 1511.0, 479.0));
    assert_eq!(rect("top-left"), ManagedRect::new(0.0, 25.0, 755.0, 478.0));
    assert_eq!(rect("top-right"), ManagedRect::new(755.0, 25.0, 756.0, 478.0));
    assert_eq!(rect("bottom-left"), ManagedRect::new(0.0, 503.0, 755.0, 479.0));
    assert_eq!(rect("bottom-right"), ManagedRect::new(755.0, 503.0, 756.0, 479.0));
    assert_eq!(rect("maximize"), work);
    assert_eq!(rect("center"), ManagedRect::new(356.0, 204.0, 800.0, 600.0));
    let huge = ManagedRect::new(0.0, 0.0, 4000.0, 3000.0);
    assert_eq!(snap_rect(&work, SnapLayout::Center, &huge), work);
    assert_eq!(SnapLayout::parse("diagonal"), None);
}

#[test]
fn mixed_dpi_displays_get_non_overlapping_logical_rects() {
    let displays = mixed_dpi();
    let logical: Vec<_> = displays.iter().map(logical_display).collect();
    assert_eq!(logical[1].rect, ManagedRect::new(0.0, 0.0, 2560.0, 1440.0));
    assert_eq!(logical[0].rect, ManagedRect::new(2560.0, 0.0, 2560.0, 1440.0));
    assert_eq!(logical[0].work_area, ManagedRect::new(2560.0, 0.0, 2560.0, 1392.0));
    assert_eq!(logical[2].rect, ManagedRect::new(-1920.0, 0.0, 1920.0, 1080.0));
    assert!(logical[0].scale > 1.4 && !logical[0].primary && logical[1].primary);
}

#[test]
fn window_rects_round_trip_between_native_and_logical_pixels() {
    let displays = mixed_dpi();
    let native = ManagedRect::new(2560.0 + 300.0, 150.0, 1500.0, 900.0);
    let window = managed_window(&window_at(native), &displays);
    assert_eq!(window.display, "\\\\.\\DISPLAY2");
    assert_eq!(window.rect, ManagedRect::new(2760.0, 100.0, 1000.0, 600.0));
    assert_eq!(window.id, "42");
    assert!(!window.maximized);
    assert_eq!(to_native(&displays[0], &window.rect), native);

    let filling = managed_window(&window_at(ManagedRect::new(0.0, 0.0, 2560.0, 1392.0)), &displays);
    assert!(filling.maximized);
}

#[test]
fn next_and_previous_displays_cycle_left_to_right() {
    let displays = mixed_dpi();
    let primary = 1;
    assert_eq!(pick_display(&displays, primary, "current"), Some(primary));
    assert_eq!(pick_display(&displays, primary, ""), Some(primary));
    assert_eq!(pick_display(&displays, primary, "next"), Some(0));
    assert_eq!(pick_display(&displays, 0, "next"), Some(2));
    assert_eq!(pick_display(&displays, primary, "previous"), Some(2));
    assert_eq!(pick_display(&displays, primary, "\\\\.\\DISPLAY3"), Some(2));
    assert_eq!(pick_display(&displays, primary, "missing"), None);
}

#[test]
fn snapping_onto_a_scaled_display_lands_in_its_native_work_area() {
    let displays = mixed_dpi();
    let current = to_logical(&displays[1], &ManagedRect::new(100.0, 100.0, 800.0, 600.0));
    let target = pick_display(&displays, 1, "next").expect("next");
    let work = logical_display(&displays[target]).work_area;
    let native = to_native(&displays[target], &snap_rect(&work, SnapLayout::RightHalf, &current));
    assert_eq!(native, ManagedRect::new(2560.0 + 1920.0, 0.0, 1920.0, 2088.0));
}

#[test]
fn points_map_to_the_display_that_contains_them_preferring_the_current_one() {
    let displays = mixed_dpi();
    assert_eq!(display_at_point(&displays, 1, 3000.0, 10.0), Some(0));
    assert_eq!(display_at_point(&displays, 0, 10.0, 10.0), Some(1));
    assert_eq!(display_at_point(&displays, 1, -10.0, 10.0), Some(2));
    assert_eq!(display_at_point(&displays, 1, 99_999.0, 10.0), None);
    assert_eq!(display_of(&displays, &ManagedRect::new(9000.0, 9000.0, 10.0, 10.0)), Some(0));
}

#[test]
fn own_and_system_windows_are_protected() {
    let mut window = window_at(ManagedRect::new(0.0, 0.0, 100.0, 100.0));
    assert!(!is_protected(&window, 1));
    assert!(is_protected(&window, 7));
    window.exe = "/System/Library/CoreServices/Dock.app".to_owned();
    assert!(is_protected(&window, 1));
    window.exe = "C:\\Windows\\System32\\LogonUI.exe".to_owned();
    assert!(is_protected(&window, 1));
    window.exe = String::new();
    window.app = "Control Center".to_owned();
    assert!(is_protected(&window, 1));
}
