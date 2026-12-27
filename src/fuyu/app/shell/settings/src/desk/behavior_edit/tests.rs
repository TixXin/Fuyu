use std::{fs, sync::{Barrier, Mutex, mpsc}};

use app_kernel::Preferences;
use app_kit::form::{Value as FormValue, Value::{Flag, Number, Text}};
use app_shell_core::bar::items::{Placement, Zone};
use serde_json::{Value, json};

use crate::{
    BarItemsSave, BehaviorReceipt, BehaviorSnapshot, BehaviorUndo, Desk, Source,
    BehaviorError::{
        Conflict, Hidden, InvalidData, InvalidInput, InvalidKey, NonFinite, OutOfRange, Unavailable,
        WriteFailed,
    },
    BehaviorSave::{Saved, Unchanged, Undone},
    tests::source::Told,
};

const TRIGGER: &str = "island/trigger";
const OPEN: &str = "island/open_delay_ms";
const FILES: &str = "island/opens_for_files";
const COLLAPSE: &str = "island/collapse";
const CLOSE: &str = "island/close_delay_ms";
const QUIET: &str = "island/scenes.quiet_in_fullscreen";
const USUAL_QUIET: bool = cfg!(not(target_os = "macos"));

fn setup() -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn listen(kept: &Preferences) -> mpsc::Receiver<String> {
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    heard
}

fn stored(kept: &Preferences) -> Option<Value> {
    kept.get("island").unwrap()
}

fn text(name: &'static str) -> FormValue {
    Text(name.into())
}

fn saved(receipt: BehaviorReceipt) -> (BehaviorSnapshot, BehaviorUndo) {
    assert!(receipt.retry.is_none());
    let Saved(undo) = receipt.result.unwrap() else { panic!("expected one change") };
    let latest = receipt.latest.unwrap();
    assert!(undo.is_current(&latest));
    (latest, undo)
}

#[test]
fn defaults_are_not_written_on_read_or_reset_and_an_unsupported_source_does_not_replace_the_island() {
    let (home, kept, desk) = setup();
    let source: &dyn Source = &desk;
    let heard = listen(&kept);
    let start = source.read_behavior().unwrap();
    let expected = [
        (TRIGGER, text("hover")), (OPEN, Number(0.0)), (FILES, Flag(true)),
        (COLLAPSE, text("leave")), (CLOSE, Number(0.0)), (QUIET, Flag(USUAL_QUIET)),
    ];
    assert_eq!(BehaviorSnapshot::keys().count(), expected.len());
    for (key, value) in expected {
        assert!(BehaviorSnapshot::keys().any(|name| name == key));
        assert_eq!(start.value(key), Ok(value.clone()));
        assert_eq!(BehaviorSnapshot::default_value(key), Ok(value.clone()));
        assert_eq!(start.changed(key), Ok(false));
        assert_eq!(start.is_explicit(key), Ok(false));
        assert!(matches!(source.edit_behavior(&start, key, &value).result, Ok(Unchanged)));
        assert!(matches!(source.reset_behavior(&start, key).result, Ok(Unchanged)));
    }
    assert!(heard.try_recv().is_err());
    assert!(!home.path().join("settings.json").exists());
    let fake = Told::default();
    assert!(matches!(fake.read_behavior(), Err(Unavailable)));
    for outcome in [fake.edit_behavior(&start, FILES, &Flag(false)), fake.reset_behavior(&start, FILES)] {
        assert!(matches!(outcome.result, Err(Unavailable)));
        assert!(matches!(outcome.latest, Err(Unavailable)));
        assert!(outcome.retry.is_none());
    }
    assert!(fake.take().is_empty());
}

