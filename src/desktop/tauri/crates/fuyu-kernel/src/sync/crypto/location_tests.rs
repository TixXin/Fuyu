use serde_json::{json, Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{
    commands::enable_with_kdf,
    migrate::{migrate_remote_to_encrypted_with, read_remote_meta},
    tests::{all_device_files_are_sealed, fast_kdf, make_sync_service, TestServicePlatform},
    DataKey,
};
use crate::sync::{
    backend::{Backend, BackendError, Listed},
    backend_folder::FolderBackend,
    base,
    categories::settings::Local,
    codec,
    config::{self, SyncBackendKind, SyncCategory, SyncConfig},
    engine::SyncService,
    platform::SyncPlatform as _,
    round::{Options, RoundResult},
    settings_meta::SettingsMeta,
    status::{ConfirmReason, SyncPhase, SyncStatus},
    test_devices::{temp, todo, Device},
};

const META: &str = "fuyu-sync/meta.json";
const OTHER: &str = "fuyu-sync/devices/a1b2c3d4e5f60718";

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(root).expect("read dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.insert(path.clone(), fs::read(&path).expect("read"));
        }
    }
    found
}

fn cloud(root: &Path, name: &str) -> (PathBuf, FolderBackend) {
    let folder = root.join(name);
    fs::create_dir_all(&folder).expect("cloud");
    (folder.clone(), FolderBackend::new(folder))
}

fn device(root: &Path, id: &str, title: &str) -> Device {
    let mut device = Device::new(id, root);
    let stamp = device.stamp();
    device.todos.data["todos"] = json!([todo(title, title, &stamp)]);
    device
}

