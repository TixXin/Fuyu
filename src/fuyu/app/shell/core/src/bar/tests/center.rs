use crate::bar::center::{CenterConflict, CenterPlan, CenterRules, Zones, place_center};

fn plan(rules: CenterRules, center: &[&'static str]) -> CenterPlan<&'static str> {
    place_center(
        rules,
        Zones {
            left: vec!["l1"],
            center: center.to_vec(),
            right: vec!["r1"],
        },
    )
}

#[test]
fn center_items_stay_centred_when_idle_and_go_right_beside_a_notch() {
    let idle = plan(CenterRules::default(), &["c1", "c2"]);
    assert_eq!(idle.zones.center, ["c1", "c2"]);
    assert_eq!(idle.zones.left, ["l1"]);
    assert_eq!(idle.zones.right, ["r1"]);
    assert!(!idle.coexist);
    let notch = plan(
        CenterRules {
            notch: true,
            coexist_fits: true,
            ..CenterRules::default()
        },
        &["c1"],
    );
    assert!(notch.zones.center.is_empty());
    assert_eq!(notch.zones.right, ["c1", "r1"]);
}

#[test]
fn a_main_line_applies_the_conflict_setting_and_an_interrupt_always_hides() {
    let base = CenterRules {
        has_main_line: true,
        coexist_fits: true,
        ..CenterRules::default()
    };
    let with = |conflict| plan(CenterRules { conflict, ..base }, &["clock"]);
    assert!(with(CenterConflict::Hide).zones.center.is_empty());
    assert_eq!(with(CenterConflict::Left).zones.left, ["l1", "clock"]);
    assert_eq!(with(CenterConflict::Right).zones.right, ["clock", "r1"]);
    let coexist = with(CenterConflict::default());
    assert!(coexist.coexist);
    assert_eq!(coexist.zones.center, ["clock"]);

    let narrow = plan(
        CenterRules {
            conflict: CenterConflict::Coexist,
            coexist_fits: false,
            ..base
        },
        &["clock"],
    );
    assert!(!narrow.coexist && narrow.zones.center.is_empty());
    assert_eq!(narrow.zones.right, ["clock", "r1"]);

    let interrupted = plan(
        CenterRules {
            interrupted: true,
            conflict: CenterConflict::Left,
            ..base
        },
        &["clock"],
    );
    assert_eq!(interrupted.zones.left, ["l1"]);
    assert!(interrupted.zones.center.is_empty());
}
