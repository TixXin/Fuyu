use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::backup::{self, Limits, Request};
use crate::package::{self, Package};
use crate::rollback::{self, Plan};
use crate::settings::{self, State};
use crate::source::{self, From, Old, Stores, Trouble};
use crate::weblocal::storage::{MAC_ORIGIN, WINDOWS_ORIGIN};

const NOW: &str = "2026-12-23T08:00:00Z";

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub(crate) fn sqlite_store(file: &Path, origin: &str, pairs: &[(&str, &str)]) {
    let connection = rusqlite::Connection::open(file).unwrap();
    connection
        .execute_batch(
            "create table meta(key text, value);\
             insert into meta values('version', 1);\
             create table maps(row_id integer primary key, storage_key blob);\
             create table map_entries(map_id integer, key blob, value blob, value_compression_type integer);",
        )
        .unwrap();
    let origin = format!("{origin}/").into_bytes();
    connection.execute("insert into maps(row_id, storage_key) values(1, ?1)", [origin]).unwrap();
    let text = |text: &str| [&[1u8][..], text.as_bytes()].concat();
    for (key, value) in pairs {
        connection
            .execute("insert into map_entries values(1, ?1, ?2, 0)", [text(key), text(value)])
            .unwrap();
    }
}

fn found(old: Result<Old, Trouble>) -> (BTreeMap<String, String>, From) {
    match old {
        Ok(Old::Found { keys, from }) => (keys, from),
        other => panic!("expected settings, got {other:?}"),
    }
}

fn snapshot_of(home: &Path, pairs: &[(&str, &str)], now_ms: u64) -> String {
    let keys = map(pairs);
    let request = Request {
        from_version: "0.4.2",
        to_version: "0.5.0",
        now_ms,
        local_storage: &keys,
        replaced: &[],
        limits: Limits::default(),
    };
    backup::create(home, &request).unwrap()
}

fn later() -> u64 {
    4_000_000_000_000
}

#[test]
fn settings_fill_only_what_is_missing_and_keep_unknown_fields() {
    let home = tempfile::tempdir().unwrap();
    write(
        &home.path().join("settings.json"),
        "\u{feff}{\"app\":\"fuyu\",\"version\":1,\"keys\":{\"fuyu-locale\":\"en\"},\"newerValues\":{\"a\":1}}",
    );
    let page = map(&[("fuyu-locale", "zh-CN"), ("fuyu-settings", "{}"), ("fuyu-todos", "[]"), ("other", "x")]);
    assert_eq!(settings::adopt(home.path(), &page, NOW).unwrap(), ["fuyu-settings"]);
    let State::Loaded(document) = settings::read(home.path()).unwrap() else { panic!("not loaded") };
    assert_eq!(document.keys(), map(&[("fuyu-locale", "en"), ("fuyu-settings", "{}")]));
    let text = fs::read_to_string(home.path().join("settings.json")).unwrap();
    assert!(text.contains("newerValues"));
}

#[test]
fn damaged_settings_are_kept_aside_and_rebuilt() {
    let home = tempfile::tempdir().unwrap();
    for bad in ["{", "{\"app\":\"fuyu\",\"version\":2,\"keys\":{}}", "{\"app\":\"fuyu\",\"version\":1,\"keys\":{\"fuyu-settings\":1}}"] {
        write(&home.path().join("settings.json"), bad);
        assert!(matches!(settings::read(home.path()).unwrap(), State::Damaged(_)), "{bad}");
        settings::adopt(home.path(), &map(&[("fuyu-locale", "en")]), NOW).unwrap();
        assert_eq!(fs::read_to_string(home.path().join("settings.json.damaged")).unwrap(), bad);
        assert!(matches!(settings::read(home.path()).unwrap(), State::Loaded(_)));
    }
}

#[test]
fn a_profile_that_never_ran_is_told_apart_from_a_wrong_place() {
    let home = tempfile::tempdir().unwrap();
    let nothing = Stores::default();
    assert!(matches!(source::read_old(home.path(), &nothing, WINDOWS_ORIGIN, "0.5.0"), Ok(Old::NeverRan)));
    settings::adopt(home.path(), &map(&[("fuyu-locale", "en")]), NOW).unwrap();
    let wrong = source::read_old(home.path(), &nothing, WINDOWS_ORIGIN, "0.5.0");
    assert!(matches!(wrong, Err(Trouble::EmptyButSynced)));
}