fn store_of_another_computer(root: &Path, name: &str, sealed: bool) -> (PathBuf, FolderBackend) {
    let (folder, backend) = cloud(root, name);
    let mut other = device(&root.join(name), "a1b2c3d4e5f60718", "theirs");
    if sealed {
        let (_, key) = migrate_remote_to_encrypted_with(&backend, 1_800_000_000_000, "their-passphrase", fast_kdf()).expect("encrypt");
        other.key = Some(key);
    }
    assert!(matches!(other.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    let _ = fs::remove_dir_all(&other.state);
    (folder, backend)
}

fn strip_header(backend: &FolderBackend) {
    let mut meta = read_remote_meta(backend).expect("meta").expect("present");
    meta.encryption = None;
    backend.write(META, &codec::encode_plain(META, &meta).expect("encode")).expect("write meta");
}

#[test]
fn a_first_connection_writes_nothing_next_to_encrypted_files_that_lost_their_header() {
    let root = temp("location-first");
    for (name, header_file_is_there) in [("no-meta", false), ("no-header", true)] {
        let (folder, backend) = store_of_another_computer(&root, name, true);
        if header_file_is_there {
            strip_header(&backend);
        } else {
            backend.delete(META).expect("meta is not here yet");
        }
        let before = files(&folder.join("fuyu-sync"));
        let mut fresh = device(&root.join(name), "b2c3d4e5f6071829", "mine");
        for options in [Options::default(), Options { allow_reset: true, ..Options::default() }] {
            assert_eq!(fresh.sync_backend(&backend, options), RoundResult::EncryptionRemoved, "{name}");
            assert_eq!(files(&folder.join("fuyu-sync")), before, "{name}: nothing is written before the user answers");
        }
        assert!(all_device_files_are_sealed(&backend));
        let agreed = Options { allow_plain: true, allow_reset: true, ..Options::default() };
        assert!(matches!(fresh.sync_backend(&backend, agreed), RoundResult::Done { encrypted_key_id: None, .. }), "{name}");
        assert!(matches!(fresh.sync_backend(&backend, Options::default()), RoundResult::Done { encrypted_key_id: None, .. }), "{name}: asked once");
    }
}

#[test]
fn a_first_connection_asks_while_the_files_there_cannot_be_judged_and_goes_on_once_they_can() {
    let root = temp("location-unclear");
    for (name, damage) in [("cut-off", Some(&b"{\"fuyuEncr"[..])), ("not-here-yet", None)] {
        let (folder, backend) = store_of_another_computer(&root, name, false);
        let kept = files(&folder.join("fuyu-sync"));
        backend.delete(META).expect("meta is not here yet");
        for path in kept.keys().filter(|path| path.starts_with(folder.join(OTHER))) {
            match damage {
                Some(bytes) => fs::write(path, bytes).expect("cut the file off"),
                None => fs::remove_file(path).expect("the file is not here yet"),
            }
        }
        let before = files(&folder.join("fuyu-sync"));
        let mut fresh = device(&root.join(name), "b2c3d4e5f6071829", "mine");
        assert_eq!(fresh.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "{name}");
        assert_eq!(files(&folder.join("fuyu-sync")), before, "{name}");
        for (path, bytes) in kept {
            fs::write(path, bytes).expect("the download finished");
        }
        assert!(matches!(fresh.sync_backend(&backend, Options::default()), RoundResult::Done { encrypted_key_id: None, .. }), "{name}: plain files need no answer");
        assert_eq!(fresh.todo_ids(), ["mine", "theirs"], "{name}");
    }
}

#[test]
fn a_file_that_is_still_in_icloud_is_not_taken_for_a_missing_one() {
    let root = temp("location-icloud");
    let (folder, backend) = store_of_another_computer(&root, "cloud", true);
    let placeholder = folder.join("fuyu-sync/.meta.json.icloud");
    fs::rename(folder.join(META), &placeholder).expect("evict meta");
    let mut fresh = device(&root, "b2c3d4e5f6071829", "mine");
    for options in [Options::default(), Options { allow_plain: true, allow_reset: true, ..Options::default() }] {
        assert!(matches!(fresh.sync_backend(&backend, options), RoundResult::Failed(_)));
        assert!(!folder.join(META).exists());
        assert!(!folder.join("fuyu-sync/devices/b2c3d4e5f6071829").exists());
    }
    fs::remove_file(&placeholder).expect("drop placeholder");
    fs::rename(folder.join(OTHER).join("todos.json"), folder.join(OTHER).join(".todos.json.icloud")).expect("evict todos");
    fs::write(folder.join(OTHER).join("device.json"), b"{}").expect("plain device file");
    assert_eq!(fresh.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
    assert!(!folder.join(META).exists());
}

#[test]
fn a_state_from_before_the_records_asks_about_encryption_before_it_writes_a_new_header() {
    let root = temp("location-old-state");
    let (folder, backend) = store_of_another_computer(&root, "cloud", true);
    backend.delete(META).expect("meta is gone");
    let mut old = device(&root, "b2c3d4e5f6071829", "mine");
    base::save_state(&old.state, &base::State { synced_once: true, ..base::State::default() }).expect("old state");
    for allow_reset in [false, true] {
        assert_eq!(old.sync_backend(&backend, Options { allow_reset, ..Options::default() }), RoundResult::EncryptionRemoved);
        assert!(!folder.join(META).exists());
    }
}

struct Computer {
    home: PathBuf,
    platform: Arc<TestServicePlatform>,
    service: Arc<SyncService>,
}

impl Computer {
    fn new(root: &Path, tag: &str) -> Self {
        let platform = Arc::new(TestServicePlatform::new("Private note", "a1b2c3d4e5f60718"));
        let (home, service) = make_sync_service(root, tag, Arc::clone(&platform));
        Self { home, platform, service }
    }

    fn connect(&self, folder: &Path) {
        self.service.configure(Some(folder.to_string_lossy().into_owned()), vec![SyncCategory::Todos], Vec::new()).expect("connect");
    }

    fn round(&self) -> SyncStatus {
        self.service.run_round_blocking().expect("round")
    }

    fn asks_about_encryption(&self) -> bool {
        let status = self.round();
        status.phase == SyncPhase::NeedsConfirm && status.confirm.map(|confirm| confirm.reason) == Some(ConfirmReason::EncryptionRemoved)
    }

    fn encrypt(&self, folder: &Path) {
        self.connect(folder);
        enable_with_kdf(&self.service, "private-passphrase-1".into(), fast_kdf()).expect("encrypt");
    }

    fn state_dir(&self) -> PathBuf {
        self.home.join(base::DIR_NAME)
    }

    fn write_config(&self, backend: SyncBackendKind, folder: Option<&Path>) {
        let config = SyncConfig { backend: Some(backend), folder: folder.map(|folder| folder.to_string_lossy().into_owned()), categories: vec![SyncCategory::Todos], ..SyncConfig::default() };
        config::save(&self.home, &config).expect("config");
    }
}

fn empty(folder: &Path) {
    fs::remove_dir_all(folder.join("fuyu-sync")).expect("empty the folder");
}

#[test]
fn an_encrypted_location_is_on_record_while_it_is_in_use() {
    let root = temp("location-record");
    let (folder, _) = cloud(&root, "cloud");
    let computer = Computer::new(&root, "older-app");
    computer.encrypt(&folder);
    fs::remove_dir_all(computer.state_dir()).expect("an older app stopped syncing");
    computer.write_config(SyncBackendKind::Off, None);
    empty(&folder);
    computer.connect(&folder);
    assert!(computer.asks_about_encryption(), "an older app that stops syncing drops only sync-state");
    assert!(!folder.join("fuyu-sync").exists());

    let computer = Computer::new(&root, "lost-state");
    let (folder, _) = cloud(&root, "second");
    computer.encrypt(&folder);
    fs::remove_dir_all(computer.state_dir()).expect("lose the state");
    empty(&folder);
    assert!(computer.asks_about_encryption(), "without a state the record decides");
    assert!(!folder.join("fuyu-sync").exists());
    computer.service.confirm();
    assert_eq!(computer.round().phase, SyncPhase::Idle);
    fs::remove_dir_all(computer.state_dir()).expect("lose the state again");
    assert_eq!(computer.round().phase, SyncPhase::Idle, "the answer took the record away");
}

#[test]
fn turning_encryption_off_or_starting_over_takes_the_record_away() {
    let root = temp("location-off");
    let (folder, _) = cloud(&root, "cloud");
    let computer = Computer::new(&root, "off");
    computer.encrypt(&folder);
    super::commands::disable(&computer.service, "private-passphrase-1".into()).expect("turn off");
    fs::remove_dir_all(computer.state_dir()).expect("lose the state");
    assert_eq!(computer.round().phase, SyncPhase::Idle);
    enable_with_kdf(&computer.service, "private-passphrase-2".into(), fast_kdf()).expect("encrypt again");
    let status = super::commands::reset_remote_with_kdf(&computer.service, None, fast_kdf()).expect("start over");
    assert_eq!(status.phase, SyncPhase::Idle);
}

#[test]
fn a_state_left_over_from_another_location_is_not_used() {
    let root = temp("location-left-over");
    let (plain, _) = cloud(&root, "plain");
    let (sealed, _) = cloud(&root, "sealed");
    let computer = Computer::new(&root, "left-over");
    computer.encrypt(&sealed);
    computer.connect(&plain);
    computer.platform.delete_data_key().expect("no key");
    assert_eq!(computer.round().phase, SyncPhase::Idle);
    assert!(base::load_state(&computer.state_dir()).known_plain);
    empty(&sealed);
    computer.write_config(SyncBackendKind::Folder, Some(&sealed));
    assert!(computer.asks_about_encryption(), "the app closed after the new location was saved and before the old state was dropped");
    assert!(!sealed.join("fuyu-sync").exists());
}

#[cfg(windows)]
#[test]
fn a_switch_that_cannot_save_the_settings_keeps_the_state() {
    use std::os::windows::fs::OpenOptionsExt;

    let root = temp("location-save-fails");
    let (sealed, _) = cloud(&root, "sealed");
    let (next, _) = cloud(&root, "next");
    let computer = Computer::new(&root, "save-fails");
    computer.encrypt(&sealed);
    let before = files(&computer.state_dir());
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(computer.home.join(config::FILE_NAME)).expect("hold the settings");
    assert!(computer.service.configure(Some(next.to_string_lossy().into_owned()), vec![SyncCategory::Todos], Vec::new()).is_err());
    drop(held);
    assert_eq!(files(&computer.state_dir()).keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    empty(&sealed);
    assert!(computer.asks_about_encryption());
}

#[test]
fn a_key_that_no_record_explains_asks_once() {
    let root = temp("location-stray-key");
    let (folder, _) = cloud(&root, "cloud");
    let computer = Computer::new(&root, "stray");
    computer.platform.save_data_key(&DataKey::generate().expect("key")).expect("save key");
    computer.connect(&folder);
    assert!(computer.asks_about_encryption());
    assert!(!folder.join("fuyu-sync").exists());
    computer.service.confirm();
    assert_eq!(computer.round().phase, SyncPhase::Idle);
    let (second, _) = cloud(&root, "second");
    computer.connect(&second);
    assert_eq!(computer.round().phase, SyncPhase::Idle);
}

#[test]
fn a_local_network_link_never_asks_about_encryption_and_keeps_the_key() {
    let root = temp("location-lan");
    let computer = Computer::new(&root, "lan");
    let key = DataKey::generate().expect("key");
    computer.platform.save_data_key(&key).expect("save key");
    computer.service.enable_worker();
    computer.write_config(SyncBackendKind::Lan, None);
    base::save_state(&computer.state_dir(), &base::State { synced_once: true, ..base::State::default() }).expect("old state");
    assert_ne!(computer.round().confirm.map(|confirm| confirm.reason), Some(ConfirmReason::EncryptionRemoved));
    computer.service.confirm();
    assert_eq!(computer.round().phase, SyncPhase::Idle);
    assert!(computer.platform.read_data_key().expect("key") == Some(key), "the key belongs to a folder");
    computer.service.disable_worker();
}

fn backup(home: &Path) {
    use crate::system::update_backup::store::{create, Request};
    create(home, &Request { from_version: "0.3.9", to_version: "0.4.0", snapshot: "{}", now_millis: 1, stamp: "20261115-100000", keep_id: None }).expect("backup");
}

fn titles(platform: &TestServicePlatform) -> Vec<String> {
    let data = platform.todos.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut titles: Vec<String> = data["todos"].as_array().into_iter().flatten().filter_map(|todo| todo["title"].as_str().map(str::to_owned)).collect();
    titles.sort();
    titles
}

#[test]
fn restoring_a_backup_does_not_bring_old_todos_back_over_newer_ones() {
    use crate::system::update_backup::{rollback::prepare_restore, store::apply_pending};

    let root = temp("location-restore");
    for restore_breaks_off in [false, true] {
        let name = format!("breaks-{restore_breaks_off}");
        let (folder, _) = cloud(&root, &name);
        let computer = Computer::new(&root, &name);
        let data_home = root.join(format!("data-{name}"));
        let mut other = Device::new("b2c3d4e5f6071829", &root.join(&name));
        let old = {
            let mut data = computer.platform.todos.lock().expect("todos");
            let stamp = |ms: u64| crate::sync::Hlc::from_millis(1_800_000_000_000 + ms, "a1b2c3d4e5f60718");
            data["todos"] = json!([todo("t1", "Draft", &stamp(1)), todo("t2", "Two", &stamp(2))]);
            data.clone()
        };
        fs::write(data_home.join("todos.json"), old.to_string()).expect("todos file");
        fs::write(data_home.join("tray-icon.json"), "{}").expect("another file");
        backup(&data_home);
        computer.connect(&folder);
        assert_eq!(computer.round().phase, SyncPhase::Idle);
        assert!(matches!(other.sync(&folder), RoundResult::Done { .. }));
        other.clock.wall += 60_000;
        let (edited, gone) = (other.stamp(), other.stamp());
        other.todos.data["todos"] = json!([todo("t1", "Edited elsewhere", &edited)]);
        other.todos.data["tombstones"] = serde_json::to_value(vec![crate::sync::Tombstone::new("t2", gone)]).expect("tombstones");
        assert!(matches!(other.sync(&folder), RoundResult::Done { .. }));
        assert_eq!(computer.round().phase, SyncPhase::Idle);
        assert_eq!(titles(&computer.platform), ["Edited elsewhere"]);

        prepare_restore(&data_home, "pre-update-0.3.9-20261115-100000", "0.4.1", None).expect("prepare");
        if restore_breaks_off {
            fs::remove_file(data_home.join("tray-icon.json")).expect("drop");
            fs::create_dir_all(data_home.join("tray-icon.json/in-the-way")).expect("block");
        }
        assert_eq!(apply_pending(&data_home).is_err(), restore_breaks_off);
        let restored: Value = serde_json::from_slice(&fs::read(data_home.join("todos.json")).expect("todos file")).expect("json");
        assert_eq!(restored, old);
        *computer.platform.todos.lock().expect("todos") = restored;

        assert_eq!(computer.round().phase, SyncPhase::Idle);
        assert!(matches!(other.sync(&folder), RoundResult::Done { .. }));
        assert_eq!(titles(&computer.platform), ["Edited elsewhere"], "{name}");
        assert_eq!(other.todo_ids(), ["t1"], "{name}");
        assert_eq!(other.todos.data["todos"][0]["title"], "Edited elsewhere", "{name}");
        assert!(base::load_state(&computer.state_dir()).synced_once, "{name}: what is known about the location stays");

        let stamp = crate::sync::Hlc::from_millis(1_800_000_000_500, "a1b2c3d4e5f60718");
        computer.platform.todos.lock().expect("todos")["todos"] = json!([todo("t1", "Edited after the restore", &stamp)]);
        assert_eq!(computer.round().phase, SyncPhase::Idle);
        assert_eq!(titles(&computer.platform), ["Edited after the restore"], "{name}: only one round starts afresh");
    }
}

fn seal_everything(folder: &Path, backend: &FolderBackend) -> DataKey {
    let plain_meta = fs::read(folder.join(META)).expect("plain meta");
    let (_, key) = migrate_remote_to_encrypted_with(backend, 1_800_000_000_000, "their-passphrase", fast_kdf()).expect("encrypt");
    fs::write(folder.join("new-meta.json"), fs::read(folder.join(META)).expect("new meta")).expect("keep the new meta");
    fs::write(folder.join(META), plain_meta).expect("the old meta is still here");
    key
}

#[test]
fn a_plain_location_stops_at_encrypted_files_that_arrive_before_the_new_meta() {
    let root = temp("location-late-meta");
    let (folder, backend) = store_of_another_computer(&root, "cloud", false);
    let mut mine = device(&root, "b2c3d4e5f6071829", "mine");
    for _ in 0..2 {
        assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    }
    let key = seal_everything(&folder, &backend);
    let before = files(&folder.join("fuyu-sync"));
    let stamp = mine.stamp();
    mine.todos.data["todos"] = json!([todo("mine", "edited meanwhile", &stamp)]);
    for options in [Options::default(), Options { allow_reset: true, allow_deletions: true, ..Options::default() }] {
        assert_eq!(mine.sync_backend(&backend, options), RoundResult::EncryptionRemoved);
        assert_eq!(files(&folder.join("fuyu-sync")), before);
    }
    fs::rename(folder.join("new-meta.json"), folder.join(META)).expect("the new meta arrives");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionLocked { .. }));
    mine.key = Some(key);
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { encrypted_key_id: Some(_), .. }));
    assert!(all_device_files_are_sealed(&backend));
}

