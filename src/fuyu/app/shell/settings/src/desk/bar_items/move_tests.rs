use app_kernel::Preferences;
use app_shell_core::bar::items::{
    Offered, Placement, Zone::{Center, Left, Right}, arrange, ids_in_zone,
};
use serde_json::{Value, json};

use super::tests::{notifications, setup};
use crate::{
    BarItemsSave::{Conflict, Saved, Unchanged},
    BarMove, BarMoveReceipt, BarMoveSave, Desk, Source,
};

const A: &str = "rust#clock";
const B: &str = "node#clock";
const C: &str = "third#clock";
const D: &str = "z#clock";
const X: &str = "x#clock";

fn trio() -> [Offered; 3] {
    [Offered::new(A, Right, 1), Offered::new(B, Right, 2), Offered::new(C, Right, 3)]
}

fn ids(items: &[Placement]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

fn save(source: &dyn Source, plan: &BarMove, offered: &[Offered]) -> BarMoveReceipt {
    let BarMoveSave::Saved(receipt) = source.save_bar_move(plan, offered).unwrap() else {
        panic!("expected a saved move")
    };
    receipt
}

#[test]
fn first_swap_survives_reopening_and_only_the_writer_can_undo_once() {
    let (home, kept, desk) = setup();
    let source: &dyn Source = &desk;
    let heard = notifications(&kept);
    let offered = &trio()[..2];
    let plan = BarMove::plan(&[], offered, B, Right, Some(A)).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), [B, A]);
    assert!(heard.try_recv().is_err());
    let mut receipt = save(source, &plan, offered);
    assert!(matches!(source.save_bar_move(&plan, offered), Ok(BarMoveSave::Unchanged)));
    let reopened = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    assert_eq!(arrange(offered, &reopened.island().0.bar_items), plan.items());
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), None);
    assert_eq!(ids(&arrange(offered, &source.island().0.bar_items)), [A, B]);
    assert_eq!(source.set_bar_items(&[], plan.proposed()), Ok(Saved));
    assert!(matches!(source.save_bar_move(&plan, offered), Ok(BarMoveSave::Unchanged)));
    assert_eq!(receipt.undo(), Ok(Unchanged));
    assert_eq!(source.island().0.bar_items, plan.proposed());
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island", "island"]);
}

#[test]
fn partial_order_restores_the_original_record_and_keeps_later_settings() {
    let (_home, kept, desk) = setup();
    let offered = trio();
    let mut raw = json!({"bar_items":[{"id":B, "zone":"right", "extra":{"v":1}}]});
    kept.set("island", &raw).unwrap();
    let original = desk.island().0.bar_items;
    let plan = BarMove::plan(&original, &offered, C, Right, Some(A)).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), [C, A, B]);
    raw["bar_fixed_width"] = json!(634);
    raw["bar_items"][0]["extra"]["v"] = json!(2);
    kept.set("island", &raw).unwrap();
    let mut receipt = save(&desk, &plan, &offered);
    assert!(desk.undo_bar_item_move(plan.proposed(), &original, C).is_err());
    let mut after = kept.get::<Value>("island").unwrap().unwrap();
    assert_eq!(after["bar_items"][2], raw["bar_items"][0]);
    after["layout"] = json!({"order":["other#page"]});
    after["page_sizes"] = json!({"other#page":{"width":760,"height":310}});
    after["bar_items"][2]["extra"]["v"] = json!(3);
    kept.set("island", &after).unwrap();
    assert_eq!(receipt.undo(), Ok(Saved));
    raw["layout"] = after["layout"].clone();
    raw["page_sizes"] = after["page_sizes"].clone();
    raw["bar_items"][0]["extra"]["v"] = json!(3);
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(raw));
}

#[test]
fn moving_one_slot_in_either_direction_and_to_the_end_keeps_defaults_where_possible() {
    let mut offered = trio();
    offered.reverse();
    for (id, before, expected) in [
        (A, Some(C), [B, A, C]),
        (C, Some(B), [A, C, B]),
        (A, None, [B, C, A]),
        (C, Some(A), [C, A, B]),
    ] {
        let plan = BarMove::plan(&[], &offered, id, Right, before).unwrap().unwrap();
        assert_eq!(ids(plan.items()), expected);
        assert_eq!(ids(&arrange(&offered, plan.proposed())), expected);
        for index in 0..plan.proposed().len() {
            let mut fewer = plan.proposed().to_vec();
            fewer.remove(index);
            assert_ne!(ids(&arrange(&offered, &fewer)), expected);
        }
    }
    let equal = [Offered::new("p#b", Right, 0), Offered::new("p#a", Right, 0)];
    let plan = BarMove::plan(&[], &equal, "p#b", Right, Some("p#a")).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), ["p#b"]);
    assert_eq!(ids(&arrange(&equal, plan.proposed())), ["p#b", "p#a"]);
}

