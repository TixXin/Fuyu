use std::{
    fs,
    sync::{Arc, Mutex, atomic::{AtomicUsize, Ordering}},
};

use app_kernel::Preferences;
use app_kit::form::Value as Input;
use serde_json::{Value, json};

use crate::{
    AppListEdit, AppListSave, AppListUndo, Desk, IslandError, Source,
    tests::{lock, source::Told},
};

const APPS: &str = "island/scenes.apps";
const NEVER: &str = "island/scenes.never_fullscreen";

fn setup(initial: Option<&Value>) -> (tempfile::TempDir, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    if let Some(value) = initial {
        kept.set("island", value).unwrap();
    }
    (home, Desk::new(kept))
}

fn raw(desk: &Desk) -> Option<Value> {
    desk.kept.get("island").unwrap()
}

fn many(processes: &[&str]) -> Input {
    Input::Many(processes.iter().map(|process| process.to_string().into()).collect())
}

fn plan(desk: &Desk, key: &str, processes: &[&str]) -> AppListEdit {
    AppListEdit::change(&desk.island_snapshot(), key, &many(processes)).unwrap()
}

fn saved(desk: &Desk, edit: AppListEdit) -> AppListUndo {
    let receipt = edit.save(desk);
    let AppListSave::Saved(undo) = receipt.result else { panic!() };
    assert_eq!(undo.check(&receipt.latest.unwrap()), Ok(()));
    undo
}

fn replace_after_write(desk: &Desk, replacement: Value) {
    let once = Mutex::new(Some(desk.kept.clone()));
    desk.kept.on_change(move |part| {
        if part == "island" {
            let writer = lock(&once).take();
            if let Some(writer) = writer {
                writer.set("island", &replacement).unwrap();
            }
        }
    });
}

#[test]
fn deleting_a_rule_restores_its_spelling_action_and_condition_amid_other_edits() {
    let mut latest = json!({"scenes":{
        "apps":[
            {"process":"Other","name":"旧名","future":1},
            {"process":"C:\\Test\\Mock.View.EXE","name":"别名","action":"tuck","only_when_filled":true},
            {"process":"Last"}
        ],
        "never_fullscreen":[{"process":"mock.view","name":"同名例外"}]
    },"layout":{"docks":{"rust#page":"left","node/p#page":"right"}},"future":1});
    let (home, desk) = setup(Some(&latest));
    let edit = plan(&desk, APPS, &["Other", "Last"]);
    latest["scenes"]["apps"][0]["name"] = json!("另一个窗口改的名字");
    latest["scenes"]["apps"][0]["future"] = json!({"v":2});
    let outside = Preferences::open(home.path().join("settings.json")).0;
    outside.set("island", &latest).unwrap();
    let undo = saved(&desk, edit);
    let removed = latest["scenes"]["apps"].as_array_mut().unwrap().remove(1);
    assert_eq!(raw(&desk).as_ref(), Some(&latest));
    latest["scenes"]["apps"][1]["only_when_filled"] = json!(true);
    latest["scenes"]["never_fullscreen"][0]["name"] = json!("后来改的例外");
    latest["layout"]["docks"]["node/p#page"] = json!("left");
    desk.kept.set("island", &latest).unwrap();
    assert_eq!(undo.check(&desk.island_snapshot()), Ok(()));
    assert!(matches!(undo.undo().result, AppListSave::Undone));
    latest["scenes"]["apps"].as_array_mut().unwrap().insert(1, removed);
    let again = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(again.get::<Value>("island").unwrap(), Some(latest));
}

#[test]
fn clearing_either_list_keeps_explicit_defaults_and_missing_fields_distinct() {
    let initial = json!({"scenes":{
        "apps":[{"process":"Example","name":"","action":"both","only_when_filled":false},
            {"process":"Sample"}, {"process":"Third","action":"quiet","only_when_filled":true}],
        "never_fullscreen":[{"process":"exAmple","name":"别名"},{"process":"Sample"}],
        "future":true
    }});
    for (key, field) in [(APPS, "apps"), (NEVER, "never_fullscreen")] {
        let (_home, desk) = setup(Some(&initial));
        let undo = saved(&desk, plan(&desk, key, &[]));
        let mut expected = initial.clone();
        expected["scenes"][field] = json!([]);
        assert_eq!(raw(&desk), Some(expected));
        assert!(matches!(undo.undo().result, AppListSave::Undone));
        assert_eq!(raw(&desk).as_ref(), Some(&initial));
    }
}