#[test]
fn encrypted_files_that_turn_up_after_the_first_plain_round_stop_the_next_one() {
    let root = temp("location-late-files");
    let (theirs, _) = store_of_another_computer(&root, "theirs", true);
    for (name, only) in [("everything", None), ("one-file", Some("links.json"))] {
        let (folder, backend) = cloud(&root, name);
        let mut mine = device(&root.join(name), "b2c3d4e5f6071829", "mine");
        assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
        fs::create_dir_all(folder.join(OTHER)).expect("their folder");
        for (path, bytes) in files(&theirs.join(OTHER)) {
            let file = path.file_name().expect("name");
            if only.is_none_or(|only| file == only) {
                fs::write(folder.join(OTHER).join(file), bytes).expect("download");
            }
        }
        let before = files(&folder.join("fuyu-sync"));
        let stamp = mine.stamp();
        mine.todos.data["todos"] = json!([todo("mine", "edited meanwhile", &stamp)]);
        assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "{name}");
        assert_eq!(files(&folder.join("fuyu-sync")), before, "{name}: no category is written");

        assert!(matches!(mine.sync_backend(&backend, Options { allow_plain: true, allow_reset: true, ..Options::default() }), RoundResult::Done { .. }), "{name}");
        let RoundResult::Done { skipped, .. } = mine.sync_backend(&backend, Options::default()) else { panic!("{name}: asked again") };
        assert!(!skipped.is_empty(), "{name}");
        fs::copy(theirs.join(OTHER).join("todos.json"), folder.join("fuyu-sync/devices/b2c3d4e5f6071829/todos.json")).expect("seal my file");
        let sealed_again = files(&folder.join("fuyu-sync"));
        assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "{name}: somebody turned encryption on again");
        assert_eq!(files(&folder.join("fuyu-sync")), sealed_again, "{name}");
    }
}

