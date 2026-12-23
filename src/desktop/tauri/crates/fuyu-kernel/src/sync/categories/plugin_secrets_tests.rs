use std::{cell::RefCell, collections::BTreeMap, fs, path::{Path, PathBuf}, rc::Rc};

use super::{entry_id, PluginSecrets};
use crate::{
    plugin_kernel::secrets::{self, Vault},
    sync::{
        backend::Backend,
        backend_folder::FolderBackend,
        categories::Category,
        config::SyncCategory,
        crypto::{
            migrate::{list_all_device_files, migrate_remote_to_encrypted_with, migrate_remote_to_plain, KdfStrength},
            DataKey,
        },
        layout::DeviceInfo,
        round::{Clockwork, Options, Outcome, Round, RoundResult},
        Clock, Hlc,
    },
};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-sync2-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[derive(Default)]
struct MemVault(RefCell<BTreeMap<(String, String), String>>);

#[derive(Clone, Default)]
struct Shared(Rc<MemVault>);

impl Vault for Shared {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String> {
        Ok(self.0 .0.borrow().get(&(service.to_owned(), name.to_owned())).cloned())
    }

    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String> {
        self.0 .0.borrow_mut().insert((service.to_owned(), name.to_owned()), value.to_owned());
        Ok(())
    }

    fn delete(&self, service: &str, name: &str) -> Result<(), String> {
        self.0 .0.borrow_mut().remove(&(service.to_owned(), name.to_owned()));
        Ok(())
    }
}

struct Side {
    home: std::path::PathBuf,
    state: std::path::PathBuf,
    vault: Shared,
    id: String,
    clock: TickClock,
    stamps: Rc<RefCell<TickClock>>,
}

struct TickClock {
    clock: Clock,
    wall: u64,
}

impl Clockwork for TickClock {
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

const START: u64 = 1_800_000_000_000;

fn side(root: &Path, id: &str) -> Side {
    let home = root.join(id);
    let stamps = Rc::new(RefCell::new(TickClock { clock: Clock::new(id), wall: START + 500_000 }));
    Side { state: home.join("sync-state"), home, vault: Shared::default(), id: id.into(), clock: TickClock { clock: Clock::new(id), wall: START }, stamps }
}

impl Side {
    fn category(&self) -> PluginSecrets {
        let stamps = Rc::clone(&self.stamps);
        let tick = move || stamps.borrow_mut().tick();
        PluginSecrets::with(&self.home, &self.state, Box::new(self.vault.clone()), Box::new(tick))
    }

    fn put(&self, plugin: &str, name: &str, value: &str) {
        secrets::set_in(&self.home, &self.vault, plugin, name, value).expect("set");
    }

    fn get(&self, plugin: &str, name: &str) -> Option<String> {
        self.vault.get(&secrets::service_of(plugin), name).expect("get")
    }

    fn sync(&mut self, backend: &dyn Backend, key: Option<&DataKey>) -> RoundResult {
        let me = DeviceInfo { device_id: self.id.clone(), name: self.id.clone(), platform: "test".into(), app_version: "1.0.0".into(), last_sync_at: 0, older_until: None };
        let mut category = self.category();
        let mut categories: Vec<&mut dyn Category> = vec![&mut category];
        let mut backup = || Ok(());
        let mut round = Round { backend, me: &me, state_dir: &self.state, place: None, clock: &mut self.clock, options: Options::default(), unlocked_key: key, backup: &mut backup };
        round.run(&mut categories, &[])
    }
}

fn outcome(result: &RoundResult) -> Outcome {
    match result {
        RoundResult::Done { categories, .. } => categories.iter().find(|(kind, _)| *kind == SyncCategory::PluginSecrets).map(|(_, outcome)| outcome.clone()).expect("plugin secrets ran"),
        other => panic!("round did not finish: {other:?}"),
    }
}

fn files_text(dir: &Path) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&files_text(&path));
        } else {
            text.push_str(&String::from_utf8_lossy(&fs::read(&path).unwrap_or_default()));
        }
    }
    text
}

#[test]
fn local_changes_get_new_stamps_and_the_stamps_file_never_holds_the_secret() {
    let root = temp("plugin-secrets-load");
    let a = side(&root, "a1b2c3d4e5f60718");
    a.put("@ann/weather", "apiKey", "k-first-123");
    let mut category = a.category();
    let first = category.load().expect("load").expect("doc");
    let id = entry_id("@ann/weather", "apiKey");
    assert_eq!(first.entries[&id].value["value"], "k-first-123");
    let again = a.category().load().expect("load").expect("doc");
    assert_eq!(again.entries[&id].updated_at, first.entries[&id].updated_at);
    assert!(!files_text(&a.state).contains("k-first-123"));

    a.put("@ann/weather", "apiKey", "k-second-456");
    let changed = a.category().load().expect("load").expect("doc");
    assert_eq!(changed.entries[&id].value["value"], "k-second-456");
    assert_ne!(changed.entries[&id].updated_at, first.entries[&id].updated_at);

    secrets::remove_in(&a.home, &a.vault, "@ann/weather", "apiKey").expect("remove");
    let gone = a.category().load().expect("load").expect("doc");
    assert!(gone.entries.is_empty());
    assert!(gone.tombstones.contains_key(&id));
}

