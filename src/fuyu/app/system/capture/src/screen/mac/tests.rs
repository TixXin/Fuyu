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