#[test]
fn after_an_agreement_any_file_that_becomes_encrypted_again_stops_the_next_round() {
    let root = temp("location-sealed-again");
    let (theirs, _) = store_of_another_computer(&root, "theirs", true);
    let sealed = |name: &str| fs::read(theirs.join(OTHER).join(name)).expect("a sealed file");
    let agreed = Options { allow_plain: true, allow_reset: true, ..Options::default() };
    for (name, path) in [("another-computer", format!("{OTHER}/todos.json")), ("rewritten-here", "fuyu-sync/devices/b2c3d4e5f6071829/todos.json".to_owned())] {
        let (folder, backend) = cloud(&root, name);
        let mut mine = device(&root.join(name), "b2c3d4e5f6071829", "mine");
        assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
        fs::create_dir_all(folder.join(OTHER)).expect("their folder");
        fs::write(folder.join(OTHER).join("links.json"), sealed("links.json")).expect("their file");
        fs::write(folder.join("fuyu-sync/devices/b2c3d4e5f6071829/todos.json"), sealed("todos.json")).expect("my file");
        assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "{name}");
        assert!(matches!(mine.sync_backend(&backend, agreed), RoundResult::Done { .. }), "{name}");
        fs::write(folder.join(&path), sealed("todos.json")).expect("encrypted again");
        let before = files(&folder.join("fuyu-sync"));
        assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "{name}");
        assert_eq!(files(&folder.join("fuyu-sync")), before, "{name}");
        assert!(matches!(mine.sync_backend(&backend, agreed), RoundResult::Done { .. }), "{name}");
        assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }), "{name}: asked once more only");
    }
}

