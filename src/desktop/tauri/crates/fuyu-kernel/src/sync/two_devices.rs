use serde_json::{json, Map, Value};
use std::fs;

use super::{
    backend::{is_ignored_name, is_safe_path, Backend, BackendError, Listed},
    backend_folder::FolderBackend,
    base,
    config::SyncCategory,
    layout::{self, Note},
    merge,
    round::{Options, Outcome, RoundResult},
    settings_meta::{PRESETS_KEY, SETTINGS_KEY},
    test_devices::{find, record, temp, todo, Device},
    Hlc, Tombstone,
};

fn done(result: &RoundResult) -> &[(SyncCategory, Outcome)] {
    match result {
        RoundResult::Done { categories, .. } => categories,
        other => panic!("the round did not finish: {other:?}"),
    }
}

fn outcome(result: &RoundResult, category: SyncCategory) -> Outcome {
    done(result).iter().find(|(kind, _)| *kind == category).map(|(_, outcome)| outcome.clone()).expect("category ran")
}

fn pair(name: &str) -> (std::path::PathBuf, Device, Device) {
    let root = temp(name);
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud folder");
    (folder, Device::new("deva", &root), Device::new("devb", &root))
}

fn settle(folder: &std::path::Path, a: &mut Device, b: &mut Device) {
    done(&a.sync(folder));
    done(&b.sync(folder));
    done(&a.sync(folder));
}

#[test]
fn an_added_todo_reaches_the_other_device() {
    let (folder, mut a, mut b) = pair("add");
    let stamp = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "Buy milk", &stamp)]);
    settle(&folder, &mut a, &mut b);
    assert_eq!(b.todo_ids(), vec!["t1"]);
    assert_eq!(b.todos.data["todos"][0]["updatedAt"], json!(stamp.to_string()));
    assert!(folder.join("fuyu-sync/meta.json").is_file());
    assert!(folder.join("fuyu-sync/devices/deva/todos.json").is_file());
    let RoundResult::Done { devices, .. } = b.sync(&folder) else { panic!("round") };
    assert_eq!(devices.iter().map(|device| device.device_id.as_str()).collect::<Vec<_>>(), vec!["deva", "devb"]);
}

#[test]
fn an_edit_and_a_delete_travel_both_ways() {
    let (folder, mut a, mut b) = pair("edit");
    let (one, two) = (a.stamp(), a.stamp());
    a.todos.data["todos"] = json!([todo("t1", "One", &one), todo("t2", "Two", &two)]);
    settle(&folder, &mut a, &mut b);
    let edited = b.stamp();
    b.todos.data["todos"][0] = todo("t1", "One, edited", &edited);
    done(&b.sync(&folder));
    done(&a.sync(&folder));
    assert_eq!(a.todos.data["todos"][0]["title"], "One, edited");
    let gone = a.stamp();
    a.todos.data["todos"] = json!([a.todos.data["todos"][0].clone()]);
    a.todos.data["tombstones"] = serde_json::to_value(vec![Tombstone::new("t2", gone)]).expect("tombstones");
    settle(&folder, &mut a, &mut b);
    assert_eq!(b.todo_ids(), vec!["t1"]);
    assert_eq!(b.todos.data["tombstones"][0]["id"], "t2");
}

#[test]
fn an_edit_made_after_one_from_a_computer_whose_clock_is_days_ahead_still_counts() {
    let (folder, mut a, mut b) = pair("fast-clock");
    let (one, two) = (a.stamp(), a.stamp());
    a.todos.data["todos"] = json!([todo("t1", "Draft", &one), todo("t2", "Two", &two)]);
    settle(&folder, &mut a, &mut b);
    b.clock.wall += 3 * 24 * 60 * 60 * 1000;
    let (ahead, ahead_too) = (b.stamp(), b.stamp());
    b.todos.data["todos"] = json!([todo("t1", "From the fast clock", &ahead), todo("t2", "Two, edited", &ahead_too)]);
    done(&b.sync(&folder));
    settle(&folder, &mut a, &mut b);
    assert_eq!(find(a.todos.data["todos"].as_array().expect("todos"), "t1").expect("t1")["title"], "From the fast clock");

    let (edited, gone) = (a.stamp(), a.stamp());
    a.todos.data["todos"] = json!([todo("t1", "Edited afterwards", &edited)]);
    a.todos.data["tombstones"] = serde_json::to_value(vec![Tombstone::new("t2", gone)]).expect("tombstones");
    settle(&folder, &mut a, &mut b);
    settle(&folder, &mut a, &mut b);
    for device in [&a, &b] {
        assert_eq!(device.todo_ids(), vec!["t1"]);
        assert_eq!(device.todos.data["todos"][0]["title"], "Edited afterwards");
    }
}

