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
fn an_old_file_keeps_what_it_stores_and_gives_the_new_defaults_to_the_rest() {
    let off = json!({ "levels": { "read": level(false), "write": level(false), "control": level(false) } });
    let path = write_old_file(json!({
        "@alice/quotes": { "levels": { "read": level(true) } },
        "builtin:media": off,
    }));
    let store = MobileGrantStore::load(path);
    assert!(!on(&store, "builtin:media", MobileSurfaceLevel::Read), "a stored off stays off");
    assert!(!on(&store, "builtin:media", MobileSurfaceLevel::Write));
    for (id, lvl) in SEVEN {
        if id != "builtin:media" {
            assert!(on(&store, id, lvl), "{id} {lvl:?} was never stored and takes the new default");
        }
    }
    assert!(on(&store, "@alice/quotes", MobileSurfaceLevel::Read));
    assert!(!on(&store, "@alice/quotes", MobileSurfaceLevel::Write));
}

#[test]
fn an_explicit_on_in_an_old_file_is_kept() {
    let path = write_old_file(json!({
        "builtin:system": { "levels": { "read": level(true), "control": level(true) } }
    }));
    let store = MobileGrantStore::load(path);
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
    assert!(on(&store, "builtin:actions", MobileSurfaceLevel::Control));
}

#[test]
fn the_migration_is_written_once_without_pinning_anything_and_the_version_does_not_change() {
    let path = write_old_file(json!({ "@alice/quotes": { "levels": { "read": level(true) } } }));
    let _ = MobileGrantStore::load(path.clone());
    let file = saved(&path);
    assert_eq!(file["version"], 1);
    assert_eq!(file["defaultsEpoch"], 1);
    assert!(file["grants"].get("builtin:system").is_none());

    let mut store = MobileGrantStore::load(path.clone());
    store.set_level("builtin:system", MobileSurfaceLevel::Read, false, 9).expect("turn off");
    let again = MobileGrantStore::load(path);
    assert!(!on(&again, "builtin:system", MobileSurfaceLevel::Control), "a later choice survives the next start");
}

#[test]
fn a_file_already_marked_is_not_migrated_again() {
    let path = temp_path();
    fs::write(&path, json!({ "version": 1, "defaultsEpoch": 1, "grants": { "@alice/quotes": { "levels": { "read": level(true) } } } }).to_string()).expect("write");
    let store = MobileGrantStore::load(path);
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
}


const SEVEN: [(&str, MobileSurfaceLevel); 8] = [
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
fn a_missing_file_gets_the_new_defaults_and_writes_the_epoch_even_with_an_empty_table() {
    let path = temp_path();
    let store = MobileGrantStore::load(path.clone());
    for (id, lvl) in SEVEN {
        assert!(on(&store, id, lvl), "{id} {lvl:?}");
    }
    let file = saved(&path);
    assert_eq!(file["defaultsEpoch"], 1);
    assert_eq!(file["version"], 1);
    assert_eq!(file["grants"], json!({}));
}

#[test]
fn an_empty_old_file_gets_the_new_defaults_and_the_epoch() {
    let path = write_old_file(json!({}));
    let store = MobileGrantStore::load(path.clone());
    assert!(on(&store, "builtin:system", MobileSurfaceLevel::Control));
    assert_eq!(saved(&path)["defaultsEpoch"], 1);
}

#[test]
fn a_damaged_grants_file_reads_as_the_old_defaults_and_is_not_rewritten() {
    for body in ["{ broken", "[]", r#"{"version":2,"grants":{}}"#] {
        let path = temp_path();
        fs::write(&path, body).expect("write");
        let store = MobileGrantStore::load(path.clone());
        for (id, lvl) in SEVEN {
            assert!(!on(&store, id, lvl), "{body} {id} {lvl:?}");
        }
        assert_eq!(fs::read_to_string(&path).expect("file"), body, "the original is left alone");
    }
}