#[test]
fn an_agreed_file_that_cannot_be_read_for_a_while_is_not_asked_about_again() {
    let root = temp("location-sealed-unreadable");
    let (theirs, _) = store_of_another_computer(&root, "theirs", true);
    let sealed = fs::read(theirs.join(OTHER).join("links.json")).expect("a sealed file");
    let agreed = Options { allow_plain: true, allow_reset: true, ..Options::default() };
    let (folder, backend) = cloud(&root, "mine-cloud");
    let mut mine = device(&root.join("mine-home"), "b2c3d4e5f6071829", "mine");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    let links = folder.join(OTHER).join("links.json");
    fs::create_dir_all(folder.join(OTHER)).expect("their folder");
    fs::write(&links, &sealed).expect("their file");
    assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
    assert!(matches!(mine.sync_backend(&backend, agreed), RoundResult::Done { .. }));

    fs::write(&links, &sealed[..sealed.len() / 2]).expect("half downloaded");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    fs::write(&links, &sealed).expect("downloaded");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }), "was only cut short");
    fs::remove_file(&links).expect("gone for a while");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    fs::write(&links, &sealed).expect("back");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }), "was only missing");

    fs::write(&links, b"{}").expect("written unencrypted");
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    fs::write(&links, &sealed).expect("encrypted again");
    assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
}

