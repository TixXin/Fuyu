use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Map, Value};

use super::{
    is_settings_file, keys_of,
    merge::merge,
    original,
    store::{self, SettingChange},
    write_key_unlocked, Switches, DAMAGED_FILE, FILE_NAME, ORIGINAL_DIR,
};
use crate::{
    settings::UPDATE_CHANNEL_KEY,
    sync::settings_meta::{self, SettingsMeta},
    system::update::prefs::{read_prefs_and_channel, UpdateChannel},
};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-settings-file-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn saved_by_the_old_version(home: &Path, keys: &Value) -> String {
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&json!({
            "app": "fuyu",
            "version": 1,
            "exportedAt": "2026-12-01T00:00:00.000Z",
            "keys": keys,
        }))
        .unwrap()
    );
    fs::write(home.join(FILE_NAME), &text).unwrap();
    text
}

fn change(key: &str, before: Option<&Value>, after: Option<&Value>) -> SettingChange {
    SettingChange { key: key.into(), before: before.map(Value::to_string), after: after.map(Value::to_string), ..SettingChange::default() }
}

fn commit(home: &Path, changes: &[SettingChange]) -> BTreeMap<String, String> {
    store::commit(home, changes, false, None).unwrap().saved.keys.unwrap()
}

fn on_disk(home: &Path, key: &str) -> Value {
    let keys = keys_of(&fs::read_to_string(home.join(FILE_NAME)).unwrap()).unwrap();
    serde_json::from_str(keys[key].as_str().unwrap()).unwrap()
}

fn merged(current: &Value, before: &Value, after: &Value) -> Value {
    serde_json::from_str(&merge(Some(&current.to_string()), Some(&before.to_string()), Some(&after.to_string()), &[]).unwrap()).unwrap()
}

