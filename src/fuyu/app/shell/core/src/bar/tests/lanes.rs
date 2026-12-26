use crate::bar::{
    lanes::{
        Entry, LEAST_PER_WING, Pair, Side, Wing, WingFit, WingItem, auto_wing, balanced_lanes,
        fit_wings, is_unbalanced, least_wing,
    },
    pill::ChipRules,
    room::AUTO_WING_MAX,
};

const GAP: f64 = 8.0;
const CHIP: f64 = 26.0;

fn rules() -> ChipRules {
    ChipRules::new(GAP, CHIP)
}

fn forced() -> ChipRules {
    ChipRules {
        force_chip: true,
        ..rules()
    }
}

fn wing(widths: &[f64], capacity: f64) -> Wing {
    Wing {
        items: widths.iter().map(|width| WingItem::fixed(*width)).collect(),
        capacity,
    }
}

fn movable(widths: &[f64], capacity: f64) -> Wing {
    Wing {
        items: widths
            .iter()
            .map(|width| WingItem::movable(*width))
            .collect(),
        capacity,
    }
}

fn fit(left: &[f64], right: &[f64]) -> WingFit {
    fit_wings(&Pair::new(wing(left, 80.0), wing(right, 80.0)), rules(), 0)
}

fn origins(lane: &[Entry]) -> Vec<(Side, usize)> {
    lane.iter().map(|entry| (entry.from, entry.index)).collect()
}

#[test]
fn nothing_is_put_away_while_both_wings_fit() {
    let fit = fit(&[54.0], &[24.0, 20.0]);
    assert_eq!(fit.away, Pair::new(vec![false], vec![false, false]));
    assert_eq!(fit.chip, None);
    assert_eq!(fit.used, Pair::new(54.0, 52.0));
}

#[test]
fn an_item_that_does_not_fit_is_skipped_and_narrower_ones_after_it_still_get_a_place() {
    let fit = fit(&[9.0], &[50.0, 50.0, 12.0]);
    assert_eq!(fit.away.right, [false, true, false]);
    assert_eq!(fit.away.left, [false]);
    assert_eq!(fit.used.right, 50.0 + GAP + 12.0);
}

#[test]
fn a_wide_item_does_not_take_the_narrow_ones_after_it_behind_the_chip() {
    assert_eq!(
        fit(&[], &[40.0, 60.0, 10.0]).away.right,
        [false, true, false]
    );
}

#[test]
fn an_item_that_does_not_fit_its_wing_moves_into_the_other_wings_free_room() {
    let wings = Pair::new(wing(&[20.0], 80.0), movable(&[28.0, 48.0, 40.0], 80.0));
    let fit = fit_wings(&wings, rules(), 0);
    assert_eq!(fit.away.right, [false, false, false]);
    assert_eq!(fit.moved.right, [false, true, false]);
    assert_eq!(fit.chip, None);
    assert_eq!(fit.used, Pair::new(20.0 + GAP + 48.0, 28.0 + GAP + 40.0));
}

#[test]
fn an_item_the_user_placed_goes_behind_the_chip_instead_of_moving() {
    let fit = fit(&[28.0], &[28.0, 60.0]);
    assert_eq!(fit.away.right, [false, true]);
    assert_eq!(fit.moved.right, [false, false]);
    assert_eq!(fit.chip, Some(Side::Left));
}

#[test]
fn an_item_that_draws_nothing_is_never_counted_or_put_away() {
    let fit = fit(&[9.0], &[0.0, 50.0, 0.0, 50.0, 0.0]);
    assert_eq!(fit.away.right, [false, false, false, true, false]);
    assert_eq!(fit.waiting(Pair::new(&[1], &[1, 1, 1, 1, 1])), 1);
}

#[test]
fn the_chip_goes_to_the_wing_with_more_room_left_and_to_the_left_on_a_tie() {
    assert_eq!(fit(&[9.0], &[50.0, 50.0]).chip, Some(Side::Left));
    assert_eq!(fit(&[70.0, 70.0], &[20.0]).chip, Some(Side::Right));
    assert_eq!(fit(&[40.0, 70.0], &[40.0, 70.0]).chip, Some(Side::Left));
}

