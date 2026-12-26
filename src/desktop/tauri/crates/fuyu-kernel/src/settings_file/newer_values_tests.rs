use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Map, Value};

use super::{confirm, PutBack, FIELD};
use crate::{
    settings_file::{
        store::{self, SettingChange},
        FILE_NAME,
    },
    sync::{
        clock,
        settings_meta::{self, SettingsMeta},
    },
};

const SHOTS: &str = "fuyu-screenshot-settings";
const PUSH: &str = "fuyu-agent-push";
const WIDGETS: &str = "fuyu-desktop-widgets";
const SETTINGS: &str = "fuyu-settings";
const TRANSLATION: &str = "fuyu-translation-settings";
const PRESETS: &str = "fuyu-setting-presets";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-newer-values-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("home");
    dir
}

fn start(home: &Path) -> Result<PutBack, String> {
    super::put_back(home, &home.join("app-data"))
}

fn put_back(home: &Path) -> Result<PutBack, String> {
    let awaiting = start(home)?;
    let stayed = confirm(home)?;
    assert_eq!(stayed, awaiting);
    Ok(stayed)
}

fn put_back_as(home: &Path, app_data: &Path, me: &str, running: &str) -> Result<PutBack, String> {
    super::put_back_as(home, app_data, me, running)?;
    confirm(home)
}

fn file(home: &Path) -> Map<String, Value> {
    serde_json::from_str(&fs::read_to_string(home.join(FILE_NAME)).expect("settings")).expect("json")
}

fn save_file(home: &Path, file: &Map<String, Value>) {
    fs::write(home.join(FILE_NAME), json!(file).to_string()).expect("settings");
}

fn setting(home: &Path, key: &str) -> Value {
    serde_json::from_str(file(home)["keys"][key].as_str().expect("a setting")).expect("json")
}

fn set(home: &Path, key: &str, value: &Value) {
    let first = !home.join(FILE_NAME).exists();
    let before = if first { None } else { file(home)["keys"].get(key).and_then(Value::as_str).map(str::to_owned) };
    let change = SettingChange { key: key.into(), before, after: Some(value.to_string()), ..SettingChange::default() };
    store::commit(home, &[change], first, None).expect("saved").saved.keys.expect("keys");
}

fn older_sets(home: &Path, key: &str, value: &Value) {
    let mut now = file(home);
    let old = now["keys"].as_object().expect("keys").clone();
    let mut keys = old.clone();
    keys.insert(key.into(), json!(value.to_string()));
    let path = home.join(settings_meta::FILE_NAME);
    let meta = settings_meta::load(&path).expect("times");
    clock::observe(settings_meta::all(&meta));
    let mut next = clock::with(|clock, wall| settings_meta::restamp(settings_meta::whitelist(), Some(&old), &keys, &meta, clock, wall));
    if let Some(stamps) = next.fields.get_mut(PUSH) {
        stamps.remove("titleOnly");
    }
    settings_meta::save(&path, &next).expect("times");
    now.insert("keys".into(), Value::Object(keys));
    now.insert("exportedAt".into(), json!("2099-01-01T00:00:00.000Z"));
    save_file(home, &now);
}

fn meta(home: &Path) -> SettingsMeta {
    settings_meta::load(&home.join(settings_meta::FILE_NAME)).expect("times")
}

fn presets(ids: &[&str]) -> Value {
    ids.iter().map(|id| json!({ "id": id, "name": id, "settings": { "themeMode": "dark" } })).collect()
}

fn preset_ids(home: &Path) -> Vec<String> {
    setting(home, PRESETS).as_array().expect("presets").iter().map(|item| item["id"].as_str().expect("id").to_owned()).collect()
}

const EIGHT: [&str; 8] = ["p8", "p7", "p6", "p5", "p4", "p3", "p2", "p1"];

#[test]
fn what_an_older_version_drops_comes_back_once() {
    let home = temp("all");
    let look = json!({ "material": "liquid-glass", "opacity": 26, "blur": 20 });
    let styled = json!({ "preset": "ios-glass", "material": "liquid-glass", "opacity": 26, "blur": 20 });
    let widgets = |appearance: &Value| json!({ "enabled": true, "widgets": [{ "id": "w1", "appearance": appearance }, { "id": "w2" }] });
    set(&home, SHOTS, &json!({ "historyDays": 0, "delaySeconds": 3 }));
    set(&home, PUSH, &json!({ "enabled": true, "titleOnly": true }));
    set(&home, WIDGETS, &widgets(&styled));
    set(&home, PRESETS, &presets(&EIGHT));
    let title_only_since = meta(&home).fields[PUSH]["titleOnly"].clone();
    assert_eq!(put_back(&home), Ok(PutBack::default()), "nothing was dropped");
    let kept = file(&home)[FIELD].clone();
    assert_eq!(kept["presets"], presets(&["p3", "p2", "p1"]), "only what the older version cannot show, and the first it pushes out");

    older_sets(&home, SHOTS, &json!({ "historyDays": 7, "delaySeconds": 5 }));
    older_sets(&home, PUSH, &json!({ "enabled": true }));
    older_sets(&home, WIDGETS, &widgets(&look));
    older_sets(&home, PRESETS, &presets(&["p8", "p6", "p5", "p4", "p3"]));
    let older = meta(&home);
    let done = PutBack { no_screenshot_history: true, title_only: true, presets: vec!["p2".into(), "p1".into()], widgets: vec!["w1".into()], ..PutBack::default() };
    assert_eq!(put_back(&home), Ok(done));
    assert_eq!(setting(&home, SHOTS), json!({ "historyDays": 0, "delaySeconds": 5 }));
    assert_eq!(setting(&home, PUSH), json!({ "enabled": true, "titleOnly": true }));
    assert_eq!(setting(&home, WIDGETS), widgets(&styled));
    assert_eq!(preset_ids(&home), ["p8", "p6", "p5", "p4", "p3", "p2", "p1"], "the one deleted there stays deleted");

    let now = meta(&home);
    let next = |stamp: &crate::sync::Hlc| stamp.just_after(&stamp.device);
    assert_eq!(now.fields[SHOTS]["historyDays"], next(&older.fields[SHOTS]["historyDays"]));
    assert_eq!(now.fields[PUSH]["titleOnly"], title_only_since);
    let deleted = older.records[PRESETS].tombstones.iter().find(|tombstone| tombstone.id == "p1").expect("deleted there");
    assert_eq!(now.records[PRESETS].items["p1"], next(&deleted.deleted_at));
    assert!(now.records[PRESETS].tombstones.iter().any(|tombstone| tombstone.id == "p7"));

    let settled = fs::read(home.join(FILE_NAME)).expect("settings");
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(fs::read(home.join(FILE_NAME)).expect("settings"), settled);
}