#[test]
fn two_stores_are_not_guessed_between() {
    let home = tempfile::tempdir().unwrap();
    let stores = Stores { leveldb: Some(home.path().join("leveldb")), sqlite: Some(home.path().join("sqlite")) };
    let guessed = source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0");
    assert!(matches!(guessed, Err(Trouble::TwoStores)));
    snapshot_of(home.path(), &[("fuyu-locale", "en")], later());
    let (keys, from) = found(source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0"));
    assert_eq!((keys, from), (map(&[("fuyu-locale", "en")]), From::SettingsAlone));
}

#[test]
fn the_install_snapshot_wins_only_while_it_is_the_newest_state() {
    let home = tempfile::tempdir().unwrap();
    let store = home.path().join("LocalStorage");
    sqlite_store(&store, WINDOWS_ORIGIN, &[("fuyu-locale", "zh-CN"), ("fuyu-position-reset", "1")]);
    let stores = Stores { leveldb: None, sqlite: Some(store) };
    let read = |home: &Path| found(source::read_old(home, &stores, WINDOWS_ORIGIN, "0.5.0"));
    assert_eq!(read(home.path()), (map(&[("fuyu-locale", "zh-CN")]), From::Store));
    snapshot_of(home.path(), &[("fuyu-locale", "en")], 1_000);
    assert_eq!(read(home.path()).1, From::Store);
    snapshot_of(home.path(), &[("fuyu-locale", "en")], later());
    assert_eq!(read(home.path()), (map(&[("fuyu-locale", "en")]), From::InstallSnapshot));
}

#[test]
fn a_broken_store_falls_back_to_the_snapshot_or_says_so() {
    let home = tempfile::tempdir().unwrap();
    let store = home.path().join("LocalStorage");
    write(&store, "not a database");
    let stores = Stores { leveldb: None, sqlite: Some(store) };
    let broken = source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0");
    assert!(matches!(broken, Err(Trouble::Unreadable(_))));
    snapshot_of(home.path(), &[("fuyu-locale", "en")], later());
    assert_eq!(found(source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0")).1, From::SettingsAlone);
}

#[test]
fn a_backup_holds_what_the_old_version_restores() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    write(&root.join("todos.json"), "{\"version\":2}");
    write(&root.join("fonts").join("a.ttf"), "font");
    write(&root.join("plugins").join("node_modules").join("skip.js"), "x");
    write(&root.join("clipboard-history.db"), &"x".repeat(100));
    write(&root.join("settings-sync-meta.json"), "{}");
    let keys = map(&[("fuyu-locale", "en"), ("fuyu-position-reset", "1"), ("other", "x")]);
    let request = Request {
        from_version: "0.4.2",
        to_version: "0.5.0",
        now_ms: 5,
        local_storage: &keys,
        replaced: &[],
        limits: Limits { file: 50, total: 1000, snapshot: 1000 },
    };
    let id = backup::create(root, &request).unwrap();
    assert_eq!(id, "pre-update-0.4.2-5");
    let folder = root.join("backups").join(&id);
    let manifest = backup::manifest(&folder).unwrap();
    let listed: Vec<&str> = manifest.files.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(listed, ["fonts/a.ttf", "todos.json"]);
    assert_eq!(manifest.skipped, ["clipboard-history.db"]);
    assert_eq!(manifest.settings_times.unwrap().path, "settings-sync-meta.json");
    assert_eq!(fs::read_to_string(folder.join("files").join("fonts").join("a.ttf")).unwrap(), "font");
    let snapshot: BTreeMap<String, String> =
        serde_json::from_slice(&fs::read(folder.join("local-storage.json")).unwrap()).unwrap();
    assert_eq!(snapshot, map(&[("fuyu-locale", "en")]));
}

#[test]
fn only_the_newest_own_backup_and_the_awaited_one_stay() {
    let home = tempfile::tempdir().unwrap();
    let first = snapshot_of(home.path(), &[], 1);
    backup::ask_restore(home.path(), &first).unwrap();
    for now in 2..=6 {
        snapshot_of(home.path(), &[], now);
    }
    assert_eq!(backups_in(home.path()), ["pre-update-0.4.2-1", "pre-update-0.4.2-6"]);
    assert!(backup::ask_restore(home.path(), "pre-update-0.4.2-2").is_err());
    assert!(backup::ask_restore(home.path(), "../outside").is_err());
}

#[test]
fn going_back_keeps_new_edits_and_skips_the_new_version() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    settings::adopt(root, &map(&[("fuyu-locale", "en")]), NOW).unwrap();
    write(&root.join("todos.json"), "{\"version\":2,\"todos\":[1]}");
    let live = fs::read(root.join("settings.json")).unwrap();
    let upgrade_day = map(&[("fuyu-locale", "zh-CN"), ("fuyu-music-sources", "[]")]);
    let plan = Plan { old_version: "0.4.2", new_version: "0.5.0", now_ms: 9, exported_at: NOW, upgrade_day: &upgrade_day };
    let id = rollback::prepare(root, &plan).unwrap();
    let folder = root.join("backups");
    assert!(!folder.join("restore-progress.json").exists());
    let pending: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("restore-pending.json")).unwrap()).unwrap();
    assert_eq!(pending, serde_json::json!({ "id": id }));
    let page: BTreeMap<String, String> =
        serde_json::from_slice(&fs::read(folder.join(&id).join("local-storage.json")).unwrap()).unwrap();
    assert!(page.is_empty());
    let bytes = fs::read(folder.join(&id).join("files").join("settings.json")).unwrap();
    let keys = settings::Document::parse(&bytes).unwrap().keys();
    assert_eq!(keys["fuyu-locale"], "en");
    let preferences: serde_json::Value = serde_json::from_str(&keys["fuyu-update-preferences"]).unwrap();
    assert_eq!(preferences, serde_json::json!({ "autoUpdate": "off", "skippedVersion": "0.5.0" }));
    assert!(!folder.join(&id).join("files/todos.json").exists());
    assert_eq!(fs::read(root.join("settings.json")).unwrap(), live);
}