#[test]
fn inserting_between_defaults_needs_one_anchor_and_never_pins_another_zone() {
    let (_home, kept, desk) = setup();
    let offered = [
        Offered::new(A, Left, 1), Offered::new(B, Left, 2), Offered::new(C, Right, 3),
        Offered::new("other#auto", Center, 4),
    ];
    for original in [vec![], vec![Placement::new(B, Left)], vec![Placement::new("away#bar", Center)]] {
        kept.set("island", &json!({"bar_items":original})).unwrap();
        let plan = BarMove::plan(&original, &offered, C, Left, Some(B)).unwrap().unwrap();
        let mut expected = vec![Placement::new(C, Left), Placement::new(B, Left)];
        expected.extend(original.iter().filter(|p| p.zone == Center).cloned());
        assert_eq!(plan.proposed(), expected);
        let mut receipt = save(&desk, &plan, &offered);
        let items = arrange(&offered, &desk.island().0.bar_items);
        assert_eq!(ids_in_zone(&items, Left, &offered), [A, C, B]);
        assert_eq!(receipt.undo(), Ok(Saved));
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"bar_items":original})));
    }
}

#[test]
fn leaving_a_zone_can_require_an_anchor_there_too() {
    let offered = trio();
    let original = [Placement::new(C, Right), Placement::new(A, Right)];
    let plan = BarMove::plan(&original, &offered, A, Center, None).unwrap().unwrap();
    let items = arrange(&offered, plan.proposed());
    assert_eq!(ids_in_zone(&items, Center, &offered), [A]);
    assert_eq!(ids_in_zone(&items, Right, &offered), [C, B]);
    let plan = BarMove::plan(&[], &offered, B, Left, None).unwrap().unwrap();
    assert_eq!(plan.proposed(), [Placement::new(B, Left)]);
}

#[test]
fn hidden_overflow_and_absent_items_keep_their_order_and_flags() {
    let (_home, kept, desk) = setup();
    let raw = json!({"bar_items":[
        {"id":A,"zone":"right"},
        {"id":"hidden#bar","zone":"right","hidden":true,"in_more":true},
        {"id":"more#bar","zone":"right","in_more":true},
        {"id":"away#bar","zone":"right","extra":9},
        {"id":B,"zone":"right","extra":8}
    ]});
    kept.set("island", &raw).unwrap();
    let original = desk.island().0.bar_items;
    let offered = [
        Offered::new(A, Right, 1), Offered::new(B, Right, 2),
        Offered::new("hidden#bar", Right, 3), Offered::new("more#bar", Right, 4),
    ];
    assert!(BarMove::plan(&original, &offered, A, Right, Some(B)).unwrap().is_none());
    assert!(BarMove::plan(&original, &offered, A, Right, Some("away#bar")).is_err());
    assert!(BarMove::plan(&original, &offered, "away#bar", Left, None).is_err());
    let plan = BarMove::plan(&original, &offered, B, Right, Some(A)).unwrap().unwrap();
    let mut receipt = save(&desk, &plan, &offered);
    let mut expected = raw.clone();
    expected["bar_items"].as_array_mut().unwrap().rotate_right(1);
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(expected));
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(raw));
}

#[test]
fn no_move_bad_candidates_and_lost_successors_cannot_write() {
    let (home, kept, desk) = setup();
    let offered = trio();
    let heard = notifications(&kept);
    for (id, before) in [(A, Some(A)), (B, Some(C)), (C, None)] {
        assert!(BarMove::plan(&[], &offered, id, Right, before).unwrap().is_none());
    }
    assert!(BarMove::plan(&[], &[], A, Left, None).is_err());
    assert!(BarMove::plan(&[], &offered, A, Left, Some(B)).is_err());
    assert!(BarMove::plan(&[], &offered, C, Right, Some("gone#clock")).is_err());
    let duplicate = [offered[0].clone(), offered[0].clone()];
    assert!(BarMove::plan(&[], &duplicate, A, Center, None).is_err());
    let plan = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    assert!(matches!(desk.save_bar_move(&plan, &offered[1..]), Ok(BarMoveSave::Conflict)));
    assert!(matches!(desk.save_bar_move(&plan, &[]), Ok(BarMoveSave::Conflict)));
    assert!(!home.path().join("settings.json").exists());
    assert!(heard.try_recv().is_err());
}

