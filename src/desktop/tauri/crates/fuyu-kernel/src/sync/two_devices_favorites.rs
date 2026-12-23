use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

use super::{
    backend::Backend,
    backend_folder::FolderBackend,
    categories::{clip_favorites, links, snippets, todos, Category},
    config::SyncCategory,
    layout::{DeviceInfo, Doc},
    round::{Clockwork, Options, Outcome, Round, RoundResult},
    Clock, Hlc, Tombstone,
};
use crate::clipboard_history::{
    edit::text_hash,
    favorites_sync::{apply_sync_doc, to_sync_doc},
    ClipboardHistoryItem,
};

const START: u64 = 1_800_000_000_000;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-sync2-clip-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

struct TestClock {
    clock: Clock,
    wall: u64,
}

impl Clockwork for TestClock {
    fn tick(&mut self) -> Hlc {
        self.wall += 1;
        self.clock.tick(self.wall)
    }

    fn observe(&mut self, seen: &Hlc) {
        self.clock.observe(seen, self.wall);
    }

    fn now_ms(&self) -> u64 {
        self.wall
    }
}

struct MemFavorites {
    items: Vec<ClipboardHistoryItem>,
    tombstones: Vec<Tombstone>,
    enabled: bool,
    device: String,
}

impl Category for MemFavorites {
    fn kind(&self) -> SyncCategory {
        SyncCategory::ClipFavorites
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        Ok(Some(to_sync_doc(&self.items, &self.tombstones, &self.device)))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        (self.items, self.tombstones) = apply_sync_doc(&self.items, merged, 1024 * 1024);
        Ok(())
    }

    fn tidy(&self, doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
        clip_favorites::tidy(doc, tick);
    }
}

struct ClipDevice {
    id: String,
    clock: TestClock,
    state: PathBuf,
    favorites: MemFavorites,
}

impl ClipDevice {
    fn new(id: &str, root: &Path) -> Self {
        Self {
            id: id.into(),
            clock: TestClock { clock: Clock::new(id), wall: START },
            state: root.join(format!("state-{id}")),
            favorites: MemFavorites { items: Vec::new(), tombstones: Vec::new(), enabled: false, device: id.into() },
        }
    }

    fn stamp(&mut self) -> Hlc {
        self.clock.wall += 1_000;
        self.clock.tick()
    }

    fn sync(&mut self, folder: &Path) -> RoundResult {
        let backend = FolderBackend::new(folder.to_path_buf());
        let me = DeviceInfo { device_id: self.id.clone(), name: format!("{} pc", self.id), platform: "test".into(), app_version: "1.0.0".into(), last_sync_at: 0, older_until: None };
        let mut backup = || Ok(());
        let favorites_on = self.favorites.enabled;
        let mut categories: Vec<&mut dyn Category> = Vec::new();
        let disabled: Vec<SyncCategory> = if favorites_on {
            categories.push(&mut self.favorites);
            Vec::new()
        } else {
            vec![SyncCategory::ClipFavorites]
        };
        let mut round = Round { backend: &backend as &dyn Backend, me: &me, state_dir: &self.state, place: None, clock: &mut self.clock, options: Options::default(), unlocked_key: None, backup: &mut backup };
        round.run(&mut categories, &disabled)
    }
}

fn done(result: &RoundResult) -> &[(SyncCategory, Outcome)] {
    match result {
        RoundResult::Done { categories, .. } => categories,
        other => panic!("the round did not finish: {other:?}"),
    }
}

fn pair(name: &str) -> (PathBuf, ClipDevice, ClipDevice) {
    let root = temp(name);
    let folder = root.join("cloud");
    fs::create_dir_all(&folder).expect("cloud folder");
    (folder, ClipDevice::new("deva", &root), ClipDevice::new("devb", &root))
}

fn settle(folder: &Path, a: &mut ClipDevice, b: &mut ClipDevice) {
    done(&a.sync(folder));
    done(&b.sync(folder));
    done(&a.sync(folder));
}

