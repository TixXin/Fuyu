use super::*;

#[test]
fn cocoa_and_top_left_coordinates_round_trip_across_multi_monitor_layouts() {
    let ground = 982.0;
    let primary = from_cocoa_rect(0.0, 0.0, 1512.0, 982.0, ground);
    assert_eq!(primary, Pixels::new(0, 0, 1512, 982));
    assert_eq!(to_cocoa_rect(primary, ground), (0.0, 0.0, 1512.0, 982.0));

    let above = from_cocoa_rect(-200.0, 982.0, 2560.0, 1440.0, ground);
    assert_eq!(above, Pixels::new(-200, -1440, 2560, 1440));
    assert_eq!(to_cocoa_rect(above, ground), (-200.0, 982.0, 2560.0, 1440.0));

    let below = from_cocoa_rect(0.0, -1080.0, 1920.0, 1080.0, ground);
    assert_eq!(below, Pixels::new(0, 982, 1920, 1080));
    assert_eq!(to_cocoa_rect(below, ground), (0.0, -1080.0, 1920.0, 1080.0));
    assert_eq!(from_quartz_rect(0.0, 0.0, 1512.0, 982.0), primary);
    assert_eq!(from_quartz_rect(-200.0, -1440.0, 2560.0, 1440.0), above);
    assert_eq!(from_quartz_rect(0.0, 982.0, 1920.0, 1080.0), below);

    assert_eq!(from_cocoa_point(755.4, 981.6, ground), Point { x: 755, y: 0 });
    assert_eq!(from_cocoa_point(755.4, 0.2, ground), Point { x: 755, y: 981 });
    assert_eq!(from_quartz_point(-0.4, 981.9), Point { x: -1, y: 981 });
}

#[test]
fn a_cover_pushed_below_the_menu_bar_belongs_back_over_its_screen() {
    let screens = [Pixels::new(0, 0, 1512, 982), Pixels::new(0, 982, 1512, 982), Pixels::new(-2560, -200, 2560, 1440)];
    assert_eq!(back_over_its_screen(Pixels::new(0, 38, 1512, 982), &screens), Some(screens[0]));
    assert_eq!(back_over_its_screen(Pixels::new(0, 1006, 1512, 982), &screens), Some(screens[1]));
    assert_eq!(back_over_its_screen(Pixels::new(-2560, -170, 2560, 1440), &screens), Some(screens[2]));
    for frame in [screens[0], screens[1], Pixels::new(0, 38, 420, 560), Pixels::new(30, 38, 1512, 982), Pixels::new(0, -40, 1512, 982)] {
        assert_eq!(back_over_its_screen(frame, &screens), None, "{frame:?}");
    }
}

#[test]
fn notch_is_measured_from_auxiliary_top_areas_and_clears_half_points() {
    let m4 = notch_from_areas(0, 37.5, 0.0, 631.0, 839.0, 631.0, 37.5);
    assert_eq!(m4, Some(Pixels::new(631, 0, 208, 38)));

    let hidden_bar = notch_from_areas(0, 0.0, 0.0, 631.0, 839.0, 631.0, 37.5);
    assert_eq!(hidden_bar, Some(Pixels::new(631, 0, 208, 38)));

    let offset = notch_from_areas(-982, 32.0, -1512.0, 656.0, -656.0, 656.0, 32.0);
    assert_eq!(offset, Some(Pixels::new(-856, -982, 200, 32)));

    assert_eq!(notch_from_areas(0, 24.0, 0.0, 0.0, 0.0, 0.0, 0.0), None);
    assert_eq!(notch_from_areas(0, 0.0, 0.0, 600.0, 600.0, 600.0, 0.0), None);
    assert_eq!(notch_from_areas(0, 37.5, 0.0, 800.0, 700.0, 600.0, 37.5), None);
    assert_eq!(notch_from_areas(0, f64::NAN, 0.0, 631.0, 839.0, 631.0, 37.5), None);
    assert_eq!(notch_from_areas(0, 37.5, f64::NAN, 631.0, 839.0, 631.0, 37.5), None);
    assert_eq!(notch_from_areas(0, f64::INFINITY, 0.0, 631.0, 839.0, 631.0, 37.5), None);
}