#[test]
fn a_newly_placed_text_item_can_change_rank_in_the_picture() {
    let (_home, _kept, desk) = setup();
    let mut offered = [
        Offered::new(A, Left, 0), Offered::new(B, Left, 2), Offered::new(C, Left, 131073),
    ];
    let automatic = offered.clone();
    offered[2] = Offered::new(C, Right, 1);
    let mut plan = BarMove::from_island(&[], &offered, &automatic, C, Left, Some(A)).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), [C, A, B]);
    assert!(!plan.refresh_preview(&offered).unwrap());
    assert_eq!(ids(&arrange(&offered, plan.proposed())), [C, A, B]);
    let mut receipt = save(&desk, &plan, &offered);
    assert_eq!(receipt.undo(), Ok(Saved));
    assert!(desk.island().0.bar_items.is_empty());
}

#[test]
fn the_preview_can_release_an_anchor_when_the_new_rank_already_orders_the_pair() {
    let automatic = [Offered::new(A, Left, 1), Offered::new(C, Left, 131072)];
    let offered = [Offered::new(A, Left, 1), Offered::new(C, Right, 0)];
    let mut plan = BarMove::from_island(&[], &offered, &automatic, C, Left, Some(A)).unwrap().unwrap();
    assert_eq!(plan.proposed(), [Placement::new(C, Left)]);
    assert_eq!(ids(&arrange(&offered, plan.proposed())), [C, A]);
    assert!(!plan.refresh_preview(&offered).unwrap());
}

#[test]
fn undo_removes_only_the_new_field_when_the_island_already_had_other_settings() {
    let (_home, kept, desk) = setup();
    let offered = trio();
    let before = json!({"bar_fixed_width":450});
    kept.set("island", &before).unwrap();
    let plan = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    let mut receipt = save(&desk, &plan, &offered);
    kept.edit(|parts| {
        parts.get_mut("island").unwrap()["bar_fixed_width"] = json!(512);
        Ok(())
    }).unwrap();
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"bar_fixed_width":512})));
}

#[test]
fn concurrent_order_changes_block_both_commit_and_undo_even_if_back_at_the_original() {
    let (_home, kept, desk) = setup();
    let offered = trio();
    let one = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    let other = BarMove::plan(&[], &offered, C, Right, Some(B)).unwrap().unwrap();
    let mut receipt = save(&desk, &one, &offered);
    let heard = notifications(&kept);
    assert!(matches!(desk.save_bar_move(&other, &offered), Ok(BarMoveSave::Conflict)));
    let mut changed = one.proposed().to_vec();
    changed.swap(0, 1);
    assert_eq!(desk.set_bar_items(one.proposed(), &changed), Ok(Saved));
    assert_eq!(receipt.undo(), Ok(Conflict));
    assert_eq!(desk.island().0.bar_items, changed);
    assert_eq!(desk.reset_all_bar_items(&changed), Ok(Saved));
    assert!(matches!(desk.save_bar_move(&other, &offered), Ok(BarMoveSave::Conflict)));
    let one = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    let mut receipt = save(&desk, &one, &offered);
    assert_eq!(desk.reset_all_bar_items(one.proposed()), Ok(Saved));
    assert_eq!(receipt.undo(), Ok(Conflict));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"; 4]);
}

#[test]
fn an_extra_field_on_a_new_anchor_blocks_the_whole_undo() {
    let (_home, kept, desk) = setup();
    let offered = trio();
    let plan = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    let mut receipt = save(&desk, &plan, &offered);
    let mut raw = kept.get::<Value>("island").unwrap().unwrap();
    raw["bar_items"][1]["future"] = json!({"data":"private-value"});
    kept.set("island", &raw).unwrap();
    let heard = notifications(&kept);
    let error = receipt.undo().unwrap_err();
    assert!(error.contains("unknown"));
    assert!(!error.contains("private-value"));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(raw));
    assert!(heard.try_recv().is_err());
}