#[test]
fn going_back_switches_automatic_updates_off_and_keeps_the_other_choices() {
    let home = tempfile::tempdir().unwrap();
    let chosen = r#"{"autoUpdate":"install","channel":"beta","skippedVersion":"0.4.0"}"#;
    let upgrade_day = map(&[("fuyu-update-preferences", chosen)]);
    let plan = Plan { old_version: "0.4.2", new_version: "0.5.0", now_ms: 9, exported_at: NOW, upgrade_day: &upgrade_day };
    let id = rollback::prepare(home.path(), &plan).unwrap();
    let folder = home.path().join("backups").join(&id);
    let page: BTreeMap<String, String> = serde_json::from_slice(&fs::read(folder.join("local-storage.json")).unwrap()).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("files").join("settings.json")).unwrap()).unwrap();
    let expected = serde_json::json!({ "autoUpdate": "off", "channel": "beta", "skippedVersion": "0.5.0" });
    assert!(page.is_empty());
    let text = file["keys"]["fuyu-update-preferences"].as_str().unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(text).unwrap(), expected);
}

#[test]
fn a_webkit_store_is_found_and_counts_as_changed_when_its_database_does() {
    let home = tempfile::tempdir().unwrap();
    let web = home.path().join("WebKit");
    let own = web.join("WebsiteData").join("Default").join("a").join("b");
    let text = |text: &str| [&u32::try_from(text.len()).unwrap().to_le_bytes()[..], &[1], text.as_bytes()].concat();
    let origin = [text("tauri"), text("localhost"), vec![0]].concat();
    fs::create_dir_all(own.join("LocalStorage")).unwrap();
    fs::write(own.join("origin"), [origin.clone(), origin].concat()).unwrap();
    let database = rusqlite::Connection::open(own.join("LocalStorage").join("localstorage.sqlite3")).unwrap();
    database
        .execute_batch("pragma journal_mode = wal; pragma wal_autocheckpoint = 0; create table ItemTable (key TEXT, value BLOB);")
        .unwrap();
    let value: Vec<u8> = "zh-CN".encode_utf16().flat_map(u16::to_le_bytes).collect();
    database.execute("insert into ItemTable values ('fuyu-locale', ?1)", [value]).unwrap();
    let stores = Stores::under(&web).unwrap();
    assert_eq!((stores.leveldb.as_deref(), stores.sqlite.as_deref()), (None, Some(web.as_path())));
    snapshot_of(home.path(), &[("fuyu-locale", "en")], 1_000);
    let read = found(source::read_old(home.path(), &stores, MAC_ORIGIN, "0.5.0"));
    assert_eq!(read, (map(&[("fuyu-locale", "zh-CN")]), From::Store));
    drop(database);
}