#[test]
fn opening_and_quiet_merge_with_a_bar_reorder_and_leave_every_other_rule_alone() {
    let (home, kept, desk) = setup();
    let old = desk.read_behavior().unwrap();
    let mut expected = json!({
        "bar_items":[{"id":"rust#clock","zone":"right","future":4},{"id":"node#clock","zone":"right"}],
        "scenes":{"apps":[{"process":"game","action":"quiet","next":1}],
                  "never_fullscreen":[{"process":"player"}],"tucks_in":["apps"],"future":null},
        "collapse":"manual","collapse_by_page":{"node/main":"leave","rust/main":"outside"},
        "fixed_page":"node/main","start":"fixed","wishes":{"order":["node","rust"]},
        "screen":"foreground","open_delay_ms":173.25,"close_delay_ms":391,
        "panel":{"width":17},"future":{"v":1}
    });
    kept.set("island", &expected).unwrap();
    kept.set("notices", &json!({"paused":true})).unwrap();
    let items = [Placement::new("rust#clock", Zone::Right), Placement::new("node#clock", Zone::Right)];
    let mut moved = items.clone();
    moved.reverse();
    let other = Desk::new(kept.clone());
    let start = Barrier::new(3);
    let (opening, quiet) = std::thread::scope(|scope| {
        let opening = scope.spawn(|| {
            start.wait();
            desk.edit_behavior(&old, TRIGGER, &text("click"))
        });
        let quiet = scope.spawn(|| {
            start.wait();
            other.edit_behavior(&old, QUIET, &Flag(!USUAL_QUIET))
        });
        start.wait();
        assert_eq!(desk.set_bar_items(&items, &moved), Ok(BarItemsSave::Saved));
        (opening.join().unwrap(), quiet.join().unwrap())
    });
    let (_, undo_open) = saved(opening);
    let (_, undo_quiet) = saved(quiet);
    expected["bar_items"].as_array_mut().unwrap().reverse();
    expected["trigger"] = json!("click");
    expected["scenes"]["quiet_in_fullscreen"] = json!(!USUAL_QUIET);
    let disk = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(stored(&disk), Some(expected.clone()));
    assert_eq!(disk.get::<Value>("notices").unwrap(), Some(json!({"paused":true})));
    assert!(matches!(undo_open.undo().result, Ok(Undone)));
    expected.as_object_mut().unwrap().remove("trigger");
    assert_eq!(stored(&kept), Some(expected.clone()));
    assert!(matches!(undo_quiet.undo().result, Ok(Undone)));
    expected["scenes"].as_object_mut().unwrap().remove("quiet_in_fullscreen");
    assert_eq!(stored(&kept), Some(expected));
}

#[test]
fn undo_removes_only_empty_parents_it_created_and_keeps_new_siblings() {
    for before in [None, Some(json!({})), Some(json!({"scenes":{}})),
        Some(json!({"scenes":{"quiet_in_fullscreen":USUAL_QUIET}}))]
    {
        let (_home, kept, desk) = setup();
        if let Some(raw) = &before {
            kept.set("island", raw).unwrap();
        }
        let old = desk.read_behavior().unwrap();
        let (_, undo) = saved(desk.edit_behavior(&old, QUIET, &Flag(!USUAL_QUIET)));
        assert_eq!(undo.key(), QUIET);
        assert!(matches!(undo.undo().result, Ok(Undone)));
        assert_eq!(stored(&kept), before);
    }
    let (_home, kept, desk) = setup();
    let old = desk.read_behavior().unwrap();
    let (_, undo) = saved(desk.edit_behavior(&old, QUIET, &Flag(!USUAL_QUIET)));
    let mut now = stored(&kept).unwrap();
    now["scenes"]["apps"] = json!([{"process":"game","only_when_filled":true}]);
    now["screen"] = json!("cursor");
    kept.set("island", &now).unwrap();
    assert!(matches!(undo.undo().result, Ok(Undone)));
    now["scenes"].as_object_mut().unwrap().remove("quiet_in_fullscreen");
    assert_eq!(stored(&kept), Some(now));
}

#[test]
fn undo_does_not_recreate_a_group_removed_after_the_reset() {
    let (_home, kept, desk) = setup();
    let original = json!({"scenes":{"quiet_in_fullscreen":!USUAL_QUIET}});
    kept.set("island", &original).unwrap();
    let (_, undo) = saved(desk.reset_behavior(&desk.read_behavior().unwrap(), QUIET));
    let newer = json!({"bar_items":[]});
    kept.set("island", &newer).unwrap();
    assert!(!undo.is_current(&desk.read_behavior().unwrap()));
    assert!(matches!(undo.undo().result, Err(Conflict)));
    assert_eq!(stored(&kept), Some(newer));
}

