use std::sync::Mutex;

use app_kernel::Preferences;
use app_kit::form::Value as Input;
use app_shell_core::bar::gestures::Gesture;
use serde_json::{Value, json};

use super::super::{Desk, ISLAND};
use crate::{
    Facts, IslandEdit, IslandError, IslandSnapshot, Source, island,
    tests::{lock, source::Told},
};
use IslandError::{Conflict, Invalid, Unavailable};

const UP: &str = "island/gestures.wheel_up";
const RUST: &str = "command:rust/p:open:tab:1";
const NODE: &str = "command:node/p:go:now:2";

fn snapshot(raw: Value) -> IslandSnapshot {
    let shown = serde_json::from_value(raw.clone()).unwrap();
    IslandSnapshot { shown, raw: Ok(raw), trouble: None }
}

fn set(snapshot: &IslandSnapshot, key: &str, value: &str) -> Result<IslandEdit, IslandError> {
    let facts = Facts::default();
    let input = Input::Text(value.to_owned().into());
    let mut proposed = snapshot.shown.clone();
    assert!(island::store(&mut proposed, &facts, key, &input));
    IslandEdit::plan(
        snapshot.raw.as_ref().unwrap(), &snapshot.shown, &mut proposed, &facts, key, &input, [false; 2],
    )
}

fn remove(snapshot: &IslandSnapshot, key: &str, expected: &str) -> Result<IslandEdit, IslandError> {
    IslandEdit::gesture(snapshot, key, Some(expected), None)
}

#[test]
fn each_first_binding_can_be_undone_without_writing_a_default() {
    for (name, value) in [
        ("double_click", RUST), ("middle_click", NODE),
        ("wheel_up", "volume-up"), ("wheel_down", "volume-down"),
    ] {
        let source = Told::default();
        *lock(&source.island_raw) = Some(json!({}));
        let key = format!("island/gestures.{name}");
        let write = set(&source.island_snapshot(), &key, value).unwrap();
        assert_eq!(source.edit_island(&write), Ok(None));
        let saved = source.island_snapshot();
        assert_eq!(saved.raw.as_ref().unwrap()["gestures"][name], value);
        let undo = remove(&saved, &key, value).unwrap();
        assert_eq!(undo.slots(), vec![(vec!["gestures".to_owned(), name.to_owned()], true)]);
        assert!(!undo.current(saved.raw.as_ref().unwrap()));
        assert_eq!(source.edit_island(&undo), Ok(None));
        let after = source.island_snapshot().raw.unwrap();
        assert_eq!(after, json!({"gestures":{}}));
        assert!(undo.current(&after));
        assert_eq!(source.edit_island(&undo), Err(Conflict));
    }
}

#[test]
fn explicit_none_is_a_value_even_when_the_display_already_shows_nothing() {
    let mut raw = json!({});
    for value in ["none", "volume-up", "none"] {
        let write = set(&snapshot(raw.clone()), UP, value).unwrap();
        write.apply(&mut raw).unwrap();
        assert_eq!(raw, json!({"gestures":{"wheel_up":value}}));
    }
    let saved = snapshot(raw.clone());
    assert!(matches!(set(&saved, UP, ""), Err(Invalid)));
    assert!(matches!(set(&saved, UP, "unknown"), Err(Invalid)));
    let undo = remove(&saved, UP, "none").unwrap();
    for value in [json!("none"), json!(null), json!("")] {
        assert!(!undo.current(&json!({"gestures":{"wheel_up":value}})));
    }
    undo.apply(&mut raw).unwrap();
    assert_eq!(raw, json!({"gestures":{}}));
    let absent = snapshot(raw);
    assert!(matches!(remove(&absent, UP, "none"), Err(Conflict)));
    assert!(matches!(IslandEdit::gesture(&absent, UP, None, None), Err(Invalid)));
}

#[test]
fn only_exact_keys_and_the_exact_saved_command_are_accepted() {
    let saved = snapshot(json!({"gestures":{"wheel_up":NODE,"extra":NODE},"screen":"primary"}));
    for key in [
        "wheel_up", "gestures.wheel_up", "island/gestures", "island/gestures.wheel_up.more",
        "island/gestures.extra", "island/gestures.wheel_up ", "island/screen",
    ] {
        assert!(matches!(remove(&saved, key, NODE), Err(Invalid)));
    }
    for expected in [RUST, "command:node/p:go:now", "command:node/p:go:now:2 ", "none", ""] {
        assert!(matches!(remove(&saved, UP, expected), Err(Conflict)));
    }
}

