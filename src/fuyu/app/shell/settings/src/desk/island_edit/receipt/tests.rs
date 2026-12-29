use std::{fs, sync::Mutex};

use app_kernel::Preferences;
use app_kit::form::Value::Text;
use app_shell_core::pages::layout::Dock;
use serde_json::{Value, json};

use super::super::{ISLAND, WINGS};
use crate::{
    Desk, Facts, IslandAfter, IslandEdit,
    IslandError::{Conflict, Invalid, Unavailable, WriteFailed},
    IslandReceipt::{Rejected, Unchanged, Unknown, Written},
    Source, island,
    tests::{lock, source::{Told, offer}},
};

const RUST: &str = "rust/p#page/a#1";
const NODE: &str = "node/p#page/a#1";
const UP: &str = "island/gestures.wheel_up";

fn setup() -> (tempfile::TempDir, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set(WINGS, &json!({"left":{"on":true},"right":{"on":true}})).unwrap();
    (home, Desk::new(kept))
}

fn plan(source: &dyn Source, key: &str, value: &'static str) -> IslandEdit {
    let snapshot = source.island_snapshot();
    let mut proposed = snapshot.shown.clone();
    let rust = offer(RUST);
    let mut node = offer(NODE);
    node.title.clone_from(&rust.title);
    let facts = Facts { pages: vec![rust, node], ..Facts::default() };
    let input = Text(value.into());
    assert!(island::store(&mut proposed, &facts, key, &input));
    let wings = source.wings().0;
    IslandEdit::plan(
        &snapshot.raw.unwrap(), &snapshot.shown, &mut proposed, &facts, key, &input,
        [wings.left.on, wings.right.on],
    ).unwrap()
}

fn place(source: &dyn Source, page: &str, side: &'static str) -> IslandEdit {
    plan(source, &format!("island/wing_page/{page}"), side)
}

fn replace_after_write(desk: &Desk, part: &'static str, replacement: Value) {
    let once = Mutex::new(Some(desk.kept.clone()));
    desk.kept.on_change(move |changed| {
        if changed == ISLAND {
            let writer = lock(&once).take();
            if let Some(writer) = writer {
                writer.set(part, &replacement).unwrap();
            }
        }
    });
}

#[test]
fn a_stale_dock_request_is_rejected_even_when_the_winner_chose_the_same_side() {
    let (_home, desk) = setup();
    let source: &dyn Source = &desk;
    assert!(matches!(source.edit_island_with_receipt(&place(source, NODE, "top")), Unchanged));
    assert_eq!(desk.kept.get::<Value>(ISLAND).unwrap(), None);
    let first = place(source, NODE, "left");
    let stale = place(source, NODE, "left");
    let other = place(source, RUST, "right");
    let Written(Ok(proof)) = source.edit_island_with_receipt(&first) else { panic!() };
    assert!(matches!(&proof, IslandAfter::Dock { page, before: None, after: Some(Dock::Left) } if page == NODE));
    assert!(matches!(source.edit_island_with_receipt(&stale), Rejected(Conflict)));
    assert!(matches!(source.edit_island_with_receipt(&other), Written(Ok(_))));
    assert_eq!(proof.check(&source.island_snapshot()), Ok(()));
    assert!(matches!(source.edit_island_with_receipt(&place(source, NODE, "left")), Unchanged));
    let back = place(source, NODE, "top");
    assert!(matches!(source.edit_island_with_receipt(&back), Written(Ok(IslandAfter::Dock {
        page, before: Some(Dock::Left), after: None,
    })) if page == NODE));
    assert_eq!(proof.check(&source.island_snapshot()), Err(Conflict));
    assert_eq!(source.island_snapshot().raw.unwrap()["layout"]["docks"], json!({(RUST): "right"}));
}

#[test]
fn closed_wings_and_a_full_layout_reject_before_inserting_the_page() {
    let (_home, desk) = setup();
    let change = place(&desk, NODE, "left");
    desk.kept.set(WINGS, &json!({})).unwrap();
    assert!(matches!(desk.edit_island_with_receipt(&change), Rejected(Conflict)));
    assert_eq!(desk.kept.get::<Value>(ISLAND).unwrap(), None);
    desk.kept.set(WINGS, &json!({"left":{"on":true},"right":{"on":true}})).unwrap();
    let mut layout = json!({"layout":{"docks":{}}});
    for i in 0..64 {
        layout["layout"]["docks"][format!("old#{i}")] = json!("left");
    }
    desk.kept.set(ISLAND, &layout).unwrap();
    assert!(matches!(desk.edit_island_with_receipt(&change), Rejected(Conflict)));
    assert_eq!(desk.island_snapshot().raw.unwrap(), layout);
}