#[test]
fn an_edit_made_since_the_last_sync_beats_the_time_taken_over_then_whatever_the_clock_did_meanwhile() {
    const HOUR: u64 = 60 * 60 * 1000;
    for (name, ahead, wait, back) in [("woke-a-day-later", 48, 25, 0), ("clock-set-back", 0, 0, 72), ("set-back-within-a-day", 20, 0, 10)] {
        let (folder, mut a, mut b) = pair(name);
        let stamps = [a.stamp(), a.stamp(), a.stamp(), a.stamp()];
        a.todos.data["todos"] = json!([todo("t1", "Draft", &stamps[0]), todo("t2", "Two", &stamps[1])]);
        a.snippets.items = vec![record("s1", "text", "draft", &stamps[2])];
        a.links.items = vec![json!({ "id": "l1", "url": "https://example.com/", "title": "Draft", "sortKey": "m", "updatedAt": stamps[3].to_string(), "deviceId": "deva" })];
        settle(&folder, &mut a, &mut b);
        b.clock.wall += ahead * HOUR;
        let later = [b.stamp(), b.stamp(), b.stamp(), b.stamp()];
        b.todos.data["todos"] = json!([todo("t1", "From B", &later[0]), todo("t2", "Two, from B", &later[1])]);
        b.snippets.items = vec![record("s1", "text", "from b", &later[2])];
        b.links.items[0]["title"] = json!("From B");
        b.links.items[0]["updatedAt"] = json!(later[3].to_string());
        done(&b.sync(&folder));
        settle(&folder, &mut a, &mut b);
        assert_eq!(a.todos.data["todos"][0]["title"], "From B", "{name}");

        a.restart_at(a.clock.wall + wait * HOUR - back * HOUR);
        let edits = [a.stamp(), a.stamp(), a.stamp(), a.stamp()];
        assert!(edits.iter().zip(&later).all(|(edit, seen)| edit < seen), "{name}: the edit is stamped below what it replaces");
        a.todos.data["todos"] = json!([todo("t1", "Edited on A", &edits[0])]);
        a.todos.data["tombstones"] = serde_json::to_value(vec![Tombstone::new("t2", edits[1].clone())]).expect("tombstones");
        a.snippets.items = vec![record("s1", "text", "edited on a", &edits[2])];
        a.links.items = Vec::new();
        a.links.tombstones = vec![Tombstone::new("l1", edits[3].clone())];
        settle(&folder, &mut a, &mut b);
        settle(&folder, &mut a, &mut b);
        for device in [&a, &b] {
            assert_eq!(device.todo_ids(), vec!["t1"], "{name}");
            assert_eq!(device.todos.data["todos"][0]["title"], "Edited on A", "{name}");
            assert_eq!(device.snippets.items[0]["text"], "edited on a", "{name}");
            assert!(device.links.items.is_empty(), "{name}");
        }
    }
}

struct AnswerLost<'a>(&'a FolderBackend);

impl Backend for AnswerLost<'_> {
    fn check(&self) -> Result<(), BackendError> {
        self.0.check()
    }

    fn list(&self, dir: &str) -> Result<Vec<Listed>, BackendError> {
        self.0.list(dir)
    }

    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, BackendError> {
        self.0.read(path)
    }

    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), BackendError> {
        self.0.write(path, bytes)?;
        Err(BackendError::Unavailable("timed out".into()))
    }

    fn delete(&self, path: &str) -> Result<(), BackendError> {
        self.0.delete(path)
    }
}

#[test]
fn an_edit_after_an_upload_whose_answer_was_lost_gets_a_later_time_than_the_upload() {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    for (name, seen_before, second_title) in [("seen", true, "Second"), ("unseen", false, "Second"), ("back-to-first", true, "Draft")] {
        let (folder, mut a, mut b) = pair(&format!("lost-answer-{name}"));
        a.clock.wall += 3 * DAY;
        let ahead = [a.stamp(), a.stamp()];
        a.todos.data["todos"] = json!([todo("t1", "Draft", &ahead[0]), todo("t2", "Two", &ahead[1])]);
        settle(&folder, &mut a, &mut b);

        let edits = [b.stamp(), b.stamp()];
        b.todos.data["todos"] = json!([todo("t1", "First", &edits[0]), todo("t2", "Two, edited", &edits[1])]);
        let backend = FolderBackend::new(folder.clone());
        assert!(matches!(b.sync_backend(&AnswerLost(&backend), Options::default()), RoundResult::FolderMissing(_)));
        if seen_before {
            done(&a.sync(&folder));
            assert_eq!(a.todos.data["todos"][0]["title"], "First", "{name}");
        }
        let (again, gone) = (b.stamp(), b.stamp());
        b.todos.data["todos"] = json!([todo("t1", second_title, &again)]);
        b.todos.data["tombstones"] = serde_json::to_value(vec![Tombstone::new("t2", gone)]).expect("tombstones");
        settle(&folder, &mut b, &mut a);
        settle(&folder, &mut b, &mut a);
        for device in [&a, &b] {
            assert_eq!(device.todo_ids(), vec!["t1"], "{name}");
            assert_eq!(device.todos.data["todos"][0]["title"], second_title, "{name}");
        }
    }
}