#[test]
fn an_agreement_survives_a_round_that_breaks_off_and_a_known_plain_state_is_no_agreement() {
    let root = temp("location-agreed");
    let (_, backend) = store_of_another_computer(&root, "cloud", true);
    strip_header(&backend);
    let mut mine = device(&root, "b2c3d4e5f6071829", "mine");
    assert_eq!(mine.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
    let agreed = Options { allow_plain: true, allow_reset: true, ..Options::default() };
    assert!(matches!(mine.sync_backend(&BreaksOff { backend: &backend, at: "links.json" }, agreed), RoundResult::FolderMissing(_)));
    assert!(matches!(mine.sync_backend(&backend, Options::default()), RoundResult::Done { .. }), "the answer counts although the network went away");

    let mut old = device(&root, "c3d4e5f607182930", "old");
    base::save_state(&old.state, &base::State { synced_once: true, known_plain: true, ..base::State::default() }).expect("state of an older version");
    assert_eq!(old.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
}

#[test]
fn a_devices_folder_without_anything_in_it_is_asked_about() {
    let root = temp("location-empty-devices");
    let (folder, backend) = cloud(&root, "cloud");
    fs::create_dir_all(folder.join("fuyu-sync/devices")).expect("devices");
    let mut fresh = device(&root, "b2c3d4e5f6071829", "mine");
    assert_eq!(fresh.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
    assert!(files(&folder).is_empty());
}

struct BreaksOff<'a> {
    backend: &'a FolderBackend,
    at: &'a str,
}

impl Backend for BreaksOff<'_> {
    fn check(&self) -> Result<(), BackendError> {
        self.backend.check()
    }

    fn list(&self, dir: &str) -> Result<Vec<Listed>, BackendError> {
        self.backend.list(dir)
    }

    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, BackendError> {
        self.backend.read(path)
    }

    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), BackendError> {
        if path.ends_with(self.at) {
            return Err(BackendError::Unavailable("timed out".into()));
        }
        self.backend.write(path, bytes)
    }

    fn delete(&self, path: &str) -> Result<(), BackendError> {
        self.backend.delete(path)
    }
}