#[test]
fn a_stale_delay_cannot_write_but_an_explicit_reset_of_a_hidden_delay_can_be_undone() {
    for (mode, active, hidden, delay, ms) in [
        (TRIGGER, "preview", "click", OPEN, 173.25),
        (COLLAPSE, "outside", "manual", CLOSE, 1937.5),
    ] {
        let (_home, kept, desk) = setup();
        let (visible, _) = saved(desk.edit_behavior(&desk.read_behavior().unwrap(), mode, &text(active)));
        assert_eq!(visible.visible(delay), Ok(true));
        let (old, _) = saved(desk.edit_behavior(&visible, delay, &Number(ms)));
        let (now, _) = saved(desk.edit_behavior(&old, mode, &text(hidden)));
        assert_eq!(now.visible(delay), Ok(false));
        assert_eq!(now.changed(delay), Ok(true));
        assert_eq!(now.value(delay), Ok(Number(ms)));
        let heard = listen(&kept);
        assert!(matches!(desk.edit_behavior(&old, delay, &Number(100.0)).result, Err(Conflict)));
        assert!(matches!(desk.reset_behavior(&old, delay).result, Err(Conflict)));
        assert!(matches!(desk.edit_behavior(&now, delay, &Number(0.0)).result, Err(Hidden)));
        assert!(heard.try_recv().is_err());
        let (usual, undo) = saved(desk.reset_behavior(&now, delay));
        assert_eq!(usual.is_explicit(delay), Ok(false));
        let restored = undo.undo();
        assert!(matches!(restored.result, Ok(Undone)));
        let ready = restored.latest.unwrap();
        assert_eq!(ready.value(delay), Ok(Number(ms)));
        assert_eq!(ready.value(mode), Ok(text(hidden)));
        let (back, _) = saved(desk.reset_behavior(&ready, mode));
        assert_eq!(back.visible(delay), Ok(true));
        assert_eq!(back.value(delay), Ok(Number(ms)));
    }
}

#[test]
fn file_drag_is_independent_of_hidden_delays_and_a_broken_scenes_group() {
    let (home, kept, desk) = setup();
    let raw = json!({
        "trigger":"click","open_delay_ms":118.75,
        "collapse":"manual","close_delay_ms":1249,"scenes":null
    });
    kept.set("island", &raw).unwrap();
    let before = desk.read_behavior().unwrap();
    let (_, undo) = saved(desk.edit_behavior(&before, FILES, &Flag(false)));
    let disk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let now = disk.read_behavior().unwrap();
    assert_eq!(now.value(FILES), Ok(Flag(false)));
    assert_eq!(now.value(OPEN), Ok(Number(118.75)));
    assert_eq!(now.value(CLOSE), Ok(Number(1249.0)));
    assert_eq!(now.value(QUIET), Err(InvalidData));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), Some(raw));
}

#[test]
fn only_the_six_form_keys_and_finite_milliseconds_in_range_are_accepted() {
    let (_home, kept, desk) = setup();
    let old = desk.read_behavior().unwrap();
    let heard = listen(&kept);
    for key in ["trigger", "look/trigger", "island/scenes", "island/scenes.apps",
        "island/scenes/quiet_in_fullscreen", "island/collapse_by_page.node/main", "island/bar_items"]
    {
        assert_eq!(old.value(key), Err(InvalidKey));
        assert!(matches!(desk.reset_behavior(&old, key).result, Err(InvalidKey)));
        assert!(matches!(desk.edit_behavior(&old, key, &Flag(true)).result, Err(InvalidKey)));
    }
    for (key, value, error) in [
        (TRIGGER, text("hover-preview"), InvalidInput),
        (COLLAPSE, text("click"), InvalidInput),
        (QUIET, text("true"), InvalidInput),
        (FILES, Number(0.0), InvalidInput),
        (OPEN, text("150"), InvalidInput),
        (CLOSE, Number(f64::NAN), NonFinite),
        (OPEN, Number(f64::INFINITY), NonFinite),
        (OPEN, Number(-0.1), OutOfRange),
        (OPEN, Number(1000.01), OutOfRange),
        (CLOSE, Number(2000.01), OutOfRange),
    ] {
        let rejected = desk.edit_behavior(&old, key, &value);
        assert_eq!(rejected.result.err(), Some(error));
        assert!(rejected.retry.is_none());
    }
    assert_eq!(stored(&kept), None);
    assert!(heard.try_recv().is_err());
    for (key, ms) in [(OPEN, 1000.0), (CLOSE, 2000.0)] {
        let (now, _) = saved(desk.edit_behavior(&old, key, &Number(ms)));
        assert_eq!(now.value(key), Ok(Number(ms)));
        assert!(matches!(desk.edit_behavior(&old, key, &Number(ms)).result, Ok(Unchanged)));
    }
}