#[test]
fn what_the_user_chose_on_the_older_version_stays() {
    let home = temp("chosen");
    let widget = |appearance: &Value| json!({ "widgets": [{ "id": "w1", "appearance": appearance }] });
    set(&home, SHOTS, &json!({ "historyDays": 0 }));
    set(&home, WIDGETS, &widget(&json!({ "preset": "ios-solid", "material": "solid", "opacity": 100 })));
    set(&home, PRESETS, &presets(&EIGHT[..6]));
    older_sets(&home, SHOTS, &json!({ "historyDays": 30 }));
    older_sets(&home, WIDGETS, &widget(&json!({ "material": "solid", "opacity": 60 })));
    older_sets(&home, PRESETS, &presets(&["p8", "p7"]));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(setting(&home, SHOTS), json!({ "historyDays": 30 }));
    assert_eq!(preset_ids(&home), ["p8", "p7"]);
    set(&home, SHOTS, &json!({ "historyDays": 7 }));
    assert_eq!(put_back(&home), Ok(PutBack::default()), "chosen on the newer version");
    assert_eq!(setting(&home, SHOTS), json!({ "historyDays": 7 }));
}

#[test]
fn opening_the_older_version_without_a_change_keeps_everything() {
    let home = temp("opened");
    set(&home, PRESETS, &presets(&EIGHT));
    older_sets(&home, "fuyu-todo-prefs", &json!({ "sort": "manual" }));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(preset_ids(&home), EIGHT);
}

#[test]
fn a_file_from_elsewhere_is_taken_as_it_is() {
    let seven = json!({ "historyDays": 7 });
    let home = temp("elsewhere");
    set(&home, SHOTS, &json!({ "historyDays": 0 }));
    let mine = file(&home);

    let exported = json!({ "app": "fuyu", "version": 1, "exportedAt": "2099-01-01T00:00:00.000Z", "keys": { SHOTS: seven.to_string() } });
    save_file(&home, exported.as_object().expect("a backup"));
    assert_eq!(put_back(&home), Ok(PutBack::default()), "a settings backup, or the file of an older version");
    assert_eq!(setting(&home, SHOTS), seven);

    let mut edited = mine.clone();
    edited["keys"][SHOTS] = json!(seven.to_string());
    save_file(&home, &edited);
    assert_eq!(put_back(&home), Ok(PutBack::default()), "edited by hand or by a tool");
    assert_eq!(setting(&home, SHOTS), seven);

    for written in [json!("2001-01-01T00:00:00.000Z"), json!("yesterday"), Value::Null] {
        edited.insert("exportedAt".into(), written);
        save_file(&home, &edited);
        assert_eq!(put_back(&home), Ok(PutBack::default()), "not a time an older version writes later");
        assert_eq!(setting(&home, SHOTS), seven);
    }

    edited.insert(FIELD.into(), json!({ "presets": "?" }));
    save_file(&home, &edited);
    assert_eq!(put_back(&home), Ok(PutBack::default()), "a copy that cannot be read");
}

#[test]
fn a_home_folder_shared_with_an_older_version_settles() {
    let home = temp("shared");
    set(&home, SHOTS, &json!({ "historyDays": 0, "delaySeconds": 3 }));
    set(&home, PRESETS, &presets(&EIGHT));
    for delay in [5, 10, 3] {
        older_sets(&home, SHOTS, &json!({ "historyDays": 7, "delaySeconds": delay }));
        older_sets(&home, PRESETS, &presets(&EIGHT[..6]));
        assert!(put_back(&home).expect("put back").no_screenshot_history);
        assert_eq!(setting(&home, SHOTS), json!({ "historyDays": 0, "delaySeconds": delay }), "its other changes stay");
        assert_eq!(preset_ids(&home), EIGHT);
        assert_eq!(put_back(&home), Ok(PutBack::default()));
    }
}

#[test]
fn the_first_start_keeps_a_copy_without_waiting_for_a_change() {
    let home = temp("first");
    let keys = json!({ SHOTS: json!({ "historyDays": 0 }).to_string() });
    save_file(&home, json!({ "app": "fuyu", "version": 1, "exportedAt": "2026-12-22T00:00:00.000Z", "keys": keys }).as_object().expect("a file"));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(file(&home)[FIELD]["noScreenshotHistory"], json!(true));
    older_sets(&home, SHOTS, &json!({ "historyDays": 7 }));
    assert!(put_back(&home).expect("put back").no_screenshot_history);
}