#[test]
fn an_older_copy_of_the_other_computers_item_is_not_taken_for_an_edit() {
    let (folder, mut a, mut b) = pair("older-copy");
    let first = b.stamp();
    b.todos.data["todos"] = json!([todo("t1", "First", &first)]);
    done(&b.sync(&folder));
    settle(&folder, &mut a, &mut b);
    let kept = a.todos.data.clone();
    let second = b.stamp();
    b.todos.data["todos"] = json!([todo("t1", "Second", &second)]);
    done(&b.sync(&folder));
    done(&a.sync(&folder));
    a.todos.data = kept;
    settle(&folder, &mut a, &mut b);
    for device in [&a, &b] {
        assert_eq!(device.todos.data["todos"][0]["title"], "Second");
    }
}

#[test]
fn when_both_edit_the_same_todo_the_later_edit_wins_everywhere() {
    let (folder, mut a, mut b) = pair("concurrent");
    let first = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "Draft", &first)]);
    settle(&folder, &mut a, &mut b);
    let early = a.stamp();
    b.clock.wall = a.clock.wall + 5_000;
    let late = b.stamp();
    a.todos.data["todos"][0] = todo("t1", "From A", &early);
    b.todos.data["todos"][0] = todo("t1", "From B", &late);
    done(&a.sync(&folder));
    done(&b.sync(&folder));
    done(&a.sync(&folder));
    assert_eq!(a.todos.data["todos"][0]["title"], "From B");
    assert_eq!(b.todos.data["todos"][0]["title"], "From B");
}

#[test]
fn a_daily_note_changed_on_both_sides_keeps_both_texts() {
    let (folder, mut a, mut b) = pair("note");
    let stamp = a.stamp();
    a.todos.data["dailyNote"] = json!("plan");
    a.todos.data["dailyNoteUpdatedAt"] = json!(stamp.to_string());
    settle(&folder, &mut a, &mut b);
    assert_eq!(b.todos.data["dailyNote"], "plan");
    let (left, right) = (a.stamp(), b.stamp());
    a.todos.data["dailyNote"] = json!("plan\nfrom A");
    a.todos.data["dailyNoteUpdatedAt"] = json!(left.to_string());
    b.todos.data["dailyNote"] = json!("plan\nfrom B");
    b.todos.data["dailyNoteUpdatedAt"] = json!(right.to_string());
    done(&a.sync(&folder));
    done(&b.sync(&folder));
    done(&a.sync(&folder));
    let note = b.todos.data["dailyNote"].as_str().expect("note").to_string();
    assert!(note.contains("from A") && note.contains("from B"), "{note}");
    assert!(note.contains("———"), "{note}");
    assert_eq!(a.todos.data["dailyNote"], json!(note));
    done(&b.sync(&folder));
    assert_eq!(b.todos.data["dailyNote"], json!(note));
}

#[test]
fn a_note_edited_on_one_side_only_is_simply_taken() {
    let base = Note { text: "x".into(), updated_at: Hlc::from_millis(1, "deva") };
    let local = layout::Doc { notes: [("d".to_string(), base.clone())].into(), ..Default::default() };
    let remote = layout::Doc { notes: [("d".to_string(), Note { text: "x y".into(), updated_at: Hlc::from_millis(2, "devb") })].into(), ..Default::default() };
    let pinned = |_: &str| false;
    let rules = merge::Rules { first: false, keeps_pinned: false, pinned: &pinned };
    let merged = merge::merge(&local, &remote, Some(&local), &rules, &mut || panic!("no conflict"));
    assert_eq!(merged.notes["d"].text, "x y");
}

#[test]
fn the_first_merge_takes_the_union_and_backs_up_once() {
    let (folder, mut a, mut b) = pair("first");
    let (one, two) = (a.stamp(), b.stamp());
    a.todos.data["todos"] = json!([todo("a1", "From A", &one)]);
    b.todos.data["todos"] = json!([todo("b1", "From B", &two)]);
    done(&a.sync(&folder));
    assert_eq!(a.backups, 0);
    done(&b.sync(&folder));
    assert_eq!(b.todo_ids(), vec!["a1", "b1"]);
    assert_eq!(b.backups, 1);
    done(&a.sync(&folder));
    assert_eq!(a.todo_ids(), vec!["a1", "b1"]);
    done(&b.sync(&folder));
    assert_eq!(b.backups, 1);
}

#[test]
fn deleting_most_of_the_data_stops_and_asks_first() {
    let (folder, mut a, mut b) = pair("brake");
    let snippets: Vec<Value> = (0..10).map(|n| {
        let stamp = a.stamp();
        record(&format!("s{n}"), "text", &format!("text {n}"), &stamp)
    }).collect();
    a.snippets.items = snippets.clone();
    settle(&folder, &mut a, &mut b);
    assert_eq!(b.snippets.items.len(), 10);
    for item in &snippets[..8] {
        let stamp = a.stamp();
        a.snippets.tombstones.push(Tombstone::new(item["id"].as_str().expect("id"), stamp));
    }
    a.snippets.items = snippets[8..].to_vec();
    done(&a.sync(&folder));
    let result = b.sync(&folder);
    assert_eq!(outcome(&result, SyncCategory::Snippets), Outcome::NeedsConfirm { removed: 8, total: 10 });
    assert_eq!(b.snippets.items.len(), 10);
    let result = b.sync_with(&folder, Options { allow_deletions: true, ..Options::default() });
    assert!(matches!(outcome(&result, SyncCategory::Snippets), Outcome::Synced { .. }));
    assert_eq!(b.snippets.items.len(), 2);
}

