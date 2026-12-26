use crate::bar::pill::{ChipRules, TriPill, fit_pill, widest_inner_width};

fn rules() -> ChipRules {
    ChipRules::new(8.0, 26.0)
}

fn away(widths: &[f64], capacity: f64) -> Vec<bool> {
    fit_pill(widths, capacity, rules()).away
}

#[test]
fn everything_stays_on_the_bar_while_it_fits() {
    let fit = fit_pill(&[24.0, 40.0, 30.0], 200.0, rules());
    assert_eq!(fit.away, [false, false, false]);
    assert!(!fit.chip);
    assert_eq!(fit.used, 24.0 + 40.0 + 30.0 + 3.0 * 8.0);
}

#[test]
fn later_items_go_first_and_the_chip_takes_room_of_its_own() {
    let fit = fit_pill(&[24.0, 40.0, 30.0, 50.0], 140.0, rules());
    assert_eq!(fit.away, [false, false, true, true]);
    assert!(fit.chip && fit.used <= 140.0);
}

#[test]
fn a_wide_item_behind_the_chip_does_not_hold_back_a_narrow_one_after_it() {
    assert_eq!(away(&[24.0, 120.0, 20.0], 100.0), [false, true, false]);
}

#[test]
fn an_item_that_draws_nothing_is_never_put_away() {
    assert_eq!(
        away(&[0.0, 60.0, 0.0, 60.0], 120.0),
        [false, false, false, true]
    );
}

#[test]
fn a_kept_chip_reserves_its_room_and_switching_put_away_off_keeps_every_item() {
    let forced = ChipRules {
        force_chip: true,
        ..rules()
    };
    assert_eq!(fit_pill(&[40.0, 40.0], 96.0, forced).away, [false, true]);
    let manual = ChipRules {
        auto: false,
        ..rules()
    };
    assert_eq!(
        fit_pill(&[40.0, 40.0, 40.0], 60.0, manual).away,
        [false, false, false]
    );
}

#[test]
fn the_widest_inner_width_is_the_room_left_up_to_the_cap() {
    assert_eq!(widest_inner_width(380.0, 380.0, 520.0), 520.0);
    assert_eq!(widest_inner_width(260.0, 260.0, 520.0), 520.0);
    assert_eq!(widest_inner_width(336.0, 340.0, 520.0), 516.0);
    assert_eq!(widest_inner_width(600.0, 600.0, 520.0), 600.0);
}

#[test]
fn a_bar_widened_past_520_counts_the_widened_cap_before_items_go_away() {
    assert_eq!(widest_inner_width(880.0, 880.0, 940.0), 940.0);
    let capacity = widest_inner_width(520.0, 520.0, 940.0);
    let rules = ChipRules::new(8.0, 40.0);
    assert!(!fit_pill(&[120.0; 7], capacity, rules).chip);
    assert!(fit_pill(&[120.0; 7], 520.0, rules).chip);
}

#[test]
fn the_wider_side_is_put_away_before_the_centre() {
    let fit = TriPill {
        left: &[20.0],
        center: &[60.0],
        right: &[40.0, 80.0, 90.0],
        fixed_left: 18.0,
        fixed_right: 18.0,
        capacity: 300.0,
        rules: ChipRules::new(8.0, 28.0),
    }
    .fit();
    assert_eq!(fit.center, [false]);
    assert!(fit.chip && fit.right[2]);
    assert!(!fit.left[0]);
}