#[test]
fn only_the_settings_backup_format_is_written() {
    assert!(is_settings_file(r#"{"app":"fuyu","version":1,"exportedAt":"x","keys":{"fuyu-locale":"en"}}"#));
    assert!(is_settings_file(r#"{"app":"fuyu","version":1,"keys":{}}"#));
    assert!(!is_settings_file(r#"{"app":"other","version":1,"keys":{}}"#));
    assert!(!is_settings_file(r#"{"app":"fuyu","version":2,"keys":{}}"#));
    assert!(!is_settings_file(r#"{"app":"fuyu","version":1,"keys":{"fuyu-x":1}}"#));
    assert!(!is_settings_file(r#"{"app":"fuyu","version":1,"keys":{"other":"x"}}"#));
    assert!(!is_settings_file("not json"));
}

#[test]
fn a_huge_file_is_refused() {
    let big = format!(r#"{{"app":"fuyu","version":1,"keys":{{"fuyu-x":"{}"}}}}"#, "a".repeat(super::MAX_BYTES));
    assert!(!is_settings_file(&big));

    let home = temp("huge");
    let before = saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en" }));
    let huge = SettingChange { key: "fuyu-page-icons".into(), before: None, after: Some("a".repeat(super::MAX_BYTES)), ..SettingChange::default() };
    assert!(store::commit(&home, &[huge], false, None).is_err());
    assert_eq!(fs::read_to_string(home.join(FILE_NAME)).unwrap(), before);
}

#[test]
fn two_windows_changing_different_settings_at_once_both_count() {
    let home = temp("two-windows");
    let start = json!({ "opacity": 90, "panelWidth": 480, "theme": "dark" });
    saved_by_the_old_version(&home, &json!({ "fuyu-settings": start.to_string() }));
    commit(&home, &[change("fuyu-settings", Some(&start), Some(&json!({ "opacity": 60, "panelWidth": 480, "theme": "dark" })))]);
    let saved = commit(&home, &[change("fuyu-settings", Some(&start), Some(&json!({ "opacity": 90, "panelWidth": 900, "theme": "dark" })))]);
    let both = json!({ "opacity": 60, "panelWidth": 900, "theme": "dark" });
    assert_eq!(on_disk(&home, "fuyu-settings"), both);
    assert_eq!(serde_json::from_str::<Value>(&saved["fuyu-settings"]).unwrap(), both);
}

#[test]
fn a_field_taken_out_goes_and_one_added_elsewhere_stays() {
    let before = json!({ "a": 1, "b": 2 });
    assert_eq!(merged(&json!({ "a": 1, "b": 2, "c": 3 }), &before, &json!({ "a": 1 })), json!({ "a": 1, "c": 3 }));
    assert_eq!(merge(Some("x"), Some("y"), None, &[]), None);
    assert_eq!(merge(None, Some("{\"a\":1}"), Some("{\"a\":2}"), &[]).as_deref(), Some("{\"a\":2}"));
    assert_eq!(merge(Some("en"), None, Some("zh-CN"), &[]).as_deref(), Some("zh-CN"));
}

#[test]
fn lists_with_ids_keep_what_each_window_added_changed_or_removed() {
    let preset = |id: &str, name: &str| json!({ "id": id, "name": name });
    let before = json!([preset("a", "A"), preset("b", "B"), preset("c", "C")]);
    let other = json!([preset("a", "A2"), preset("b", "B"), preset("c", "C"), preset("d", "D")]);
    let mine = json!([preset("c", "C3"), preset("a", "A"), preset("e", "E")]);
    assert_eq!(merged(&other, &before, &mine), json!([preset("c", "C3"), preset("a", "A2"), preset("e", "E"), preset("d", "D")]));
    let projects = |list: &Value| json!({ "todoProjects": list, "opacity": 1 });
    assert_eq!(merged(&projects(&other), &projects(&before), &projects(&before)), projects(&other));
    assert_eq!(merged(&json!(["x", "z"]), &json!(["x"]), &json!(["x", "y"])), json!(["x", "y"]));
}

#[test]
fn saving_keeps_the_format_the_old_version_reads_and_what_it_does_not_know() {
    let home = temp("format");
    saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en", "fuyu-from-a-newer-version": "x" }));
    let saved = store::commit(&home, &[SettingChange { key: "fuyu-locale".into(), before: Some("en".into()), after: Some("zh-CN".into()), ..SettingChange::default() }], false, None).unwrap().saved.keys.unwrap();
    assert_eq!(saved, BTreeMap::from([("fuyu-locale".to_owned(), "zh-CN".to_owned())]));
    let text = fs::read_to_string(home.join(FILE_NAME)).unwrap();
    let file: Map<String, Value> = serde_json::from_str(&text).unwrap();
    assert_eq!(file.keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), ["app", "exportedAt", "keys", "version"].into());
    assert_eq!((&file["app"], &file["version"]), (&json!("fuyu"), &json!(1)));
    assert_eq!(file["keys"], json!({ "fuyu-locale": "zh-CN", "fuyu-from-a-newer-version": "x" }));
    assert!(chrono::DateTime::parse_from_rfc3339(file["exportedAt"].as_str().unwrap()).is_ok());
    assert!(store::commit(&home, &[SettingChange { key: "fuyu-todos".into(), before: None, after: Some("[]".into()), ..SettingChange::default() }], false, None).is_err());
    assert_eq!(fs::read_to_string(home.join(FILE_NAME)).unwrap(), text);
}

#[test]
fn nothing_changed_writes_nothing() {
    let home = temp("unchanged");
    let settings = json!({ "opacity": 90 });
    let before = saved_by_the_old_version(&home, &json!({ "fuyu-settings": settings.to_string() }));
    let kept = store::commit(&home, &[change("fuyu-settings", Some(&settings), Some(&settings))], false, None).unwrap();
    assert!(kept.written.is_none());
    assert_eq!(fs::read_to_string(home.join(FILE_NAME)).unwrap(), before);
    assert!(!home.join(ORIGINAL_DIR).exists());
}

#[test]
fn the_first_save_keeps_the_original_text_and_later_ones_do_not_touch_it() {
    let home = temp("original");
    let original_text = saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en" }));
    let page = r#"{"fuyu-locale":"en","fuyu-settings":"{\"opacity\":60}"}"#;
    original::keep_page(&home, page).unwrap();
    for opacity in [70, 80] {
        commit(&home, &[change("fuyu-settings", None, Some(&json!({ "opacity": opacity })))]);
        original::keep_page(&home, "{}").unwrap();
    }
    let kept = home.join(ORIGINAL_DIR);
    assert_eq!(fs::read_to_string(kept.join(FILE_NAME)).unwrap(), original_text);
    assert_eq!(fs::read_to_string(kept.join("local-storage.json")).unwrap(), page);
    assert!(original::keep_page(&home, "not json").is_err());
}

#[test]
fn when_the_original_cannot_be_kept_the_old_settings_stay() {
    let home = temp("no-original");
    let before = saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en" }));
    fs::write(home.join(ORIGINAL_DIR), "in the way").unwrap();
    fs::write(home.join(format!("{ORIGINAL_DIR}.tmp")), "in the way").unwrap();
    assert!(store::commit(&home, &[change("fuyu-settings", None, Some(&json!({ "opacity": 1 })))], false, None).is_err());
    assert!(original::keep_page(&home, "{}").is_err());
    assert_eq!(fs::read_to_string(home.join(FILE_NAME)).unwrap(), before);
    assert!(!home.join(settings_meta::FILE_NAME).exists());
}

#[test]
fn a_missing_or_damaged_file_waits_for_every_setting_and_the_damaged_one_is_kept() {
    let home = temp("damaged");
    let one = [change("fuyu-settings", None, Some(&json!({ "opacity": 60 })))];
    assert!(store::commit(&home, &one, false, None).unwrap().saved.keys.is_none());
    assert!(!home.join(FILE_NAME).exists());

    fs::write(home.join(FILE_NAME), "{ broken").unwrap();
    assert!(store::commit(&home, &one, false, None).unwrap().saved.keys.is_none());
    assert_eq!(fs::read_to_string(home.join(FILE_NAME)).unwrap(), "{ broken");

    assert!(store::commit(&home, &one, true, None).unwrap().written.is_some());
    assert_eq!(on_disk(&home, "fuyu-settings"), json!({ "opacity": 60 }));
    assert_eq!(fs::read_to_string(home.join(DAMAGED_FILE)).unwrap(), "{ broken");

    let stale = [change("fuyu-settings", None, Some(&json!({ "opacity": 1 })))];
    assert!(store::commit(&home, &stale, true, None).unwrap().saved.keys.is_none());
    assert_eq!(on_disk(&home, "fuyu-settings"), json!({ "opacity": 60 }));
}

#[test]
fn a_save_stamps_only_the_changed_setting_for_the_next_sync() {
    let home = temp("stamps");
    saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en", "fuyu-agent-session-filters": "[]" }));
    commit(&home, &[SettingChange { key: "fuyu-locale".into(), before: Some("en".into()), after: Some("zh-CN".into()), ..SettingChange::default() }]);
    let meta = settings_meta::load(&home.join(settings_meta::FILE_NAME)).unwrap();
    assert!(meta.keys["fuyu-locale"].ms > 0);
    assert_eq!(meta.keys["fuyu-agent-session-filters"].ms, 0);
}

#[test]
fn settings_from_another_computer_are_stored_without_a_window_and_survive_a_stale_one() {
    let home = temp("synced");
    let start = json!({ "opacity": 90, "panelWidth": 480 });
    saved_by_the_old_version(&home, &json!({ "fuyu-settings": start.to_string(), "fuyu-locale": "en" }));
    let expected = store::current_keys(&home).unwrap().unwrap();
    let mut synced = expected.clone();
    synced.insert("fuyu-settings".into(), json!(json!({ "opacity": 50, "panelWidth": 480 }).to_string()));
    store::store(&home, &expected, synced.clone(), &SettingsMeta::default()).unwrap();
    assert!(home.join(ORIGINAL_DIR).join(FILE_NAME).exists());
    assert!(store::store(&home, &expected, synced, &SettingsMeta::default()).is_err());

    commit(&home, &[change("fuyu-settings", Some(&start), Some(&json!({ "opacity": 90, "panelWidth": 700 })))]);
    assert_eq!(on_disk(&home, "fuyu-settings"), json!({ "opacity": 50, "panelWidth": 700 }));
}

#[test]
fn the_file_carries_the_real_state_of_the_built_in_switches() {
    let switches = Switches {
        plugins: [("todos", false), ("music", true), ("screenshot", false), ("voice-input", true)].map(|(id, on)| (id.to_owned(), on)).into(),
        messages: [("qq", false), ("wechat", true), ("mail", false)].map(|(id, on)| (id.to_owned(), on)).into(),
    };
    let home = temp("switches");
    saved_by_the_old_version(&home, &json!({ "fuyu-settings": json!({ "opacity": 90, "todoEnabled": true }).to_string() }));
    assert!(store::commit(&home, &[], false, Some(&switches)).unwrap().written.is_some());
    assert_eq!(on_disk(&home, "fuyu-settings"), json!({ "opacity": 90, "todoEnabled": false, "musicEnabled": true, "screenshotEnabled": false, "mailEnabled": false }));
    assert_eq!(on_disk(&home, "fuyu-qq-notifications-enabled"), json!(false));
    assert_eq!(on_disk(&home, "fuyu-wechat-reminders-enabled"), json!(true));
    assert_eq!(on_disk(&home, "fuyu-voice-input"), json!({ "enabled": true, "shortcut": "Ctrl+Shift+Space" }));
    assert!(store::commit(&home, &[], false, Some(&switches)).unwrap().written.is_none());

    let keys = store::current_keys(&home).unwrap().unwrap();
    assert_eq!(Switches::read_from(&keys), switches);
    let mut turned_on = keys.clone();
    turned_on.insert("fuyu-settings".into(), json!(json!({ "todoEnabled": true, "musicEnabled": true }).to_string()));
    let changed = Switches::read_from(&turned_on).changed_since(&Switches::read_from(&keys));
    assert_eq!(changed, Switches { plugins: [("todos".to_owned(), true)].into(), messages: BTreeMap::new() });
}

#[test]
fn a_fresh_install_does_not_store_default_switches() {
    let defaults = Switches { plugins: [("todos".to_owned(), true), ("screenshot".to_owned(), false)].into(), messages: [("qq".to_owned(), true)].into() };
    let home = temp("fresh");
    store::commit(&home, &[], true, Some(&defaults)).unwrap();
    assert_eq!(store::current_keys(&home).unwrap(), Some(Map::new()));
}

#[test]
fn host_mirror_key_helpers_enforce_whitelist_and_round_trip_values() {
    assert!(super::require_mirror_key("fuyu-market-plugins").is_ok());
    assert!(super::require_mirror_key("fuyu-plugin-storage").is_ok());
    assert!(super::require_mirror_key("fuyu-actions").is_ok());
    assert!(super::require_mirror_key("fuyu-settings").is_err());

    let home = temp("host-mirror-key");
    saved_by_the_old_version(&home, &json!({}));
    assert_eq!(super::read_key_in(&home, "fuyu-market-plugins").unwrap(), None);
    let payload = r#"[{"id":"@fuyu/weather","source":"market","enabled":true}]"#.to_string();
    let saved = write_key_unlocked(&home, "fuyu-market-plugins", None, Some(payload.clone()), None)
        .unwrap()
        .committed;
    assert_eq!(saved.as_deref(), Some(payload.as_str()));
    assert_eq!(super::read_key_in(&home, "fuyu-market-plugins").unwrap().as_deref(), Some(payload.as_str()));
}

#[test]
fn the_host_mirrors_hear_an_error_not_an_empty_list_while_the_file_is_missing_or_damaged() {
    let home = temp("host-mirror-unreadable");
    let payload = r#"[{"id":"local/a","doc":{"id":"local/a"}}]"#.to_string();
    assert!(super::read_key_in(&home, "fuyu-actions").is_err());
    assert!(write_key_unlocked(&home, "fuyu-actions", None, Some(payload.clone()), None).is_err());
    fs::write(home.join(FILE_NAME), "{ broken").unwrap();
    assert!(super::read_key_in(&home, "fuyu-actions").is_err());
    assert!(write_key_unlocked(&home, "fuyu-actions", None, Some(payload), None).is_err());
    assert_eq!(fs::read_to_string(home.join(FILE_NAME)).unwrap(), "{ broken");
}

#[test]
fn a_synced_change_that_could_not_be_written_is_not_stamped_as_stored() {
    let home = temp("sync-write-fails");
    saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en" }));
    let expected = store::current_keys(&home).unwrap().unwrap();
    let mut synced = expected.clone();
    synced.insert("fuyu-locale".into(), json!("zh-CN"));
    fs::create_dir_all(home.join(format!("{FILE_NAME}.tmp")).join("in-the-way")).unwrap();
    assert!(store::store(&home, &expected, synced, &SettingsMeta::default()).is_err());
    assert_eq!(store::current_keys(&home).unwrap().unwrap(), expected);
    assert!(!home.join(settings_meta::FILE_NAME).exists());
}

#[test]
fn the_channel_picked_on_this_computer_replaces_the_one_an_old_version_left_for_the_background_check() {
    let home = temp("update-channel");
    saved_by_the_old_version(&home, &json!({ "fuyu-locale": "en", "fuyu-update-channel": "beta" }));
    let channel = || {
        let settings = crate::settings::Settings::parse(&fs::read_to_string(home.join(FILE_NAME)).unwrap());
        read_prefs_and_channel(&settings, "0.4.1", 0).1
    };
    assert_eq!(channel(), UpdateChannel::Beta);

    write_key_unlocked(&home, UPDATE_CHANNEL_KEY, None, Some("stable".into()), None).unwrap();
    assert_eq!(channel(), UpdateChannel::Stable);

    let page_sees = commit(&home, &[change("fuyu-locale", Some(&json!("en")), Some(&json!("zh-CN")))]);
    assert_eq!(channel(), UpdateChannel::Stable);
    assert!(!page_sees.contains_key(UPDATE_CHANNEL_KEY));

    write_key_unlocked(&home, UPDATE_CHANNEL_KEY, Some("stable".into()), None, None).unwrap();
    assert!(!store::current_keys(&home).unwrap().unwrap().contains_key(UPDATE_CHANNEL_KEY));
}

#[test]
fn a_field_the_page_only_tidied_is_written_when_nobody_else_changed_it() {
    let tidied = |current: Option<&Value>, before: Option<&Value>, after: &Value| -> Value {
        let text = |value: Option<&Value>| value.map(Value::to_string);
        let saved = merge(text(current).as_deref(), text(before).as_deref(), Some(&after.to_string()), &["list".into(), "size".into()]);
        serde_json::from_str(&saved.unwrap()).unwrap()
    };
    let before = json!({ "size": 900 });
    let after = json!({ "size": 300, "list": [], "theme": "dark" });
    assert_eq!(tidied(Some(&before), Some(&before), &after), after);
    assert_eq!(tidied(Some(&json!({ "size": 900, "new": 1 })), Some(&before), &after), json!({ "size": 300, "list": [], "theme": "dark", "new": 1 }));
    assert_eq!(tidied(Some(&json!({ "size": 200, "list": ["x"] })), Some(&before), &after), json!({ "size": 200, "list": ["x"], "theme": "dark" }));
    assert_eq!(tidied(None, None, &after), after);
}

#[test]
fn lists_of_programs_are_merged_by_program() {
    let app = |process: &str, action: &str| json!({ "process": process, "action": action });
    let before = json!({ "apps": [app("a.exe", "hide"), app("b.exe", "hide")] });
    let other = json!({ "apps": [app("a.exe", "quiet"), app("b.exe", "hide"), app("c.exe", "hide")] });
    let mine = json!({ "apps": [app("a.exe", "hide")] });
    assert_eq!(merged(&other, &before, &mine), json!({ "apps": [app("a.exe", "quiet"), app("c.exe", "hide")] }));
}