#[test]
fn a_start_that_could_not_write_tries_again_and_a_save_in_between_keeps_the_copy() {
    let home = temp("failed");
    set(&home, SHOTS, &json!({ "historyDays": 0 }));
    older_sets(&home, SHOTS, &json!({ "historyDays": 7 }));
    let before = fs::read(home.join(FILE_NAME)).expect("settings");
    let kept = home.join(super::super::ORIGINAL_DIR);
    let _ = fs::remove_dir_all(&kept);
    fs::write(&kept, b"in the way").expect("a file in the way");
    fs::write(home.join(format!("{}.tmp", super::super::ORIGINAL_DIR)), b"in the way").expect("a file in the way");
    assert!(put_back(&home).is_err());
    crate::system::update_backup::put_back_newer_values(&home, &home.join("app-data"));
    assert_eq!(confirm(&home), Ok(PutBack::default()), "the start goes on and nothing is said");
    assert_eq!(fs::read(home.join(FILE_NAME)).expect("settings"), before);

    fs::remove_file(&kept).expect("free again");
    fs::remove_file(home.join(format!("{}.tmp", super::super::ORIGINAL_DIR))).expect("free again");
    set(&home, "fuyu-todo-prefs", &json!({ "sort": "manual" }));
    assert!(put_back(&home).expect("put back").no_screenshot_history);
    assert_eq!(setting(&home, SHOTS), json!({ "historyDays": 0 }));
}

#[test]
fn a_copy_that_does_not_fit_is_left_out() {
    let home = temp("large");
    let big = "x".repeat(crate::settings_file::MAX_BYTES * 2 / 5);
    let mut items = presets(&EIGHT);
    items[7]["name"] = json!(big);
    set(&home, PRESETS, &items);
    assert!(file(&home).contains_key(FIELD));
    items[6]["name"] = json!("y".repeat(crate::settings_file::MAX_BYTES / 5));
    set(&home, PRESETS, &items);
    assert_eq!(setting(&home, PRESETS), items, "the settings themselves are saved");
    assert!(!file(&home).contains_key(FIELD));
}

#[test]
fn a_preset_pushed_out_by_a_new_one_comes_back() {
    let home = temp("pushed-out");
    set(&home, PRESETS, &presets(&EIGHT));
    older_sets(&home, PRESETS, &presets(&["new", "p8", "p7", "p6", "p5", "p4"]));
    assert_eq!(put_back(&home).expect("put back").presets, ["p3", "p2", "p1"]);
    assert_eq!(preset_ids(&home), ["new", "p8", "p7", "p6", "p5", "p4", "p3", "p2", "p1"]);
}

#[test]
fn more_presets_than_an_older_version_keeps_were_not_cut_by_one() {
    let home = temp("too-many-left");
    set(&home, PRESETS, &presets(&EIGHT));
    older_sets(&home, PRESETS, &presets(&EIGHT[..7]));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(preset_ids(&home), EIGHT[..7]);
}

#[test]
fn the_backups_before_updates_tell_which_version_wrote() {
    let running = "0.4.1";
    for (name, updates, repaired) in [
        ("beta-1", vec![("0.4.1", "0.4.1-beta.1"), ("0.4.1-beta.1", "0.4.1")], false),
        ("beta-1-and-first-sync", vec![("0.4.1-beta.1", "sync"), ("0.4.1-beta.1", "0.4.1")], false),
        ("beta-3", vec![("0.4.0-beta.3", "0.4.1")], true),
        ("beta-3-then-beta-1", vec![("0.4.0-beta.3", "0.4.1-beta.1"), ("0.4.1-beta.1", "0.4.1")], true),
        ("back-to-beta-3-by-the-updater-only", vec![("0.4.1", "0.4.0-beta.3")], true),
        ("back-to-beta-1-by-the-updater-only", vec![("0.4.1", "0.4.1-beta.1")], true),
        ("installers", vec![], true),
    ] {
        let home = temp(name);
        set(&home, SHOTS, &json!({ "historyDays": 0 }));
        std::thread::sleep(std::time::Duration::from_millis(5));
        for (from, to) in updates {
            crate::system::update_backup::create(&home, from, to, "{}", None, || {}).expect("a backup");
        }
        older_sets(&home, SHOTS, &json!({ "historyDays": 7 }));
        assert_eq!(put_back_as(&home, &home.join("app-data"), "local", running).expect("put back").no_screenshot_history, repaired, "{name}");
        assert_eq!(setting(&home, SHOTS), json!({ "historyDays": if repaired { 0 } else { 7 } }), "{name}");
        assert_eq!(put_back_as(&home, &home.join("app-data"), "local", running), Ok(PutBack::default()), "{name}");
    }
}