#[test]
fn unreliable_or_inconsistent_snapshots_cannot_authorize_removal() {
    let mut saved = snapshot(json!({"gestures":{"wheel_up":"volume-up"}}));
    saved.trouble = Some("unreadable".into());
    assert!(matches!(remove(&saved, UP, "volume-up"), Err(Unavailable)));
    saved.trouble = None;
    saved.shown.gestures.wheel_up = Gesture::VolumeDown;
    assert!(matches!(remove(&saved, UP, "volume-up"), Err(Invalid)));
    saved.raw = Err(Unavailable);
    assert!(matches!(remove(&saved, UP, "volume-up"), Err(Unavailable)));
    let mut split = snapshot(json!({"gestures":{"wheel_up":NODE}}));
    split.shown.gestures.wheel_up = Gesture::Command {
        plugin: "node/p:go".into(), command: "now:2".into(),
    };
    assert!(matches!(remove(&split, UP, NODE), Err(Invalid)));
    for value in ["", "future", "command:node/p:", "command:rust/p: run "] {
        let old = snapshot(json!({"gestures":{"wheel_up":value}}));
        assert!(matches!(remove(&old, UP, value), Err(Invalid)));
        assert!(matches!(remove(&old, UP, "none"), Err(Invalid)));
        assert!(matches!(set(&old, UP, "volume-up"), Err(Invalid)));
    }
    let mut broken = snapshot(json!({}));
    broken.shown.gestures.wheel_up = Gesture::VolumeUp;
    assert!(matches!(remove(&broken, UP, "volume-up"), Err(Invalid)));
    broken.shown.gestures.wheel_up = Gesture::Nothing;
    for raw in [
        json!([]), json!({"gestures":false}), json!({"gestures":{"wheel_up":null}}),
        json!({"gestures":{"wheel_up":2}}), json!({"gestures":{"wheel_up":[]}}),
    ] {
        broken.raw = Ok(raw);
        assert!(matches!(remove(&broken, UP, "none"), Err(Invalid)));
    }
}

#[test]
fn a_concurrent_binding_or_removal_blocks_the_undo_without_mutation() {
    let saved = snapshot(json!({"gestures":{"wheel_up":RUST}}));
    let undo = remove(&saved, UP, RUST).unwrap();
    for latest in [
        json!({}), json!({"gestures":{}}), json!({"gestures":{"wheel_up":NODE}}),
        json!({"gestures":{"wheel_up":"none"}}), json!({"gestures":{"wheel_up":null}}),
        json!({"gestures":{"wheel_up":"command:rust/p:open:tab:2"}}),
    ] {
        let mut raw = latest.clone();
        assert_eq!(undo.apply(&mut raw), Err(Conflict));
        assert_eq!(raw, latest);
    }
}

#[test]
fn a_new_order_other_bindings_and_unknown_fields_survive_the_undo() {
    let saved = snapshot(json!({"gestures":{"wheel_up":"volume-up","wheel_down":"volume-down"},
        "bar_items":[{"id":"rust#one","zone":"left"},{"id":"node/p#two","zone":"right"}]}));
    let undo = remove(&saved, UP, "volume-up").unwrap();
    let expected = json!({
        "bar_items":[{"id":"node/p#two","zone":"right","future":true},{"id":"rust#one","zone":"left"}],
        "gestures":{"double_click":null,"middle_click":"none","wheel_down":NODE,"future":""},
        "layout":{"order":["node/p#two","rust#one"]},"unknown":{"empty":null}
    });
    let mut latest = expected.clone();
    latest["gestures"]["wheel_up"] = json!("volume-up");
    undo.apply(&mut latest).unwrap();
    assert_eq!(latest, expected);
    assert!(undo.current(&latest));
}

#[test]
fn a_replacement_between_write_and_readback_is_not_a_success() {
    for replacement in [json!({"gestures":{"wheel_up":"none"}}), json!({"gestures":null})] {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        kept.set(ISLAND, &json!({"gestures":{"wheel_up":"volume-up"}})).unwrap();
        let desk = Desk::new(kept.clone());
        let undo = remove(&desk.island_snapshot(), UP, "volume-up").unwrap();
        let once = Mutex::new(Some(kept.clone()));
        kept.on_change(move |part| {
            let writer = once.lock().unwrap().take();
            if let Some(writer) = writer {
                assert_eq!(writer.get::<Value>(part).unwrap(), Some(json!({"gestures":{}})));
                writer.set(part, &replacement).unwrap();
            }
        });
        assert_eq!(desk.edit_island(&undo), Err(Conflict));
        assert!(!undo.current(&desk.island_snapshot().raw.unwrap()));
    }
}