#[test]
fn only_a_manifest_with_a_safe_address_names_an_installer() {
    let manifest = br#"{"platforms":{"windows-x86_64":{"url":"https://example.invalid/a.exe","signature":"c2ln"}}}"#;
    assert_eq!(rollback::installer_of(manifest, "windows-x86_64").unwrap().signature, "c2ln");
    assert!(rollback::installer_of(manifest, "darwin-aarch64").is_none());
    let plain = br#"{"platforms":{"windows-x86_64":{"url":"http://example.invalid/a.exe","signature":"c2ln"}}}"#;
    assert!(rollback::installer_of(plain, "windows-x86_64").is_none());
    assert!(rollback::verify(b"installer", "bm90IGEgc2lnbmF0dXJl", "bm90IGEga2V5", "0.4.2").is_err());
}

#[test]
fn the_kind_of_package_is_read_from_the_program_folder() {
    let folder = tempfile::tempdir().unwrap();
    let at: PathBuf = folder.path().to_path_buf();
    assert_eq!(package::of(&at), Package::Unknown);
    write(&at.join("uninstall.exe"), "");
    assert_eq!(package::of(&at), Package::Installer);
    write(&at.join("fuyu-portable.txt"), "");
    assert_eq!(package::of(&at), Package::Portable);
}