#[test]
fn the_not_full_screen_list_comes_back_when_the_field_is_gone() {
    let listed = json!([{ "process": "player.exe", "name": "Player" }, { "process": "notes.exe", "name": "Notes" }]);
    let home = temp("not-full-screen");
    set(&home, SETTINGS, &json!({ "themeMode": "dark", "notFullscreenApps": listed }));
    older_sets(&home, SETTINGS, &json!({ "themeMode": "light" }));
    assert_eq!(put_back(&home), Ok(PutBack { not_fullscreen_apps: vec!["player.exe".into(), "notes.exe".into()], ..PutBack::default() }));
    assert_eq!(setting(&home, SETTINGS), json!({ "themeMode": "light", "notFullscreenApps": listed }), "its other changes stay");
    assert_eq!(put_back(&home), Ok(PutBack::default()));

    for left in [json!([]), json!([{ "process": "other.exe", "name": "Other" }])] {
        older_sets(&home, SETTINGS, &json!({ "notFullscreenApps": left }));
        assert_eq!(put_back(&home), Ok(PutBack::default()), "written by a version that knows the list");
        assert_eq!(setting(&home, SETTINGS), json!({ "notFullscreenApps": left }));
        set(&home, SETTINGS, &json!({ "notFullscreenApps": listed }));
    }

    set(&home, SETTINGS, &json!({ "notFullscreenApps": [] }));
    older_sets(&home, SETTINGS, &json!({ "themeMode": "dark" }));
    assert_eq!(put_back(&home), Ok(PutBack::default()), "an empty list is not worth a word");
}

#[test]
fn the_first_version_with_new_limits_does_not_know_the_not_full_screen_list() {
    let home = temp("not-full-screen-beta-1");
    let listed = json!([{ "process": "player.exe", "name": "Player" }]);
    set(&home, SHOTS, &json!({ "historyDays": 0 }));
    set(&home, SETTINGS, &json!({ "notFullscreenApps": listed }));
    std::thread::sleep(std::time::Duration::from_millis(5));
    crate::system::update_backup::create(&home, "0.4.1-beta.1", "0.4.1", "{}", None, || {}).expect("a backup");
    older_sets(&home, SHOTS, &json!({ "historyDays": 7 }));
    older_sets(&home, SETTINGS, &json!({ "themeMode": "light" }));
    let done = put_back_as(&home, &home.join("app-data"), "local", "0.4.1");
    assert_eq!(done, Ok(PutBack { not_fullscreen_apps: vec!["player.exe".into()], ..PutBack::default() }));
    assert_eq!(setting(&home, SETTINGS), json!({ "themeMode": "light", "notFullscreenApps": listed }));
    assert_eq!(setting(&home, SHOTS), json!({ "historyDays": 7 }), "chosen on a version with the new limits");
}

fn tuck_settings(apps: Value) -> Value {
    json!({ "gameAutoTuck": false, "appAutoTuck": false, "tuckScenesKept": ["fullscreen", "apps"], "gameModeApps": apps })
}

fn tuck_apps() -> Value {
    json!([
        { "process": "Slides.exe", "name": "Slides", "action": "both", "onlyWhenFilled": true },
        { "process": "game.exe", "name": "Game", "action": "tuck" },
    ])
}

fn tuck_apps_in_an_older_version() -> Value {
    json!([
        { "process": "slides", "name": "Slides", "action": "tuck" },
        { "process": "game.exe", "name": "Game", "action": "tuck" },
        { "process": "new.exe", "name": "New", "action": "both" },
    ])
}

#[test]
fn when_listed_apps_tuck_comes_back_after_an_older_version_dropped_it() {
    let home = temp("tuck-choices");
    set(&home, SETTINGS, &tuck_settings(tuck_apps()));
    assert_eq!(put_back(&home), Ok(PutBack::default()), "nothing was dropped");
    older_sets(&home, SETTINGS, &json!({ "gameAutoTuck": true, "gameModeApps": tuck_apps_in_an_older_version() }));
    assert_eq!(start(&home), Ok(PutBack { tuck_choices: true, ..PutBack::default() }));
    let mut apps = tuck_apps_in_an_older_version();
    apps[0]["onlyWhenFilled"] = json!(true);
    let mut expected = tuck_settings(apps);
    expected["gameAutoTuck"] = json!(true);
    assert_eq!(setting(&home, SETTINGS), expected, "what was changed there stays");
    assert_eq!(confirm(&home), Ok(PutBack { tuck_choices: true, ..PutBack::default() }));
    let settled = fs::read(home.join(FILE_NAME)).expect("settings");
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(fs::read(home.join(FILE_NAME)).expect("settings"), settled);
}

#[test]
fn a_version_that_rewrites_the_other_copy_does_not_lose_when_listed_apps_tuck() {
    let home = temp("tuck-choices-0-4-1");
    let listed = json!([{ "process": "player.exe", "name": "Player" }]);
    let mut settings = tuck_settings(tuck_apps());
    settings["notFullscreenApps"] = listed.clone();
    set(&home, SETTINGS, &settings);
    older_sets(&home, SETTINGS, &json!({ "gameAutoTuck": false, "gameModeApps": tuck_apps_in_an_older_version(), "notFullscreenApps": listed }));
    let mut now = file(&home);
    let written = now["exportedAt"].clone();
    now[FIELD]["exportedAt"] = written;
    save_file(&home, &now);
    assert_eq!(put_back(&home), Ok(PutBack { tuck_choices: true, ..PutBack::default() }));
    assert_eq!(setting(&home, SETTINGS)["appAutoTuck"], json!(false));
    assert_eq!(setting(&home, SETTINGS)["gameModeApps"][0]["onlyWhenFilled"], json!(true));
}