#[test]
fn without_end_to_end_encryption_plugin_secrets_stay_home() {
    let root = temp("plugin-secrets-plain");
    let folder = root.join("remote");
    fs::create_dir_all(&folder).expect("folder");
    let backend = FolderBackend::new(folder.clone());
    let mut a = side(&root, "a1b2c3d4e5f60718");
    a.put("@ann/weather", "apiKey", "k-plain-789");
    assert_eq!(outcome(&a.sync(&backend, None)), Outcome::NotReady);
    assert!(list_all_device_files(&backend).expect("list").iter().all(|path| !path.ends_with("plugin-secrets.json")));
    assert!(!files_text(&folder).contains("k-plain-789"));
}

#[test]
fn with_encryption_secrets_reach_the_other_device_sealed_and_turning_encryption_off_deletes_them() {
    let root = temp("plugin-secrets-sealed");
    let folder = root.join("remote");
    fs::create_dir_all(&folder).expect("folder");
    let backend = FolderBackend::new(folder.clone());
    let strength = KdfStrength { memory_kib: 8_192, iterations: 1, parallelism: 1 };
    let (_, key) = migrate_remote_to_encrypted_with(&backend, START, "alpha-bravo-99", strength).expect("encrypt");
    let mut a = side(&root, "a1b2c3d4e5f60718");
    let mut b = side(&root, "b2c3d4e5f6071829");
    a.put("@ann/weather", "apiKey", "k-sealed-321");
    b.put("@ann/mail", "token", "t-only-on-b");

    assert!(matches!(outcome(&a.sync(&backend, Some(&key))), Outcome::Synced { .. }));
    b.clock.wall = a.clock.wall + 10;
    assert!(matches!(outcome(&b.sync(&backend, Some(&key))), Outcome::Synced { changed_local: true, .. }));
    assert_eq!(b.get("@ann/weather", "apiKey").as_deref(), Some("k-sealed-321"));
    assert_eq!(b.get("@ann/mail", "token").as_deref(), Some("t-only-on-b"));
    assert_eq!(secrets::names_by_plugin(&b.home), vec![("@ann/mail".to_owned(), vec!["token".to_owned()]), ("@ann/weather".to_owned(), vec!["apiKey".to_owned()])]);
    a.clock.wall = b.clock.wall + 10;
    assert!(matches!(outcome(&a.sync(&backend, Some(&key))), Outcome::Synced { .. }));
    assert_eq!(a.get("@ann/mail", "token").as_deref(), Some("t-only-on-b"));

    let remote = files_text(&folder);
    assert!(!remote.contains("k-sealed-321") && !remote.contains("t-only-on-b"));
    assert!(!files_text(&a.state).contains("k-sealed-321") && !files_text(&b.state).contains("k-sealed-321"));

    migrate_remote_to_plain(&backend, &key).expect("turn encryption off");
    let left = list_all_device_files(&backend).expect("list");
    assert!(!left.is_empty());
    assert!(left.iter().all(|path| !path.ends_with("plugin-secrets.json")));
    let remote = files_text(&folder);
    assert!(!remote.contains("k-sealed-321") && !remote.contains("t-only-on-b"));
}

#[test]
fn a_secret_deleted_on_one_device_is_deleted_on_the_other() {
    let root = temp("plugin-secrets-delete");
    let folder = root.join("remote");
    fs::create_dir_all(&folder).expect("folder");
    let backend = FolderBackend::new(folder);
    let strength = KdfStrength { memory_kib: 8_192, iterations: 1, parallelism: 1 };
    let (_, key) = migrate_remote_to_encrypted_with(&backend, START, "alpha-bravo-99", strength).expect("encrypt");
    let mut a = side(&root, "a1b2c3d4e5f60718");
    let mut b = side(&root, "b2c3d4e5f6071829");
    a.put("@ann/weather", "apiKey", "k-1");
    a.sync(&backend, Some(&key));
    b.sync(&backend, Some(&key));
    assert_eq!(b.get("@ann/weather", "apiKey").as_deref(), Some("k-1"));

    secrets::remove_in(&a.home, &a.vault, "@ann/weather", "apiKey").expect("remove");
    a.clock.wall = b.clock.wall + 10;
    a.sync(&backend, Some(&key));
    b.sync(&backend, Some(&key));
    assert_eq!(b.get("@ann/weather", "apiKey"), None);
    assert!(secrets::names_by_plugin(&b.home).is_empty());
}
