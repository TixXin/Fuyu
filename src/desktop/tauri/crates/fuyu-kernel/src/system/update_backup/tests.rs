use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{
    rollback,
    store::{self, Request, BACKUP_DIR, KEEP, PENDING},
    RestoreFailure,
};

fn temp_home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-update-backup-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn request<'a>(stamp: &'a str, at: i64, snapshot: &'a str) -> Request<'a> {
    Request { from_version: "0.3.9", to_version: "0.4.0", snapshot, now_millis: at, stamp, keep_id: None }
}

fn seed(home: &Path) {
    fs::write(home.join("settings.json"), "{\"a\":1}").unwrap();
    fs::write(home.join("todos.json"), "[1,2]").unwrap();
    fs::write(home.join("local-api.json"), "{\"token\":\"secret\"}").unwrap();
    fs::write(home.join("agent-approval.json"), "{\"token\":\"secret\"}").unwrap();
    fs::create_dir_all(home.join("plugins-data/demo")).unwrap();
    fs::write(home.join("plugins-data/demo/state.json"), "x").unwrap();
    fs::create_dir_all(home.join("screenshots")).unwrap();
    fs::write(home.join("screenshots/1.png"), "png").unwrap();
}

#[test]
fn backs_up_data_files_but_not_tokens_or_caches() {
    let home = temp_home("create");
    seed(&home);
    let snapshot = r#"{"fuyu-settings":"{}","fuyu-settings-focus":"x","other":"y"}"#;
    store::create(&home, &request("20261115-100000", 1, snapshot)).unwrap();
    let id = "pre-update-0.3.9-20261115-100000";
    let dir = home.join(BACKUP_DIR).join(id);
    assert!(dir.join("files/settings.json").is_file());
    assert!(dir.join("files/todos.json").is_file());
    assert!(dir.join("files/plugins-data/demo/state.json").is_file());
    assert!(!dir.join("files/local-api.json").exists());
    assert!(!dir.join("files/agent-approval.json").exists());
    assert!(!dir.join("files/screenshots").exists());
    let keys = fs::read_to_string(dir.join("local-storage.json")).unwrap();
    assert!(keys.contains("fuyu-settings"));
    assert!(!keys.contains("fuyu-settings-focus"));
    assert!(!keys.contains("other"));
    let list = store::list(&home);
    let json = serde_json::to_value(&list).unwrap();
    assert_eq!(json["backups"][0]["id"], id);
    assert_eq!(json["backups"][0]["fromVersion"], "0.3.9");
    assert_eq!(json["backups"][0]["files"], 3);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn keeps_only_the_newest_three() {
    let home = temp_home("prune");
    seed(&home);
    for n in 0..5 {
        store::create(&home, &request(&format!("2026111{n}-000000"), n, "{}")).unwrap();
    }
    let list = serde_json::to_value(store::list(&home)).unwrap();
    let ids: Vec<&str> = list["backups"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), KEEP);
    assert_eq!(ids[0], "pre-update-0.3.9-20261114-000000");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn rejects_snapshots_that_are_not_string_maps() {
    let home = temp_home("bad");
    let error = store::create(&home, &request("1", 1, r#"{"fuyu-settings":1}"#)).unwrap_err();
    assert_eq!(error.code(), "updateBackup.badSnapshot");
    assert_eq!(store::create(&home, &request("1", 1, "[]")).unwrap_err().code(), "updateBackup.badSnapshot");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn restore_puts_files_back_on_the_next_start() {
    let home = temp_home("restore");
    seed(&home);
    store::create(&home, &request("20261115-100000", 1, r#"{"fuyu-locale":"\"en\""}"#)).unwrap();
    let id = "pre-update-0.3.9-20261115-100000";
    fs::write(home.join("todos.json"), "broken").unwrap();
    fs::remove_file(home.join("plugins-data/demo/state.json")).unwrap();
    let keys = rollback::prepare_restore(&home, id, "0.4.1", None).unwrap();
    assert_eq!(keys.get("fuyu-locale").map(String::as_str), Some("\"en\""));
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "broken");
    assert_eq!(serde_json::to_value(store::list(&home)).unwrap()["pendingRestore"], id);
    assert_eq!(store::apply_pending(&home).unwrap().as_deref(), Some(id));
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "[1,2]");
    assert_eq!(fs::read_to_string(home.join("plugins-data/demo/state.json")).unwrap(), "x");
    assert!(!home.join(BACKUP_DIR).join(PENDING).exists());
    assert_eq!(store::apply_pending(&home).unwrap(), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_cancelled_restore_leaves_the_files_alone_on_the_next_start() {
    let home = temp_home("cancel");
    seed(&home);
    store::cancel_restore(&home).unwrap();
    store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
    fs::write(home.join("todos.json"), "[3]").unwrap();
    rollback::prepare_restore(&home, "pre-update-0.3.9-20261115-100000", "0.4.1", None).unwrap();
    store::cancel_restore(&home).unwrap();
    assert!(serde_json::to_value(store::list(&home)).unwrap()["pendingRestore"].is_null());
    assert_eq!(store::apply_pending(&home).unwrap(), None);
    assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), "[3]");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn cancel_restore_reports_when_the_pending_marker_cannot_be_removed() {
    let home = temp_home("cancel-stuck");
    fs::create_dir_all(home.join(BACKUP_DIR).join(PENDING)).unwrap();
    fs::write(home.join(BACKUP_DIR).join(PENDING).join("inside"), "held").unwrap();
    let error = store::cancel_restore(&home).unwrap_err();
    assert_eq!(error.code(), "updateBackup.cancelFailed");
    let _ = fs::remove_dir_all(&home);
}

#[cfg(windows)]
#[test]
fn cancel_restore_waits_out_a_brief_lock_on_the_pending_marker() {
    use std::os::windows::fs::OpenOptionsExt;

    let home = temp_home("cancel-held");
    seed(&home);
    store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
    rollback::prepare_restore(&home, "pre-update-0.3.9-20261115-100000", "0.4.1", None).unwrap();
    let marker = home.join(BACKUP_DIR).join(PENDING);
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&marker).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        drop(held);
    });
    store::cancel_restore(&home).unwrap();
    release.join().unwrap();
    assert!(!marker.exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn damaged_or_unknown_backups_are_refused() {
    let home = temp_home("damaged");
    seed(&home);
    store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
    let id = "pre-update-0.3.9-20261115-100000";
    fs::write(home.join(BACKUP_DIR).join(id).join("files/todos.json"), "tampered").unwrap();
    assert_eq!(rollback::prepare_restore(&home, id, "0.4.1", None).unwrap_err().code(), "updateBackup.corrupt");
    assert_eq!(rollback::prepare_restore(&home, "../escape", "0.4.1", None).unwrap_err().code(), "updateBackup.notFound");
    assert_eq!(rollback::prepare_restore(&home, "pre-update-missing", "0.4.1", None).unwrap_err().code(), "updateBackup.notFound");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn broken_plugin_files_newer_than_the_backup_are_reported() {
    let home = temp_home("broken");
    seed(&home);
    store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
    fs::write(home.join("plugins.broken-1.json"), "x").unwrap();
    let list = serde_json::to_value(store::list(&home)).unwrap();
    assert_eq!(list["brokenFiles"][0], "plugins.broken-1.json");
    let _ = fs::remove_dir_all(&home);
}

fn restore_latest(home: &Path) {
    let id = "pre-update-0.3.9-20261115-100000";
    rollback::prepare_restore(home, id, "0.4.1", None).unwrap();
    assert_eq!(store::apply_pending(home).unwrap().as_deref(), Some(id));
}

#[test]
fn restoring_the_clipboard_database_drops_the_newer_write_ahead_log() {
    let home = temp_home("clipboard-db");
    fs::write(home.join("clipboard-history.db"), "db at backup time").unwrap();
    store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
    fs::write(home.join("clipboard-history.db"), "db later").unwrap();
    fs::write(home.join("clipboard-history.db-wal"), "later pages").unwrap();
    fs::write(home.join("clipboard-history.db-shm"), "index").unwrap();
    restore_latest(&home);
    assert_eq!(fs::read_to_string(home.join("clipboard-history.db")).unwrap(), "db at backup time");
    assert!(!home.join("clipboard-history.db-wal").exists());
    assert!(!home.join("clipboard-history.db-shm").exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn restoring_a_json_only_backup_sets_the_newer_database_aside() {
    let home = temp_home("clipboard-json");
    fs::write(home.join("clipboard-history.json"), "{\"old\":true}").unwrap();
    store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
    fs::write(home.join("clipboard-history.db"), "db").unwrap();
    fs::write(home.join("clipboard-history.db-wal"), "wal").unwrap();
    restore_latest(&home);
    assert_eq!(fs::read_to_string(home.join("clipboard-history.json")).unwrap(), "{\"old\":true}");
    assert!(!home.join("clipboard-history.db").exists());
    assert!(!home.join("clipboard-history.db-wal").exists());
    let aside: Vec<String> = fs::read_dir(&home).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).filter(|name| name.contains(".before-restore-")).collect();
    assert_eq!(aside.len(), 2, "{aside:?}");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_backup_before_a_background_install_or_sync_settles_the_clipboard_first_and_keeps_the_saved_keys() {
    let home = temp_home("from-settings");
    seed(&home);
    fs::write(home.join("settings.json"), r#"{"keys":{"fuyu-locale":"\"en\""}}"#).unwrap();
    let settle = || fs::write(home.join("clipboard-history.db"), "settled").unwrap();

    super::create_from_settings_file(&home, "0.3.9", "0.4.0", settle).unwrap();

    let root = home.join(BACKUP_DIR);
    let id = store::list(&home);
    let id = serde_json::to_value(&id).unwrap()["backups"][0]["id"].as_str().unwrap().to_owned();
    let stamp = id.strip_prefix("pre-update-0.3.9-").unwrap();
    assert!(stamp.len() == 15 && stamp.as_bytes()[8] == b'-');
    assert_eq!(fs::read_to_string(root.join(&id).join("files/clipboard-history.db")).unwrap(), "settled");
    assert!(fs::read_to_string(root.join(&id).join("local-storage.json")).unwrap().contains("fuyu-locale"));

    fs::write(home.join("settings.json"), "broken").unwrap();
    super::create_before_sync(&home, "0.4.0", || ()).unwrap();
    let listed = serde_json::to_value(store::list(&home)).unwrap();
    assert!(listed["backups"].as_array().unwrap().iter().any(|backup| backup["toVersion"] == "sync" && backup["fromVersion"] == "0.4.0"));
    let _ = fs::remove_dir_all(&home);
}

fn only_backup(home: &Path) -> serde_json::Value {
    let id = serde_json::to_value(store::list(home)).unwrap()["backups"][0]["id"].as_str().unwrap().to_owned();
    let dir = home.join(BACKUP_DIR).join(&id);
    let read = |name: &str| serde_json::from_str::<serde_json::Value>(&fs::read_to_string(dir.join(name)).unwrap()).unwrap();
    serde_json::json!({ "id": id, "manifest": read("manifest.json"), "page": read("local-storage.json") })
}

#[test]
fn a_backup_made_while_the_settings_file_is_damaged_or_holds_nothing_leaves_the_settings_out() {
    for content in ["damaged", r#"{"app":"fuyu","version":1,"keys":{}}"#] {
        let home = temp_home("damaged-settings");
        seed(&home);
        fs::write(home.join("settings.json"), content).unwrap();
        fs::write(home.join("settings-sync-meta.json"), "times").unwrap();
        super::create_from_settings_file(&home, "0.4.0", "0.4.1", || ()).unwrap();
        let backup = only_backup(&home);
        let manifest = &backup["manifest"];
        assert!(manifest["files"].as_array().unwrap().iter().all(|file| file["path"] != "settings.json"));
        assert!(manifest["skipped"].as_array().unwrap().iter().any(|name| name == "settings.json"));
        assert!(manifest.get("settingsTimes").is_none());

        let kept = fs::read_to_string(home.join("todos.json")).unwrap();
        for (name, content) in [("settings.json", "made again since"), ("settings-sync-meta.json", "times since"), ("todos.json", "changed since")] {
            fs::write(home.join(name), content).unwrap();
        }
        rollback::prepare_restore(&home, backup["id"].as_str().unwrap(), "0.4.1", None).unwrap();
        assert!(store::apply_pending(&home).unwrap().is_some());
        assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "made again since");
        assert_eq!(fs::read_to_string(home.join("settings-sync-meta.json")).unwrap(), "times since");
        assert_eq!(fs::read_to_string(home.join("todos.json")).unwrap(), kept);
        let _ = fs::remove_dir_all(&home);
    }
}

#[test]
fn a_settings_file_that_starts_with_a_mark_is_not_taken_for_a_damaged_one() {
    let home = temp_home("marked-settings");
    let settings = r#"{"app":"fuyu","version":1,"exportedAt":"2026-12-01T00:00:00.000Z","keys":{"fuyu-locale":"\"en\""}}"#;
    fs::write(home.join("settings.json"), format!("\u{feff}{settings}")).unwrap();
    super::create_from_settings_file(&home, "0.4.0", "0.4.1", || ()).unwrap();
    let backup = only_backup(&home);
    assert_eq!(backup["page"]["fuyu-locale"], "\"en\"");
    assert_eq!(backup["manifest"]["files"][0]["path"], "settings.json");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn no_backup_is_made_while_the_settings_file_cannot_be_read() {
    let home = temp_home("unreadable-settings");
    seed(&home);
    let _ = fs::remove_file(home.join("settings.json"));
    fs::create_dir_all(home.join("settings.json")).unwrap();
    assert_eq!(super::create_from_settings_file(&home, "0.4.0", "0.4.1", || ()).unwrap_err().code(), "updateBackup.failed");
    assert!(super::create_before_sync(&home, "0.4.0", || ()).is_err());
    assert!(serde_json::to_value(store::list(&home)).unwrap()["backups"].as_array().unwrap().is_empty());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_times_of_the_settings_go_back_together_with_the_settings() {
    let home = temp_home("settings-times");
    let times = home.join("settings-sync-meta.json");
    seed(&home);
    let id = "pre-update-0.3.9-20261115-100000";
    for (stamp, id, with_times) in [("20261115-100000", id, true), ("20261116-100000", "pre-update-0.3.9-20261116-100000", false)] {
        fs::write(home.join("settings.json"), "{\"a\":1}").unwrap();
        if with_times {
            fs::write(&times, "old times").unwrap();
        } else {
            fs::remove_file(&times).unwrap();
        }
        store::create(&home, &request(stamp, 1, "{}")).unwrap();
        fs::write(home.join("settings.json"), "{\"a\":2}").unwrap();
        fs::write(&times, "new times").unwrap();
        rollback::prepare_restore(&home, id, "0.4.1", None).unwrap();
        assert_eq!(store::apply_pending(&home).unwrap().as_deref(), Some(id));
        assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "{\"a\":1}");
        assert_eq!(fs::read_to_string(&times).ok().as_deref(), with_times.then_some("old times"));
        fs::write(&times, "new times").unwrap();
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_settings_and_their_times_change_together_or_not_at_all_when_a_file_is_in_the_way() {
    for (blocked, times_after) in [("todos.json", "old times"), ("settings.json", "new times")] {
        let home = temp_home(&format!("settings-times-{blocked}"));
        let times = home.join("settings-sync-meta.json");
        seed(&home);
        fs::write(&times, "old times").unwrap();
        store::create(&home, &request("20261115-100000", 1, "{}")).unwrap();
        fs::write(home.join("settings.json"), "{\"a\":2}").unwrap();
        fs::write(&times, "new times").unwrap();
        fs::remove_file(home.join(blocked)).unwrap();
        fs::create_dir_all(home.join(blocked).join("in-the-way")).unwrap();
        rollback::prepare_restore(&home, "pre-update-0.3.9-20261115-100000", "0.4.1", None).unwrap();
        assert_eq!(store::apply_pending(&home).unwrap_err(), RestoreFailure::Incomplete(vec![blocked.to_owned()]));
        assert_eq!(fs::read_to_string(&times).unwrap(), times_after, "{blocked}");
        if blocked != "settings.json" {
            assert_eq!(fs::read_to_string(home.join("settings.json")).unwrap(), "{\"a\":1}");
        }
        let _ = fs::remove_dir_all(&home);
    }
}