fn tuck_put_back(name: &str) -> (PathBuf, Value) {
    let home = temp(name);
    let chosen = json!({ "other": 1, "appAutoTuck": false, "tuckScenesKept": ["fullscreen"], "gameModeApps": tuck_apps() });
    set(&home, SETTINGS, &chosen);
    let mut older = json!({ "other": 1, "gameModeApps": tuck_apps() });
    older["gameModeApps"][0].as_object_mut().expect("an app").remove("onlyWhenFilled");
    older_sets(&home, SETTINGS, &older);
    assert_eq!(start(&home), Ok(PutBack { tuck_choices: true, ..PutBack::default() }));
    assert_eq!(setting(&home, SETTINGS), chosen);
    assert_eq!(file(&home)["newerTuckChoices"]["putBack"], json!(["slides", "appsOff", "scenesKept"]));
    (home, chosen)
}

#[test]
fn a_page_that_only_filled_in_defaults_does_not_undo_when_listed_apps_tuck() {
    let (home, chosen) = tuck_put_back("tuck-filled");
    let mut stale = chosen.clone();
    let fields = stale.as_object_mut().expect("settings");
    fields.retain(|name, _| name == "other" || name == "gameModeApps");
    stale["gameModeApps"][0].as_object_mut().expect("an app").remove("onlyWhenFilled");
    let mut filled = stale.clone();
    filled["appAutoTuck"] = json!(true);
    filled["tuckScenesKept"] = json!([]);
    page_saves(&home, SETTINGS, Some(&stale), &filled, &["appAutoTuck", "tuckScenesKept"]);
    assert_eq!(setting(&home, SETTINGS), chosen);
    assert_eq!(confirm(&home), Ok(PutBack { tuck_choices: true, ..PutBack::default() }));
    assert!(file(&home)["newerTuckChoices"].get("putBack").is_none());
    assert_eq!(confirm(&home), Ok(PutBack::default()), "said once");
}

#[test]
fn tuck_choices_lost_before_a_window_had_them_come_back_at_the_next_start() {
    let (home, chosen) = tuck_put_back("tuck-lost");
    let mut lost = chosen.clone();
    lost["appAutoTuck"] = json!(true);
    lost["tuckScenesKept"] = json!([]);
    lost["gameModeApps"][0].as_object_mut().expect("an app").remove("onlyWhenFilled");
    let mut now = file(&home);
    now["keys"][SETTINGS] = json!(lost.to_string());
    save_file(&home, &now);
    assert_eq!(confirm(&home), Ok(PutBack::default()), "nothing is said");
    assert_eq!(put_back(&home), Ok(PutBack { tuck_choices: true, ..PutBack::default() }));
    assert_eq!(setting(&home, SETTINGS), chosen);
}

#[test]
fn tuck_choices_the_user_changes_back_are_not_put_back_again() {
    let (home, chosen) = tuck_put_back("tuck-changed");
    let mut now = chosen.clone();
    now["appAutoTuck"] = json!(true);
    now["tuckScenesKept"] = json!([]);
    now["gameModeApps"][0].as_object_mut().expect("an app").remove("onlyWhenFilled");
    page_saves(&home, SETTINGS, Some(&chosen), &now, &[]);
    assert_eq!(setting(&home, SETTINGS), now);
    assert_eq!(confirm(&home), Ok(PutBack::default()));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(setting(&home, SETTINGS), now);
}

#[test]
fn what_a_version_that_knows_the_choice_saved_is_not_overruled() {
    let home = temp("tuck-choices-chosen");
    set(&home, SETTINGS, &tuck_settings(tuck_apps()));
    let mut apps = tuck_apps();
    apps[0].as_object_mut().expect("an app").remove("onlyWhenFilled");
    let chosen = json!({ "gameAutoTuck": true, "appAutoTuck": true, "tuckScenesKept": [], "gameModeApps": apps });
    set(&home, SETTINGS, &chosen);
    older_sets(&home, SHOTS, &json!({ "historyDays": 7 }));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(setting(&home, SETTINGS), chosen);
}

fn older_reads(translation: &Value) -> Value {
    let builtin = |engine: &str| ["deepseek", "moonshot", "openai"].contains(&engine);
    let mut now = translation.clone();
    if !builtin(now["provider"].as_str().expect("an engine")) {
        now["provider"] = json!("deepseek");
    }
    let provider = now["provider"].clone();
    now["models"].as_object_mut().expect("models").retain(|engine, _| builtin(engine));
    now["disabledProviders"].as_array_mut().expect("engines").retain(|engine| *engine != provider && builtin(engine.as_str().expect("an engine")));
    now
}

const DECLARED: &str = r#"{ "fuyu": { "host": "host.js", "inject": { "required": ["translator.engines"] } } }"#;
const PLAIN: &str = r#"{ "fuyu": { "host": "host.js" } }"#;

fn install(home: &Path, id: &str, manifest: &str, host: &str) {
    let package = home.join("plugins-v3/packages").join(id);
    fs::create_dir_all(&package).expect("a package");
    fs::write(package.join("package.json"), manifest).expect("a manifest");
    fs::write(package.join("host.js"), host).expect("host code");
}

fn list_plugins(home: &Path, text: &str) {
    fs::create_dir_all(home.join("plugins-v3")).expect("a folder");
    fs::write(home.join("plugins-v3/plugins.yml"), text).expect("the list");
}

fn with_dictionary(name: &str) -> PathBuf {
    let home = temp(name);
    install(&home, "@fuyu/ecdict", DECLARED, "");
    list_plugins(&home, "- id: messages\n- id: \"@fuyu/ecdict\"\n  source: market\n");
    home
}