#[test]
fn damaged_rows_are_not_defaults_and_do_not_block_independent_rows() {
    let (_home, kept, desk) = setup();
    let mut bad = json!({
        "open_delay_ms":-1, "close_delay_ms":2001, "opens_for_files":null,
        "scenes":{"quiet_in_fullscreen":"off","apps":[3]}
    });
    kept.set("island", &bad).unwrap();
    let old = desk.read_behavior().unwrap();
    let heard = listen(&kept);
    for key in [OPEN, CLOSE, FILES, QUIET] {
        assert_eq!(old.value(key), Err(InvalidData));
        assert_eq!(old.changed(key), Err(InvalidData));
        assert!(matches!(desk.reset_behavior(&old, key).result, Err(InvalidData)));
    }
    assert!(matches!(desk.edit_behavior(&old, OPEN, &Number(0.0)).result, Err(InvalidData)));
    assert!(heard.try_recv().is_err());
    bad["open_delay_ms"] = json!(-2);
    kept.set("island", &bad).unwrap();
    assert!(matches!(desk.edit_behavior(&old, OPEN, &Number(5.0)).result, Err(Conflict)));
    let _ = saved(desk.edit_behavior(&old, COLLAPSE, &text("outside")));
    bad["collapse"] = json!("outside");
    assert_eq!(stored(&kept), Some(bad));

    for broken in [Value::Null, json!([]), json!(false)] {
        let raw = json!({"scenes":broken,"trigger":{"click":null},"collapse":"unknown"});
        kept.set("island", &raw).unwrap();
        let snapshot = desk.read_behavior().unwrap();
        for key in [QUIET, TRIGGER, COLLAPSE] {
            assert_eq!(snapshot.value(key), Err(InvalidData));
            assert!(matches!(desk.reset_behavior(&snapshot, key).result, Err(InvalidData)));
        }
        for key in [OPEN, CLOSE] {
            assert_eq!(snapshot.visible(key), Err(InvalidData));
            assert!(matches!(desk.edit_behavior(&snapshot, key, &Number(5.0)).result, Err(InvalidData)));
        }
        assert_eq!(stored(&kept), Some(raw));
        kept.set("island", &broken).unwrap();
        assert!(matches!(desk.read_behavior(), Err(InvalidData)));
        let failed = desk.edit_behavior(&old, TRIGGER, &text("click"));
        assert!(matches!(failed.result, Err(InvalidData)));
        assert!(matches!(failed.latest, Err(InvalidData)));
        assert_eq!(stored(&kept), Some(broken));
    }
}

