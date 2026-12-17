use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::{json, Value};

use super::{MobileGrantStore, MobileSurfaceLevel};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_path() -> PathBuf {
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fuyu-mobile-defaults-{}-{seq}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir.join("grants.json")
}

fn write_old_file(grants: Value) -> PathBuf {
    let path = temp_path();
    fs::write(&path, json!({ "version": 1, "grants": grants }).to_string()).expect("write old file");
    path
}

fn level(granted: bool) -> Value {
    json!({ "granted": granted, "at": 5 })
}

fn on(store: &MobileGrantStore, id: &str, level: MobileSurfaceLevel) -> bool {
    store.allows(id, level)
}

const NEW_ON: [(&str, MobileSurfaceLevel); 14] = [
    ("builtin:media", MobileSurfaceLevel::Write),
    ("builtin:timers", MobileSurfaceLevel::Write),
    ("builtin:file-shelf", MobileSurfaceLevel::Write),
    ("builtin:system", MobileSurfaceLevel::Control),
    ("builtin:actions", MobileSurfaceLevel::Control),
    ("builtin:clipboard", MobileSurfaceLevel::Control),
    ("builtin:desktop", MobileSurfaceLevel::Read),
    ("builtin:desktop", MobileSurfaceLevel::Control),
    ("builtin:media", MobileSurfaceLevel::Read),
    ("builtin:system", MobileSurfaceLevel::Read),
    ("builtin:timers", MobileSurfaceLevel::Read),
    ("builtin:file-shelf", MobileSurfaceLevel::Read),
    ("builtin:actions", MobileSurfaceLevel::Read),
    ("builtin:clipboard", MobileSurfaceLevel::Write),
];

#[test]
fn a_fresh_install_has_every_panel_on_and_third_party_plugins_off() {
    let store = MobileGrantStore::load(temp_path());
    for (id, lvl) in NEW_ON {
        assert!(on(&store, id, lvl), "{id} {lvl:?} should default on");
    }
    assert!(!on(&store, "builtin:desktop", MobileSurfaceLevel::Write));
    assert!(!on(&store, "builtin:media", MobileSurfaceLevel::Control));
    assert!(!on(&store, "@alice/quotes", MobileSurfaceLevel::Read));
    assert!(store.list().iter().any(|grant| grant.plugin_id == "builtin:desktop" && grant.read && grant.control));
}

#[test]
fn an_empty_old_file_takes_the_new_defaults() {
    let store = MobileGrantStore::load(write_old_file(json!({})));
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
}

#[test]
fn an_explicit_off_in_an_old_file_stays_off() {
    let off = json!({ "levels": { "read": level(false), "write": level(false), "control": level(false) } });
    let store = MobileGrantStore::load(write_old_file(json!({ "builtin:media": off })));
    assert!(!on(&store, "builtin:media", MobileSurfaceLevel::Read));
    assert!(!on(&store, "builtin:media", MobileSurfaceLevel::Write));
}

#[test]
fn old_defaults_that_were_off_and_never_stored_stay_off_for_a_user_with_records() {
    let path = write_old_file(json!({ "@alice/quotes": { "levels": { "read": level(true) } } }));
    let store = MobileGrantStore::load(path);
    for (id, lvl) in [
        ("builtin:media", MobileSurfaceLevel::Write),
        ("builtin:timers", MobileSurfaceLevel::Write),
        ("builtin:file-shelf", MobileSurfaceLevel::Write),
        ("builtin:system", MobileSurfaceLevel::Control),
        ("builtin:actions", MobileSurfaceLevel::Control),
        ("builtin:clipboard", MobileSurfaceLevel::Control),
        ("builtin:desktop", MobileSurfaceLevel::Read),
        ("builtin:desktop", MobileSurfaceLevel::Control),
    ] {
        assert!(!on(&store, id, lvl), "{id} {lvl:?} was off by default before and must stay off");
    }
    assert!(on(&store, "builtin:media", MobileSurfaceLevel::Read), "old default on stays on");
    assert!(on(&store, "builtin:clipboard", MobileSurfaceLevel::Write));
    assert!(on(&store, "@alice/quotes", MobileSurfaceLevel::Read));
}

#[test]
fn an_explicit_on_in_an_old_file_is_kept() {
    let path = write_old_file(json!({
        "builtin:system": { "levels": { "read": level(true), "control": level(true) } }
    }));
    let store = MobileGrantStore::load(path);
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
    assert!(!on(&store, "builtin:actions", MobileSurfaceLevel::Control));
}

#[test]
fn the_migration_is_written_once_and_the_version_does_not_change() {
    let path = write_old_file(json!({ "@alice/quotes": { "levels": { "read": level(true) } } }));
    let _ = MobileGrantStore::load(path.clone());
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).expect("saved")).expect("json");
    assert_eq!(saved["version"], 1);
    assert!(saved["defaultsEpoch"].as_u64().is_some_and(|epoch| epoch >= 1));
    assert_eq!(saved["grants"]["builtin:system"]["levels"]["control"]["granted"], false);

    let mut store = MobileGrantStore::load(path.clone());
    assert!(!on(&store, "builtin:system", MobileSurfaceLevel::Control));
    store.set_level("builtin:system", MobileSurfaceLevel::Control, true, 9).expect("turn on");
    let again = MobileGrantStore::load(path);
    assert!(on(&again, "builtin:system", MobileSurfaceLevel::Control), "a later choice is not pinned back off");
}