fn dictionary() -> Value {
    json!({
        "direction": "auto",
        "provider": "ecdict",
        "models": { "ecdict": "full", "openai": "gpt" },
        "disabledProviders": ["moonshot", "ollama", "deepseek"],
        "overrides": { "translate": { "provider": "ollama", "model": "" }, "ask": { "provider": "openai", "model": "" } }
    })
}

#[test]
fn an_engine_from_a_plugin_comes_back() {
    let home = with_dictionary("engine");
    set(&home, TRANSLATION, &dictionary());
    let mut older = older_reads(&dictionary());
    older["direction"] = json!("toEnglish");
    older_sets(&home, TRANSLATION, &older);
    let stamps = meta(&home).fields[TRANSLATION].clone();
    let done = put_back(&home).expect("put back");
    assert_eq!(done, PutBack { plugin_engines: ["provider", "models", "disabledProviders"].map(str::to_owned).to_vec(), ..PutBack::default() });
    let mut expected = dictionary();
    expected["direction"] = json!("toEnglish");
    assert_eq!(setting(&home, TRANSLATION), expected, "its other changes stay, and the overrides were never touched");
    let now = meta(&home).fields[TRANSLATION].clone();
    for name in done.plugin_engines {
        assert_eq!(now[&name], stamps[&name].just_after(&stamps[&name].device), "{name}");
    }
    assert_eq!(now["direction"], stamps["direction"]);
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    set(&home, TRANSLATION, &older_reads(&dictionary()));
    assert_eq!(put_back(&home), Ok(PutBack::default()), "chosen on the newer version");
    assert_eq!(setting(&home, TRANSLATION)["provider"], json!("deepseek"));
}

#[test]
fn an_engine_chosen_on_the_older_version_stays() {
    let home = with_dictionary("engine-chosen");
    set(&home, TRANSLATION, &dictionary());
    let mut older = older_reads(&dictionary());
    older["provider"] = json!("openai");
    older_sets(&home, TRANSLATION, &older);
    let done = put_back(&home).expect("put back");
    assert!(!done.translation_engine());
    let now = setting(&home, TRANSLATION);
    assert_eq!(now["provider"], json!("openai"));
    assert_eq!(now["models"], dictionary()["models"], "the model of an engine it does not know");
    assert_eq!(now["disabledProviders"], json!(["moonshot", "ollama", "deepseek"]));
}

#[test]
fn an_engine_whose_plugin_is_gone_or_off_is_not_chosen_again() {
    let market = "- id: \"@fuyu/ecdict\"\n  source: market\n";
    let off = format!("{market}  disabled: true\n");
    let others = "- id: messages\n- id: \"@fuyu/weather\"\n  source: market\n";
    let undeclared = "ctx.translatorEngines.register(spec)";
    for (name, list, package, there) in [
        ("no-list", None, None, false),
        ("off", Some(off.as_str()), Some((DECLARED, "")), false),
        ("removed", Some(others), None, false),
        ("files-gone", Some(market), None, false),
        ("no-engine", Some(market), Some((PLAIN, "")), false),
        ("declared", Some(market), Some((DECLARED, "")), true),
        ("undeclared", Some(market), Some((PLAIN, undeclared)), true),
        ("dev", Some("- id: \"@me/engine\"\n  source: dev\n  name: ../engine\n"), None, true),
        ("unreadable", Some("{ broken: [\n"), None, true),
    ] {
        let home = temp(&format!("engine-plugin-{name}"));
        install(&home, "@fuyu/weather", PLAIN, "");
        if let Some((manifest, host)) = package {
            install(&home, "@fuyu/ecdict", manifest, host);
        }
        if let Some(list) = list {
            list_plugins(&home, list);
        }
        set(&home, TRANSLATION, &dictionary());
        let older = older_reads(&dictionary());
        older_sets(&home, TRANSLATION, &older);
        let done = put_back(&home).expect("put back");
        assert_eq!(done.translation_engine(), there, "{name}");
        assert_eq!(done.is_empty(), !there, "{name}: nothing is said when nothing came back");
        assert_eq!(setting(&home, TRANSLATION), if there { dictionary() } else { older }, "{name}");
    }
}

#[test]
fn deepseek_and_the_other_built_in_engines_are_left_alone() {
    let home = temp("engine-built-in");
    let built_in = json!({ "provider": "openai", "models": { "openai": "gpt" }, "disabledProviders": ["deepseek"] });
    set(&home, TRANSLATION, &built_in);
    assert!(!file(&home).contains_key(FIELD), "nothing to keep");
    let changed = json!({ "provider": "deepseek", "models": {}, "disabledProviders": [] });
    set(&home, SHOTS, &json!({ "historyDays": 0 }));
    older_sets(&home, TRANSLATION, &changed);
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(setting(&home, TRANSLATION), changed);
}

#[test]
fn the_first_version_with_new_limits_does_not_know_plugin_engines() {
    let home = with_dictionary("engine-beta-1");
    set(&home, TRANSLATION, &dictionary());
    std::thread::sleep(std::time::Duration::from_millis(5));
    crate::system::update_backup::create(&home, "0.4.1-beta.1", "0.4.1", "{}", None, || {}).expect("a backup");
    older_sets(&home, TRANSLATION, &older_reads(&dictionary()));
    assert!(put_back_as(&home, &home.join("app-data"), "local", "0.4.1").expect("put back").translation_engine());
}

