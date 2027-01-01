use std::sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}};

use app_kernel::Preferences;
use serde_json::{Value, json};

use super::*;
use crate::{Desk, TurnAction::*, TurnField::*, TurnReceipt::*, TurnValue::*};

fn open(raw: Value) -> (tempfile::TempDir, Desk, SaveWindow) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set("island", &raw).unwrap();
    let desk = Desk::new(kept);
    let owner = desk.save_issues().unwrap().window();
    (home, desk, owner)
}

fn run(desk: &Desk, owner: &SaveWindow, field: TurnField, action: TurnAction) -> TurnSave {
    TurnEdit::begin(owner, &desk.island_snapshot(), field, action).unwrap().save(desk)
}

fn raw(desk: &Desk) -> Value {
    desk.kept.get("island").unwrap().unwrap()
}

#[test]
fn only_the_requested_leaf_is_written_and_undo_recovers_presence() {
    let gestures = json!({
        "middle_click":"command:rust/demo:open", "double_click":"command:node/demo:open", "future":1,
    });
    let initial = json!({
        "gestures":gestures, "layout":{"order":["demo/one"],"extra":7}, "future":[1,2], "swipe":true,
    });
    let (_home, desk, first) = open(initial.clone());
    let second = desk.save_issues().unwrap().window();
    let snapshot = desk.island_snapshot();
    let arrows = TurnEdit::begin(&first, &snapshot, Arrows, Change(false)).unwrap();
    let swipe = TurnEdit::begin(&second, &snapshot, Swipe, Change(false)).unwrap();
    let saved = arrows.save(&desk);
    assert_eq!(saved.id.turn_receipt(), Some(Written));
    assert_eq!(saved.change.original, Missing);
    assert_eq!(raw(&desk)["gestures"], gestures);
    desk.kept.edit(|parts| {
        parts["island"]["gestures"]["wheel_up"] = "volume-up".into();
        Ok(())
    }).unwrap();
    let other = swipe.save(&desk);
    assert_eq!(other.id.turn_receipt(), Some(Written));
    assert_eq!(other.change.original, Stored(true));
    let mut expected = initial;
    expected["gestures"]["wheel_up"] = "volume-up".into();
    expected["arrows"] = false.into();
    expected["swipe"] = false.into();
    assert_eq!(raw(&desk), expected);
    assert_eq!(run(&desk, &first, Arrows, Undo(None)).id.turn_receipt(), Some(Written));
    assert_eq!(run(&desk, &second, Swipe, Undo(Some(true))).id.turn_receipt(), Some(Written));
    expected.as_object_mut().unwrap().remove("arrows");
    expected["swipe"] = true.into();
    assert_eq!(raw(&desk), expected);
}

#[test]
fn a_stale_default_is_not_authority_to_overwrite_a_new_explicit_default() {
    let (_home, desk, first) = open(json!({}));
    let second = desk.save_issues().unwrap().window();
    let queued = TurnEdit::begin(&first, &desk.island_snapshot(), Arrows, Change(false)).unwrap();
    let other = run(&desk, &second, Arrows, Change(true));
    assert_eq!(other.id.turn_receipt(), Some(Written));
    let refused = queued.save(&desk);
    assert_eq!(refused.id.turn_receipt(), Some(Rejected));
    assert_eq!(refused.result, Err(IslandError::Conflict));
    assert_eq!(raw(&desk), json!({"arrows":true}));
    let clear = TurnEdit::begin(&first, &desk.island_snapshot(), Arrows, Undo(None)).unwrap();
    assert_eq!(run(&desk, &second, Arrows, Change(false)).id.turn_receipt(), Some(Written));
    assert_eq!(clear.save(&desk).id.turn_receipt(), Some(Rejected));
    assert_eq!(raw(&desk), json!({"arrows":false}));
}

#[test]
fn no_op_reset_invalid_and_unreadable_values_do_not_write() {
    let (_home, desk, owner) = open(json!({"swipe":true,"arrows":null}));
    let count = Arc::new(AtomicUsize::default());
    let writes = count.clone();
    desk.kept.on_change(move |_| { writes.fetch_add(1, Ordering::Relaxed); });
    let mut snapshot = desk.island_snapshot();
    assert_eq!(Arrows.read(&snapshot), TurnValue::Invalid);
    assert!(TurnEdit::begin(&owner, &snapshot, Arrows, Change(true)).is_err());
    snapshot.raw = Err(IslandError::Unavailable);
    assert!(TurnEdit::begin(&owner, &snapshot, Swipe, Change(false)).is_err());
    assert_eq!(run(&desk, &owner, Swipe, Change(true)).id.turn_receipt(), Some(Unchanged));
    assert_eq!(count.load(Ordering::Relaxed), 0);
    assert_eq!(run(&desk, &owner, Swipe, Undo(None)).id.turn_receipt(), Some(Written));
    assert_eq!(run(&desk, &owner, Swipe, Undo(None)).id.turn_receipt(), Some(Unchanged));
    assert_eq!(count.load(Ordering::Relaxed), 1);
    assert_eq!(raw(&desk), json!({"arrows":null}));
}

#[test]
fn the_receipt_distinguishes_rejection_later_changes_and_failed_verification() {
    for (next, receipt) in [(json!({}), ChangedAfterWrite), (json!({"arrows":42}), UnverifiedAfterWrite)] {
        let (_home, desk, owner) = open(json!({}));
        let once = Mutex::new(Some(desk.kept.clone()));
        desk.kept.on_change(move |_| {
            let kept = once.lock().unwrap().take();
            if let Some(kept) = kept {
                kept.set("island", &next).unwrap();
            }
        });
        let result = run(&desk, &owner, Arrows, Change(false));
        assert_eq!(result.id.turn_receipt(), Some(receipt));
        assert_eq!(result.result, Ok(None));
    }
    let (home, desk, owner) = open(json!({}));
    let edit = TurnEdit::begin(&owner, &desk.island_snapshot(), Arrows, Change(false)).unwrap();
    let file = home.path().join("settings.json");
    std::fs::write(&file, "{").unwrap();
    let failed = edit.save(&desk);
    assert_eq!(failed.id.turn_receipt(), Some(Rejected));
    assert_eq!(failed.result, Err(IslandError::WriteFailed));
    assert_eq!(std::fs::read_to_string(file).unwrap(), "{");
}