#[test]
fn a_missing_folder_skips_the_whole_round() {
    let (folder, mut a, _) = pair("missing");
    let stamp = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "Keep", &stamp)]);
    done(&a.sync(&folder));
    fs::remove_dir_all(&folder).expect("remove folder");
    assert!(matches!(a.sync(&folder), RoundResult::FolderMissing(_)));
    assert_eq!(a.todo_ids(), vec!["t1"]);
    assert!(!folder.exists());
}

#[test]
fn a_cleared_remote_asks_before_starting_over() {
    let (folder, mut a, _) = pair("cleared");
    done(&a.sync(&folder));
    fs::remove_dir_all(folder.join("fuyu-sync")).expect("clear remote");
    assert_eq!(a.sync(&folder), RoundResult::RemoteCleared);
    done(&a.sync_with(&folder, Options { allow_reset: true, ..Options::default() }));
    assert!(folder.join("fuyu-sync/meta.json").is_file());
}

#[test]
fn a_newer_format_stops_only_what_it_touches() {
    let (folder, mut a, mut b) = pair("newer");
    settle(&folder, &mut a, &mut b);
    let path = folder.join("fuyu-sync/devices/devb/snippets.json");
    fs::write(&path, r#"{"schemaVersion":2,"category":"snippets","deviceId":"devb","entries":{}}"#).expect("newer file");
    let result = a.sync(&folder);
    assert_eq!(outcome(&result, SyncCategory::Snippets), Outcome::NewerVersion);
    assert!(matches!(outcome(&result, SyncCategory::Todos), Outcome::Synced { .. }));
    fs::write(folder.join(layout::META_FILE), r#"{"schemaVersion":2,"app":"fuyu"}"#).expect("newer meta");
    assert_eq!(a.sync(&folder), RoundResult::NewerVersion);
}

#[test]
fn an_unreadable_file_is_skipped() {
    let (folder, mut a, mut b) = pair("unreadable");
    let stamp = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "Fine", &stamp)]);
    settle(&folder, &mut a, &mut b);
    fs::create_dir_all(folder.join("fuyu-sync/devices/devc")).expect("third device");
    fs::write(folder.join("fuyu-sync/devices/devc/todos.json"), "{ half a file").expect("broken file");
    let RoundResult::Done { skipped, .. } = b.sync(&folder) else { panic!("round") };
    assert_eq!(skipped, vec!["fuyu-sync/devices/devc/todos.json".to_string()]);
    assert_eq!(b.todo_ids(), vec!["t1"]);
}

#[test]
fn todos_move_between_lists_and_archives_by_their_newest_place() {
    let (folder, mut a, mut b) = pair("archive");
    let stamp = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "Ship it", &stamp)]);
    settle(&folder, &mut a, &mut b);
    let moved = a.stamp();
    a.todos.data["todos"] = json!([]);
    a.todos.data["archives"] = json!([{ "date": "2026-11-14", "todos": [todo("t1", "Ship it", &moved)], "dailyNote": "old day", "savedAt": 5, "savedToDisk": true, "filePath": "/a/b.md", "updatedAt": moved.to_string() }]);
    settle(&folder, &mut a, &mut b);
    assert!(b.todo_ids().is_empty());
    let archive = &b.todos.data["archives"][0];
    assert_eq!(archive["date"], "2026-11-14");
    assert_eq!(archive["todos"][0]["id"], "t1");
    assert_eq!(archive["dailyNote"], "old day");
    assert_eq!(archive["savedToDisk"], false);
    assert!(archive.get("filePath").is_none());
}

#[test]
fn standalone_notes_sync_edits_pins_and_deletions() {
    let (folder, mut a, mut b) = pair("notes");
    let s1 = a.stamp();
    let s2 = b.stamp();
    a.todos.data["notes"] = json!([{ "id": "n1", "content": "long-term memo", "pinned": true, "createdAt": 1, "modifiedAt": 10, "updatedAt": s1.to_string(), "deviceId": "deva" }]);
    b.todos.data["notes"] = json!([{ "id": "n2", "content": "quick thought", "createdAt": 2, "modifiedAt": 20, "updatedAt": s2.to_string(), "deviceId": "devb" }]);
    settle(&folder, &mut a, &mut b);
    assert_eq!(a.todos.data["notes"].as_array().expect("a notes").len(), 2);
    assert_eq!(b.todos.data["notes"].as_array().expect("b notes").len(), 2);
    let del = a.stamp();
    a.todos.data["notes"] = json!([a.todos.data["notes"][0].clone()]);
    a.todos.data["tombstones"] = json!([{ "id": "n2", "deletedAt": del.to_string(), "deviceId": "deva" }]);
    settle(&folder, &mut a, &mut b);
    assert_eq!(b.todos.data["notes"].as_array().expect("b notes after delete").len(), 1);
    assert_eq!(b.todos.data["notes"][0]["id"], "n1");
    assert_eq!(b.todos.data["notes"][0]["pinned"], true);
}