#[test]
fn pointer_ears_only_run_for_visible_shaped_panels() {
    assert!(wants_pointer_ears(true, true, true));
    assert!(!wants_pointer_ears(true, false, true));
    assert!(!wants_pointer_ears(false, true, true));
    assert!(!wants_pointer_ears(true, true, false));
}

#[test]
fn pointer_passthrough_follows_the_rounded_shape_and_shoulders_not_the_bounding_box() {
    let frame = Pixels::new(100, 0, 1200, 760);
    let shape = Outline { left: 400.0, top: 0.0, width: 400.0, height: 40.0, radii: [0.0, 0.0, 20.0, 20.0], flush: true, shoulder: 10.0, exponent: 2.0 };
    let ask = |at: Option<Point>, was: Option<bool>, down: bool| {
        should_ignore_pointer(true, false, Some(std::slice::from_ref(&shape)), frame, at, was, down)
    };

    assert_eq!(ask(Some(Point { x: 700, y: 20 }), None, false), Some(false));
    assert_eq!(ask(Some(Point { x: 700, y: 20 }), Some(false), false), None);

    assert_eq!(ask(Some(Point { x: 501, y: 39 }), Some(false), false), Some(true));
    assert_eq!(ask(Some(Point { x: 899, y: 39 }), Some(false), false), Some(true));

    assert_eq!(ask(Some(Point { x: 493, y: 0 }), Some(true), false), Some(false));
    assert_eq!(ask(Some(Point { x: 493, y: 8 }), Some(false), false), Some(true));

    assert_eq!(ask(Some(Point { x: 200, y: 200 }), Some(false), true), None);
    assert_eq!(ask(Some(Point { x: 200, y: 200 }), Some(false), false), Some(true));
    assert_eq!(ask(Some(Point { x: 200, y: 200 }), Some(true), true), None);

    assert_eq!(should_ignore_pointer(true, false, Some(&[]), frame, Some(Point { x: 700, y: 20 }), None, false), Some(true));
    assert_eq!(should_ignore_pointer(true, true, Some(std::slice::from_ref(&shape)), frame, Some(Point { x: 700, y: 20 }), Some(false), false), Some(true));
    assert_eq!(should_ignore_pointer(true, false, None, frame, None, None, false), Some(false));
    assert_eq!(should_ignore_pointer(true, true, None, frame, Some(Point { x: 700, y: 20 }), Some(false), false), Some(true));
    assert_eq!(should_ignore_pointer(false, false, Some(std::slice::from_ref(&shape)), frame, Some(Point { x: 700, y: 20 }), None, false), None);
}

fn under_a_panel(shape: &Outline, at: (i32, i32), left_down: bool) -> Sight<'_> {
    Sight {
        visible: true,
        through: false,
        outlines: Some(std::slice::from_ref(shape)),
        frame: Pixels::new(100, 0, 1200, 760),
        cursor: Some(Point { x: at.0, y: at.1 }),
        left_down,
    }
}

#[test]
fn only_a_press_that_began_on_the_island_keeps_it_catching_outside_its_shape() {
    let panel = Outline { left: 300.0, top: 0.0, width: 600.0, height: 460.0, radii: [0.0, 0.0, 24.0, 24.0], flush: true, shoulder: 12.0, exponent: 2.0 };
    let (on_it, beside_it) = ((700, 200), (1100, 200));
    let drag = |ours: bool| {
        let mut catch = Catch::default();
        assert_eq!(catch.look(under_a_panel(&panel, if ours { on_it } else { beside_it }, false)).ignore, Some(!ours));
        catch.hear(LeftButton::Pressed, ours);
        assert_eq!(catch.look(under_a_panel(&panel, on_it, true)).ignore, (!ours).then_some(false));
        catch.hear(LeftButton::Dragged, ours);
        (catch.look(under_a_panel(&panel, beside_it, true)).ignore, catch)
    };

    let (foreign, _) = drag(false);
    assert_eq!(foreign, Some(true), "what another program drags lands beside the island");

    let (own, mut catch) = drag(true);
    assert_eq!(own, None, "a slider of ours goes on");
    catch.hear(LeftButton::Untold, false);
    assert_eq!(catch.look(under_a_panel(&panel, beside_it, true)).ignore, None);
    let mut lost = catch;
    lost.hear(LeftButton::Dragged, false);
    assert_eq!(lost.look(under_a_panel(&panel, beside_it, true)).ignore, Some(true), "the drag now goes to another program");
    catch.hear(LeftButton::Up, true);
    assert_eq!(catch.look(under_a_panel(&panel, beside_it, false)).ignore, Some(true));
}