#[test]
fn a_listener_moving_back_or_closing_both_wings_cannot_erase_a_commit() {
    for part in [ISLAND, WINGS] {
        let (_home, desk) = setup();
        let change = place(&desk, NODE, "left");
        replace_after_write(&desk, part, json!({}));
        assert!(matches!(desk.edit_island_with_receipt(&change), Written(Err(Conflict))));
        assert_eq!(desk.kept.get::<Value>(part).unwrap(), Some(json!({})));
    }
}

#[test]
fn a_listener_changing_another_field_does_not_supply_the_evidence() {
    let (_home, desk) = setup();
    let change = place(&desk, NODE, "left");
    let later = json!({"layout":{"docks":{(NODE):"left",(RUST):"right"}}});
    replace_after_write(&desk, ISLAND, later.clone());
    let Written(Ok(proof)) = desk.edit_island_with_receipt(&change) else { panic!() };
    assert!(matches!(&proof, IslandAfter::Dock { page, before: None, after: Some(Dock::Left) } if page == NODE));
    assert_eq!(desk.kept.get::<Value>(ISLAND).unwrap(), Some(later));
    assert_eq!(proof.check(&desk.island_snapshot()), Ok(()));
}

#[test]
fn each_binding_keeps_its_exact_value_and_can_return_to_absence() {
    let (_home, desk) = setup();
    for (name, target) in [
        ("double_click", "command:rust/p:open:tab:1"),
        ("middle_click", "command:node/p:go:now:2"),
        ("wheel_up", "none"),
        ("wheel_down", "volume-down"),
    ] {
        let key = format!("island/gestures.{name}");
        let edit = plan(&desk, &key, target);
        let Written(Ok(proof)) = desk.edit_island_with_receipt(&edit) else { panic!() };
        assert!(matches!(&proof, IslandAfter::Gesture {
            name: saved, before: None, after: Some(value),
        } if saved == name && value == target));
        assert!(matches!(desk.edit_island_with_receipt(&plan(&desk, &key, target)), Unchanged));
        let undo = IslandEdit::gesture(&desk.island_snapshot(), &key, Some(target), None).unwrap();
        assert!(matches!(desk.edit_island_with_receipt(&undo), Written(Ok(IslandAfter::Gesture {
            name: saved, before: Some(value), after: None,
        })) if saved == name && value == target));
        assert_eq!(proof.check(&desk.island_snapshot()), Err(Conflict));
        assert_eq!(desk.island_snapshot().raw.unwrap()["gestures"], json!({}));
    }
}

#[test]
fn a_missing_or_unreadable_binding_after_commit_is_not_a_rejection() {
    for replacement in [json!({}), json!({"gestures":null}), json!({"gestures":{"wheel_up":null}})] {
        let (_home, desk) = setup();
        let edit = plan(&desk, UP, "none");
        replace_after_write(&desk, ISLAND, replacement.clone());
        let Written(Err(reason)) = desk.edit_island_with_receipt(&edit) else { panic!() };
        if replacement == json!({}) {
            assert_eq!(reason, Conflict);
        } else {
            assert!(matches!(reason, Invalid | Unavailable));
        }
        assert_eq!(desk.kept.get::<Value>(ISLAND).unwrap(), Some(replacement));
    }
}

#[test]
fn failed_storage_does_not_issue_proof_or_leak_the_underlying_error() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.json");
    fs::create_dir(&path).unwrap();
    let desk = Desk::new(Preferences::open(path).0);
    let edit = plan(&desk, UP, "volume-up");
    assert!(matches!(desk.edit_island_with_receipt(&edit), Unknown(Err(WriteFailed))));
    assert_eq!(desk.kept.get::<Value>(ISLAND).unwrap(), None);
}

#[test]
fn a_legacy_source_is_called_once_and_cannot_attest_to_either_stage() {
    let told = Told::default();
    *lock(&told.island_raw) = Some(json!({}));
    let source: &dyn Source = &told;
    let edit = plan(source, UP, "volume-up");
    assert!(matches!(source.edit_island_with_receipt(&edit), Unknown(Ok(()))));
    assert_eq!(told.take().len(), 1);
    assert!(matches!(source.edit_island_with_receipt(&edit), Unknown(Err(Conflict))));
    assert!(told.take().is_empty());
}
