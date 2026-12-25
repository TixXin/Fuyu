use std::sync::{Mutex, PoisonError};

use app_system_base::Code;

use super::*;

fn cg(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect {
        x,
        y,
        width,
        height,
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn adjacent_displays_tile_without_overlap_or_gaps_in_desktop_points() {
    let main = rect_from_cg(cg(0.0, 0.0, 1440.0, 900.0));
    let right = rect_from_cg(cg(1440.0, 0.0, 1920.0, 1080.0));
    let left = rect_from_cg(cg(-2560.0, -180.0, 2560.0, 1440.0));
    assert_eq!(main, rect(0, 0, 1440, 900));
    assert_eq!(right, rect(1440, 0, 1920, 1080));
    assert_eq!(left, rect(-2560, -180, 2560, 1440));
    assert_eq!(overlap(main, right), None);
    assert_eq!(overlap(main, left), None);
    let seam_left = rect_from_cg(cg(0.0, 0.0, 1440.4, 900.0));
    let seam_right = rect_from_cg(cg(1440.4, 0.0, 1920.0, 1080.0));
    assert_eq!(seam_left.x + seam_left.width, seam_right.x);
    assert_eq!(overlap(seam_left, seam_right), None);
}

#[test]
fn mode_scale_handles_retina_standard_and_rotated_monitors() {
    assert_eq!(scale_from_mode(2880, 1440, 1440.0, None), 2.0);
    assert_eq!(scale_from_mode(1920, 1920, 1920.0, None), 1.0);
    assert_eq!(scale_from_mode(3840, 1920, 1080.0, None), 2.0);
    assert_eq!(scale_from_mode(0, 0, 1440.0, Some(2.0)), 2.0);
    assert_eq!(scale_from_mode(0, 0, 0.0, Some(f64::NAN)), 1.0);
}

#[test]
fn appkit_visible_frames_flip_to_top_left_work_areas_and_stay_inside_bounds() {
    let main_bounds = rect(0, 0, 1440, 900);
    let main_visible = cg(0.0, 70.0, 1440.0, 805.0);
    assert_eq!(
        visible_to_cg(main_visible, 900.0, main_bounds),
        rect(0, 25, 1440, 805)
    );

    let above_bounds = rect(0, -1080, 1920, 1080);
    let above_visible = cg(0.0, 900.0, 1920.0, 1055.0);
    assert_eq!(
        visible_to_cg(above_visible, 900.0, above_bounds),
        rect(0, -1055, 1920, 1055)
    );

    let below_bounds = rect(0, 900, 1920, 1080);
    let below_visible = cg(60.0, -1080.0, 1860.0, 1055.0);
    assert_eq!(
        visible_to_cg(below_visible, 900.0, below_bounds),
        rect(60, 925, 1860, 1055)
    );

    assert_eq!(
        visible_to_cg(cg(0.0, 0.0, 0.0, 0.0), 900.0, main_bounds),
        main_bounds
    );
    assert_eq!(
        visible_to_cg(cg(f64::NAN, 0.0, 1440.0, 800.0), 900.0, main_bounds),
        main_bounds
    );
    assert_eq!(
        visible_to_cg(main_visible, f64::INFINITY, main_bounds),
        main_bounds
    );
}

#[test]
fn rect_from_cg_handles_non_finite_negative_and_overflowing_rectangles() {
    assert_eq!(
        rect_from_cg(cg(f64::NAN, 0.0, 100.0, 100.0)),
        rect(0, 0, 0, 0)
    );
    assert_eq!(
        rect_from_cg(cg(0.0, f64::INFINITY, 100.0, 100.0)),
        rect(0, 0, 0, 0)
    );
    assert_eq!(
        rect_from_cg(cg(10.0, 20.0, -5.0, 30.0)),
        rect(10, 20, 0, 0)
    );
    let huge = rect_from_cg(cg(-1e20, -1e20, 2e20, 2e20));
    assert_eq!(huge.width, i32::MAX);
    assert_eq!(huge.height, i32::MAX);
}

struct FakePanel {
    get_status: i32,
    get_level: f32,
    can_change: u8,
    set_status: i32,
    writes: Vec<(u32, f32)>,
    notifications: Vec<(u32, f32)>,
}

static FAKE_PANEL: Mutex<FakePanel> = Mutex::new(FakePanel {
    get_status: 0,
    get_level: 0.5,
    can_change: 1,
    set_status: 0,
    writes: Vec::new(),
    notifications: Vec::new(),
});

unsafe extern "C" fn fake_get(_display: u32, out: *mut f32) -> i32 {
    let panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
    if !out.is_null() {
        unsafe { *out = panel.get_level };
    }
    panel.get_status
}

unsafe extern "C" fn fake_set(display: u32, level: f32) -> i32 {
    let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
    panel.writes.push((display, level));
    panel.set_status
}

unsafe extern "C" fn fake_can_change(_display: u32) -> u8 {
    FAKE_PANEL
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .can_change
}

unsafe extern "C" fn fake_changed(display: u32, level: f32) -> i32 {
    let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
    panel.notifications.push((display, level));
    0
}

#[test]
fn brightness_symbols_enforce_can_change_clamping_finiteness_and_notify_on_write() {
    let symbols = Symbols {
        get: fake_get,
        set: Some(fake_set),
        can_change: Some(fake_can_change),
        changed: Some(fake_changed),
    };
    {
        let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        *panel = FakePanel {
            get_status: 0,
            get_level: 1.4,
            can_change: 2,
            set_status: 0,
            writes: Vec::new(),
            notifications: Vec::new(),
        };
    }
    assert_eq!(
        symbols.read(7).unwrap(),
        Brightness {
            level: 1.0,
            settable: true,
        }
    );

    assert_eq!(symbols.write(7, f32::NAN).unwrap_err().code, Code::Invalid);
    assert_eq!(
        symbols.write(7, f32::INFINITY).unwrap_err().code,
        Code::Invalid
    );
    symbols.write(7, 1.5).unwrap();
    symbols.write(7, -0.2).unwrap();
    {
        let panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(panel.writes, [(7, 1.0), (7, 0.0)]);
        assert_eq!(panel.notifications, [(7, 1.0), (7, 0.0)]);
    }

    {
        let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        panel.can_change = 0;
        panel.writes.clear();
        panel.notifications.clear();
    }
    assert!(!symbols.read(7).unwrap().settable);
    assert_eq!(symbols.write(7, 0.5).unwrap_err().code, Code::Unsupported);
    {
        let panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(panel.writes.is_empty());
        assert!(panel.notifications.is_empty());
    }

    {
        let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        panel.can_change = 1;
        panel.set_status = -1;
    }
    assert_eq!(symbols.write(7, 0.5).unwrap_err().code, Code::Unsupported);
    assert!(
        FAKE_PANEL
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notifications
            .is_empty()
    );

    {
        let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        panel.get_level = f32::NAN;
    }
    assert_eq!(symbols.read(7).unwrap_err().code, Code::Unsupported);
    {
        let mut panel = FAKE_PANEL.lock().unwrap_or_else(PoisonError::into_inner);
        panel.get_level = 0.5;
        panel.get_status = -1;
    }
    assert_eq!(symbols.read(7).unwrap_err().code, Code::Unsupported);
}

#[test]
fn the_real_displays_and_brightness_can_be_read() {
    let system = System {
        poller: Default::default(),
    };
    let found = system.displays().unwrap();
    for display in &found {
        assert!(display.bounds.width > 0 && display.bounds.height > 0);
        assert!(display.scale >= 1.0);
        assert_eq!(overlap(display.work_area, display.bounds), Some(display.work_area));
    }
    assert!(found.iter().filter(|display| display.primary).count() <= 1);
    match (system.open_reader())() {
        Ok(now) => assert!((0.0..=1.0).contains(&now.level)),
        Err(error) => assert_eq!(error.code, Code::Unsupported),
    }
    let watch = system.watch_displays(Box::new(|| {})).unwrap();
    drop(watch);
}

#[test]
#[ignore = "changes the real built-in screen brightness: run with someone watching"]
fn the_built_in_display_brightness_can_be_set_and_restored() {
    let system = System {
        poller: Default::default(),
    };
    let mut reader = system.open_reader();
    let Ok(before) = reader() else {
        return;
    };
    if !before.settable {
        return;
    }
    let target = if before.level > 0.5 {
        before.level - 0.05
    } else {
        before.level + 0.05
    };
    system.set_brightness(target).unwrap();
    system.set_brightness(before.level).unwrap();
}

#[test]
fn a_busy_main_thread_does_not_give_the_menu_bar_and_dock_back_to_the_work_area() {
    let display = |id: &str, bounds: Rect, work_area: Rect| Display {
        id: id.into(),
        bounds,
        work_area,
        scale: 2.0,
        primary: id == "1",
    };
    let whole = rect(0, 0, 1440, 900);
    let free = rect(0, 25, 1440, 805);
    let beside = rect(1440, 0, 1920, 1080);
    let last = Mutex::new(Vec::new());

    let never_told = vec![display("1", whole, whole)];
    assert_eq!(settle(never_told.clone(), false, &last), never_told);

    let told = vec![display("1", whole, free)];
    assert_eq!(settle(told.clone(), true, &last), told);
    let late = vec![display("1", whole, whole), display("2", beside, beside)];
    assert_eq!(
        settle(late, false, &last),
        [display("1", whole, free), display("2", beside, beside)]
    );

    let resized = vec![display("1", beside, beside)];
    assert_eq!(settle(resized.clone(), false, &last), resized);
    let hidden_dock = vec![display("1", whole, rect(0, 25, 1440, 875))];
    assert_eq!(settle(hidden_dock.clone(), true, &last), hidden_dock);
    assert_eq!(settle(never_told, false, &last), hidden_dock);
}