#[test]
fn a_copy_from_before_a_field_was_added_is_filled_in_at_the_start() {
    let home = temp("engine-old-copy");
    set(&home, SHOTS, &json!({ "historyDays": 0 }));
    set(&home, TRANSLATION, &dictionary());
    let mut before = file(&home);
    before[FIELD].as_object_mut().expect("a copy").remove("pluginEngines");
    save_file(&home, &before);
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(file(&home)[FIELD]["pluginEngines"]["provider"], json!("ecdict"));
    let settled = fs::read(home.join(FILE_NAME)).expect("settings");
    assert_eq!(put_back(&home), Ok(PutBack::default()));
    assert_eq!(fs::read(home.join(FILE_NAME)).expect("settings"), settled, "only once");
}

#[test]
fn a_damaged_widget_does_not_stop_the_start() {
    let home = temp("damaged-widget");
    set(&home, WIDGETS, &json!({ "widgets": [{ "id": "w1", "appearance": { "preset": "ios-solid" } }] }));
    older_sets(&home, WIDGETS, &json!({ "widgets": [{ "id": "w1", "appearance": "?" }] }));
    assert_eq!(put_back(&home), Ok(PutBack::default()));
}

fn page_saves(home: &Path, key: &str, before: Option<&Value>, after: &Value, tidied: &[&str]) {
    let tidied = tidied.iter().map(|field| (*field).to_owned()).collect();
    let change = SettingChange { key: key.into(), before: before.map(Value::to_string), after: Some(after.to_string()), tidied, ..SettingChange::default() };
    store::commit(home, &[change], false, None).expect("saved");
}

struct Case {
    name: &'static str,
    key: &'static str,
    newer: Value,
    older: Value,
    done: PutBack,
}

fn cases() -> Vec<Case> {
    let widget = |appearance: Value| json!({ "widgets": [{ "id": "w1", "appearance": appearance }] });
    let none = PutBack::default;
    vec![
        Case {
            name: "list",
            key: SETTINGS,
            newer: json!({ "themeMode": "dark", "notFullscreenApps": [{ "process": "player.exe", "name": "Player" }] }),
            older: json!({ "themeMode": "dark" }),
            done: PutBack { not_fullscreen_apps: vec!["player.exe".into()], ..none() },
        },
        Case {
            name: "titles",
            key: PUSH,
            newer: json!({ "enabled": true, "titleOnly": true }),
            older: json!({ "enabled": true }),
            done: PutBack { title_only: true, ..none() },
        },
        Case {
            name: "history",
            key: SHOTS,
            newer: json!({ "historyDays": 0, "delaySeconds": 3 }),
            older: json!({ "historyDays": 7, "delaySeconds": 3 }),
            done: PutBack { no_screenshot_history: true, ..none() },
        },
        Case {
            name: "presets",
            key: PRESETS,
            newer: presets(&EIGHT),
            older: presets(&EIGHT[..6]),
            done: PutBack { presets: vec!["p2".into(), "p1".into()], ..none() },
        },
        Case {
            name: "widgets",
            key: WIDGETS,
            newer: widget(json!({ "preset": "ios-solid", "material": "solid" })),
            older: widget(json!({ "material": "solid" })),
            done: PutBack { widgets: vec!["w1".into()], ..none() },
        },
        Case {
            name: "engine",
            key: TRANSLATION,
            newer: dictionary(),
            older: older_reads(&dictionary()),
            done: PutBack { plugin_engines: ["provider", "models", "disabledProviders"].map(str::to_owned).to_vec(), ..none() },
        },
    ]
}

fn upgraded(case: &Case, name: &str) -> PathBuf {
    let home = with_dictionary(&format!("{name}-{}", case.name));
    set(&home, case.key, &case.newer);
    older_sets(&home, case.key, &case.older);
    assert_eq!(start(&home), Ok(case.done.clone()), "{}", case.name);
    assert_eq!(setting(&home, case.key), case.newer, "{}", case.name);
    home
}

#[test]
fn the_copy_stays_until_a_window_has_the_values() {
    for case in cases() {
        let home = upgraded(&case, "stays");
        let waiting = fs::read(home.join(FILE_NAME)).expect("settings");
        assert_eq!(start(&home), Ok(case.done.clone()), "{}: closed before a window opened", case.name);
        assert_eq!(fs::read(home.join(FILE_NAME)).expect("settings"), waiting, "{}", case.name);
        page_saves(&home, "fuyu-todo-prefs", None, &json!({ "sort": "manual" }), &[]);
        assert!(file(&home)[FIELD].get("putBack").is_some(), "{}", case.name);

        assert_eq!(confirm(&home), Ok(case.done.clone()), "{}", case.name);
        assert!(file(&home)[FIELD].get("putBack").is_none(), "{}", case.name);
        assert_eq!(confirm(&home), Ok(PutBack::default()), "{}: said once", case.name);
        assert_eq!(start(&home), Ok(PutBack::default()), "{}", case.name);
        assert_eq!(setting(&home, case.key), case.newer, "{}", case.name);
    }
}

#[test]
fn values_lost_before_a_window_had_them_are_not_announced_and_come_back_at_the_next_start() {
    for case in cases() {
        let home = upgraded(&case, "lost");
        let mut stale = case.older.clone();
        match case.name {
            "list" => stale["notFullscreenApps"] = json!([]),
            "titles" => stale["titleOnly"] = json!(false),
            _ => {}
        }
        let mut now = file(&home);
        now["keys"][case.key] = json!(stale.to_string());
        save_file(&home, &now);
        assert_eq!(confirm(&home), Ok(PutBack::default()), "{}: nothing is said", case.name);
        page_saves(&home, "fuyu-todo-prefs", None, &json!({ "sort": "manual" }), &[]);
        assert_eq!(start(&home), Ok(case.done.clone()), "{}", case.name);
        assert_eq!(setting(&home, case.key), case.newer, "{}", case.name);
        assert_eq!(confirm(&home), Ok(case.done.clone()), "{}", case.name);
    }
}

