use super::super::notch::{
    NOTCH_BOTTOM_RADIUS, collapsed_size, resolve_auto_form, shown_auto_form,
};
use super::super::*;

const NOTCH: Notch = Notch::real(200.0, 32.0);

fn sized(
    width: f64,
    scale: f64,
    notch: Notch,
    tucked: bool,
    drop: bool,
    ring_extra: f64,
) -> (f64, f64) {
    let stage = Stage {
        collapsed_width: width,
        collapsed_scale: scale,
        tucked,
        notch_drop: drop,
        notch_ring_extra: ring_extra,
        ..Stage::default()
    };
    collapsed_size(&stage, notch)
}

#[test]
fn collapsed_island_is_at_least_notch_plus_two_wings() {
    let (width, height) = sized(220.0, 1.0, NOTCH, false, false, 0.0);
    assert_eq!(width, 200.0 + 2.0 * MIN_NOTCH_WING);
    assert_eq!(height, 32.0);
    assert_eq!(sized(500.0, 1.0, NOTCH, false, false, 0.0).0, 500.0);
}

#[test]
fn sizes_are_in_unscaled_layer_units() {
    let (width, height) = sized(220.0, 0.8, NOTCH, false, false, 0.0);
    assert!((width - (250.0 + 2.0 * MIN_NOTCH_WING)).abs() < 1e-9);
    assert!((height - 40.0).abs() < 1e-9);
}

#[test]
fn a_message_drops_one_row_below_the_notch() {
    assert_eq!(
        sized(220.0, 1.0, NOTCH, false, true, 0.0).1,
        32.0 + NOTCH_DROP_HEIGHT
    );
}

#[test]
fn a_full_notch_ring_grows_the_island_below_the_notch_but_not_when_tucked() {
    assert_eq!(sized(220.0, 1.0, NOTCH, false, false, 5.0).1, 37.0);
    assert_eq!(
        sized(220.0, 1.0, NOTCH, false, true, 5.0).1,
        37.0 + NOTCH_DROP_HEIGHT
    );
    assert_eq!(sized(340.0, 1.0, NOTCH, true, false, 5.0).1, 32.0);
    assert_eq!(
        sized(240.0, 1.0, Notch::simulated(1.0), false, false, 5.0).1,
        32.0
    );
    assert_eq!(notch_ring_extra(Some(40.0)), MAX_NOTCH_RING_EXTRA);
    assert_eq!(notch_ring_extra(Some(f64::NAN)), 0.0);
    assert_eq!(notch_ring_extra(None), 0.0);
}

#[test]
fn tucked_island_hides_just_inside_the_notch() {
    let (width, height) = sized(340.0, 1.0, NOTCH, true, true, 0.0);
    assert_eq!(width, 200.0 - 2.0 * TUCKED_NOTCH_INSET);
    assert_eq!(height, 32.0);
}

#[test]
fn notch_only_when_centered_flush_and_over_the_menu_bar() {
    let base = Stage {
        fit_notch: true,
        under_menu_bar: false,
        ..Stage::default()
    };
    assert!(wants_notch(&base));
    assert!(!wants_notch(&Stage {
        fit_notch: false,
        ..base
    }));
    assert!(!wants_notch(&Stage {
        under_menu_bar: true,
        ..base
    }));
    assert!(!wants_notch(&Stage {
        margin_y: 8.0,
        ..base
    }));
    assert!(!wants_notch(&Stage {
        position: Some(Position::at(10, 0)),
        ..base
    }));
}

#[test]
fn a_notch_left_behind_by_a_drag_is_settled_again() {
    let on_notch = Stage {
        fit_notch: true,
        under_menu_bar: false,
        notch: Some(NOTCH),
        ..Stage::default()
    };
    assert!(!has_stale_notch(&on_notch));
    assert!(has_stale_notch(&Stage {
        under_menu_bar: true,
        ..on_notch
    }));
    let dragged = Stage {
        position: Some(Position::at(420, 180)),
        ..on_notch
    };
    assert!(has_stale_notch(&dragged));
    assert!(!has_stale_notch(&Stage {
        notch: None,
        ..dragged
    }));
}

#[test]
fn auto_form_fits_the_notch_only_on_a_screen_with_one() {
    let auto = Stage {
        auto_form: true,
        under_menu_bar: true,
        margin_y: 12.0,
        ..Stage::default()
    };
    let on_notch = resolve_auto_form(&auto, true);
    assert!(on_notch.fit_notch && !on_notch.under_menu_bar && on_notch.margin_y == 0.0);
    assert!(wants_notch(&on_notch));
    assert_eq!(shown_auto_form(&on_notch), Some(AutoForm::Notch));
    let elsewhere = resolve_auto_form(
        &Stage {
            fit_notch: true,
            ..auto
        },
        false,
    );
    assert!(!elsewhere.fit_notch && elsewhere.under_menu_bar && elsewhere.margin_y == 12.0);
    assert_eq!(shown_auto_form(&elsewhere), Some(AutoForm::Top));
}

#[test]
fn chosen_forms_are_left_alone() {
    let top = Stage {
        under_menu_bar: true,
        ..Stage::default()
    };
    let resolved = resolve_auto_form(&top, true);
    assert!(!resolved.fit_notch && resolved.under_menu_bar);
    assert_eq!(shown_auto_form(&resolved), None);
    let notch = Stage {
        fit_notch: true,
        under_menu_bar: false,
        ..Stage::default()
    };
    let resolved_notch = resolve_auto_form(&notch, false);
    assert!(resolved_notch.fit_notch && !resolved_notch.under_menu_bar);
}

#[test]
fn simulated_notch_is_240_by_32_with_a_30_percent_gap_and_scales() {
    let notch = Notch::simulated(1.0);
    assert!((notch.width - 72.0).abs() < 1e-9);
    assert_eq!(notch.height, 32.0);
    assert!(notch.slides_to_tuck());
    let scaled = Notch::simulated(1.25);
    assert!((scaled.height - 40.0).abs() < 1e-9);
    assert!((scaled.tucked_depth() - 34.0).abs() < 1e-9);
    assert_eq!(scaled.bottom_radius(true), NOTCH_BOTTOM_RADIUS);
}

#[test]
fn tucked_simulated_notch_keeps_its_width_and_drops_no_row() {
    let (width, height) = sized(240.0, 1.0, Notch::simulated(1.0), true, true, 0.0);
    assert_eq!(width, 240.0);
    assert_eq!(height, 32.0);
}