#[test]
fn failed_writes_neither_publish_changes_nor_spend_the_receipt() {
    let (home, kept, desk) = setup();
    let offered = trio();
    let plan = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    let path = home.path().join("settings.json");
    let heard = notifications(&kept);
    std::fs::create_dir(&path).unwrap();
    assert!(desk.save_bar_move(&plan, &offered).is_err());
    assert_eq!(kept.get::<Value>("island").unwrap(), None);
    assert!(heard.try_recv().is_err());
    std::fs::remove_dir(&path).unwrap();
    assert!(matches!(desk.save_bar_move(&plan, &offered), Ok(BarMoveSave::Conflict)));
    let plan = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
    let mut receipt = save(&desk, &plan, &offered);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    std::fs::rename(&path, home.path().join("saved.json")).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(receipt.undo().is_err());
    assert_eq!(desk.island().0.bar_items, plan.proposed());
    assert!(heard.try_recv().is_err());
    std::fs::remove_dir(&path).unwrap();
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
}

fn picture(initial: &[Offered], raw: &[Offered], saved: &[Placement]) -> Vec<Offered> {
    initial.iter().map(|item| {
        if saved.iter().any(|p| p.id == item.id) {
            raw.iter().find(|entry| entry.id == item.id).unwrap().clone()
        } else {
            item.clone()
        }
    }).collect()
}

#[test]
fn moving_text_to_the_front_keeps_only_one_record_and_reopens_in_the_preview_order() {
    for (moved, initial, raw, expected) in [
        (
            C,
            [Offered::new(A, Left, 65536), Offered::new(B, Left, 65538), Offered::new(C, Left, 131073)],
            [Offered::new(A, Left, 0), Offered::new(C, Right, 1), Offered::new(B, Left, 2)],
            [C, A, B],
        ),
        (
            B,
            [Offered::new(A, Left, 65536), Offered::new(B, Left, 65537), Offered::new(C, Left, 65538)],
            [Offered::new(A, Left, 0), Offered::new(B, Left, 1), Offered::new(C, Left, 2)],
            [B, A, C],
        ),
    ] {
        let (home, kept, desk) = setup();
        let start = || BarMove::from_island(&[], &raw, &initial, moved, Left, Some(A)).unwrap().unwrap();
        let mut stale = start();
        assert!(matches!(desk.save_bar_move(&stale, &initial), Ok(BarMoveSave::Conflict)));
        let mut plan = start();
        assert_eq!(ids(plan.items()), expected);
        assert_eq!(plan.proposed(), [Placement::new(moved, Left)]);
        let mut latest = picture(&initial, &raw, plan.proposed());
        assert!(stale.refresh_preview(&latest).is_err());
        latest.reverse();
        assert_eq!(arrange(&latest, plan.proposed()), plan.items());
        assert!(!plan.refresh_preview(&latest).unwrap());
        assert_eq!(kept.get::<Value>("island").unwrap(), None);
        latest.reverse();
        let mut receipt = save(&desk, &plan, &latest);
        let reopened = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        let saved = reopened.island().0.bar_items;
        assert_eq!(saved, plan.proposed());
        assert_eq!(arrange(&picture(&initial, &raw, &saved), &saved), plan.items());
        assert_eq!(receipt.undo(), Ok(Saved));
        assert_eq!(ids(&arrange(&initial, &desk.island().0.bar_items)), [A, B, C]);
        assert_eq!(receipt.undo(), Ok(Unchanged));
    }
}

#[test]
fn the_column_replays_the_whole_order_even_when_each_zone_alone_would_match() {
    let (home, _kept, desk) = setup();
    let original = [Placement::new(C, Right), Placement::new(B, Left)];
    let offered = [Offered::new(A, Left, 1), Offered::new(B, Left, 2), Offered::new(C, Right, 3)];
    assert_eq!(desk.set_bar_items(&[], &original), Ok(Saved));
    let plan = BarMove::plan(&original, &offered, B, Right, None).unwrap().unwrap();
    let expected = [Placement::new(C, Right), Placement::new(B, Right), Placement::new(A, Left)];
    assert_eq!(plan.items(), expected);
    assert_eq!(plan.proposed(), expected);
    let mut receipt = save(&desk, &plan, &offered);
    let reopened = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    assert_eq!(arrange(&offered, &reopened.island().0.bar_items), expected);
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(desk.island().0.bar_items, original);
    assert_eq!(ids(&arrange(&offered, &original)), [C, A, B]);
}