fn walk_out(shape: &Outline, (across, down): (f64, f64), step: (f64, f64)) -> bool {
    let mut catch = Catch::default();
    let mut hovered = true;
    for count in 0..2000 {
        let at = (across + step.0 * f64::from(count), down + step.1 * f64::from(count));
        let hears = !catch.lets_go();
        let caught = catch.look(under_a_panel(shape, (100 + at.0.floor() as i32, at.1.floor() as i32), false));
        if hears {
            let (left, top) = (f64::from(shape.left), f64::from(shape.top));
            hovered = (left..=left + f64::from(shape.width)).contains(&at.0) && (top..=top + f64::from(shape.height)).contains(&at.1);
        }
        hovered &= !(caught.turned && catch.lets_go());
    }
    hovered
}

#[test]
fn every_way_off_the_island_is_told_even_through_a_rounded_corner() {
    let panel = Outline { left: 300.0, top: 0.0, width: 600.0, height: 460.0, radii: [0.0, 0.0, 24.0, 24.0], flush: true, shoulder: 12.0, exponent: 2.0 };
    let bar = Outline { left: 450.0, top: 0.0, width: 300.0, height: 38.0, radii: [0.0, 0.0, 19.0, 19.0], flush: true, shoulder: 12.0, exponent: 2.0 };
    for (shape, from) in [(&panel, (600.0, 300.0)), (&bar, (600.0, 10.0)), (&panel, (860.0, 420.0)), (&bar, (720.0, 10.0))] {
        for degrees in 1..180 {
            for speed in 1..=12 {
                let angle = f64::from(degrees).to_radians();
                let step = (angle.cos() * f64::from(speed), angle.sin() * f64::from(speed));
                assert!(!walk_out(shape, from, step), "{from:?} {degrees} degrees, {speed} points a step");
            }
        }
    }
}

#[test]
fn coming_and_leaving_are_told_once_and_not_while_a_button_is_down_or_clicks_pass_through() {
    let panel = Outline { left: 300.0, top: 0.0, width: 600.0, height: 460.0, ..Outline::default() };
    let away = Outline { left: 20.0, width: 10.0, height: 10.0, ..Outline::default() };
    let on_it = (700, 200);
    let told = |ignore, turned| Caught { ignore, turned };
    let mut catch = Catch::default();
    assert_eq!(catch.look(under_a_panel(&away, on_it, false)), told(Some(true), false), "it was never on it");
    assert_eq!(catch.look(under_a_panel(&panel, on_it, false)), told(Some(false), true), "the shape grew under it");
    catch.forget();
    assert_eq!(catch.look(under_a_panel(&panel, on_it, false)), told(Some(false), false));
    assert_eq!(catch.look(under_a_panel(&away, on_it, true)), told(Some(true), false));
    assert_eq!(catch.look(Sight { through: true, ..under_a_panel(&away, on_it, false) }), told(None, false));
    assert_eq!(catch.look(under_a_panel(&away, on_it, false)), told(None, true));
    assert_eq!(catch.look(under_a_panel(&away, on_it, false)), told(None, false));
    assert_eq!(catch.look(under_a_panel(&panel, on_it, true)), told(Some(false), false), "something is being dragged over it");

    let whole = Sight { outlines: None, ..under_a_panel(&panel, on_it, false) };
    assert_eq!(Catch::default().look(whole), told(Some(false), false), "a window without a shape hears the pointer itself");
}

#[test]
fn resetting_catch_on_hide_clears_stale_press_and_hover_state() {
    let panel = Outline { left: 300.0, top: 0.0, width: 600.0, height: 460.0, ..Outline::default() };
    let (on_it, beside_it) = ((700, 200), (1100, 200));
    let mut catch = Catch::default();
    assert_eq!(catch.look(under_a_panel(&panel, on_it, false)), Caught { ignore: Some(false), turned: true });
    catch.hear(LeftButton::Pressed, true);
    assert_eq!(catch.look(under_a_panel(&panel, beside_it, true)).ignore, None);

    catch.reset();
    assert_eq!(catch.look(under_a_panel(&panel, on_it, true)), Caught { ignore: Some(false), turned: false });
    assert_eq!(catch.look(under_a_panel(&panel, beside_it, true)).ignore, Some(true));

    catch.reset();
    assert_eq!(catch.look(under_a_panel(&panel, on_it, false)), Caught { ignore: Some(false), turned: true });
    catch.reset();
    assert_eq!(catch.look(under_a_panel(&panel, beside_it, false)), Caught { ignore: Some(true), turned: false });
}