#[test]
fn the_roomier_wing_gives_up_one_more_item_when_neither_has_room_for_the_chip() {
    let fit = fit(&[70.0, 30.0], &[40.0, 30.0, 30.0]);
    assert_eq!(fit.chip, Some(Side::Left));
    assert_eq!(fit.away.left, [true, false]);
    assert_eq!(fit.away.right, [false, false, true]);
    assert!(fit.used.left <= 80.0 && fit.used.right <= 80.0);
}

#[test]
fn what_is_drawn_never_exceeds_a_wings_room() {
    let cases: [&[f64]; 6] = [
        &[30.0, 30.0, 30.0, 30.0],
        &[80.0],
        &[81.0],
        &[10.0; 7],
        &[79.0, 1.0],
        &[50.0, 20.0, 45.0, 9.0],
    ];
    for widths in cases {
        let wings = Pair::new(movable(widths, 60.0), movable(widths, 80.0));
        let fit = fit_wings(&wings, rules(), 0);
        assert!(
            fit.used.left <= 60.0 && fit.used.right <= 80.0,
            "{widths:?}"
        );
    }
}

#[test]
fn a_grouped_unit_counts_as_many_as_it_holds() {
    let fit = fit(&[9.0], &[60.0, 44.0]);
    assert_eq!(fit.waiting(Pair::new(&[1], &[1, 2])), 2);
}

#[test]
fn an_item_kept_in_the_panel_draws_the_chip_even_when_everything_fits() {
    let wings = Pair::new(wing(&[9.0], 80.0), wing(&[24.0, 20.0], 80.0));
    let fit = fit_wings(&wings, forced(), 0);
    assert_eq!(fit.away, Pair::new(vec![false], vec![false, false]));
    assert_eq!(fit.chip, Some(Side::Left));
    assert_eq!(fit.used.left, 9.0 + GAP + CHIP);
}

#[test]
fn a_forced_chip_still_makes_room_for_itself() {
    let wings = Pair::new(wing(&[70.0], 80.0), wing(&[70.0], 80.0));
    let fit = fit_wings(&wings, forced(), 0);
    assert_eq!(fit.chip, Some(Side::Left));
    assert_eq!(fit.away, Pair::new(vec![true], vec![false]));
}

#[test]
fn with_putting_away_switched_off_the_chip_appears_only_when_forced() {
    let wings = Pair::new(wing(&[9.0], 80.0), wing(&[50.0; 3], 80.0));
    let off = ChipRules {
        auto: false,
        ..rules()
    };
    let fit = fit_wings(&wings, off, 0);
    assert_eq!(fit.away.right, [false; 3]);
    assert_eq!(fit.chip, None);
    let forced = ChipRules {
        force_chip: true,
        ..off
    };
    let fit = fit_wings(&wings, forced, 0);
    assert_eq!(fit.away.right, [false; 3]);
    assert_eq!(fit.chip, Some(Side::Left));
}

#[test]
fn a_wing_short_of_two_items_takes_those_next_to_the_notch_in_reading_order() {
    let lanes = balanced_lanes(&[31.0], &[20.0, 66.0, 34.0], 2);
    assert_eq!(origins(&lanes.left), [(Side::Left, 0), (Side::Right, 0)]);
    assert_eq!(origins(&lanes.right), [(Side::Right, 1), (Side::Right, 2)]);
    let back = balanced_lanes(&[10.0, 20.0, 30.0, 40.0], &[], 2);
    assert_eq!(origins(&back.left), [(Side::Left, 0), (Side::Left, 1)]);
    assert_eq!(origins(&back.right), [(Side::Left, 2), (Side::Left, 3)]);
}

