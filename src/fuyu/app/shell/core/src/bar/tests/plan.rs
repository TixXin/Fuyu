use crate::bar::{
    items::{Offered, Placement, Zone},
    plan::{Measured, Plan, PlanRules, plan},
    width::MIN_BARE_WIDTH,
};

const RULES: PlanRules = PlanRules {
    padding: 14.0,
    gap: 10.0,
    chip: 28.0,
    cap: 520.0,
    fixed: None,
    width_extra: 0.0,
    shows_more: true,
    lead: 0.0,
};

fn item(id: &str, zone: Zone, rank: u32, width: f64) -> Measured {
    Measured {
        offered: Offered::new(id, zone, rank),
        width,
    }
}

fn many(count: u32) -> Vec<Measured> {
    (0..count)
        .map(|rank| item(&rank.to_string(), Zone::Right, rank, 90.0))
        .collect()
}

#[test]
fn an_empty_bar_is_the_smallest_one() {
    let plan = plan(&[], &[], RULES);
    assert!(plan.is_empty());
    assert_eq!(plan.width, MIN_BARE_WIDTH);
}

#[test]
fn the_bar_is_as_wide_as_what_it_shows() {
    let items = [
        item("a", Zone::Left, 0, 60.0),
        item("b", Zone::Right, 1, 80.2),
    ];
    let plan = plan(&items, &[], RULES);
    assert_eq!((plan.left, plan.right), (vec![0], vec![1]));
    assert_eq!(plan.width, 14.0 + 60.0 + 10.0 + 81.0 + 14.0);
}

#[test]
fn what_does_not_fit_goes_behind_the_chip_and_the_bar_stays_within_its_cap() {
    let plan = plan(&many(8), &[], RULES);
    assert_eq!(plan.right, [0, 1, 2, 3]);
    assert_eq!(plan.more, [4, 5, 6, 7]);
    assert!(plan.width <= RULES.cap);
}

#[test]
fn without_the_chip_the_rest_is_simply_not_shown() {
    let rules = PlanRules {
        shows_more: false,
        ..RULES
    };
    let plan = plan(&many(8), &[], rules);
    assert_eq!(plan.right.len(), 5);
    assert!(plan.more.is_empty());
}

#[test]
fn saved_places_win_and_empty_items_take_no_room() {
    let items = [
        item("a", Zone::Right, 0, 60.0),
        item("b", Zone::Right, 1, 60.0),
        item("c", Zone::Right, 2, 0.0),
        item("d", Zone::Right, 3, 60.0),
    ];
    let saved = [
        Placement::new("b", Zone::Left),
        Placement {
            in_more: true,
            ..Placement::new("a", Zone::Right)
        },
        Placement {
            hidden: true,
            ..Placement::new("d", Zone::Right)
        },
    ];
    let made = plan(&items, &saved, RULES);
    assert_eq!(
        made,
        Plan {
            left: vec![1],
            more: vec![0],
            width: 14.0 + 60.0 + 10.0 + 28.0 + 14.0,
            ..Plan::default()
        }
    );
}

#[test]
fn what_is_in_the_middle_keeps_the_same_room_on_both_sides() {
    let items = [
        item("a", Zone::Left, 0, 40.0),
        item("b", Zone::Center, 1, 100.0),
        item("c", Zone::Right, 2, 70.0),
    ];
    let plan = plan(&items, &[], RULES);
    assert_eq!(plan.width, 100.0 + 2.0 * (70.0 + 10.0) + 28.0);
}

#[test]
fn a_fixed_width_does_not_follow_the_content() {
    let rules = PlanRules {
        fixed: Some(240.0),
        ..RULES
    };
    let plan = plan(&many(4), &[], rules);
    assert_eq!(plan.width, 240.0);
    assert_eq!((plan.right.len(), plan.more.len()), (1, 3));
}

#[test]
fn a_lead_takes_room_at_the_left_and_never_goes_behind_the_chip() {
    let led = PlanRules {
        lead: 25.4,
        ..RULES
    };
    let alone = plan(&[], &[], led);
    assert!(alone.is_empty());
    assert_eq!(alone.width, MIN_BARE_WIDTH);
    let items = [
        item("a", Zone::Left, 0, 60.0),
        item("b", Zone::Right, 1, 80.0),
    ];
    let both = plan(&items, &[], led);
    assert_eq!(
        both.width,
        14.0 + 26.0 + 10.0 + 60.0 + 10.0 + 80.0 + 14.0
    );
    let wide = PlanRules {
        lead: 120.0,
        ..RULES
    };
    let full = plan(&many(8), &[], wide);
    assert_eq!((full.right.len(), full.more.len()), (3, 5));
    assert!(full.width <= RULES.cap);
}

#[test]
fn a_held_item_leaves_its_zone_and_one_that_did_not_fit_is_not_held() {
    let items = [item("a", Zone::Left, 0, 40.0), item("b", Zone::Center, 1, 60.0)];
    let mut made = plan(&items, &[], RULES);
    assert!(made.hold(1));
    assert_eq!(made.held, Some(Zone::Center));
    assert!(made.center.is_empty());
    assert!(!made.is_empty());
    let mut full = plan(&many(8), &[], RULES);
    let away = full.more[0];
    assert!(!full.hold(away));
    assert_eq!(full.held, None);
}