#[test]
fn only_what_stayed_is_announced() {
    let home = temp("partly");
    let app = |process: &str| json!({ "process": process, "name": process });
    set(&home, SETTINGS, &json!({ "notFullscreenApps": [app("a.exe")] }));
    set(&home, PUSH, &json!({ "titleOnly": true }));
    older_sets(&home, SETTINGS, &json!({}));
    older_sets(&home, PUSH, &json!({}));
    start(&home).expect("put back");
    let mut now = file(&home);
    now["keys"][SETTINGS] = json!(json!({ "notFullscreenApps": [] }).to_string());
    save_file(&home, &now);
    assert_eq!(confirm(&home), Ok(PutBack { title_only: true, ..PutBack::default() }));
    assert_eq!(confirm(&home), Ok(PutBack::default()), "a second window says nothing more");
    let list = PutBack { not_fullscreen_apps: vec!["a.exe".into()], ..PutBack::default() };
    assert_eq!(put_back(&home), Ok(list));
}

#[test]
fn a_page_that_only_filled_in_defaults_does_not_undo_what_was_put_back() {
    let app = json!([{ "process": "player.exe", "name": "Player" }]);
    for (key, field, value, default) in [
        (SETTINGS, "notFullscreenApps", app, json!([])),
        (PUSH, "titleOnly", json!(true), json!(false)),
        (SHOTS, "historyDays", json!(0), json!(7)),
        (TRANSLATION, "provider", json!("ecdict"), json!("deepseek")),
    ] {
        let home = with_dictionary(&format!("filled-{field}"));
        set(&home, key, &json!({ "other": 1, field: value }));
        older_sets(&home, key, &if field == "provider" { json!({ "other": 1, field: "deepseek" }) } else { json!({ "other": 1 }) });
        assert!(!start(&home).expect("put back").is_empty(), "{field}");
        page_saves(&home, key, Some(&json!({ "other": 1 })), &json!({ "other": 2, field: default, "added": true }), &[field, "added"]);
        assert_eq!(setting(&home, key), json!({ "other": 2, field: value, "added": true }), "{field}: the change made meanwhile is kept");
        page_saves(&home, key, None, &json!({ "other": 1, field: default }), &["other", field]);
        assert_eq!(setting(&home, key), json!({ "other": 2, field: value, "added": true }), "{field}: a page without any settings");
        assert!(!confirm(&home).expect("confirmed").is_empty(), "{field}");
    }
}

#[test]
fn what_the_user_takes_out_after_seeing_it_is_not_put_back_again() {
    for case in cases() {
        let home = upgraded(&case, "removed");
        page_saves(&home, case.key, Some(&case.newer), &case.older, &[]);
        assert_eq!(setting(&home, case.key), case.older, "{}", case.name);
        assert_eq!(confirm(&home), Ok(PutBack::default()), "{}", case.name);
        assert_eq!(start(&home), Ok(PutBack::default()), "{}", case.name);
        assert_eq!(setting(&home, case.key), case.older, "{}", case.name);
    }
    let home = temp("removed-one");
    let app = |process: &str| json!({ "process": process, "name": process });
    let both = json!({ "notFullscreenApps": [app("a.exe"), app("b.exe")] });
    set(&home, SETTINGS, &both);
    older_sets(&home, SETTINGS, &json!({}));
    start(&home).expect("put back");
    page_saves(&home, SETTINGS, Some(&both), &json!({ "notFullscreenApps": [app("b.exe")] }), &[]);
    let left = PutBack { not_fullscreen_apps: vec!["b.exe".into()], ..PutBack::default() };
    assert_eq!(start(&home), Ok(left.clone()));
    assert_eq!(confirm(&home), Ok(left));
}

#[test]
fn an_app_added_before_the_page_saw_the_list_joins_it() {
    let app = |process: &str| json!({ "process": process, "name": process });
    let home = temp("joined");
    set(&home, SETTINGS, &json!({ "notFullscreenApps": [app("a.exe")] }));
    older_sets(&home, SETTINGS, &json!({}));
    start(&home).expect("put back");
    page_saves(&home, SETTINGS, Some(&json!({})), &json!({ "notFullscreenApps": [app("b.exe")] }), &[]);
    assert_eq!(setting(&home, SETTINGS)["notFullscreenApps"], json!([app("b.exe"), app("a.exe")]));
    assert_eq!(confirm(&home), Ok(PutBack { not_fullscreen_apps: vec!["a.exe".into()], ..PutBack::default() }));
}

#[test]
fn a_later_change_from_another_computer_is_not_undone_at_the_next_start() {
    for case in cases().into_iter().filter(|case| case.name != "list") {
        let home = upgraded(&case, "synced");
        let expected = file(&home)["keys"].as_object().expect("keys").clone();
        let mut keys = expected.clone();
        keys.insert(case.key.into(), json!(case.older.to_string()));
        store::store(&home, &expected, keys, &meta(&home)).expect("synced");
        assert_eq!(confirm(&home), Ok(PutBack::default()), "{}", case.name);
        assert_eq!(start(&home), Ok(PutBack::default()), "{}", case.name);
        assert_eq!(setting(&home, case.key), case.older, "{}", case.name);
    }
}