#[test]
fn a_changed_offer_invalidates_the_drag_even_if_the_old_list_is_submitted_later() {
    let (_home, kept, desk) = setup();
    let heard = notifications(&kept);
    let [a, b, c] = trio();
    let offered = trio();
    for changed in [
        vec![a.clone(), b.clone()],
        vec![b.clone(), c.clone()],
        vec![a.clone(), c.clone()],
        vec![a.clone(), b.clone(), c.clone(), Offered::new("new#bar", Right, 4)],
        vec![a.clone(), Offered::new("other#clock", Right, 2), c.clone()],
        vec![a.clone(), b.clone(), Offered::new(C, Right, 4)],
        vec![a.clone(), b.clone(), Offered::new(C, Left, 3)],
        vec![a.clone(), b.clone(), c.clone().off()],
        vec![a.clone(), Offered::new(B, Right, 4), c.clone()],
    ] {
        let mut plan = BarMove::plan(&[], &offered, C, Right, Some(A)).unwrap().unwrap();
        assert!(matches!(desk.save_bar_move(&plan, &changed), Ok(BarMoveSave::Conflict)));
        assert!(matches!(desk.save_bar_move(&plan, &offered), Ok(BarMoveSave::Conflict)));
        assert!(plan.refresh_preview(&changed).is_err());
        assert!(matches!(desk.save_bar_move(&plan, &offered), Ok(BarMoveSave::Conflict)));
    }
    assert_eq!(kept.get::<Value>("island").unwrap(), None);
    assert!(heard.try_recv().is_err());
}

#[test]
fn a_released_anchor_must_return_to_its_own_automatic_offer() {
    let (_home, kept, desk) = setup();
    let initial = [Offered::new(A, Left, 65536), Offered::new(B, Left, 65538), Offered::new(C, Left, 131073)];
    let raw = [Offered::new(A, Left, 0), Offered::new(C, Right, 1), Offered::new(B, Left, 2)];
    let start = || BarMove::from_island(&[], &raw, &initial, C, Left, Some(A)).unwrap().unwrap();
    let mut plan = start();
    let here = picture(&initial, &raw, plan.proposed());
    let extra = picture(&initial, &raw, &[Placement::new(C, Left), Placement::new(A, Left)]);
    assert!(start().refresh_preview(&initial).is_err());
    assert!(start().refresh_preview(&extra).is_err());
    assert!(!plan.refresh_preview(&here).unwrap());
    assert!(matches!(desk.save_bar_move(&plan, &extra), Ok(BarMoveSave::Conflict)));
    assert!(matches!(desk.save_bar_move(&plan, &here), Ok(BarMoveSave::Conflict)));
    let mut changed = here;
    changed[2] = Offered::new(C, Right, 2);
    assert!(start().refresh_preview(&changed).is_err());
    assert_eq!(kept.get::<Value>("island").unwrap(), None);
}

#[test]
fn a_missing_record_survives_a_new_drag_and_a_later_arrival_stays_automatic() {
    let (_home, kept, desk) = setup();
    let away = "away#bar";
    let prior = json!({"bar_items":[{"id":away, "zone":"right", "extra":9}]});
    kept.set("island", &prior).unwrap();
    let original = desk.island().0.bar_items;
    let offered = &trio()[..2];
    let cancelled = BarMove::plan(&original, offered, A, Center, None).unwrap().unwrap();
    assert_eq!(ids(cancelled.proposed()), [A, away]);
    drop(cancelled);
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(prior.clone()));
    let plan = BarMove::plan(&original, offered, B, Right, Some(A)).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), [B, A, away]);
    let mut receipt = save(&desk, &plan, offered);
    let later = trio();
    let saved = desk.island().0.bar_items;
    assert_eq!(ids(&arrange(&later, &saved)), [B, C, A, away]);
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(prior));
    assert_eq!(ids(&arrange(&later, &original)), [A, B, C, away]);
}

#[test]
fn a_move_that_would_require_pinning_an_unrelated_zone_is_rejected() {
    let original = [Placement::new(C, Right), Placement::new(B, Left)];
    let offered = [Offered::new(A, Center, 1), Offered::new(B, Left, 2), Offered::new(C, Right, 3)];
    assert_eq!(ids(&arrange(&offered, &original)), [A, C, B]);
    assert!(BarMove::plan(&original, &offered, C, Left, None).is_err());
}