fn clip_item(id: &str, text: &str, favorite: bool, note: &str, pin_key: Option<&str>, stamp: Option<&Hlc>) -> ClipboardHistoryItem {
    let hash = text_hash(text);
    let mut value = json!({
        "id": id,
        "kind": "text",
        "hash": hash,
        "createdAt": 1_000,
        "copiedAt": 1_000,
        "favorite": favorite,
        "note": note,
        "preview": text,
        "text": text,
    });
    if let Some(key) = pin_key {
        value["pinKey"] = json!(key);
    }
    if let Some(hlc) = stamp {
        value["updatedAt"] = json!(hlc.to_string());
        value["deviceId"] = json!(hlc.device);
    }
    serde_json::from_value(value).expect("clip item")
}

#[test]
fn clipboard_favorites_start_off_by_default_and_merge_by_content_hash_when_enabled() {
    assert!(!super::config::SyncConfig::default().enabled(SyncCategory::ClipFavorites));
    let (folder, mut a, mut b) = pair("clip-fav-hash");
    let s1 = a.stamp();
    a.favorites.items = vec![clip_item("100-a", "same phrase", true, "old note", None, Some(&s1))];
    settle(&folder, &mut a, &mut b);
    assert!(!folder.join("fuyu-sync/devices/deva/clip-favorites.json").exists());
    assert!(b.favorites.items.is_empty());

    a.favorites.enabled = true;
    b.favorites.enabled = true;
    b.clock.wall = a.clock.wall + 2_000;
    let s2 = b.stamp();
    let s3 = b.stamp();
    b.favorites.items = vec![
        clip_item("999-b", "same phrase", true, "newer note", None, Some(&s2)),
        clip_item("999-only-b", "only on B", true, "", None, Some(&s3)),
    ];
    settle(&folder, &mut a, &mut b);

    assert_eq!(a.favorites.items.iter().filter(|item| item.is_favorite()).count(), 2);
    assert_eq!(b.favorites.items.iter().filter(|item| item.is_favorite()).count(), 2);
    let a_same: Value = serde_json::to_value(a.favorites.items.iter().find(|item| item.id() == "100-a").expect("kept local id on A")).expect("json");
    let b_same: Value = serde_json::to_value(b.favorites.items.iter().find(|item| item.id() == "999-b").expect("kept local id on B")).expect("json");
    assert_eq!(a_same["note"], "newer note");
    assert_eq!(b_same["note"], "newer note");
}

#[test]
fn unfavoriting_and_deleting_clipboard_favorites_propagate_to_the_other_device() {
    let (folder, mut a, mut b) = pair("clip-fav-remove");
    a.favorites.enabled = true;
    b.favorites.enabled = true;
    let (s1, s2) = (a.stamp(), a.stamp());
    let first = clip_item("a-1", "unfav me", true, "", None, Some(&s1));
    let second = clip_item("a-2", "delete me", true, "", None, Some(&s2));
    let hash1 = text_hash("unfav me");
    let hash2 = text_hash("delete me");
    a.favorites.items = vec![first, second];
    settle(&folder, &mut a, &mut b);
    assert_eq!(b.favorites.items.len(), 2);

    b.clock.wall = a.clock.wall + 2_000;
    let unfav_at = b.stamp();
    let mut b_unfav: Value = serde_json::to_value(&b.favorites.items[0]).expect("json");
    let target_hash = b_unfav["hash"].as_str().expect("hash").to_string();
    b_unfav["favorite"] = json!(false);
    b_unfav["fromSync"] = json!(false);
    b_unfav.as_object_mut().expect("obj").remove("updatedAt");
    b.favorites.items[0] = serde_json::from_value(b_unfav).expect("item");
    b.favorites.tombstones.push(Tombstone::new(&target_hash, unfav_at));
    settle(&folder, &mut a, &mut b);

    let a_target: Value = serde_json::to_value(a.favorites.items.iter().find(|item| {
        serde_json::to_value(item).expect("v")["hash"] == target_hash
    }).expect("local copy kept on A")).expect("json");
    assert_eq!(a_target["favorite"], false);

    a.clock.wall = b.clock.wall + 2_000;
    let remaining_hash = if target_hash == hash1 { hash2 } else { hash1 };
    let del_at = a.stamp();
    a.favorites.items.retain(|item| serde_json::to_value(item).expect("v")["hash"] != remaining_hash);
    a.favorites.tombstones.push(Tombstone::new(&remaining_hash, del_at));
    settle(&folder, &mut a, &mut b);

    assert_eq!(a.favorites.items.iter().filter(|item| item.is_favorite()).count(), 0);
    assert_eq!(b.favorites.items.iter().filter(|item| item.is_favorite()).count(), 0);
}