#[test]
fn a_file_already_marked_is_not_migrated_again() {
    let path = temp_path();
    fs::write(&path, json!({ "version": 1, "defaultsEpoch": 1, "grants": { "@alice/quotes": { "levels": { "read": level(true) } } } }).to_string()).expect("write");
    let store = MobileGrantStore::load(path);
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
}


fn devices_path(grants: &std::path::Path) -> PathBuf {
    grants.parent().expect("dir").join("plugins-v3").join("data").join("@fuyu").join("mobile-bridge").join("devices.json")
}

fn write_devices(grants: &std::path::Path, body: &str) {
    let path = devices_path(grants);
    fs::create_dir_all(path.parent().expect("dir")).expect("dirs");
    fs::write(path, body).expect("devices");
}

fn paired_book() -> String {
    json!({
        "desktopId": "desk-abcdefghijkl",
        "room": "room-abcdefghijklmnopqr",
        "devices": [{ "id": "m-1", "name": "Pixel", "publicKey": "pk", "pairedAt": 1, "lastSeenAt": 2 }]
    })
    .to_string()
}

const SEVEN_OFF: [(&str, MobileSurfaceLevel); 8] = [
    ("builtin:media", MobileSurfaceLevel::Write),
    ("builtin:timers", MobileSurfaceLevel::Write),
    ("builtin:file-shelf", MobileSurfaceLevel::Write),
    ("builtin:system", MobileSurfaceLevel::Control),
    ("builtin:actions", MobileSurfaceLevel::Control),
    ("builtin:clipboard", MobileSurfaceLevel::Control),
    ("builtin:desktop", MobileSurfaceLevel::Read),
    ("builtin:desktop", MobileSurfaceLevel::Control),
];

fn saved(path: &std::path::Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("grants file")).expect("json")
}

#[test]
fn a_paired_phone_without_a_grants_file_keeps_the_old_off_defaults_and_writes_the_epoch() {
    let path = temp_path();
    write_devices(&path, &paired_book());
    let store = MobileGrantStore::load(path.clone());
    for (id, lvl) in SEVEN_OFF {
        assert!(!on(&store, id, lvl), "{id} {lvl:?}");
    }
    assert!(on(&store, "builtin:media", MobileSurfaceLevel::Read));
    assert_eq!(saved(&path)["defaultsEpoch"], 1);
}

#[test]
fn an_empty_old_grants_file_with_a_paired_phone_is_an_old_user() {
    let path = write_old_file(json!({}));
    write_devices(&path, &paired_book());
    let store = MobileGrantStore::load(path);
    assert!(!on(&store, "builtin:system", MobileSurfaceLevel::Control));
}

#[test]
fn no_paired_phone_takes_the_new_defaults_and_writes_the_epoch_even_with_an_empty_table() {
    let path = temp_path();
    let store = MobileGrantStore::load(path.clone());
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
    let file = saved(&path);
    assert_eq!(file["defaultsEpoch"], 1);
    assert_eq!(file["version"], 1);
    assert_eq!(file["grants"], json!({}));

    write_devices(&path, &json!({ "desktopId": "d", "room": "r", "devices": [] }).to_string());
    let store = MobileGrantStore::load(path);
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control), "a book with no devices is still a fresh install");
}

#[test]
fn pairing_after_a_fresh_first_load_does_not_flip_the_new_defaults_back() {
    let path = temp_path();
    let _ = MobileGrantStore::load(path.clone());
    write_devices(&path, &paired_book());
    let store = MobileGrantStore::load(path);
    for (id, lvl) in SEVEN_OFF {
        assert!(on(&store, id, lvl), "{id} {lvl:?}");
    }
}

#[test]
fn an_unreadable_device_book_counts_as_an_old_user() {
    for body in ["not json", "[]", "null", r#"{"devices":"x"}"#] {
        let path = temp_path();
        write_devices(&path, body);
        let store = MobileGrantStore::load(path);
        assert!(!on(&store, "builtin:system", MobileSurfaceLevel::Control), "{body}");
    }
    let path = temp_path();
    fs::create_dir_all(devices_path(&path)).expect("a directory where the book should be");
    assert!(!on(&MobileGrantStore::load(path), "builtin:system", MobileSurfaceLevel::Control));
}

#[test]
fn a_book_with_only_malformed_entries_is_a_fresh_install() {
    let path = temp_path();
    write_devices(&path, &json!({ "devices": [{ "id": 3 }, "x", null] }).to_string());
    assert!(on(&MobileGrantStore::load(path), "builtin:system", MobileSurfaceLevel::Control));
}

#[test]
fn a_marked_file_ignores_the_device_book() {
    let path = temp_path();
    fs::write(&path, json!({ "version": 1, "defaultsEpoch": 1, "grants": {} }).to_string()).expect("write");
    write_devices(&path, &paired_book());
    assert!(on(&MobileGrantStore::load(path), "builtin:system", MobileSurfaceLevel::Control));
}

#[test]
fn a_damaged_grants_file_reads_as_the_old_defaults_and_is_not_rewritten() {
    for body in ["{ broken", "[]", r#"{"version":2,"grants":{}}"#] {
        let path = temp_path();
        fs::write(&path, body).expect("write");
        let store = MobileGrantStore::load(path.clone());
        for (id, lvl) in SEVEN_OFF {
            assert!(!on(&store, id, lvl), "{body} {id} {lvl:?}");
        }
        assert_eq!(fs::read_to_string(&path).expect("file"), body, "the original is left alone");
    }
}