#[test]
fn raising_topmost_restores_the_saved_frame_without_revealing_a_hidden_island() {
    let saved = Some(Pixels::new(156, 0, 1200, 760));
    assert_eq!(
        plan_topmost(false, true, true, 27, saved),
        TopmostPlan { level: 0, pin_space: false, restore_frame: None, order_front: false, order_back: true }
    );
    assert_eq!(
        plan_topmost(true, true, true, 27, saved),
        TopmostPlan { level: 27, pin_space: true, restore_frame: saved, order_front: true, order_back: false }
    );
    assert_eq!(
        plan_topmost(true, false, true, 27, saved),
        TopmostPlan { level: 27, pin_space: true, restore_frame: saved, order_front: false, order_back: false }
    );
}

#[test]
fn popup_topmost_toggle_neither_sends_it_back_nor_resets_its_frame() {
    let saved = Some(Pixels::new(100, 100, 400, 300));
    assert_eq!(
        plan_topmost(false, true, false, 28, saved),
        TopmostPlan { level: 0, pin_space: false, restore_frame: None, order_front: false, order_back: false }
    );
    assert_eq!(
        plan_topmost(true, true, false, 28, saved),
        TopmostPlan { level: 28, pin_space: false, restore_frame: None, order_front: true, order_back: false }
    );
}

fn holding_the_keyboard_of(pid: isize) -> FocusContext {
    FocusContext {
        is_key: true,
        app_active: false,
        other_fuyu_key: false,
        own_window_waits: false,
        still_holds_asked: false,
        why: Reason::Asked,
        front_pid: Some(pid),
        target_pid: Some(pid),
        target_alive: true,
        target_visible: true,
    }
}

#[test]
fn giving_back_keyboard_goes_to_the_program_it_came_from() {
    let base = holding_the_keyboard_of(420);
    assert_eq!(plan_focus_return(base), FocusReturn::Activate { pid: 420, resign: true });
    assert_eq!(plan_focus_return(FocusContext { app_active: true, front_pid: None, ..base }), FocusReturn::Activate { pid: 420, resign: true });
    assert_eq!(plan_focus_return(FocusContext { is_key: false, app_active: true, front_pid: None, ..base }), FocusReturn::Activate { pid: 420, resign: false });
    assert_eq!(plan_focus_return(FocusContext { why: Reason::Hover, still_holds_asked: true, ..base }), FocusReturn::Keep);
    assert_eq!(
        plan_focus_return(FocusContext { target_alive: false, app_active: true, front_pid: None, ..base }),
        FocusReturn::DeactivateSelf { resign: true }
    );
    assert_eq!(plan_focus_return(FocusContext { target_visible: false, ..base }), FocusReturn::ResignOnly);
    let settings = FocusContext { is_key: false, app_active: true, other_fuyu_key: true, front_pid: None, ..base };
    assert_eq!(plan_focus_return(settings), FocusReturn::Keep);
}

#[test]
fn giving_back_keyboard_goes_to_the_fuyu_window_that_had_it() {
    let over_settings = FocusContext { app_active: true, own_window_waits: true, front_pid: None, target_pid: None, target_alive: false, ..holding_the_keyboard_of(420) };
    assert_eq!(plan_focus_return(over_settings), FocusReturn::OwnWindow);
    assert_eq!(plan_focus_return(FocusContext { own_window_waits: false, ..over_settings }), FocusReturn::DeactivateSelf { resign: true });
    assert_eq!(plan_focus_return(FocusContext { why: Reason::Hover, still_holds_asked: true, ..over_settings }), FocusReturn::Keep);
    let went_away = FocusContext { app_active: false, front_pid: Some(77), target_pid: Some(77), target_alive: true, ..over_settings };
    assert_eq!(plan_focus_return(went_away), FocusReturn::Activate { pid: 77, resign: true });
}