fn switches(music: bool, scale: f64) -> Map<String, Value> {
    let mut keys = Map::new();
    keys.insert("fuyu-settings".into(), Value::String(json!({ "musicEnabled": music, "fontScale": scale }).to_string()));
    keys
}

fn setting(device: &Device, field: &str) -> Value {
    let text = device.settings.local.keys["fuyu-settings"].as_str().expect("settings");
    serde_json::from_str::<Value>(text).expect("json")[field].clone()
}

#[test]
fn a_first_round_that_breaks_off_does_not_take_over_the_switches_twice() {
    let root = temp("location-first-twice");
    let (folder, backend) = cloud(&root, "cloud");
    let mut other = Device::new("a1b2c3d4e5f60718", &root);
    other.set_settings(switches(true, 1.2));
    assert!(matches!(other.sync(&folder), RoundResult::Done { .. }));
    let mut mine = Device::new("b2c3d4e5f6071829", &root);
    mine.state = root.join("mine").join(base::DIR_NAME);
    mine.target = Some("folder:/cloud".into());
    mine.set_settings(switches(false, 1.0));
    assert!(matches!(mine.sync_backend(&BreaksOff { backend: &backend, at: "presets.json" }, Options::default()), RoundResult::FolderMissing(_)));
    assert_eq!(setting(&mine, "musicEnabled"), json!(true), "the first round takes the switch over");
    mine.set_settings(switches(false, 1.2));
    assert!(matches!(mine.sync(&folder), RoundResult::Done { .. }));
    assert_eq!(setting(&mine, "musicEnabled"), json!(false), "turned off since");
}

