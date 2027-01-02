use crate::bar::{
    items::{Offered, Placement, Zone},
    line::{FLOOR, LineSize, plan_around, plan_beside},
    plan::{Measured, Plan, PlanRules},
    room::AUTO_WING_MAX,
};

const RULES: PlanRules = PlanRules {
    padding: 14.0,
    gap: 10.0,
    chip: 30.0,
    cap: 520.0,
    fixed: None,
    width_extra: 0.0,
    shows_more: true,
    lead: 0.0,
};
const LONG: LineSize = LineSize {
    measure: "这一句歌词很长很长一行根本放不下",
    natural: 900.0,
};
const NOTCH: f64 = 200.0;

fn item(id: &str, zone: Zone, width: f64) -> Measured {
    Measured {
        offered: Offered::new(id, zone, 0),
        width,
    }
}

fn spent(items: &[Measured], plan: &Plan) -> f64 {
    let shown = plan.left.iter().chain(&plan.center).chain(&plan.right);
    let items: f64 = shown.map(|index| items[*index].width + RULES.gap).sum();
    let chip = if plan.more.is_empty() {
        0.0
    } else {
        RULES.chip + RULES.gap
    };
    items + chip + 2.0 * RULES.padding
}

#[test]
fn a_line_widens_the_bar_by_its_longest_words_and_items_come_on_top() {
    let short = LineSize {
        measure: "短",
        natural: 40.0,
    };
    let items = [item("a", Zone::Right, 50.0)];
    assert_eq!(plan_beside(&[], &[], RULES, short).width, 280.0);
    assert_eq!(plan_beside(&[], &[], RULES, LONG).width, 340.0);
    let made = plan_beside(&items, &[], RULES, LONG);
    assert_eq!((made.width, made.line), (400.0, 400.0 - 28.0 - 60.0));
}

#[test]
fn a_full_bar_puts_items_away_before_the_line_gets_too_narrow() {
    let items: Vec<_> = (0..9)
        .map(|at| item(&at.to_string(), Zone::Right, 80.0))
        .collect();
    let made = plan_beside(&items, &[], RULES, LONG);
    assert!(made.width <= RULES.cap && made.line >= FLOOR);
    assert!(!made.right.is_empty() && !made.more.is_empty());
    assert!((spent(&items, &made) + made.line - made.width).abs() < 0.001);
    let fixed = PlanRules {
        fixed: Some(240.0),
        ..RULES
    };
    let made = plan_beside(&items, &[], fixed, LONG);
    assert_eq!((made.width, made.right.len()), (240.0, 0));
    assert!(made.line >= FLOOR);
}

#[test]
fn the_middle_item_stays_beside_the_line_on_a_wide_bar_and_moves_right_on_a_narrow_one() {
    let items = [
        item("clock", Zone::Center, 40.0),
        item("a", Zone::Right, 30.0),
    ];
    let wide = PlanRules {
        fixed: Some(500.0),
        ..RULES
    };
    let made = plan_beside(&items, &[], wide, LONG);
    assert_eq!((made.center, made.right), (vec![0], vec![1]));
    assert_eq!(made.line, (500.0 - 28.0 - 40.0 - 20.0) / 2.0);
    let made = plan_beside(&items, &[], RULES, LONG);
    assert!(made.width < 440.0 || made.center.is_empty());
    let narrow = PlanRules {
        fixed: Some(420.0),
        ..RULES
    };
    let made = plan_beside(&items, &[], narrow, LONG);
    assert_eq!((made.center, made.right), (vec![], vec![0, 1]));
}

#[test]
fn beside_a_notch_the_items_stand_on_both_sides_and_never_under_it() {
    let items = [
        item("a", Zone::Left, 60.0),
        item("b", Zone::Center, 40.0),
        item("c", Zone::Right, 50.0),
    ];
    let made = plan_around(&items, &[], RULES, (NOTCH, 600.0), None);
    assert_eq!((made.left, made.right), (vec![0], vec![1, 2]));
    let wing = (made.width - NOTCH) / 2.0;
    assert_eq!(wing, 14.0 + 40.0 + 10.0 + 50.0 + 10.0);
    let bare = plan_around(&[], &[], RULES, (NOTCH, 600.0), None);
    assert_eq!(bare.width, NOTCH + 2.0 * 56.0);
}

#[test]
fn a_line_under_the_notch_widens_the_wings_and_a_wing_has_its_limit() {
    let made = plan_around(&[], &[], RULES, (NOTCH, 600.0), Some(LONG));
    assert_eq!(made.width, NOTCH + 2.0 * (56.0 + 60.0));
    let items: Vec<_> = (0..9)
        .map(|at| item(&at.to_string(), Zone::Right, 60.0))
        .collect();
    let made = plan_around(&items, &[], RULES, (NOTCH, 600.0), Some(LONG));
    assert_eq!(made.width, NOTCH + 2.0 * AUTO_WING_MAX);
    assert_eq!(made.left.len() + made.right.len() + made.more.len(), 9);
    assert!(!made.more.is_empty());
    let made = plan_around(&items, &[], RULES, (NOTCH, 90.0), Some(LONG));
    assert_eq!(made.width, NOTCH + 180.0);
}

#[test]
fn what_the_user_put_behind_the_chip_stays_there_with_a_line_or_a_notch() {
    let items = [item("a", Zone::Left, 40.0), item("b", Zone::Right, 40.0)];
    let saved = [Placement {
        in_more: true,
        ..Placement::new("a", Zone::Left)
    }];
    let beside = plan_beside(&items, &saved, RULES, LONG);
    let around = plan_around(&items, &saved, RULES, (NOTCH, 600.0), None);
    assert_eq!((beside.more, around.more), (vec![0], vec![0]));
    assert!(around.chip_on_left);
}

#[test]
fn user_placed_items_beside_a_notch_go_to_more_instead_of_crossing_sides() {
    let items = [
        item("a", Zone::Left, 60.0),
        item("b", Zone::Left, 60.0),
        item("c", Zone::Left, 60.0),
        item("d", Zone::Right, 20.0),
        item("e", Zone::Right, 20.0),
    ];
    let saved = [
        Placement::new("a", Zone::Left),
        Placement::new("b", Zone::Left),
        Placement::new("c", Zone::Left),
    ];
    let fixed = plan_around(&items, &saved, RULES, (NOTCH, 160.0), None);
    assert_eq!(fixed.left, vec![0, 1]);
    assert_eq!(fixed.right, vec![3, 4]);
    assert_eq!(fixed.more, vec![2]);

    let auto = plan_around(&items, &[], RULES, (NOTCH, 160.0), None);
    assert_eq!(auto.left, vec![0, 1]);
    assert_eq!(auto.right, vec![2, 3, 4]);
    assert!(auto.more.is_empty());
}