#[test]
fn giving_back_keyboard_never_pulls_a_program_over_the_one_the_user_went_to() {
    let base = holding_the_keyboard_of(420);
    let lost = FocusContext { is_key: false, ..base };
    assert_eq!(plan_focus_return(lost), FocusReturn::Keep, "the click took the keyboard before the other program came forward");
    assert_eq!(plan_focus_return(FocusContext { front_pid: Some(77), ..lost }), FocusReturn::Keep);
    assert_eq!(plan_focus_return(FocusContext { front_pid: Some(77), ..base }), FocusReturn::ResignOnly);
    assert_eq!(plan_focus_return(FocusContext { front_pid: Some(77), app_active: true, ..lost }), FocusReturn::Keep);
}

#[test]
fn closing_settings_leaves_fuyu_unless_the_user_typed_in_a_panel_already() {
    use KeyHolder::{Nobody, Panel, Window};
    assert!(nobody_types_in_fuyu(Window, Nobody));
    assert!(nobody_types_in_fuyu(Window, Panel), "AppKit passed the keyboard to a pinned picture by itself");
    assert!(nobody_types_in_fuyu(Nobody, Nobody));
    assert!(!nobody_types_in_fuyu(Panel, Panel));
    assert!(!nobody_types_in_fuyu(Window, Window));
}

#[test]
fn mac_browsers_are_the_known_ones_and_not_whatever_opens_a_link() {
    assert_eq!(bundle_stem("/Users/me/apps.app/TextEdit.app/Contents/MacOS/TextEdit"), Some("TextEdit"));
    assert_eq!(bundle_stem("/Applications/微信/Contents/MacOS/微信"), None);
    assert_eq!(bundle_stem("/Applications/浮屿.app/Contents/MacOS/fuyu"), Some("浮屿"));

    for browser in [
        "/System/Volumes/Preboot/Cryptexes/App/System/Applications/Safari.app/Contents/MacOS/Safari",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Firefox.app/Contents/MacOS/firefox",
        "/Applications/Floorp.app/Contents/MacOS/floorp",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/Applications/Orion.app/Contents/MacOS/Orion",
        "/Applications/Orion.App/",
    ] {
        assert!(is_mac_browser(browser), "{browser}");
    }
    for non_browser in [
        "",
        "/Applications/.app",
        "/Applications/cmux.app/Contents/MacOS/cmux",
        "/Applications/Qianwen.app/Contents/MacOS/Qianwen",
        "/Applications/ima.copilot.app/Contents/MacOS/ima.copilot",
        "/Applications/Doubao.app/Contents/MacOS/Doubao",
        "/Applications/SomeChat.app/Contents/Frameworks/SomeChat Helper.app/Contents/MacOS/SomeChat Helper",
        "/System/Applications/TextEdit.app/Contents/MacOS/TextEdit",
        "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
        "/Users/me/Orion.app/TextEdit.app/Contents/MacOS/TextEdit",
    ] {
        assert!(!is_mac_browser(non_browser), "{non_browser}");
    }
}

#[test]
fn glass_frame_flips_with_superview_and_keeps_full_docked_bottom_radius() {
    let docked = Outline { left: 400.0, top: 0.0, width: 320.0, height: 36.0, flush: true, radii: [0.0, 0.0, 32.0, 32.0], shoulder: 12.0, exponent: 2.0 };
    assert_eq!(
        glass_frame(&docked, 760.0, false),
        Some(GlassBox { x: 400.0, y: 724.0, width: 320.0, height: 36.0, radius: 32.0, all_corners: false })
    );
    assert_eq!(
        glass_frame(&docked, 760.0, true),
        Some(GlassBox { x: 400.0, y: 0.0, width: 320.0, height: 36.0, radius: 32.0, all_corners: false })
    );

    let floating = Outline { top: 10.0, radii: [32.0; 4], flush: false, ..docked };
    assert_eq!(
        glass_frame(&floating, 760.0, false),
        Some(GlassBox { x: 400.0, y: 714.0, width: 320.0, height: 36.0, radius: 18.0, all_corners: true })
    );
    assert_eq!(glass_frame(&Outline::default(), 760.0, false), None);
    assert_eq!(glass_frame(&Outline { width: f32::NAN, ..docked }, 760.0, false), None);
    assert_eq!(glass_frame(&Outline { left: f32::INFINITY, ..docked }, 760.0, false), None);
    assert_eq!(
        glass_frame(&Outline { radii: [f32::NAN; 4], ..docked }, f64::NAN, false),
        Some(GlassBox { x: 400.0, y: 0.0, width: 320.0, height: 36.0, radius: 0.0, all_corners: false })
    );
}