#[test]
fn first_addition_restores_only_the_keys_it_created_in_one_write_each_way() {
    for (key, field) in [(APPS, "apps"), (NEVER, "never_fullscreen")] {
        for initial in [
            None, Some(json!({})), Some(json!({"scenes":{}})),
            Some(json!({"scenes":{(field):[]}})),
            Some(json!({"scenes":{(field):[{"process":"Earlier"}]}})),
        ] {
            let (_home, desk) = setup(initial.as_ref());
            let calls = Arc::new(AtomicUsize::new(0));
            let count = calls.clone();
            desk.kept.on_change(move |_| { count.fetch_add(1, Ordering::Relaxed); });
            let edit = AppListEdit::add(&desk.island_snapshot(), key, "MiXeD", "显示名").unwrap();
            let undo = saved(&desk, edit);
            let now = raw(&desk).unwrap();
            let added = now["scenes"][field].as_array().unwrap().last().unwrap();
            assert_eq!(added["process"], "MiXeD");
            assert_eq!(added["name"], "显示名");
            assert_eq!(calls.load(Ordering::Relaxed), 1);
            assert!(matches!(undo.undo().result, AppListSave::Undone));
            assert_eq!(raw(&desk), initial);
            assert_eq!(calls.load(Ordering::Relaxed), 2);
        }
    }
}