#[test]
fn moving_the_first_right_item_keeps_the_center_automatic_after_reopening() {
    let (home, _kept, desk) = setup();
    let original = [Placement::new(X, Right), Placement::new(B, Left)];
    let mut offered = [
        Offered::new(X, Right, 0), Offered::new(A, Center, 1),
        Offered::new(D, Right, 2), Offered::new(B, Left, 3),
    ];
    assert_eq!(desk.set_bar_items(&[], &original), Ok(Saved));
    assert_eq!(ids(&arrange(&offered, &original)), [A, X, D, B]);
    let mut plan = BarMove::plan(&original, &offered, X, Left, None).unwrap().unwrap();
    assert_eq!(ids(plan.items()), [A, D, B, X]);
    assert_eq!(plan.proposed(), [
        Placement::new(D, Right), Placement::new(B, Left), Placement::new(X, Left),
    ]);
    offered.reverse();
    assert!(!plan.refresh_preview(&offered).unwrap());
    let mut receipt = save(&desk, &plan, &offered);
    assert!(matches!(desk.save_bar_move(&plan, &offered), Ok(BarMoveSave::Unchanged)));
    let reopened = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let saved = reopened.island().0.bar_items;
    assert_eq!(saved, plan.proposed());
    assert_eq!(arrange(&offered, &saved), plan.items());
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(desk.island().0.bar_items, original);
}

#[test]
fn tied_center_items_stay_automatic_before_the_remaining_right_item() {
    let prefix = "prefix#clock";
    let side = "side#clock";
    let original = [Placement::new(prefix, Left), Placement::new(X, Right), Placement::new(B, Left)];
    let offered = [
        Offered::new(D, Right, 1), Offered::new(B, Left, 2), Offered::new(C, Center, 1),
        Offered::new(A, Center, 1), Offered::new(X, Right, 0), Offered::new(prefix, Left, 1),
        Offered::new(side, Left, 1),
    ];
    assert_eq!(ids(&arrange(&offered, &original)), [prefix, side, A, C, X, D, B]);
    let plan = BarMove::plan(&original, &offered, X, Left, Some(B)).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), [prefix, D, X, B]);
    assert_eq!(ids(&arrange(&offered, plan.proposed())), [prefix, side, A, C, D, X, B]);
    let reverse = BarMove::plan(&original, &offered, B, Right, None).unwrap().unwrap();
    assert_eq!(reverse.proposed(), [
        Placement::new(prefix, Left), Placement::new(X, Right), Placement::new(B, Right),
    ]);
    assert_eq!(ids(&arrange(&offered, reverse.proposed())), [prefix, side, A, C, X, D, B]);
}

#[test]
fn interleaved_groups_release_redundant_anchors_and_keep_hidden_more_and_missing_items() {
    let (_home, kept, desk) = setup();
    let hidden = "hidden#bar";
    let more = "more#bar";
    let away = "away#bar";
    let raw = json!({"bar_items":[
        {"id":X,"zone":"right"}, {"id":B,"zone":"left","extra":8},
        {"id":more,"zone":"right","in_more":true}, {"id":away,"zone":"right","extra":9}
    ]});
    kept.set("island", &raw).unwrap();
    let original = desk.island().0.bar_items;
    let offered = [
        Offered::new(A, Center, 0), Offered::new(D, Right, 1), Offered::new(more, Right, 2),
        Offered::new(X, Right, 3), Offered::new(C, Right, 4), Offered::new(hidden, Left, 4).off(),
        Offered::new(B, Left, 5),
    ];
    assert_eq!(ids(&arrange(&offered, &original)), [A, D, X, C, hidden, B, more, away]);
    let plan = BarMove::plan(&original, &offered, X, Left, None).unwrap().unwrap();
    assert_eq!(ids(plan.proposed()), [C, hidden, B, X, more, away]);
    assert_eq!(ids(plan.items()), [A, D, C, hidden, B, X, more, away]);
    let mut receipt = save(&desk, &plan, &offered);
    let saved = desk.island().0.bar_items;
    assert!(saved[1].hidden);
    assert!(saved[4].in_more);
    assert_eq!(arrange(&offered, &saved), plan.items());
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(raw));
}