#[test]
fn a_newer_snapshot_keeps_what_only_the_web_store_holds() {
    let home = tempfile::tempdir().unwrap();
    let store = home.path().join("LocalStorage");
    sqlite_store(&store, WINDOWS_ORIGIN, &[("fuyu-locale", "zh-CN"), ("fuyu-quick-launch", "[1]")]);
    let stores = Stores { leveldb: None, sqlite: Some(store) };
    snapshot_of(home.path(), &[("fuyu-locale", "en")], later());
    let (keys, _) = found(source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0"));
    assert_eq!(keys, map(&[("fuyu-locale", "en"), ("fuyu-quick-launch", "[1]")]));
}

#[test]
fn the_backups_the_old_version_made_are_never_pruned() {
    let home = tempfile::tempdir().unwrap();
    for now in 1..=3 {
        let id = snapshot_of(home.path(), &[], now);
        let manifest = home.path().join("backups").join(id).join("manifest.json");
        let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        value.as_object_mut().unwrap().remove("by");
        fs::write(&manifest, value.to_string()).unwrap();
    }
    for now in 10..=13 {
        snapshot_of(home.path(), &[], now);
    }
    assert_eq!(
        backups_in(home.path()),
        ["pre-update-0.4.2-1", "pre-update-0.4.2-13", "pre-update-0.4.2-2", "pre-update-0.4.2-3"]
    );
}

fn backups_in(home: &Path) -> Vec<String> {
    let mut left: Vec<String> = fs::read_dir(home.join("backups"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    left
}

#[test]
fn what_is_not_moved_yet_survives_pruning_and_going_back() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let servers = r#"{"version":1,"servers":[{"id":"notes","name":"Notes","transport":"stdio","env":[{"name":"A_KEY","secret":true}]}]}"#;
    write(&root.join("mcp-servers.json"), servers);
    for now in 1..=5 {
        snapshot_of(root, &[], now);
    }
    let upgrade_day = map(&[]);
    let plan = Plan { old_version: "0.4.2", new_version: "0.5.0", now_ms: 9, exported_at: NOW, upgrade_day: &upgrade_day };
    rollback::prepare(root, &plan).unwrap();
    assert_eq!(fs::read_to_string(root.join("mcp-servers.json")).unwrap(), servers);
}

#[test]
fn a_full_snapshot_wins_even_if_only_web_only_values_changed() {
    let home = tempfile::tempdir().unwrap();
    let store = home.path().join("LocalStorage");
    sqlite_store(&store, WINDOWS_ORIGIN, &[("fuyu-locale", "en"), ("fuyu-quick-launch", "[1]"), ("fuyu-removed", "old")]);
    let stores = Stores { leveldb: None, sqlite: Some(store) };
    let latest = [("fuyu-locale", "en"), ("fuyu-quick-launch", "[2]")];
    snapshot_of(home.path(), &latest, later());
    let got = found(source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0"));
    assert_eq!(got, (map(&latest), From::InstallSnapshot));
}

#[test]
fn a_lone_windows_journal_or_an_inaccessible_profile_is_not_an_empty_computer() {
    let home = tempfile::tempdir().unwrap();
    let web = home.path().join("web");
    write(&web.join("Default/LocalStorage-wal"), "journal");
    let stores = Stores::under(&web).unwrap();
    assert!(matches!(source::read_old(home.path(), &stores, WINDOWS_ORIGIN, "0.5.0"), Err(Trouble::Unreadable(_))));
    write(&web.join("Default/Local Storage"), "not a directory");
    assert!(Stores::under(&web).is_err());
}

fn going_back(upgrade_day: &BTreeMap<String, String>) -> Plan<'_> {
    Plan { old_version: "0.4.2", new_version: "0.5.0", now_ms: 9, exported_at: NOW, upgrade_day }
}

#[test]
fn exports_share_the_old_document_and_an_absent_export_does_not_replace_a_file() {
    use serde_json::{Map, Value, json};
    struct Changes;
    impl rollback::Exports for Changes {
        fn todos(&self, document: &mut Map<String, Value>) -> std::io::Result<bool> {
            document.insert("todos".into(), json!([2]));
            Ok(true)
        }
        fn notes(&self, document: &mut Map<String, Value>) -> std::io::Result<bool> {
            document.insert("notes".into(), json!(["today"]));
            Ok(true)
        }
    }
    let home = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let root = home.path();
    let original = r#"{"todos":[1],"unknown":7}"#;
    write(&root.join("todos.json"), original);
    write(&root.join("clipboard-links.json"), "{}");
    let id = rollback::stage(root, destination.path(), &going_back(&map(&[])), &Changes).unwrap();
    let folder = destination.path().join("backups").join(id);
    let todos: Value = serde_json::from_slice(&fs::read(folder.join("files/todos.json")).unwrap()).unwrap();
    assert_eq!(todos, json!({"todos":[2],"unknown":7,"notes":["today"]}));
    assert_eq!(fs::read_to_string(folder.join("local-storage.json")).unwrap(), "{}");
    assert!(!folder.join("files/clipboard-links.json").exists());
    assert_eq!(fs::read_to_string(root.join("todos.json")).unwrap(), original);
    assert!(!root.join("backups").exists());
}

#[test]
fn going_back_brings_committed_clipboard_rows_from_the_wal_without_touching_it() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let file = root.join("clipboard-history.db");
    let wal = root.join("clipboard-history.db-wal");
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch("pragma journal_mode=wal; pragma wal_autocheckpoint=0;
        create table items(id integer); pragma wal_checkpoint(truncate); insert into items values(42);").unwrap();
    let before = (fs::read(&file).unwrap(), fs::read(&wal).unwrap());
    let id = rollback::prepare(root, &going_back(&map(&[]))).unwrap();
    let copy = root.join("backups").join(id).join("files/clipboard-history.db");
    assert!(!copy.with_file_name("clipboard-history.db-wal").exists());
    let backup = rusqlite::Connection::open(copy).unwrap();
    let id: i64 = backup.query_row("select id from items", [], |row| row.get(0)).unwrap();
    assert_eq!(id, 42);
    assert_eq!(before, (fs::read(file).unwrap(), fs::read(wal).unwrap()));
    drop(db);
}

#[test]
fn a_damaged_clipboard_cannot_be_scheduled_for_restore() {
    let home = tempfile::tempdir().unwrap();
    write(&home.path().join("clipboard-history.db"), "damaged");
    assert!(rollback::prepare(home.path(), &going_back(&map(&[]))).is_err());
    assert!(!home.path().join("backups/restore-pending.json").exists());
}

#[test]
fn a_pending_or_interrupted_restore_keeps_both_the_request_and_its_progress() {
    for name in ["restore-progress.json", "restore-pending.json"] {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        let id = snapshot_of(root, &[], 1);
        let marker = root.join("backups").join(name);
        let old = r#"{"id":"earlier","tries":2}"#;
        write(&marker, old);
        assert_eq!(backup::ask_restore(root, &id).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(rollback::prepare(root, &going_back(&map(&[]))).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(marker).unwrap(), old);
        assert_eq!(backups_in(root), [id]);
        if name == "restore-progress.json" {
            assert!(!root.join("backups/restore-pending.json").exists());
        }
    }
}

#[test]
fn a_return_copy_does_not_hide_the_original_upgrade_snapshot() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    snapshot_of(root, &[("fuyu-quick-launch", "[1]")], 5);
    rollback::prepare(root, &going_back(&map(&[]))).unwrap();
    let (taken, keys) = backup::taken_for(root, "0.5.0").unwrap().unwrap();
    assert_eq!(taken, 5);
    assert_eq!(keys["fuyu-quick-launch"], "[1]");
}