#[test]
fn parent_presence_is_captured_during_the_write_and_new_siblings_survive() {
    let (_home, desk) = setup(None);
    let edit = plan(&desk, APPS, &[r#""C:\Test Dir\Mock.View.exe" --quiet"#]);
    desk.kept.set("island", &json!({"scenes":{}})).unwrap();
    let undo = saved(&desk, edit);
    assert_eq!(raw(&desk).unwrap()["scenes"]["apps"][0]["process"], "Mock.View.exe");
    assert!(matches!(undo.undo().result, AppListSave::Undone));
    assert_eq!(raw(&desk), Some(json!({"scenes":{}})));

    let (_home, desk) = setup(None);
    let undo = saved(&desk, plan(&desk, NEVER, &["Test"]));
    let mut now = raw(&desk).unwrap();
    now["scenes"]["apps"] = json!([{"process":"TEST.exe","action":"quiet"}]);
    now["future"] = json!({"node":true,"rust":true});
    desk.kept.set("island", &now).unwrap();
    assert!(matches!(undo.undo().result, AppListSave::Undone));
    now["scenes"].as_object_mut().unwrap().remove("never_fullscreen");
    assert_eq!(raw(&desk), Some(now));
}

#[test]
fn sorting_carries_later_attributes_but_never_overwrites_another_order() {
    for (key, field) in [(APPS, "apps"), (NEVER, "never_fullscreen")] {
        let mut initial = json!({"scenes":{(field):[
            {"process":"One","future":true},{"process":"Two"},{"process":"Three"}
        ]}});
        let (_home, desk) = setup(Some(&initial));
        let edit = plan(&desk, key, &["Two", "One", "Three"]);
        let stale = plan(&desk, key, &["Three", "Two", "One"]);
        let undo = saved(&desk, edit);
        assert!(matches!(stale.save(&desk).result, AppListSave::Rejected(IslandError::Conflict)));
        let mut latest = raw(&desk).unwrap();
        latest["scenes"][field][1]["name"] = json!("新别名");
        desk.kept.set("island", &latest).unwrap();
        assert!(matches!(undo.undo().result, AppListSave::Undone));
        initial["scenes"][field][0]["name"] = json!("新别名");
        assert_eq!(raw(&desk).as_ref(), Some(&initial));
        let undo = saved(&desk, plan(&desk, key, &["Two", "One", "Three"]));
        initial["scenes"][field].as_array_mut().unwrap().reverse();
        desk.kept.set("island", &initial).unwrap();
        assert_eq!(undo.check(&desk.island_snapshot()), Err(IslandError::Conflict));
        assert!(matches!(undo.undo().result, AppListSave::Rejected(IslandError::Conflict)));
        assert_eq!(raw(&desk), Some(initial));
    }
}

#[test]
fn a_changed_or_readded_target_blocks_both_removal_and_reinstatement() {
    for (key, field) in [(APPS, "apps"), (NEVER, "never_fullscreen")] {
        let initial = json!({"scenes":{(field):[{"process":"MiXeD","name":"同名"}]}});
        let (_home, desk) = setup(Some(&initial));
        let stale = plan(&desk, key, &[]);
        let newer = json!({"scenes":{(field):[{"process":"MiXeD","name":"修改"}]}});
        desk.kept.set("island", &newer).unwrap();
        assert!(matches!(stale.save(&desk).result, AppListSave::Rejected(IslandError::Conflict)));
        let undo = saved(&desk, plan(&desk, key, &[]));
        assert_eq!(undo.check(&desk.island_snapshot()), Ok(()));
        let readded = json!({"scenes":{(field):[{"process":"mixed.exe","name":"同名"}]}});
        desk.kept.set("island", &readded).unwrap();
        assert!(matches!(undo.undo().result, AppListSave::Rejected(IslandError::Conflict)));
        assert_eq!(raw(&desk), Some(readded));
        let undo = saved(&desk, plan(&desk, key, &["mixed.exe", "Test"]));
        let mut now = raw(&desk).unwrap();
        now["scenes"][field][1]["future"] = json!(false);
        desk.kept.set("island", &now).unwrap();
        assert_eq!(undo.check(&desk.island_snapshot()), Err(IslandError::Conflict));
        assert!(matches!(undo.undo().result, AppListSave::Rejected(IslandError::Conflict)));
        assert_eq!(raw(&desk), Some(now));
    }
}

#[test]
fn unknown_fields_and_ambiguous_or_invalid_input_cannot_be_lost() {
    for (key, field) in [(APPS, "apps"), (NEVER, "never_fullscreen")] {
        let initial = json!({"scenes":{(field):[{"process":"Test","future":null}]}});
        let (_home, desk) = setup(Some(&initial));
        assert!(matches!(plan(&desk, key, &[]).save(&desk).result, AppListSave::Rejected(IslandError::Conflict)));
        let snapshot = desk.island_snapshot();
        assert!(AppListEdit::add(&snapshot, key, "tEsT.EXE", "新名字").is_err());
        let long = "x".repeat(129);
        assert!(AppListEdit::add(&snapshot, key, &long, "").is_err());
        assert!(AppListEdit::change(&snapshot, key, &many(&["Test", &long])).is_err());
        for input in [many(&["Test", "TEST.exe"]), many(&["Test", "Bad.app"]), Input::Flag(true)] {
            assert!(AppListEdit::change(&snapshot, key, &input).is_err());
        }
        let many_rows = (0..51).map(|i| format!("Mock{i}").into()).collect();
        assert!(AppListEdit::change(&snapshot, key, &Input::Many(many_rows)).is_err());
        assert_eq!(raw(&desk), Some(initial));
        let oversized: Vec<_> = (0..51).map(|i| json!({"process":format!("Test{i}")})).collect();
        for rows in [json!(null), json!([{}]), json!([{"process":"X.exe"},{"process":"x"}]), json!(oversized)] {
            let bad = json!({"scenes":{(field):rows}});
            desk.kept.set("island", &bad).unwrap();
            assert!(AppListEdit::change(&desk.island_snapshot(), key, &many(&[])).is_err());
            assert_eq!(raw(&desk), Some(bad));
        }
    }
}

#[test]
fn only_one_writer_can_take_the_fiftieth_slot_even_with_identical_input() {
    let rows: Vec<_> = (0..49).map(|i| json!({"process":format!("Mock{i}")})).collect();
    let initial = json!({"scenes":{"never_fullscreen":rows}});
    let (_home, desk) = setup(Some(&initial));
    let snapshot = desk.island_snapshot();
    let add = || AppListEdit::add(&snapshot, NEVER, "Last", "同名").unwrap();
    let stale = add();
    let undo = saved(&desk, add());
    assert!(matches!(stale.save(&desk).result, AppListSave::Rejected(IslandError::Conflict)));
    assert!(AppListEdit::add(&desk.island_snapshot(), NEVER, "Next", "同名").is_err());
    assert!(matches!(undo.undo().result, AppListSave::Undone));
    assert_eq!(raw(&desk), Some(initial));
}

#[test]
fn queued_edits_recheck_the_raw_identity_and_validity_of_retained_rules() {
    let initial = json!({"scenes":{"apps":[{"process":"Mock.View.EXE"}]}});
    for row in [
        json!({"process":"mock.view"}),
        json!({"process":"Mock.View.EXE","action":"new-action"}),
        json!({"process":"Mock.View.EXE","only_when_filled":1}),
    ] {
        let (_home, desk) = setup(Some(&initial));
        let edit = plan(&desk, APPS, &["Mock.View.EXE", "Second"]);
        let other = json!({"scenes":{"apps":[row]}});
        desk.kept.set("island", &other).unwrap();
        assert!(matches!(edit.save(&desk).result, AppListSave::Rejected(_)));
        assert_eq!(raw(&desk), Some(other));
    }
}

#[test]
fn another_window_adding_a_row_or_removing_the_empty_key_stops_undo() {
    let initial = json!({"scenes":{"never_fullscreen":[{"process":"Mock"}]}});
    for other in [json!({}), json!({"scenes":{"never_fullscreen":[{"process":"Second"}]}})] {
        let (_home, desk) = setup(Some(&initial));
        let undo = saved(&desk, plan(&desk, NEVER, &[]));
        desk.kept.set("island", &other).unwrap();
        assert_eq!(undo.check(&desk.island_snapshot()), Err(IslandError::Conflict));
        assert!(matches!(undo.undo().result, AppListSave::Rejected(IslandError::Conflict)));
        assert_eq!(raw(&desk), Some(other));
    }
}

#[test]
fn unchanged_and_unsupported_or_blocked_writes_issue_no_undo() {
    let (_home, desk) = setup(None);
    let source = Told::default();
    let result = plan(&desk, APPS, &["Mock"]).save(&source);
    assert!(matches!(result.result, AppListSave::Rejected(IslandError::Unavailable)));
    assert!(source.take().is_empty());
    assert!(matches!(plan(&desk, APPS, &[]).save(&desk).result, AppListSave::Unchanged));
    assert_eq!(raw(&desk), None);
    let initial = json!({"scenes":{"apps":[{"process":"Test"}]}});
    desk.kept.set("island", &initial).unwrap();
    assert!(matches!(plan(&desk, APPS, &["Test"]).save(&desk).result, AppListSave::Unchanged));
    assert_eq!(raw(&desk), Some(initial));

    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.json");
    fs::create_dir(&path).unwrap();
    let desk = Desk::new(Preferences::open(path).0);
    let receipt = plan(&desk, NEVER, &["Mock"]).save(&desk);
    assert!(matches!(receipt.result, AppListSave::WriteFailed));
    assert_eq!(raw(&desk), None);
}

#[test]
fn post_commit_replacement_cannot_requalify_as_a_successful_save_or_undo() {
    let (_home, desk) = setup(None);
    let edit = AppListEdit::add(&desk.island_snapshot(), APPS, "Test", "旧名").unwrap();
    let later = json!({"scenes":{"apps":[{"process":"Test","name":"新名","action":"both","only_when_filled":false}]}});
    replace_after_write(&desk, later.clone());
    assert!(matches!(edit.save(&desk).result, AppListSave::ChangedAfterWrite));
    assert_eq!(raw(&desk), Some(later));
    let undo = saved(&desk, plan(&desk, APPS, &[]));
    let changed = json!({"scenes":{"apps":[{"process":"Test","name":"新名","action":"both"}]}});
    replace_after_write(&desk, changed.clone());
    assert!(matches!(undo.undo().result, AppListSave::ChangedAfterWrite));
    assert_eq!(raw(&desk), Some(changed));

    let edit = plan(&desk, APPS, &[]);
    replace_after_write(&desk, json!({"scenes":{"apps":null}}));
    assert!(matches!(edit.save(&desk).result, AppListSave::Unverified(_)));
}