#[test]
fn duplicate_pin_keys_resolve_by_hlc_and_sensitive_entries_never_leave_or_get_overwritten() {
    let (folder, mut a, mut b) = pair("clip-fav-pin-privacy");
    a.favorites.enabled = true;
    b.favorites.enabled = true;

    let early = a.stamp();
    b.clock.wall = a.clock.wall + 3_000;
    let late = b.stamp();

    let mut private_item: Value = serde_json::to_value(clip_item("priv-1", "internal memo", true, "local private", Some("P"), Some(&early))).expect("json");
    private_item["private"] = json!(true);
    let mut masked_item: Value = serde_json::to_value(clip_item("mask-1", "normal looking note", true, "masked local", None, Some(&early))).expect("json");
    masked_item["masked"] = json!(true);
    let secret_item = clip_item("sec-1", "sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789", true, "api key", None, Some(&early));

    a.favorites.items = vec![
        clip_item("a-k", "alpha command", true, "", Some("K"), Some(&early)),
        serde_json::from_value(private_item).expect("private"),
        serde_json::from_value(masked_item).expect("masked"),
        secret_item,
    ];
    let private_hash = text_hash("internal memo");
    b.favorites.items = vec![clip_item("b-k", "beta command", true, "", Some("K"), Some(&late))];
    b.favorites.tombstones.push(Tombstone::new(&private_hash, late.clone()));

    settle(&folder, &mut a, &mut b);

    let pushed_a = fs::read_to_string(folder.join("fuyu-sync/devices/deva/clip-favorites.json")).expect("pushed clip-favorites");
    assert!(!pushed_a.contains("internal memo") && !pushed_a.contains("normal looking note") && !pushed_a.contains("sk-ant-api03"), "{pushed_a}");

    for device in [&a, &b] {
        let alpha: Value = serde_json::to_value(device.favorites.items.iter().find(|item| {
            serde_json::to_value(item).expect("v")["text"] == "alpha command"
        }).expect("alpha")).expect("json");
        let beta: Value = serde_json::to_value(device.favorites.items.iter().find(|item| {
            serde_json::to_value(item).expect("v")["text"] == "beta command"
        }).expect("beta")).expect("json");
        assert!(alpha.get("pinKey").is_none(), "{alpha}");
        assert_eq!(beta["pinKey"], "K");
    }

    let kept_private: Value = serde_json::to_value(a.favorites.items.iter().find(|item| item.id() == "priv-1").expect("private preserved")).expect("json");
    assert_eq!(kept_private["favorite"], true);
    assert_eq!(kept_private["note"], "local private");
    assert_eq!(kept_private["pinKey"], "P");
}

#[test]
fn a_store_that_is_not_open_skips_the_round_instead_of_writing_an_empty_file() {
    let closed = || "Clipboard history service is not initialized.".to_string();
    let mut favorites = clip_favorites::ClipFavorites::new(Box::new(move || Err(closed())), "deva");
    let mut snippets = snippets::Snippets::new(Box::new(move || Err(closed())), "deva");
    let mut todos = todos::Todos::new(Box::new(move || Err(closed())), "deva");
    let mut links = links::Links::new(Box::new(move || Err(closed())), "deva");

    assert_eq!(favorites.load(), Ok(None));
    assert_eq!(snippets.load(), Ok(None));
    assert_eq!(todos.load(), Ok(None));
    assert!(links.load().is_err());
    for category in [&mut favorites as &mut dyn Category, &mut snippets, &mut todos, &mut links] {
        assert!(category.store(&Doc::default()).is_err());
    }
}