#[test]
fn a_restored_backup_keeps_this_computers_switches_and_takes_newer_settings() {
    let root = temp("location-restore-settings");
    let (folder, _) = cloud(&root, "cloud");
    let mut other = Device::new("a1b2c3d4e5f60718", &root);
    let mut mine = Device::new("b2c3d4e5f6071829", &root);
    mine.set_settings(switches(false, 1.0));
    assert!(matches!(mine.sync(&folder), RoundResult::Done { .. }));
    assert!(matches!(other.sync(&folder), RoundResult::Done { .. }));
    other.set_settings(switches(true, 1.0));
    for device in [&mut other, &mut mine] {
        assert!(matches!(device.sync(&folder), RoundResult::Done { .. }));
    }
    let old = mine.settings.local.clone();
    other.clock.wall += 60_000;
    other.set_settings(switches(true, 1.2));
    for device in [&mut other, &mut mine] {
        assert!(matches!(device.sync(&folder), RoundResult::Done { .. }));
    }
    assert_eq!((setting(&mine, "musicEnabled"), setting(&mine, "fontScale")), (json!(false), json!(1.2)));

    for with_times in [true, false] {
        mine.settings.local = Local { keys: old.keys.clone(), meta: if with_times { old.meta.clone() } else { SettingsMeta::default() } };
        let marker = root.join("restored.json");
        fs::write(&marker, "{}").expect("marker");
        base::drop_docs_after_restore(&mine.state, &marker).expect("restore");
        assert!(!marker.exists());
        for device in [&mut mine, &mut other] {
            assert!(matches!(device.sync(&folder), RoundResult::Done { .. }));
        }
        assert_eq!((setting(&mine, "musicEnabled"), setting(&mine, "fontScale")), (json!(false), json!(1.2)), "{with_times}");
        assert_eq!((setting(&other, "musicEnabled"), setting(&other, "fontScale")), (json!(true), json!(1.2)), "{with_times}");
    }
}

#[test]
fn going_on_unencrypted_elsewhere_keeps_the_key_of_an_encrypted_location() {
    let root = temp("location-key-elsewhere");
    let (sealed, _) = cloud(&root, "sealed");
    let (plain, backend) = store_of_another_computer(&root, "plain", false);
    let computer = Computer::new(&root, "two-places");
    computer.encrypt(&sealed);
    for path in files(&plain.join(OTHER)).keys() {
        fs::write(path, b"{\"cut").expect("a damaged file");
    }
    computer.connect(&plain);
    assert!(computer.asks_about_encryption());
    computer.service.confirm();
    assert_eq!(computer.round().phase, SyncPhase::Idle);
    assert!(read_remote_meta(&backend).expect("meta").is_some());
    assert!(computer.platform.has_data_key());
    computer.connect(&sealed);
    assert_eq!(computer.round().phase, SyncPhase::Idle, "no passphrase is needed to go back");
}