#[test]
fn haptic_strengths_map_to_appkit_alignment_generic_and_level_change_patterns() {
    assert_eq!(HapticStrength::default(), HapticStrength::Light);
    assert_eq!(HapticStrength::Light.pattern_id(), 1);
    assert_eq!(HapticStrength::Medium.pattern_id(), 0);
    assert_eq!(HapticStrength::Strong.pattern_id(), 2);
}

fn display_spaces(name: &str, current: i64, spaces: &[(i64, bool)]) -> DisplaySpaces {
    DisplaySpaces {
        display: name.to_owned(),
        current,
        spaces: spaces
            .iter()
            .map(|&(id, user)| SpaceEntry { id, user })
            .collect(),
    }
}

const ROW: [(i64, bool); 4] = [(1, true), (2, true), (9, false), (3, true)];

#[test]
fn moving_along_spaces_computes_direction_and_ordinary_desktop_number() {
    let right = switch_between(
        Some(&display_spaces("A", 1, &ROW)),
        &display_spaces("A", 2, &ROW),
    );
    assert_eq!(
        right,
        Some(SpaceSwitch {
            direction: Some(SpaceDirection::Right),
            desktop: Some(2),
            desktops: 3,
        })
    );

    let left = switch_between(
        Some(&display_spaces("A", 3, &ROW)),
        &display_spaces("A", 2, &ROW),
    );
    assert_eq!(
        left,
        Some(SpaceSwitch {
            direction: Some(SpaceDirection::Left),
            desktop: Some(2),
            desktops: 3,
        })
    );

    let jump = switch_between(
        Some(&display_spaces("A", 2, &ROW)),
        &display_spaces("A", 3, &ROW),
    );
    assert_eq!(
        jump,
        Some(SpaceSwitch {
            direction: Some(SpaceDirection::Right),
            desktop: Some(3),
            desktops: 3,
        })
    );
}

#[test]
fn fullscreen_closed_and_unchanged_spaces_report_expected_switch_facts() {
    let into_full = switch_between(
        Some(&display_spaces("A", 2, &ROW)),
        &display_spaces("A", 9, &ROW),
    );
    assert_eq!(
        into_full,
        Some(SpaceSwitch {
            direction: Some(SpaceDirection::Right),
            desktop: None,
            desktops: 3,
        })
    );

    let after_close = [(1, true), (2, true)];
    let closed = switch_between(
        Some(&display_spaces("A", 9, &ROW)),
        &display_spaces("A", 2, &after_close),
    );
    assert_eq!(
        closed,
        Some(SpaceSwitch {
            direction: None,
            desktop: Some(2),
            desktops: 2,
        })
    );

    assert_eq!(
        switch_between(
            Some(&display_spaces("A", 2, &ROW)),
            &display_spaces("A", 2, &ROW)
        ),
        None
    );
    assert_eq!(switch_between(None, &display_spaces("A", 2, &ROW)), None);
}

#[test]
fn multi_display_space_switch_tracks_only_the_island_display() {
    let before = vec![
        display_spaces("UUID-A", 1, &ROW),
        display_spaces("UUID-B", 10, &[(10, true), (11, true)]),
    ];
    let other_moved = vec![
        display_spaces("UUID-A", 1, &ROW),
        display_spaces("UUID-B", 11, &[(10, true), (11, true)]),
    ];
    assert_eq!(space_switched(&before, &other_moved, Some("uuid-a")), None);
    assert_eq!(
        space_switched(&before, &other_moved, Some("UUID-B")),
        Some(SpaceSwitch {
            direction: Some(SpaceDirection::Right),
            desktop: Some(2),
            desktops: 2,
        })
    );
    assert_eq!(pick_display_spaces(&before, Some("UUID-C")), None);

    let single_before = vec![display_spaces("Main", 1, &ROW)];
    let single_after = vec![display_spaces("Main", 2, &ROW)];
    assert_eq!(
        space_switched(&single_before, &single_after, Some("other-id")),
        Some(SpaceSwitch {
            direction: Some(SpaceDirection::Right),
            desktop: Some(2),
            desktops: 3,
        })
    );
    assert_eq!(
        pick_display_spaces(&single_after, None).map(|entry| entry.current),
        Some(2)
    );
}