#[test]
fn a_later_right_item_cannot_put_the_center_before_a_saved_left_item() {
    let original = [Placement::new(X, Right), Placement::new(B, Left), Placement::new(C, Right)];
    let offered = [
        Offered::new(X, Right, 0), Offered::new(A, Center, 1), Offered::new(C, Right, 2),
        Offered::new(D, Right, 3), Offered::new(B, Left, 4),
    ];
    assert_eq!(ids(&arrange(&offered, &original)), [A, X, B, C, D]);
    assert!(BarMove::plan(&original, &offered, X, Left, None).is_err());
}

#[test]
fn hiding_or_parking_the_last_word_keeps_its_slot_even_when_shown_after_reopening() {
    for with_c in [false, true] {
        for more in [false, true] {
            let (home, kept, desk) = setup();
            let mut raw = vec![Offered::new(A, Left, 0), Offered::new(B, Left, 1)];
            let mut auto = vec![Offered::new(A, Left, 65536), Offered::new(B, Left, 65537)];
            let mut original = Vec::new();
            if with_c {
                raw[1].rank = 2;
                auto[1].rank = 65538;
                raw.insert(1, Offered::new(C, Right, 1));
                auto.insert(1, Offered::new(C, Left, 131073));
                original.push(json!({"id":C, "zone":"left", "future":17}));
            }
            kept.set("island", &json!({"bar_items":original})).unwrap();
            let before = desk.island().0.bar_items;
            let start = arrange(&picture(&auto, &raw, &before), &before);
            let mut hide = BarMove::visibility(&before, &raw, &auto, B, !more, more).unwrap().unwrap();
            let mut expected = start.clone();
            let item = expected.last_mut().unwrap();
            assert_eq!(item.id, B);
            item.hidden = !more;
            item.in_more = more;
            let offered = picture(&auto, &raw, hide.proposed());
            assert!(!hide.refresh_preview(&offered).unwrap());
            let _receipt = save(&desk, &hide, &offered);
            let path = home.path().join("settings.json");
            let again = Desk::new(Preferences::open(path.clone()).0);
            let saved = again.island().0.bar_items;
            assert_eq!(arrange(&picture(&auto, &raw, &saved), &saved), expected);
            let mut show = BarMove::visibility(&saved, &raw, &auto, B, false, false).unwrap().unwrap();
            let offered = picture(&auto, &raw, show.proposed());
            assert!(!show.refresh_preview(&offered).unwrap());
            let mut receipt = save(&again, &show, &offered);
            let reopened = Preferences::open(path).0;
            let latest = Desk::new(reopened.clone()).island().0.bar_items;
            assert_eq!(arrange(&picture(&auto, &raw, &latest), &latest), start);
            if with_c {
                assert_eq!(reopened.get::<Value>("island").unwrap().unwrap()["bar_items"][0], original[0]);
            }
            assert_eq!(receipt.undo(), Ok(Saved));
            assert_eq!(again.island().0.bar_items, saved);
        }
    }
}

#[test]
fn high_icon_and_saturated_words_use_their_actual_offers() {
    let icon = Offered::new(A, Left, 65536);
    let mut one = BarMove::from_island(&[], std::slice::from_ref(&icon), std::slice::from_ref(&icon), A, Right, None)
        .unwrap().unwrap();
    assert!(!one.refresh_preview(std::slice::from_ref(&icon)).unwrap());
    let raw = [icon.clone(), Offered::new(B, Left, u32::MAX - 2), Offered::new(C, Left, u32::MAX - 1)];
    let auto = [icon, Offered::new(B, Left, u32::MAX), Offered::new(C, Left, u32::MAX)];
    let mut plan = BarMove::from_island(&[], &raw, &auto, B, Left, Some(A)).unwrap().unwrap();
    let offered = picture(&auto, &raw, plan.proposed());
    assert!(!plan.refresh_preview(&offered).unwrap());
    assert_eq!(ids(&arrange(&offered, plan.proposed())), [B, A, C]);
}

#[test]
fn a_cancelled_window_request_cannot_write_even_with_matching_candidates() {
    let (_home, kept, desk) = setup();
    let raw = trio();
    let mut plan = BarMove::plan(&[], &raw, C, Right, Some(A)).unwrap().unwrap();
    let token = std::sync::Arc::new(());
    plan.bind(std::sync::Arc::downgrade(&token));
    drop(token);
    assert!(matches!(desk.save_bar_move(&plan, &raw), Ok(BarMoveSave::Conflict)));
    assert_eq!(kept.get::<Value>("island").unwrap(), None);
}