#[test]
fn missing_and_explicit_defaults_conflict_and_undo_compares_the_exact_record() {
    let (_home, kept, desk) = setup();
    let missing = desk.read_behavior().unwrap();
    let raw = json!({"open_delay_ms":0,"close_delay_ms":187});
    kept.set("island", &raw).unwrap();
    let explicit = desk.read_behavior().unwrap();
    assert_eq!(missing.value(OPEN), explicit.value(OPEN));
    assert_eq!(explicit.is_explicit(OPEN), Ok(true));
    let heard = listen(&kept);
    assert!(matches!(desk.edit_behavior(&missing, OPEN, &Number(95.0)).result, Err(Conflict)));
    assert!(matches!(desk.reset_behavior(&explicit, OPEN).result, Ok(Unchanged)));
    assert!(matches!(desk.edit_behavior(&explicit, CLOSE, &Number(187.0)).result, Ok(Unchanged)));
    assert!(heard.try_recv().is_err());
    let (written, undo) = saved(desk.edit_behavior(&explicit, OPEN, &Number(95.0)));
    assert!(matches!(desk.edit_behavior(&explicit, OPEN, &Number(0.0)).result, Err(Conflict)));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), Some(raw.clone()));
    let (_, undo) = saved(desk.reset_behavior(&written, CLOSE));
    let other = json!({"open_delay_ms":0,"close_delay_ms":0});
    kept.set("island", &other).unwrap();
    let now = desk.read_behavior().unwrap();
    assert!(!undo.is_current(&now));
    let stale = undo.undo();
    assert!(matches!(stale.result, Err(Conflict)));
    assert!(stale.retry.is_none());
    assert_eq!(stored(&kept), Some(other));
    kept.set("island", &raw).unwrap();
    let (_, undo) = saved(desk.reset_behavior(&explicit, CLOSE));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), Some(raw));
}

fn replace_during_notification(kept: &Preferences, replacement: Value) {
    let once = Mutex::new(Some(kept.clone()));
    kept.on_change(move |part| {
        let writer = once.lock().unwrap().take();
        if let Some(writer) = writer {
            writer.set(part, &replacement).unwrap();
        }
    });
}

#[test]
fn a_reversal_during_save_or_undo_returns_the_new_snapshot_without_a_stale_success() {
    let (_home, kept, desk) = setup();
    let old = desk.read_behavior().unwrap();
    replace_during_notification(&kept, json!({"bar_items":[]}));
    let changed_back = desk.edit_behavior(&old, TRIGGER, &text("click"));
    assert!(matches!(changed_back.result, Err(Conflict)));
    assert_eq!(changed_back.latest.unwrap().value(TRIGGER), Ok(text("hover")));
    assert!(changed_back.retry.is_none());
    let (_, undo) = saved(desk.edit_behavior(&old, TRIGGER, &text("click")));
    replace_during_notification(&kept, json!({"trigger":"preview"}));
    let replaced = undo.undo();
    assert!(matches!(replaced.result, Err(Conflict)));
    assert_eq!(replaced.latest.unwrap().value(TRIGGER), Ok(text("preview")));
    assert!(replaced.retry.is_none());
}

#[test]
fn retry_keeps_the_original_condition_and_can_repeat_a_failed_undo() {
    let (home, kept, desk) = setup();
    let path = home.path().join("settings.json");
    let old = desk.read_behavior().unwrap();
    let heard = listen(&kept);
    fs::create_dir(&path).unwrap();
    let failed = desk.edit_behavior(&old, OPEN, &Number(91.25));
    assert!(matches!(failed.result, Err(WriteFailed)));
    assert_eq!(failed.latest.unwrap().is_explicit(OPEN), Ok(false));
    let retry = failed.retry.unwrap();
    assert_eq!(retry.key(), OPEN);
    let stale = desk.edit_behavior(&old, OPEN, &Number(75.0)).retry.unwrap();
    assert!(heard.try_recv().is_err());
    fs::remove_dir(&path).unwrap();
    let (_, undo) = saved(retry.retry());
    fs::rename(&path, home.path().join("saved.json")).unwrap();
    fs::create_dir(&path).unwrap();
    let failed = undo.undo();
    assert!(matches!(failed.result, Err(WriteFailed)));
    assert_eq!(failed.latest.unwrap().value(OPEN), Ok(Number(91.25)));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    fs::remove_dir(&path).unwrap();
    assert!(matches!(failed.retry.unwrap().retry().result, Ok(Undone)));
    assert_eq!(stored(&kept), None);
    let _ = saved(desk.edit_behavior(&old, TRIGGER, &text("click")));
    let result = stale.retry();
    assert!(matches!(result.result, Err(Conflict)));
    assert!(result.retry.is_none());
    assert_eq!(stored(&kept), Some(json!({"trigger":"click"})));
}