fn settings_keys(theme: &str, music: bool, width: u32, projects: Value) -> Map<String, Value> {
    let settings = json!({ "themeMode": theme, "musicEnabled": music, "panelWidth": width, "todoProjects": projects });
    let mut keys = Map::new();
    keys.insert(SETTINGS_KEY.into(), Value::String(settings.to_string()));
    keys.insert("fuyu-locale".into(), Value::String("zh-CN".into()));
    keys
}

fn setting(device: &Device, field: &str) -> Value {
    let raw = device.settings.local.keys[SETTINGS_KEY].as_str().expect("settings");
    serde_json::from_str::<Value>(raw).expect("json")[field].clone()
}

#[test]
fn settings_merge_by_field_and_keep_local_ones_local() {
    let (folder, mut a, mut b) = pair("settings");
    a.set_settings(settings_keys("dark", false, 500, json!([{ "id": "p1", "name": "Work" }])));
    b.set_settings(settings_keys("light", true, 700, json!([])));
    done(&a.sync(&folder));
    done(&b.sync(&folder));
    assert_eq!(setting(&b, "themeMode"), "light");
    assert_eq!(setting(&b, "musicEnabled"), false);
    assert_eq!(setting(&b, "panelWidth"), 700);
    assert_eq!(setting(&b, "todoProjects"), json!([{ "id": "p1", "name": "Work" }]));
    a.set_settings(settings_keys("blue", true, 500, json!([{ "id": "p1", "name": "Work" }])));
    done(&a.sync(&folder));
    done(&b.sync(&folder));
    assert_eq!(setting(&b, "themeMode"), "blue");
    assert_eq!(setting(&b, "musicEnabled"), false, "a module switch only comes over on the first merge");
    assert_eq!(b.settings.local.meta.fields[SETTINGS_KEY]["themeMode"], a.settings.local.meta.fields[SETTINGS_KEY]["themeMode"]);
}

#[test]
fn presets_keep_the_local_only_fields_of_this_device() {
    let (folder, mut a, mut b) = pair("presets");
    let preset = |width: u32, theme: &str| json!([{ "id": "p", "name": "Night", "settings": { "themeMode": theme, "panelWidth": width } }]);
    let keys = |presets: Value| {
        let mut keys = Map::new();
        keys.insert(PRESETS_KEY.into(), Value::String(presets.to_string()));
        keys
    };
    a.set_settings(keys(preset(500, "dark")));
    settle(&folder, &mut a, &mut b);
    b.set_settings(keys(preset(800, "dark")));
    a.set_settings(keys(preset(500, "light")));
    done(&a.sync(&folder));
    done(&b.sync(&folder));
    let raw = b.presets.local.keys[PRESETS_KEY].as_str().expect("presets");
    let presets: Value = serde_json::from_str(raw).expect("json");
    assert_eq!(presets[0]["settings"]["themeMode"], "light");
    assert_eq!(presets[0]["settings"]["panelWidth"], 800);
}