#[test]
fn balancing_skips_empty_items_and_leaves_wings_alone_when_neither_is_short() {
    let lanes = balanced_lanes(&[9.0], &[0.0, 50.0, 0.0, 40.0, 30.0], 2);
    assert_eq!(origins(&lanes.left), [(Side::Left, 0), (Side::Right, 1)]);
    assert_eq!(balanced_lanes(&[9.0], &[50.0, 40.0], 2).left.len(), 1);
    let even = balanced_lanes(&[9.0, 9.0], &[50.0, 40.0, 30.0], 2);
    assert_eq!(even.left.len(), 2);
    assert!(is_unbalanced(1, 3, LEAST_PER_WING));
    assert!(!is_unbalanced(1, 2, LEAST_PER_WING));
    assert!(is_unbalanced(3, 0, LEAST_PER_WING));
}

#[test]
fn user_placed_items_are_balanced_too() {
    let wings = Pair::new(wing(&[31.0], 110.0), wing(&[20.0, 66.0, 34.0], 110.0));
    let fit = fit_wings(&wings, rules(), 2);
    assert_eq!(fit.away.right, [false; 3]);
    assert_eq!(fit.moved.right, [true, false, false]);
    assert_eq!(fit.chip, None);
    assert_eq!(fit.used, Pair::new(31.0 + GAP + 20.0, 66.0 + GAP + 34.0));
}

#[test]
fn the_least_wing_fits_two_items_and_the_chip_when_more_are_waiting() {
    let reserved = Pair::new(20.0, 28.0);
    let even = balanced_lanes(&[31.0], &[20.0, 66.0, 34.0], 2);
    assert_eq!(
        least_wing(&even, reserved, rules(), 2),
        28.0 + 66.0 + GAP + 34.0
    );
    let crowded = balanced_lanes(&[31.0, 20.0, 40.0], &[66.0, 34.0], 2);
    let left = 20.0 + 31.0 + GAP + 20.0;
    let right: f64 = 28.0 + 66.0 + GAP + 34.0;
    assert_eq!(
        least_wing(&crowded, reserved, rules(), 2),
        right.max(left + CHIP + GAP)
    );
}

#[test]
fn a_forced_chip_gets_room_of_its_own_beside_the_first_item() {
    let lanes = balanced_lanes(&[46.0], &[33.0, 20.0], 2);
    let room = least_wing(&lanes, Pair::new(20.0, 20.0), forced(), 2);
    let left: f64 = 20.0 + 46.0 + GAP + CHIP;
    assert_eq!(room, left.max(20.0 + 33.0 + GAP + 20.0));
    let wings = Pair::new(wing(&[46.0], room - 20.0), wing(&[33.0, 20.0], room - 20.0));
    let fit = fit_wings(&wings, forced(), 2);
    assert_eq!(fit.away, Pair::new(vec![false], vec![false, false]));
    assert_eq!(fit.chip, Some(Side::Left));
}

#[test]
fn a_wing_grows_by_itself_to_a_limit_and_a_width_set_by_hand_is_kept() {
    const PADDING: f64 = 20.0;
    let wings = |wing: f64| {
        let side = |widths: [f64; 2]| Wing {
            items: widths.map(WingItem::movable).to_vec(),
            capacity: wing - PADDING,
        };
        Pair::new(side([114.0, 46.0]), side([110.0, 50.0]))
    };
    let reserved = Pair::new(PADDING, PADDING);
    let grown = |set: f64| auto_wing(&wings(set), reserved, rules(), set);
    let away = |wing: f64| {
        let fit = fit_wings(&wings(wing), rules(), 1);
        let hidden = |side: &[bool]| side.iter().filter(|away| **away).count();
        hidden(&fit.away.left) + hidden(&fit.away.right)
    };
    assert_eq!(grown(100.0), AUTO_WING_MAX);
    assert!(away(grown(100.0)) > 0);
    for by_hand in [220.0, 500.0] {
        assert_eq!(grown(by_hand), by_hand);
        assert_eq!(away(by_hand), 0);
    }
}