#[test]
fn bookmarks_with_the_same_address_are_folded_into_one() {
    let (folder, mut a, mut b) = pair("links");
    let (one, two) = (a.stamp(), b.stamp());
    a.links.items = vec![json!({ "id": "la", "url": "https://x.dev/", "title": "A", "addedAt": 1, "sortKey": "m", "updatedAt": one.to_string() })];
    b.links.items = vec![json!({ "id": "lb", "url": "https://x.dev/", "title": "B", "addedAt": 2, "sortKey": "m", "updatedAt": two.to_string() }), json!({ "id": "lc", "url": "https://y.dev/", "title": "C", "addedAt": 3, "sortKey": "m", "updatedAt": two.to_string() })];
    settle(&folder, &mut a, &mut b);
    done(&b.sync(&folder));
    let ids = |device: &Device| device.links.items.iter().map(|link| link["id"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>();
    assert_eq!(ids(&a).len(), 2);
    assert_eq!(ids(&a), ids(&b));
    assert!(find(&a.links.items, "la").is_none());
    let keys: Vec<&str> = a.links.items.iter().map(|link| link["sortKey"].as_str().unwrap_or_default()).collect();
    assert!(keys[0] < keys[1], "{keys:?}");
}

#[test]
fn the_folder_backend_writes_through_a_hidden_temporary_file() {
    let root = temp("folder");
    let backend = FolderBackend::new(root.clone());
    backend.write("fuyu-sync/devices/deva/todos.json", b"{}").expect("write");
    let names: Vec<String> = fs::read_dir(root.join("fuyu-sync/devices/deva")).expect("dir").flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["todos.json".to_string()]);
    assert_eq!(backend.read("fuyu-sync/devices/deva/todos.json").expect("read"), Some(b"{}".to_vec()));
    assert_eq!(backend.read("fuyu-sync/nothing.json").expect("read"), None);
    fs::write(root.join("fuyu-sync/devices/deva/todos (1).json"), "x").expect("copy");
    fs::write(root.join("fuyu-sync/devices/.todos.json.fuyu-tmp"), "x").expect("tmp");
    let listed: Vec<String> = backend.list("fuyu-sync/devices/deva").expect("list").into_iter().map(|item| item.name).collect();
    assert_eq!(listed, vec!["todos.json".to_string()]);
    backend.delete("fuyu-sync/devices/deva/todos.json").expect("delete");
    assert!(backend.write("../escape.json", b"x").is_err());
    assert!(backend.read("/etc/passwd").is_err());
    let _ = fs::remove_dir_all(&root);
    assert!(backend.check().is_err());
}

#[test]
fn copies_from_cloud_drives_are_ignored() {
    for name in ["todos (1).json", "todos.sync-conflict-20261115.json", "todos (冲突副本).json", "todos-Conflict.json", "~$todos.json", ".todos.json.icloud", "todos.json.tmp"] {
        assert!(is_ignored_name(name), "{name}");
    }
    for name in ["todos.json", "deva", "a1b2c3d4e5f60718", "settings.json"] {
        assert!(!is_ignored_name(name), "{name}");
    }
    assert!(is_safe_path("fuyu-sync/meta.json"));
    assert!(!is_safe_path("fuyu-sync/../x") && !is_safe_path("a\\b") && !is_safe_path("") && !is_safe_path("a//b"));
}

#[test]
fn old_tombstones_are_pruned_and_a_changed_folder_starts_fresh() {
    let mut doc = layout::Doc::default();
    doc.tombstones.insert("old".into(), Hlc::from_millis(1, "deva"));
    doc.tombstones.insert("new".into(), Hlc::from_millis(super::record::TOMBSTONE_KEEP_MS, "deva"));
    merge::prune(&mut doc, super::record::TOMBSTONE_KEEP_MS + 10);
    assert_eq!(doc.tombstones.keys().collect::<Vec<_>>(), vec!["new"]);
    let dir = temp("forget");
    base::save(&dir, "todos", &doc).expect("save base");
    assert_eq!(base::load(&dir, "todos"), Ok(Some(doc)));
    base::clear(&dir).expect("clear");
    assert_eq!(base::load(&dir, "todos"), Ok(None));
}

fn optional_keys(provider: &str) -> Map<String, Value> {
    let mut keys = Map::new();
    keys.insert("fuyu-translation-settings".into(), Value::String(json!({ "provider": provider, "direction": "auto" }).to_string()));
    let mail = json!({ "accounts": [{ "email": "me@example.com", "host": "imap.example.com", "enabled": true, "password": "hunter2", "authCode": "x" }] });
    keys.insert("fuyu-qq-mail-settings".into(), Value::String(mail.to_string()));
    keys
}

fn provider(device: &Device) -> Value {
    let raw = device.settings.local.keys["fuyu-translation-settings"].as_str().expect("translation");
    serde_json::from_str::<Value>(raw).expect("json")["provider"].clone()
}

#[test]
fn an_optional_group_stays_on_this_device_until_it_is_turned_on() {
    let (folder, mut a, mut b) = pair("optional");
    a.set_settings(optional_keys("deepl"));
    b.set_settings(optional_keys("google"));
    settle(&folder, &mut a, &mut b);
    assert_eq!(provider(&a), "deepl");
    assert_eq!(provider(&b), "google");
    let pushed = fs::read_to_string(folder.join("fuyu-sync/devices/devb/settings.json")).expect("pushed settings");
    assert!(pushed.contains("field:fuyu-translation-settings/direction"), "{pushed}");
    assert!(!pushed.contains("provider") && !pushed.contains("qq-mail"), "{pushed}");
    for device in [&mut a, &mut b] {
        device.settings.groups = vec!["qqMail".into(), "translationProvider".into()];
    }
    a.set_settings(optional_keys("openai"));
    settle(&folder, &mut a, &mut b);
    assert_eq!(provider(&b), "openai");
    let mail = a.settings.local.keys["fuyu-qq-mail-settings"].as_str().expect("mail").to_string();
    assert!(mail.contains("me@example.com") && !mail.contains("hunter2") && !mail.contains("authCode"), "{mail}");
    for device in ["deva", "devb"] {
        let pushed = fs::read_to_string(folder.join(format!("fuyu-sync/devices/{device}/settings.json"))).expect("pushed settings");
        assert!(pushed.contains("qq-mail") && !pushed.contains("hunter2"), "{pushed}");
    }
}

fn with_layout(theme: &str, layout: Option<Value>) -> Map<String, Value> {
    let mut keys = settings_keys(theme, false, 500, json!([]));
    if let Some(layout) = layout {
        keys.insert("fuyu-collapsed-items".into(), Value::String(layout.to_string()));
    }
    keys
}

#[test]
fn a_layout_put_back_to_the_default_stays_that_way_on_both_devices() {
    let (folder, mut a, mut b) = pair("reset-key");
    let layout = || Some(json!({ "order": ["music", "timer"] }));
    let key = "fuyu-collapsed-items";
    a.set_settings(with_layout("dark", layout()));
    b.set_settings(with_layout("dark", None));
    for device in [&mut a, &mut b] {
        device.settings.groups = vec!["collapsedItems".into()];
    }
    settle(&folder, &mut a, &mut b);
    assert!(b.settings.local.keys.contains_key(key));

    a.clock.wall += 60_000;
    a.set_settings(with_layout("dark", None));
    settle(&folder, &mut a, &mut b);
    assert!(!a.settings.local.keys.contains_key(key), "the other device brought the old layout back");
    assert!(!b.settings.local.keys.contains_key(key), "the reset did not reach the other device");
    let pushed = fs::read_to_string(folder.join("fuyu-sync/devices/devb/settings.json")).expect("pushed settings");
    assert!(pushed.contains("key:fuyu-collapsed-items"), "{pushed}");

    b.clock.wall = a.clock.wall + 60_000;
    b.set_settings(with_layout("dark", layout()));
    settle(&folder, &mut b, &mut a);
    assert!(a.settings.local.keys.contains_key(key), "a layout made after the reset has to come through");
}

#[test]
fn a_reset_that_an_older_version_did_not_carry_out_is_not_undone_after_the_upgrade() {
    let (folder, mut a, mut b) = pair("reset-older-version");
    let key = "fuyu-collapsed-items";
    a.set_settings(with_layout("dark", None));
    b.set_settings(with_layout("dark", Some(json!({ "order": ["music", "timer"] }))));
    for device in [&mut a, &mut b] {
        device.settings.groups = vec!["collapsedItems".into()];
    }
    settle(&folder, &mut b, &mut a);
    let kept_by_the_older_version = b.settings.local.clone();
    a.clock.wall += 60_000;
    a.set_settings(with_layout("dark", None));
    settle(&folder, &mut a, &mut b);
    b.settings.local = kept_by_the_older_version;
    b.clock.wall = a.clock.wall + 60_000;
    settle(&folder, &mut b, &mut a);
    assert!(!b.settings.local.keys.contains_key(key), "the old layout stayed");
    assert!(!a.settings.local.keys.contains_key(key), "the old layout came back");
}

#[test]
fn a_reset_of_a_group_that_is_not_shared_stays_on_this_device() {
    let (folder, mut a, mut b) = pair("reset-closed");
    let key = "fuyu-collapsed-items";
    a.set_settings(with_layout("dark", Some(json!({ "order": ["music"] }))));
    b.set_settings(with_layout("dark", Some(json!({ "order": ["timer"] }))));
    settle(&folder, &mut a, &mut b);
    a.set_settings(with_layout("dark", None));
    settle(&folder, &mut a, &mut b);
    assert!(b.settings.local.keys.contains_key(key));
    let pushed = fs::read_to_string(folder.join("fuyu-sync/devices/deva/settings.json")).expect("pushed settings");
    assert!(!pushed.contains(key), "{pushed}");
}

#[test]
fn removed_plugin_keys_are_neither_merged_nor_pushed() {
    let (folder, mut a, mut b) = pair("removed-keys");
    let mut mine = optional_keys("deepl");
    mine.insert("fuyu-plugin-market-favorites".into(), Value::String(json!(["@mine/y"]).to_string()));
    a.set_settings(mine);
    b.set_settings(optional_keys("google"));
    settle(&folder, &mut a, &mut b);
    let path = folder.join("fuyu-sync/devices/devb/settings.json");
    let mut pushed: Value = serde_json::from_str(&fs::read_to_string(&path).expect("pushed settings")).expect("json");
    let stamp = b.stamp().to_string();
    pushed["entries"]["key:fuyu-plugin-pages"] = json!({ "value": json!({ "order": ["plugin:x/main"], "hidden": [] }).to_string(), "updatedAt": stamp });
    pushed["entries"]["key:fuyu-plugin-market-favorites"] = json!({ "value": json!(["@acme/x"]).to_string(), "updatedAt": stamp });
    fs::write(&path, pushed.to_string()).expect("old device's settings");
    a.settings.groups = vec!["pluginPages".into()];
    done(&a.sync(&folder));
    assert!(!a.settings.local.keys.contains_key("fuyu-plugin-pages"));
    assert_eq!(a.settings.local.keys["fuyu-plugin-market-favorites"], Value::String(json!(["@mine/y"]).to_string()));
    let mine = fs::read_to_string(folder.join("fuyu-sync/devices/deva/settings.json")).expect("own settings");
    assert!(!mine.contains("fuyu-plugin"), "{mine}");
}

#[test]
fn todo_deadline_and_carried_from_survive_two_device_sync() {
    let (folder, mut a, mut b) = pair("todo-deadline-carried");
    let first = a.stamp();
    let mut item = todo("t1", "Finish slides", &first);
    item["deadline"] = json!("2026-11-28");
    item["carriedFrom"] = json!("2026-11-22");
    let mut sched = todo("s1", "File tax", &first);
    sched["date"] = json!("2026-11-26");
    sched["deadline"] = json!("2026-11-30");
    a.todos.data["todos"] = json!([item]);
    a.todos.data["scheduled"] = json!([sched]);
    settle(&folder, &mut a, &mut b);

    let decoded_b: crate::todos::TodosData = serde_json::from_value(b.todos.data.clone()).expect("decode b");
    assert_eq!(decoded_b.todos.len(), 1);
    assert_eq!(decoded_b.todos[0].deadline.as_deref(), Some("2026-11-28"));
    assert_eq!(decoded_b.todos[0].carried_from.as_deref(), Some("2026-11-22"));
    assert_eq!(decoded_b.scheduled.len(), 1);
    assert_eq!(decoded_b.scheduled[0].deadline.as_deref(), Some("2026-11-30"));

    b.clock.wall = a.clock.wall + 2_000;
    let edited = b.stamp();
    let mut updated = todo("t1", "Finish slides", &edited);
    updated["deadline"] = json!("2026-11-29");
    updated["carriedFrom"] = json!("2026-11-22");
    b.todos.data["todos"] = json!([updated]);
    settle(&folder, &mut a, &mut b);

    let decoded_a: crate::todos::TodosData = serde_json::from_value(a.todos.data.clone()).expect("decode a");
    assert_eq!(decoded_a.todos[0].deadline.as_deref(), Some("2026-11-29"));
    assert_eq!(decoded_a.todos[0].carried_from.as_deref(), Some("2026-11-22"));
}

#[test]
fn a_scheduled_note_and_unknown_fields_survive_sync_even_when_an_older_device_sends_a_copy_without_them() {
    let root = temp("sched-note");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud folder");
    let (mut older, mut newer) = (Device::new("deva", &root), Device::new("devb", &root));
    let stamp = newer.stamp();
    let mut sched = todo("s1", "交报销", &stamp);
    sched["date"] = json!("2026-11-26");
    sched["note"] = json!("发票 ![截图](</kept/s.png>)");
    sched["later"] = json!({ "v": 1 });
    newer.todos.data["scheduled"] = json!([sched.clone()]);
    settle(&folder, &mut newer, &mut older);

    let typed: crate::todos::TodosData = serde_json::from_value(older.todos.data.clone()).expect("decode");
    let round_trip = serde_json::to_value(typed).expect("encode");
    assert_eq!(round_trip["scheduled"][0], sched);

    let copy = older.todos.data["scheduled"][0].as_object_mut().expect("scheduled item");
    copy.remove("note");
    copy.remove("later");
    done(&older.sync(&folder));
    done(&newer.sync(&folder));
    let mut fresh = Device::new("devc", &root);
    done(&fresh.sync(&folder));
    assert_eq!(fresh.todos.data["scheduled"][0], sched);
    assert_eq!(newer.todos.data["scheduled"][0], sched);
}

#[test]
fn a_snippet_copy_that_lost_fields_under_the_same_stamp_does_not_win_on_a_fresh_device() {
    let root = temp("snippet-lossy");
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud folder");
    let (mut older, mut newer) = (Device::new("deva", &root), Device::new("devb", &root));
    let stamp = newer.stamp();
    let mut snippet = record("n1", "text", "签名", &stamp);
    snippet["later"] = json!({ "v": 1 });
    newer.snippets.items = vec![snippet.clone()];
    done(&newer.sync(&folder));
    done(&older.sync(&folder));
    older.snippets.items[0].as_object_mut().expect("snippet").remove("later");
    done(&older.sync(&folder));
    let mut fresh = Device::new("devc", &root);
    done(&fresh.sync(&folder));
    assert_eq!(find(&fresh.snippets.items, "n1"), Some(&snippet));
}

#[test]
fn same_stamp_entries_with_as_many_fields_keep_the_local_one_as_before() {
    let stamp = Hlc::from_millis(5, "deva");
    let (mut local, mut remote) = (layout::Doc::default(), layout::Doc::default());
    local.put("k", json!({ "theme": "dark" }), stamp.clone());
    remote.put("k", json!({ "theme": "light" }), stamp);
    let pinned = |_: &str| false;
    let rules = merge::Rules { first: false, keeps_pinned: false, pinned: &pinned };
    let merged = merge::merge(&local, &remote, None, &rules, &mut || panic!("no conflict"));
    assert_eq!(merged.entries["k"].value, json!({ "theme": "dark" }));
    let merged = merge::merge(&remote, &local, None, &rules, &mut || panic!("no conflict"));
    assert_eq!(merged.entries["k"].value, json!({ "theme": "light" }));
}
