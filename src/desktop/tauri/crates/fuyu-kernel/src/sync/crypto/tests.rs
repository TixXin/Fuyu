use serde_json::{json, Value};

use super::{
    migrate::{
        list_all_device_files, migrate_remote_to_encrypted_with, migrate_remote_to_plain,
        read_remote_meta, reset_remote_store_with, rewrap_remote_passphrase_with, KdfStrength,
    },
    open_bytes, seal_bytes, unwrap_with_secret, wrap_data_key, wrap_data_key_with_params, DataKey,
    ARGON2_ITERATIONS, ARGON2_MEMORY_KIB, ARGON2_PARALLELISM,
};
use crate::sync::{
    backend::Backend,
    backend_folder::FolderBackend,
    base,
    codec::{self, Cipher},
    config::{SyncBackendKind, SyncCategory, SyncConfig},
    layout::SCHEMA_VERSION,
    round::{Options, Outcome, RoundResult},
    status::{EncryptionState, SyncPhase, SyncStatus},
    test_devices::{record, temp, todo, Device},
    webdav::{
        tests::{EtagFlavor, MockDavServer},
        WebdavBackend,
    },
};

pub(super) fn fast_kdf() -> KdfStrength {
    KdfStrength {
        memory_kib: 8_192,
        iterations: 1,
        parallelism: 1,
    }
}

#[test]
fn argon2id_64mib_three_rounds_wraps_and_unwraps_data_key() {
    let key = DataKey::generate().expect("generate key");
    let meta = wrap_data_key(&key, "correct horse battery staple").expect("wrap 64 MiB");
    assert_eq!(meta.version, 1);
    assert_eq!(meta.kdf.algorithm, "argon2id");
    assert_eq!(meta.kdf.memory_kib, ARGON2_MEMORY_KIB);
    assert_eq!(meta.kdf.iterations, ARGON2_ITERATIONS);
    assert_eq!(meta.kdf.parallelism, ARGON2_PARALLELISM);
    assert_eq!(meta.key_check, key.key_check());

    let unwrapped = unwrap_with_secret(&meta, "correct horse battery staple").expect("unwrap");
    assert_eq!(unwrapped, key);
}

#[test]
fn wrong_or_short_passphrase_returns_typed_user_errors() {
    let key = DataKey::generate().expect("generate key");
    let short_err = wrap_data_key_with_params(&key, "12345", 8_192, 1, 1).expect_err("too short");
    assert_eq!(short_err.code(), "sync.passphraseTooShort");

    let meta = wrap_data_key_with_params(&key, "alpha-bravo-99", 8_192, 1, 1).expect("wrap");
    let wrong = unwrap_with_secret(&meta, "wrong-passphrase").expect_err("wrong pass");
    assert_eq!(wrong.code(), "sync.badPassphrase");

    let empty = unwrap_with_secret(&meta, "   ").expect_err("empty pass");
    assert_eq!(empty.code(), "sync.badPassphrase");
}

#[test]
fn recovery_key_roundtrips_tolerates_formatting_and_rejects_typos() {
    let key = DataKey::generate().expect("generate key");
    let formatted = key.to_recovery_key();
    assert!(formatted.starts_with("FUYU-"), "{formatted}");
    assert_eq!(formatted.split('-').count(), 9, "{formatted}");

    let parsed = DataKey::from_recovery_key(&formatted).expect("parse exact");
    assert_eq!(parsed, key);

    let sloppy = formatted.to_ascii_lowercase().replace('-', " ");
    let parsed_sloppy = DataKey::from_recovery_key(&sloppy).expect("parse lowercase spaces");
    assert_eq!(parsed_sloppy, key);

    let mut mutated: Vec<char> = formatted.chars().collect();
    let idx = mutated
        .iter()
        .rposition(|ch| *ch != '-')
        .expect("char index");
    mutated[idx] = if mutated[idx] == 'A' { 'B' } else { 'A' };
    let corrupted: String = mutated.into_iter().collect();
    assert!(DataKey::from_recovery_key(&corrupted).is_none());

    let meta = wrap_data_key_with_params(&key, "original-pass-123", 8_192, 1, 1).expect("wrap");
    let via_recovery = unwrap_with_secret(&meta, &formatted).expect("unlock via recovery key");
    assert_eq!(via_recovery, key);

    let other_key = DataKey::generate().expect("other key");
    let mismatch = unwrap_with_secret(&meta, &other_key.to_recovery_key()).expect_err("other rk");
    assert_eq!(mismatch.code(), "sync.badPassphrase");
}

#[test]
fn xchacha20_poly1305_binds_aad_to_remote_path_and_schema_version() {
    let key = DataKey::generate().expect("generate key");
    let path_todos = "fuyu-sync/devices/a1b2c3d4e5f60718/todos.json";
    let path_links = "fuyu-sync/devices/a1b2c3d4e5f60718/links.json";
    let payload = json!({
        "schemaVersion": SCHEMA_VERSION,
        "category": "todos",
        "secretTitle": "Top secret launch checklist"
    });

    let sealed = codec::encode(path_todos, SCHEMA_VERSION, &payload, &Cipher::Encrypted(key.clone()))
        .expect("seal");
    let raw_str = String::from_utf8(sealed.clone()).expect("utf8 envelope");
    assert!(raw_str.contains("\"fuyuEncrypted\":1"), "{raw_str}");
    assert!(!raw_str.contains("Top secret launch checklist"), "{raw_str}");
    assert_eq!(codec::peek_schema_version(&sealed), Some(u64::from(SCHEMA_VERSION)));

    let opened = codec::decode(path_todos, &sealed, &Cipher::Encrypted(key.clone())).expect("open");
    assert_eq!(opened, payload);

    assert!(codec::decode(path_links, &sealed, &Cipher::Encrypted(key.clone())).is_err());
    assert!(codec::decode(path_todos, &sealed, &Cipher::Plain).is_err());

    let wrong_key = DataKey::generate().expect("wrong key");
    assert!(open_bytes(&wrong_key, path_todos, &sealed).is_err());

    let mut tampered: Value = serde_json::from_slice(&sealed).expect("envelope json");
    tampered["schemaVersion"] = json!(SCHEMA_VERSION + 1);
    let tampered_bytes = serde_json::to_vec(&tampered).expect("tampered vec");
    assert_eq!(
        codec::peek_schema_version(&tampered_bytes),
        Some(u64::from(SCHEMA_VERSION + 1))
    );
    assert!(open_bytes(&key, path_todos, &tampered_bytes).is_err());

    let future_sealed = seal_bytes(&key, path_todos, 99, b"{\"schemaVersion\":99}").expect("future");
    assert_eq!(codec::peek_schema_version(&future_sealed), Some(99));
}

#[test]
fn changing_passphrase_rewraps_meta_without_rewriting_device_files() {
    let root = temp("crypto-rewrap");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let backend = FolderBackend::new(folder.clone());

    let mut dev = Device::new("a1b2c3d4e5f60718", &root);
    let s1 = dev.stamp();
    dev.todos.data["todos"] = json!([todo("t1", "Keep exact ciphertext", &s1)]);
    assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));

    let (enc1, key) =
        migrate_remote_to_encrypted_with(&backend, 1_800_000_000_000, "first-passphrase", fast_kdf())
            .expect("enable encryption");
    let todos_path = "fuyu-sync/devices/a1b2c3d4e5f60718/todos.json";
    let before_bytes = backend.read(todos_path).expect("read").expect("exists");

    let enc2 = rewrap_remote_passphrase_with(&backend, &key, "second-passphrase", fast_kdf())
        .expect("change passphrase");
    assert_eq!(enc1.key_check, enc2.key_check);
    assert_ne!(enc1.wrapped_key.ciphertext, enc2.wrapped_key.ciphertext);

    let after_bytes = backend.read(todos_path).expect("read").expect("exists");
    assert_eq!(before_bytes, after_bytes);

    let remote_meta = read_remote_meta(&backend).expect("meta").expect("present");
    let remote_enc = remote_meta.encryption.expect("encrypted");
    assert!(unwrap_with_secret(&remote_enc, "first-passphrase").is_err());
    assert_eq!(
        unwrap_with_secret(&remote_enc, "second-passphrase").expect("new pass"),
        key
    );
    assert_eq!(
        unwrap_with_secret(&remote_enc, &key.to_recovery_key()).expect("recovery still works"),
        key
    );
}

pub(super) fn all_device_files_are_sealed(backend: &dyn Backend) -> bool {
    list_all_device_files(backend).expect("list").iter().all(|path| {
        let raw = backend.read(path).expect("read").expect("bytes");
        String::from_utf8_lossy(&raw).contains("\"fuyuEncrypted\"")
    })
}

#[test]
fn reconnecting_a_folder_that_was_encrypted_uploads_nothing_until_the_user_chooses() {
    let root = temp("crypto-reconnect");
    let home = root.join("home");
    for locked in [false, true] {
        let folder = root.join(format!("cloud-{locked}"));
        std::fs::create_dir_all(&folder).expect("cloud");
        let backend = FolderBackend::new(folder.clone());
        let target = format!("folder:{}", folder.display());
        let mut dev = Device::new("a1b2c3d4e5f60718", &root);
        dev.state = home.join(base::DIR_NAME);
        let stamp = dev.stamp();
        dev.todos.data["todos"] = json!([todo("t1", "Private item", &stamp)]);
        let (_, key) = migrate_remote_to_encrypted_with(&backend, 1_800_000_000_000, "first-passphrase", fast_kdf()).expect("enable encryption");
        if locked {
            assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::EncryptionLocked { .. }));
        } else {
            dev.key = Some(key);
            assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::Done { encrypted_key_id: Some(_), .. }));
        }

        base::retarget(&home, Some(&target), None).expect("stop sync");
        std::fs::remove_dir_all(folder.join("fuyu-sync")).expect("empty the folder");
        base::retarget(&home, None, Some(&target)).expect("reconnect");
        assert_eq!(dev.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
        assert!(read_remote_meta(&backend).expect("meta").is_none());
        assert!(list_all_device_files(&backend).expect("files").is_empty());

        base::retarget(&home, Some(&target), Some("folder:elsewhere")).expect("switch away");
        base::retarget(&home, Some("folder:elsewhere"), Some(&target)).expect("and back");
        assert_eq!(dev.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "asking again is not an answer");
        assert!(matches!(dev.sync_backend(&backend, Options { allow_plain: true, allow_reset: true, ..Options::default() }), RoundResult::Done { encrypted_key_id: None, .. }));

        base::retarget(&home, Some(&target), None).expect("stop after choosing");
        base::retarget(&home, None, Some(&target)).expect("reconnect after choosing");
        assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::Done { encrypted_key_id: None, .. }), "the choice is remembered");
    }
}

#[test]
fn a_remote_store_that_lost_its_encryption_header_is_not_trusted_until_the_user_confirms() {
    let root = temp("crypto-downgrade");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let backend = FolderBackend::new(folder.clone());
    let mut dev = Device::new("a1b2c3d4e5f60718", &root);
    let s1 = dev.stamp();
    dev.todos.data["todos"] = json!([todo("t1", "Private item", &s1)]);
    assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    let (_, key) = migrate_remote_to_encrypted_with(&backend, 1_800_000_000_000, "first-passphrase", fast_kdf()).expect("enable encryption");
    dev.key = Some(key);
    assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::Done { encrypted_key_id: Some(_), .. }));
    assert!(base::load_state(&dev.state).encrypted_key_id.is_some());

    let mut meta = read_remote_meta(&backend).expect("meta").expect("present");
    meta.encryption = None;
    backend.write("fuyu-sync/meta.json", &codec::encode_plain("fuyu-sync/meta.json", &meta).expect("encode")).expect("write meta");
    let s2 = dev.stamp();
    dev.todos.data["todos"] = json!([todo("t1", "Private item", &s1), todo("t2", "Newer private item", &s2)]);
    assert_eq!(dev.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved);
    assert!(all_device_files_are_sealed(&backend), "nothing is written in the clear while the user has not confirmed");

    dev.key = None;
    assert_eq!(dev.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "the record in sync-state holds even without the key");
    backend.delete("fuyu-sync/meta.json").expect("drop meta");
    assert_eq!(dev.sync_backend(&backend, Options::default()), RoundResult::EncryptionRemoved, "a missing meta.json asks this one question, not whether the folder was cleared first");
    assert_eq!(dev.sync_backend(&backend, Options { allow_reset: true, ..Options::default() }), RoundResult::EncryptionRemoved, "a missing header is not rewritten as a plain one");
    assert!(read_remote_meta(&backend).expect("meta").is_none());

    assert!(matches!(dev.sync_backend(&backend, Options { allow_plain: true, allow_reset: true, ..Options::default() }), RoundResult::Done { encrypted_key_id: None, .. }));
    assert_eq!(base::load_state(&dev.state).encrypted_key_id, None);
    assert!(matches!(dev.sync_backend(&backend, Options::default()), RoundResult::Done { .. }), "after the user agreed, later rounds go on unencrypted");

    let other = root.join("other-cloud");
    std::fs::create_dir_all(&other).expect("other cloud");
    let mut fresh = Device::new("b2c3d4e5f6071829", &root);
    fresh.key = Some(DataKey::generate().expect("key left from another store"));
    for _ in 0..2 {
        assert!(matches!(fresh.sync_backend(&FolderBackend::new(other.clone()), Options::default()), RoundResult::Done { encrypted_key_id: None, .. }), "a store that was plain from the start does not ask");
    }
}

#[test]
fn an_older_copy_of_another_device_file_put_back_in_the_store_is_skipped() {
    let root = temp("crypto-rollback");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let backend = FolderBackend::new(folder.clone());
    let mut a = Device::new("a1b2c3d4e5f60718", &root);
    let mut b = Device::new("b2c3d4e5f6071829", &root);
    let path = "fuyu-sync/devices/a1b2c3d4e5f60718/todos.json";
    let s1 = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "First", &s1)]);
    assert!(matches!(a.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    let old_bytes = backend.read(path).expect("read").expect("bytes");
    assert!(matches!(b.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    let s2 = a.stamp();
    a.todos.data["todos"] = json!([todo("t1", "First", &s1), todo("t2", "Second", &s2)]);
    a.clock.wall -= 60_000;
    assert!(matches!(a.sync_backend(&backend, Options::default()), RoundResult::Done { .. }));
    let RoundResult::Done { skipped, .. } = b.sync_backend(&backend, Options::default()) else { panic!("b syncs") };
    assert!(skipped.is_empty(), "a newer write from a device whose clock went back still counts: {skipped:?}");
    assert_eq!(b.todo_ids(), vec!["t1", "t2"]);

    backend.write(path, &old_bytes).expect("put the old copy back");
    let RoundResult::Done { skipped, .. } = b.sync_backend(&backend, Options::default()) else { panic!("b syncs") };
    assert_eq!(skipped, vec![path.to_string()]);
    assert_eq!(b.todo_ids(), vec!["t1", "t2"]);
}

#[test]
fn confirming_a_lost_encryption_header_only_allows_plain_data_and_deletions_stay_guarded() {
    use crate::sync::{engine::confirm_options, status::ConfirmReason};
    let plain = confirm_options(Some(ConfirmReason::EncryptionRemoved));
    assert!(plain.allow_plain && !plain.allow_deletions);
    for reason in [Some(ConfirmReason::ManyDeletions), Some(ConfirmReason::RemoteCleared), None] {
        assert!(!confirm_options(reason).allow_plain, "{reason:?}");
    }
}

fn exercise_full_migration_and_sync(name: &str, backend_a: &dyn Backend, backend_b: &dyn Backend) {
    let root = temp(name);
    let mut a = Device::new("a1b2c3d4e5f60718", &root);
    let mut b = Device::new("b2c3d4e5f6071829", &root);

    let s1 = a.stamp();
    a.todos.data["todos"] = json!([todo("t-plain", "Private roadmap item", &s1)]);
    a.todos.data["dailyNote"] = json!("Confidential daily journal");
    a.todos.data["dailyNoteUpdatedAt"] = json!(s1.to_string());
    a.snippets.items = vec![record("snip-1", "text", "ssh root@10.0.0.8", &s1)];

    assert!(matches!(a.sync_backend(backend_a, Options::default()), RoundResult::Done { .. }));
    assert!(matches!(b.sync_backend(backend_b, Options::default()), RoundResult::Done { .. }));
    assert_eq!(b.todo_ids(), vec!["t-plain"]);

    let (enc_meta, key) = migrate_remote_to_encrypted_with(
        backend_a,
        1_800_000_010_000,
        "vault-passphrase-2026",
        fast_kdf(),
    )
    .expect("migrate to encrypted");

    for path in list_all_device_files(backend_a).expect("list encrypted files") {
        let raw = backend_a.read(&path).expect("read").expect("bytes");
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("\"fuyuEncrypted\":1"), "{path}: {text}");
        assert!(!text.contains("Private roadmap item"), "{path}: {text}");
        assert!(!text.contains("Confidential daily journal"), "{path}: {text}");
        assert!(!text.contains("10.0.0.8"), "{path}: {text}");
    }

    let locked_round = b.sync_backend(backend_b, Options::default());
    assert_eq!(
        locked_round,
        RoundResult::EncryptionLocked {
            key_id: enc_meta.key_id()
        }
    );

    let cfg = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Folder),
        folder: Some("/tmp/sync".into()),
        webdav: None,
        categories: vec![SyncCategory::Todos],
        optional_groups: Vec::new(),
        plugin_secrets: false,
    };
    let mut status = SyncStatus::new(&cfg, Some(b.id.clone()), false, false);
    status.finish(locked_round, None, &b.id, 1_800_000_011_000);
    assert_eq!(status.phase, SyncPhase::Locked);
    assert_eq!(status.encryption.state, EncryptionState::Locked);
    assert_eq!(status.encryption.key_id.as_deref(), Some(enc_meta.key_id().as_str()));

    b.key = Some(DataKey::generate().expect("wrong local key"));
    assert_eq!(
        b.sync_backend(backend_b, Options::default()),
        RoundResult::EncryptionLocked {
            key_id: enc_meta.key_id()
        }
    );

    let unlocked_b = unwrap_with_secret(&enc_meta, "vault-passphrase-2026").expect("unlock B");
    a.key = Some(key.clone());
    b.key = Some(unlocked_b);

    b.clock.wall = a.clock.wall + 2_000;
    let s2 = b.stamp();
    b.todos.data["todos"] = json!([
        todo("t-plain", "Private roadmap item", &s1),
        todo("t-enc", "Added while E2EE active", &s2)
    ]);
    assert!(matches!(b.sync_backend(backend_b, Options::default()), RoundResult::Done { .. }));
    let done_a = a.sync_backend(backend_a, Options::default());
    assert!(matches!(done_a, RoundResult::Done { .. }));
    assert_eq!(a.todo_ids(), vec!["t-enc", "t-plain"]);

    status.configure(&cfg, false, true);
    status.finish(done_a, None, &a.id, 1_800_000_015_000);
    assert_eq!(status.phase, SyncPhase::Idle);
    assert_eq!(status.encryption.state, EncryptionState::Unlocked);

    let future_bytes = seal_bytes(
        &key,
        "fuyu-sync/devices/b2c3d4e5f6071829/snippets.json",
        SCHEMA_VERSION + 1,
        br#"{"schemaVersion":2,"category":"snippets","deviceId":"b2c3d4e5f6071829","entries":{}}"#,
    )
    .expect("seal newer");
    backend_b
        .write("fuyu-sync/devices/b2c3d4e5f6071829/snippets.json", &future_bytes)
        .expect("write newer");
    let newer_res = a.sync_backend(backend_a, Options::default());
    let RoundResult::Done { categories, .. } = newer_res else {
        panic!("expected Done with category NewerVersion")
    };
    assert!(categories.contains(&(SyncCategory::Snippets, Outcome::NewerVersion)));
    assert!(matches!(b.sync_backend(backend_b, Options::default()), RoundResult::Done { .. }));

    migrate_remote_to_plain(backend_a, &key).expect("disable encryption back to plain");
    base::forget_encryption(&a.state).expect("this device turned encryption off");
    a.key = None;
    b.key = None;

    for path in list_all_device_files(backend_a).expect("list plain files") {
        let raw = backend_a.read(&path).expect("read").expect("bytes");
        let text = String::from_utf8_lossy(&raw);
        assert!(!text.contains("\"fuyuEncrypted\""), "{path}: {text}");
    }

    a.clock.wall = b.clock.wall + 2_000;
    let s3 = a.stamp();
    a.todos.data["todos"] = json!([
        todo("t-plain", "Private roadmap item", &s1),
        todo("t-enc", "Added while E2EE active", &s2),
        todo("t-after-off", "Added after turning E2EE off", &s3)
    ]);
    assert!(matches!(a.sync_backend(backend_a, Options::default()), RoundResult::Done { .. }));
    assert_eq!(b.sync_backend(backend_b, Options::default()), RoundResult::EncryptionRemoved, "another device turning encryption off asks first");
    assert!(matches!(b.sync_backend(backend_b, Options { allow_plain: true, ..Options::default() }), RoundResult::Done { .. }));
    assert_eq!(b.todo_ids(), vec!["t-after-off", "t-enc", "t-plain"]);
    assert_eq!(b.todos.data["dailyNote"], "Confidential daily journal");
    assert_eq!(b.snippets.items.len(), 1);

    let reset_created = reset_remote_store_with(
        backend_a,
        1_800_000_030_000,
        Some("fresh-reset-passphrase"),
        fast_kdf(),
    )
    .expect("reset remote")
    .expect("encrypted reset");
    assert!(list_all_device_files(backend_a).expect("empty after reset").is_empty());

    base::clear(&a.state).expect("clear");
    a.key = Some(reset_created.1.clone());
    assert!(matches!(
        a.sync_backend(
            backend_a,
            Options {
                allow_reset: true,
                ..Options::default()
            }
        ),
        RoundResult::Done { .. }
    ));

    let mut c = Device::new("c3d4e5f60718293a", &root);
    c.key = Some(
        unwrap_with_secret(&reset_created.0, "fresh-reset-passphrase").expect("unlock C after reset"),
    );
    assert!(matches!(c.sync_backend(backend_b, Options::default()), RoundResult::Done { .. }));
    assert_eq!(c.todo_ids(), vec!["t-after-off", "t-enc", "t-plain"]);
}

#[test]
fn folder_backend_preserves_all_data_across_enable_sync_disable_and_reset() {
    let root = temp("crypto-folder-e2e");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let backend_a = FolderBackend::new(folder.clone());
    let backend_b = FolderBackend::new(folder);
    exercise_full_migration_and_sync("crypto-folder-devs", &backend_a, &backend_b);
}

#[test]
fn webdav_backend_preserves_all_data_across_enable_sync_disable_and_reset() {
    let server = MockDavServer::start("alice@example.com", "app-pass-xyz", EtagFlavor::NutstoreUnquoted);
    let url = server.url("/dav/我的坚果云/FuyuSync");
    let backend_a = WebdavBackend::new(&url, "alice@example.com", "app-pass-xyz").expect("dav a");
    let backend_b = WebdavBackend::new(&url, "alice@example.com", "app-pass-xyz").expect("dav b");
    exercise_full_migration_and_sync("crypto-webdav-devs", &backend_a, &backend_b);
}

#[test]
fn from_hex_rejects_multibyte_utf8_with_matching_byte_length() {
    let key = DataKey::generate().expect("key");
    assert_eq!(DataKey::from_hex(&key.to_hex()), Some(key));

    let multibyte = format!("{}a", "测".repeat(21));
    assert_eq!(multibyte.len(), 64);
    assert_eq!(DataKey::from_hex(&multibyte), None);
}

struct ServiceTodos {
    data: std::sync::Arc<std::sync::Mutex<Value>>,
    device: String,
}

impl crate::sync::categories::Category for ServiceTodos {
    fn kind(&self) -> SyncCategory {
        SyncCategory::Todos
    }

    fn load(&mut self) -> Result<Option<crate::sync::layout::Doc>, String> {
        let data = self.data.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(Some(crate::sync::categories::todos::to_doc(&data, &self.device)))
    }

    fn store(&mut self, merged: &crate::sync::layout::Doc) -> Result<(), String> {
        let mut data = self.data.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *data = crate::sync::categories::todos::apply(&data, merged);
        Ok(())
    }
}

struct DeletePwGate {
    calls: std::sync::atomic::AtomicUsize,
    arrived: std::sync::Mutex<usize>,
    cvar: std::sync::Condvar,
}

impl DeletePwGate {
    fn new() -> Self {
        Self {
            calls: std::sync::atomic::AtomicUsize::new(0),
            arrived: std::sync::Mutex::new(0),
            cvar: std::sync::Condvar::new(),
        }
    }
}

pub(super) struct TestServicePlatform {
    pub(super) todos: std::sync::Arc<std::sync::Mutex<Value>>,
    webdav_password: std::sync::Mutex<Option<String>>,
    data_key: std::sync::Mutex<Option<DataKey>>,
    fail_data_key_read: std::sync::atomic::AtomicBool,
    delete_pw_gate: Option<std::sync::Arc<DeletePwGate>>,
}

impl TestServicePlatform {
    pub(super) fn new(secret_title: &str, device_id: &str) -> Self {
        let initial = json!({
            "date": "2026-12-22",
            "todos": [{
                "id": "t-secret",
                "title": secret_title,
                "completed": false,
                "createdAt": 1,
                "updatedAt": crate::sync::Hlc::from_millis(1_800_000_001_000, device_id).to_string(),
                "deviceId": device_id
            }],
            "scheduled": [],
            "archives": [],
            "dailyNote": "",
            "tombstones": []
        });
        Self {
            todos: std::sync::Arc::new(std::sync::Mutex::new(initial)),
            webdav_password: std::sync::Mutex::new(None),
            data_key: std::sync::Mutex::new(None),
            fail_data_key_read: std::sync::atomic::AtomicBool::new(false),
            delete_pw_gate: None,
        }
    }
}

impl crate::sync::platform::SyncPlatform for TestServicePlatform {
    fn build_categories(
        &self,
        _home: &std::path::Path,
        _data_home: &std::path::Path,
        device_id: &str,
        _config: &SyncConfig,
    ) -> Vec<Box<dyn crate::sync::categories::Category>> {
        vec![Box::new(ServiceTodos {
            data: std::sync::Arc::clone(&self.todos),
            device: device_id.to_owned(),
        })]
    }

    fn read_webdav_password(&self) -> Result<Option<String>, fuyu_base::user_error::UserError> {
        Ok(self
            .webdav_password
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    }

    fn save_webdav_password(&self, secret: &str) -> Result<(), fuyu_base::user_error::UserError> {
        *self
            .webdav_password
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(secret.to_owned());
        Ok(())
    }

    fn delete_webdav_password(&self) -> Result<(), fuyu_base::user_error::UserError> {
        if let Some(gate) = &self.delete_pw_gate {
            gate.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut arrived = gate
                .arrived
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *arrived += 1;
            if *arrived >= 2 {
                gate.cvar.notify_all();
            } else {
                let _ = gate.cvar.wait_timeout_while(
                    arrived,
                    std::time::Duration::from_millis(120),
                    |count| *count < 2,
                );
            }
        }
        *self
            .webdav_password
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        Ok(())
    }

    fn read_data_key(&self) -> Result<Option<DataKey>, fuyu_base::user_error::UserError> {
        if self.fail_data_key_read.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(fuyu_base::user_error::UserError::new(
                "credential.read",
                "Could not read from the system credential store.",
            ));
        }
        Ok(self
            .data_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    }

    fn save_data_key(&self, key: &DataKey) -> Result<(), fuyu_base::user_error::UserError> {
        *self
            .data_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(key.clone());
        Ok(())
    }

    fn delete_data_key(&self) -> Result<(), fuyu_base::user_error::UserError> {
        *self
            .data_key
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        Ok(())
    }

    fn start_lan(
        &self,
        home: &std::path::Path,
        device_id: &str,
        name: &str,
        wake: crate::sync::lan::runtime::Wake,
    ) -> Result<std::sync::Arc<crate::sync::lan::host::Host>, fuyu_base::user_error::UserError> {
        use crate::sync::lan::{host::Host, identity::generate, store::StoreServe};
        let serve = StoreServe::new(home, device_id, wake, std::sync::Arc::new(|_, _| Ok(())));
        Ok(Host::new(generate().expect("identity"), device_id.into(), name.into(), home.to_path_buf(), std::sync::Arc::new(serve)))
    }

    fn stop_lan(&self) {}
}

pub(super) fn make_sync_service(
    root: &std::path::Path,
    tag: &str,
    platform: std::sync::Arc<TestServicePlatform>,
) -> (std::path::PathBuf, std::sync::Arc<crate::sync::engine::SyncService>) {
    let home = root.join(format!("home-{tag}"));
    let data_home = root.join(format!("data-{tag}"));
    std::fs::create_dir_all(&home).expect("home");
    std::fs::create_dir_all(&data_home).expect("data");
    let events = std::sync::Arc::new(crate::events::RecordedEvents::default());
    let service = crate::sync::engine::SyncService::new(
        crate::sync::engine::SyncServiceConfig {
            home: home.clone(),
            data_home,
            app_version: "0.3.18-test".into(),
            device_id: Some("a1b2c3d4e5f60718".into()),
        },
        events,
        platform,
    );
    (home, service)
}

#[test]
fn upgrading_from_before_d255_with_missing_meta_keeps_asking_after_stopping_and_reconnecting() {
    use crate::sync::{platform::SyncPlatform as _, status::ConfirmReason};

    let root = temp("crypto-pre-d255-upgrade");
    for ran_missing_meta_round_first in [true, false] {
        let tag = format!("case-{ran_missing_meta_round_first}");
        let folder = root.join(format!("cloud-{tag}"));
        std::fs::create_dir_all(&folder).expect("cloud");
        let platform = std::sync::Arc::new(TestServicePlatform::new(
            "Pre-D255 private note",
            "a1b2c3d4e5f60718",
        ));
        platform
            .save_data_key(&DataKey::generate().expect("legacy key"))
            .expect("save key");

        let home = root.join(format!("home-{tag}"));
        let data_home = root.join(format!("data-{tag}"));
        std::fs::create_dir_all(&home).expect("home");
        std::fs::create_dir_all(&data_home).expect("data");
        crate::sync::config::save(
            &home,
            &SyncConfig {
                version: 1,
                backend: Some(SyncBackendKind::Folder),
                folder: Some(folder.to_string_lossy().into_owned()),
                webdav: None,
                categories: vec![SyncCategory::Todos],
                optional_groups: Vec::new(),
                plugin_secrets: false,
            }
            .normalized(),
        )
        .expect("save legacy config");
        base::save_state(
            &home.join(base::DIR_NAME),
            &base::State {
                synced_once: true,
                backed_up: true,
                last_sync_at: 1_799_000_000_000,
                device_info_at: 1_799_000_000_000,
                encrypted_key_id: None,
                known_plain: false,
                seen_writes: Default::default(),
                ..base::State::default()
            },
        )
        .expect("save pre-d255 state");

        let events = std::sync::Arc::new(crate::events::RecordedEvents::default());
        let service = crate::sync::engine::SyncService::new(
            crate::sync::engine::SyncServiceConfig {
                home: home.clone(),
                data_home,
                app_version: "0.3.18-test".into(),
                device_id: Some("a1b2c3d4e5f60718".into()),
            },
            events,
            platform,
        );

        if ran_missing_meta_round_first {
            let first = service.run_round_blocking().expect("first round");
            assert_eq!(first.phase, SyncPhase::NeedsConfirm);
            assert_eq!(
                first.confirm.as_ref().map(|c| c.reason),
                Some(ConfirmReason::EncryptionRemoved)
            );
        }

        service.stop(false).expect("stop sync");
        service
            .configure(
                Some(folder.to_string_lossy().into_owned()),
                vec![SyncCategory::Todos],
                Vec::new(),
            )
            .expect("reconnect same folder");
        let after_reconnect = service.run_round_blocking().expect("round after reconnect");
        let backend = FolderBackend::new(folder);
        assert_eq!(
            after_reconnect.phase,
            SyncPhase::NeedsConfirm,
            "ran_first={ran_missing_meta_round_first}"
        );
        assert_eq!(
            after_reconnect.confirm.as_ref().map(|c| c.reason),
            Some(ConfirmReason::EncryptionRemoved),
            "ran_first={ran_missing_meta_round_first}"
        );
        assert!(read_remote_meta(&backend).expect("meta").is_none());
        assert!(list_all_device_files(&backend).expect("files").is_empty());
    }
}

#[test]
fn reconnecting_the_same_webdav_or_folder_under_a_different_spelling_or_legacy_record_still_asks() {
    use crate::sync::{
        config::WebdavConfig, crypto::commands::enable_with_kdf, status::ConfirmReason,
    };

    let server = MockDavServer::start("alice@example.com", "app-pass-xyz", EtagFlavor::NutstoreUnquoted);
    let url_chinese = server.url("/dav/我的坚果云/FuyuSync");
    let url_encoded_alt = server
        .url("/dav/%e6%88%91%e7%9a%84%e5%9d%9a%e6%9e%9c%e4%ba%91/%46uyuSync")
        .replacen("http://", "HTTP://", 1);

    let root = temp("crypto-target-norm");
    let platform = std::sync::Arc::new(TestServicePlatform::new(
        "Confidential WebDAV todo",
        "a1b2c3d4e5f60718",
    ));
    let (_, service) = make_sync_service(&root, "dav", platform);

    service
        .configure_webdav(
            url_chinese.clone(),
            "alice@example.com".into(),
            Some("app-pass-xyz".into()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure webdav chinese");
    enable_with_kdf(&service, "webdav-passphrase-123".into(), fast_kdf())
        .expect("enable webdav encryption");
    service.stop(false).expect("stop webdav");

    let cleaner = WebdavBackend::new(&url_chinese, "alice@example.com", "app-pass-xyz").expect("dav cleaner");
    for path in list_all_device_files(&cleaner).expect("list dav") {
        cleaner.delete(&path).expect("delete dav file");
    }
    cleaner.delete("fuyu-sync/meta.json").expect("delete dav meta");

    service
        .configure_webdav(
            url_encoded_alt,
            "alice@example.com".into(),
            Some("app-pass-xyz".into()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("reconnect webdav with alternate url spelling");
    let status = service.run_round_blocking().expect("round after webdav reconnect");
    assert_eq!(status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        status.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );
    assert!(read_remote_meta(&cleaner).expect("meta").is_none());
    assert!(list_all_device_files(&cleaner).expect("files").is_empty());

    let webdav_a = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Webdav),
        folder: None,
        webdav: Some(WebdavConfig {
            url: "https://dav.jianguoyun.com/dav/我的坚果云/".into(),
            username: "alice@example.com".into(),
        }),
        categories: vec![SyncCategory::Todos],
        optional_groups: Vec::new(),
        plugin_secrets: false,
    };
    let webdav_b = SyncConfig {
        webdav: Some(WebdavConfig {
            url: "HTTPS://DAV.JIANGUOYUN.COM:443/dav/%e6%88%91%e7%9a%84%e5%9d%9a%e6%9e%9c%e4%ba%91".into(),
            username: "alice@example.com".into(),
        }),
        ..webdav_a.clone()
    };
    assert_eq!(webdav_a.target_key(), webdav_b.target_key());

    let folder_a = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Folder),
        folder: Some(r"C:\Users\Alice\OneDrive\FuyuSync\".into()),
        webdav: None,
        categories: vec![SyncCategory::Todos],
        optional_groups: Vec::new(),
        plugin_secrets: false,
    };
    let folder_b = SyncConfig {
        folder: Some("c:/users/alice/onedrive/other/../fuyusync".into()),
        ..folder_a.clone()
    };
    assert!(crate::sync::target::same_target(
        &folder_a.target_key().expect("folder a"),
        &folder_b.target_key().expect("folder b"),
        &Default::default(),
    ));

    let legacy_home = root.join("legacy-encrypted-json");
    std::fs::create_dir_all(&legacy_home).expect("legacy home");
    std::fs::write(
        legacy_home.join("sync-encrypted.json"),
        serde_json::to_vec_pretty(&json!({
            "webdav:https://DAV.Jianguoyun.com:443/dav/我的坚果云/|alice@example.com": "legacywebdav1",
            "folder:C:\\Users\\Alice\\OneDrive\\FuyuSync\\": "legacyfolder1"
        }))
        .expect("json"),
    )
    .expect("write legacy sync-encrypted.json");

    base::retarget(&legacy_home, None, webdav_b.target_key().as_deref())
        .expect("retarget legacy webdav");
    assert_eq!(
        base::load_state(&legacy_home.join(base::DIR_NAME)).encrypted_key_id.as_deref(),
        Some("legacywebdav1")
    );
    base::forget_encryption(&legacy_home.join(base::DIR_NAME)).expect("forget webdav enc");
    base::retarget(&legacy_home, webdav_b.target_key().as_deref(), folder_b.target_key().as_deref())
        .expect("retarget to legacy folder");
    assert_eq!(
        base::load_state(&legacy_home.join(base::DIR_NAME)).encrypted_key_id.as_deref(),
        Some("legacyfolder1")
    );

    let folder = root.join("CloudFolder");
    std::fs::create_dir_all(&folder).expect("cloud folder");
    service
        .configure(
            Some(folder.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure real folder");
    enable_with_kdf(&service, "folder-passphrase-123".into(), fast_kdf())
        .expect("enable folder encryption");
    service.stop(false).expect("stop folder");
    std::fs::remove_dir_all(folder.join("fuyu-sync")).expect("wipe folder fuyu-sync");

    let alt_folder = format!("{}/./", folder.to_string_lossy().replace('\\', "/"));
    service
        .configure(Some(alt_folder), vec![SyncCategory::Todos], Vec::new())
        .expect("reconnect folder with alternate separators and dot segment");
    let folder_status = service.run_round_blocking().expect("round after folder reconnect");
    assert_eq!(folder_status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        folder_status.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );
    assert!(list_all_device_files(&FolderBackend::new(folder)).expect("files").is_empty());

    let damaged_home = root.join("damaged-encrypted-json");
    std::fs::create_dir_all(&damaged_home).expect("damaged home");
    std::fs::write(damaged_home.join("sync-encrypted.json"), b"{damaged").expect("write damaged");
    base::retarget(&damaged_home, None, folder_b.target_key().as_deref())
        .expect("retarget with damaged file falls back to asking");
    assert!(base::load_state(&damaged_home.join(base::DIR_NAME)).encrypted_key_id.is_some());
    assert!(crate::sync::LOCAL_FILES.contains(&"sync-encrypted.json"));
}

#[test]
fn encryption_removed_resets_status_to_off_so_encryption_can_be_turned_on_again() {
    use crate::sync::{crypto::commands::enable_with_kdf, status::ConfirmReason};

    let root = temp("crypto-removed-reenable");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let platform = std::sync::Arc::new(TestServicePlatform::new(
        "Re-encrypted without stopping",
        "a1b2c3d4e5f60718",
    ));
    let (_, service) = make_sync_service(&root, "reenable", platform);

    service
        .configure(
            Some(folder.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure folder");
    let enabled = enable_with_kdf(&service, "initial-passphrase-123".into(), fast_kdf())
        .expect("enable encryption");
    assert_eq!(enabled.encryption.state, EncryptionState::Unlocked);
    assert!(enabled.encryption.key_id.is_some());

    std::fs::remove_dir_all(folder.join("fuyu-sync")).expect("wipe remote fuyu-sync");
    let missing = service.run_round_blocking().expect("round with missing meta");
    assert_eq!(missing.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        missing.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );
    assert_eq!(missing.encryption.state, EncryptionState::Off);
    assert_eq!(missing.encryption.key_id, None);

    let reenabled = enable_with_kdf(&service, "second-passphrase-456".into(), fast_kdf())
        .expect("turn encryption back on directly");
    assert_eq!(reenabled.phase, SyncPhase::Idle);
    assert_eq!(reenabled.confirm, None);
    assert_eq!(reenabled.encryption.state, EncryptionState::Unlocked);
    assert!(all_device_files_are_sealed(&FolderBackend::new(folder)));
}

#[test]
fn concurrent_stop_does_not_erase_saved_encrypted_target() {
    use crate::sync::{crypto::commands::enable_with_kdf, status::ConfirmReason};

    let root = temp("crypto-concurrent-stop");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let gate = std::sync::Arc::new(DeletePwGate::new());
    let mut raw_platform = TestServicePlatform::new("Race-guarded secret", "a1b2c3d4e5f60718");
    raw_platform.delete_pw_gate = Some(std::sync::Arc::clone(&gate));
    let platform = std::sync::Arc::new(raw_platform);
    let (_, service) = make_sync_service(&root, "race", platform);

    service
        .configure(
            Some(folder.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure folder");
    enable_with_kdf(&service, "race-passphrase-123".into(), fast_kdf())
        .expect("enable encryption");

    let svc1 = std::sync::Arc::clone(&service);
    let svc2 = std::sync::Arc::clone(&service);
    let t1 = std::thread::spawn(move || svc1.stop(true).expect("stop 1"));
    let t2 = std::thread::spawn(move || svc2.stop(true).expect("stop 2"));
    t1.join().expect("join 1");
    t2.join().expect("join 2");
    assert_eq!(gate.calls.load(std::sync::atomic::Ordering::SeqCst), 2);

    std::fs::remove_dir_all(folder.join("fuyu-sync")).expect("wipe remote");
    service
        .configure(
            Some(folder.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("reconnect after concurrent stop");
    let status = service.run_round_blocking().expect("round after reconnect");
    let backend = FolderBackend::new(folder);
    assert_eq!(status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        status.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );
    assert!(read_remote_meta(&backend).expect("meta").is_none());
    assert!(list_all_device_files(&backend).expect("files").is_empty());
}

#[test]
fn unreadable_encrypted_targets_file_keeps_other_entries_and_damaged_file_backs_up_and_rebuilds() {
    use crate::sync::{crypto::commands::enable_with_kdf, status::ConfirmReason};
    use std::collections::BTreeMap;

    let root = temp("crypto-targets-io");
    let folder_a = root.join("cloud-a");
    let folder_b = root.join("cloud-b");
    let folder_c = root.join("cloud-c");
    let folder_d = root.join("cloud-d");
    for dir in [&folder_a, &folder_b, &folder_c, &folder_d] {
        std::fs::create_dir_all(dir).expect("cloud dir");
    }

    let platform = std::sync::Arc::new(TestServicePlatform::new("Locked targets test", "a1b2c3d4e5f60718"));
    let (home, service) = make_sync_service(&root, "io", platform);

    service
        .configure(
            Some(folder_c.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure c");
    enable_with_kdf(&service, "passphrase-for-c-123".into(), fast_kdf()).expect("encrypt c");

    service
        .configure(
            Some(folder_d.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure d");
    enable_with_kdf(&service, "passphrase-for-d-123".into(), fast_kdf()).expect("encrypt d");

    service
        .configure(
            Some(folder_a.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure a");
    enable_with_kdf(&service, "passphrase-for-a-123".into(), fast_kdf()).expect("encrypt a");

    let targets_path = home.join(base::ENCRYPTED_TARGETS_FILE);
    let saved_before: BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(&targets_path).expect("read initial")).expect("parse initial");
    assert_eq!(saved_before.len(), 3);

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;

        let brief_lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&targets_path)
            .expect("brief exclusive lock");
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(35));
            drop(brief_lock);
        });
        service
            .configure(
                Some(folder_b.to_string_lossy().into_owned()),
                vec![SyncCategory::Todos],
                Vec::new(),
            )
            .expect("switch to b after brief lock");
        releaser.join().expect("join brief lock");

        let after_brief: BTreeMap<String, String> =
            serde_json::from_slice(&std::fs::read(&targets_path).expect("read after brief")).expect("parse after brief");
        assert_eq!(after_brief.len(), 3, "transient sharing violation must not drop C and D: {after_brief:?}");

        service
            .configure(
                Some(folder_a.to_string_lossy().into_owned()),
                vec![SyncCategory::Todos],
                Vec::new(),
            )
            .expect("back to a");
        let _round_a = service.run_round_blocking().expect("sync a");

        let held_lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&targets_path)
            .expect("sustained exclusive lock");
        let blocked = service.configure(
            Some(folder_b.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        );
        assert!(blocked.is_err(), "switching while targets file stays locked must wait/fail instead of overwriting");
        drop(held_lock);

        let after_held: BTreeMap<String, String> =
            serde_json::from_slice(&std::fs::read(&targets_path).expect("read after held")).expect("parse after held");
        assert_eq!(after_held.len(), 3);
        assert_eq!(
            crate::sync::config::load(&home).expect("config").folder.as_deref(),
            Some(folder_a.to_string_lossy().as_ref())
        );
    }

    let dir_collision_home = root.join("unreadable-dir-home");
    std::fs::create_dir_all(dir_collision_home.join(base::ENCRYPTED_TARGETS_FILE)).expect("make directory at file path");
    base::save_state(
        &dir_collision_home.join(base::DIR_NAME),
        &base::State {
            synced_once: true,
            encrypted_key_id: Some("key-still-in-state".into()),
            ..base::State::default()
        },
    )
    .expect("seed state");
    assert!(
        base::retarget(
            &dir_collision_home,
            Some("folder:/old-enc"),
            Some("folder:/new-plain"),
        )
        .is_err(),
        "unreadable path must return an error without wiping sync-state"
    );
    assert_eq!(
        base::load_state(&dir_collision_home.join(base::DIR_NAME))
            .encrypted_key_id
            .as_deref(),
        Some("key-still-in-state")
    );

    let damaged_root = root.join("damaged-recovery");
    let plain_one = damaged_root.join("plain-one");
    let plain_two = damaged_root.join("plain-two");
    let plain_three = damaged_root.join("plain-three");
    for dir in [&plain_one, &plain_two, &plain_three] {
        std::fs::create_dir_all(dir).expect("plain dir");
    }
    let damaged_platform = std::sync::Arc::new(TestServicePlatform::new("Plain note", "a1b2c3d4e5f60718"));
    let (damaged_home, damaged_svc) = make_sync_service(&damaged_root, "damaged", damaged_platform);
    damaged_svc
        .configure(
            Some(plain_one.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure plain one");
    assert_eq!(damaged_svc.run_round_blocking().expect("sync plain one").phase, SyncPhase::Idle);

    let raw_damaged = b"{corrupted-encrypted-targets";
    std::fs::write(damaged_home.join(base::ENCRYPTED_TARGETS_FILE), raw_damaged).expect("corrupt targets");

    damaged_svc
        .configure(
            Some(plain_two.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("switch from unkeyed target while file is damaged");

    let home_entries: Vec<String> = std::fs::read_dir(&damaged_home)
        .expect("list damaged home")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let backup_name = home_entries
        .iter()
        .find(|name| name.starts_with("sync-encrypted.damaged-"))
        .expect("damaged copy kept aside");
    assert_eq!(
        std::fs::read(damaged_home.join(backup_name)).expect("read backup"),
        raw_damaged
    );
    assert!(crate::uninstall_cleanup::is_managed_home_entry(backup_name));
    assert!(!crate::dev_lane::data_copy::carried(backup_name));

    let rebuilt: BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(damaged_home.join(base::ENCRYPTED_TARGETS_FILE)).expect("read rebuilt"))
            .expect("rebuilt valid json");
    assert!(rebuilt.is_empty());

    let first_after_damage = damaged_svc.run_round_blocking().expect("first after damage");
    assert_eq!(first_after_damage.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        first_after_damage.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );

    damaged_svc
        .configure(
            Some(plain_three.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("switch to another new folder after rebuild");
    let later_new_target = damaged_svc.run_round_blocking().expect("sync plain three");
    assert_eq!(
        later_new_target.phase,
        SyncPhase::Idle,
        "later new locations must not keep asking after damaged file was rebuilt"
    );

    let targets_file = damaged_home.join(base::ENCRYPTED_TARGETS_FILE);
    std::fs::write(&targets_file, "{\n  \"folder:/kept\": \"kept-key\",\n  \"folder:/cut").expect("truncate targets");
    base::retarget(&damaged_home, Some("folder:/plain"), None).expect("stop while the file is damaged");
    let marked = |next: &str| {
        base::retarget(&damaged_home, None, Some(next)).expect("connect");
        let state = base::load_state(&damaged_home.join(base::DIR_NAME));
        base::clear(&damaged_home.join(base::DIR_NAME)).expect("clear");
        state.encrypted_key_id
    };
    assert_eq!(marked("folder:/kept").as_deref(), Some("kept-key"), "entries that can still be read are kept");
    assert_eq!(marked("folder:/first-after-stop").as_deref(), Some("unknown"), "stopping does not use up the question");
    assert_eq!(marked("folder:/second-after-stop"), None);

    std::fs::write(damaged_home.join(base::ENCRYPTED_TARGETS_FILE), b"not-json").expect("corrupt again before lan");
    base::retarget(&damaged_home, Some("folder:/plain"), Some("lan")).expect("retarget to lan on damaged file");
    assert_eq!(
        base::load_state(&damaged_home.join(base::DIR_NAME)).encrypted_key_id,
        None,
        "LAN never uses end-to-end encryption key ids"
    );
}

#[test]
fn pre_d255_plain_store_keeps_syncing_when_keychain_errors_while_unproven_store_still_asks() {
    use crate::sync::status::ConfirmReason;

    let root = temp("crypto-pre-d255-keychain-err");

    let folder_plain = root.join("cloud-plain");
    std::fs::create_dir_all(&folder_plain).expect("cloud plain");
    let platform_plain = std::sync::Arc::new(TestServicePlatform::new("Legacy plain todo", "a1b2c3d4e5f60718"));
    let (home_plain, svc_plain) = make_sync_service(&root, "plain", std::sync::Arc::clone(&platform_plain));
    svc_plain
        .configure(
            Some(folder_plain.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure plain");
    assert_eq!(svc_plain.run_round_blocking().expect("initial plain sync").phase, SyncPhase::Idle);

    let legacy_state = base::State {
        synced_once: true,
        backed_up: true,
        last_sync_at: 1_799_000_000_000,
        device_info_at: 1_799_000_000_000,
        encrypted_key_id: None,
        known_plain: false,
        seen_writes: Default::default(),
        ..base::State::default()
    };
    base::save_state(&home_plain.join(base::DIR_NAME), &legacy_state).expect("write pre-d255 state");

    assert_eq!(svc_plain.run_round_blocking().expect("normal round after upgrade").phase, SyncPhase::Idle);
    assert!(
        base::load_state(&home_plain.join(base::DIR_NAME)).known_plain,
        "a completed plain round after pre-D255 upgrade must mark known_plain"
    );

    base::save_state(&home_plain.join(base::DIR_NAME), &legacy_state).expect("reset to pre-d255 state");
    platform_plain
        .fail_data_key_read
        .store(true, std::sync::atomic::Ordering::SeqCst);

    let under_keychain_error = svc_plain
        .run_round_blocking()
        .expect("proven plain store still syncs when keychain errors");
    assert_eq!(under_keychain_error.phase, SyncPhase::Idle);
    assert!(base::load_state(&home_plain.join(base::DIR_NAME)).known_plain);

    base::save_state(&home_plain.join(base::DIR_NAME), &legacy_state).expect("reset to pre-d255 state before stop");
    svc_plain.stop(false).expect("stop plain while keychain errors");
    svc_plain
        .configure(
            Some(folder_plain.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("reconnect plain while keychain errors");
    let after_reconnect = svc_plain
        .run_round_blocking()
        .expect("reconnected plain store syncs");
    assert_eq!(after_reconnect.phase, SyncPhase::Idle);

    let folder_missing_meta = root.join("cloud-missing-meta");
    std::fs::create_dir_all(&folder_missing_meta).expect("cloud missing meta");
    let platform_unproven = std::sync::Arc::new(TestServicePlatform::new("Possibly secret todo", "a1b2c3d4e5f60718"));
    let (home_unproven, svc_unproven) = make_sync_service(&root, "unproven", std::sync::Arc::clone(&platform_unproven));
    svc_unproven
        .configure(
            Some(folder_missing_meta.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure unproven");
    assert_eq!(svc_unproven.run_round_blocking().expect("seed round").phase, SyncPhase::Idle);
    base::save_state(&home_unproven.join(base::DIR_NAME), &legacy_state).expect("write pre-d255 state");
    std::fs::remove_dir_all(folder_missing_meta.join("fuyu-sync")).expect("clear remote so plain cannot be proven");
    platform_unproven
        .fail_data_key_read
        .store(true, std::sync::atomic::Ordering::SeqCst);

    let unproven_status = svc_unproven.run_round_blocking().expect("unproven round");
    assert_eq!(unproven_status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        unproven_status.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );
    assert!(
        list_all_device_files(&FolderBackend::new(folder_missing_meta))
            .expect("list empty")
            .is_empty()
    );

    let asked_again = svc_unproven.run_round_blocking().expect("next round while the key stays unreadable");
    assert_eq!(asked_again.phase, SyncPhase::NeedsConfirm, "the question must stay on screen until it is answered");
    svc_unproven.confirm();
    assert_eq!(svc_unproven.run_round_blocking().expect("confirmed round").phase, SyncPhase::Idle);

    let folder_stripped = root.join("cloud-stripped");
    std::fs::create_dir_all(&folder_stripped).expect("cloud stripped");
    let platform_stripped = std::sync::Arc::new(TestServicePlatform::new("Sealed todo", "a1b2c3d4e5f60718"));
    let (home_stripped, svc_stripped) = make_sync_service(&root, "stripped", std::sync::Arc::clone(&platform_stripped));
    svc_stripped
        .configure(
            Some(folder_stripped.to_string_lossy().into_owned()),
            vec![SyncCategory::Todos],
            Vec::new(),
        )
        .expect("configure stripped");
    crate::sync::crypto::commands::enable_with_kdf(&svc_stripped, "sealed-passphrase-123".into(), fast_kdf())
        .expect("encrypt stripped");
    base::save_state(&home_stripped.join(base::DIR_NAME), &legacy_state).expect("pre-d255 state on encrypted store");
    platform_stripped
        .fail_data_key_read
        .store(true, std::sync::atomic::Ordering::SeqCst);

    let intact_enc_err = svc_stripped.run_round_blocking().expect("round on intact encrypted store");
    assert_eq!(intact_enc_err.phase, SyncPhase::Error);
    assert_eq!(
        intact_enc_err.error.as_ref().map(|e| e.code()),
        Some("credential.read")
    );

    base::save_state(&home_stripped.join(base::DIR_NAME), &legacy_state).expect("reset pre-d255 state");
    let backend_stripped = FolderBackend::new(folder_stripped);
    let mut meta = read_remote_meta(&backend_stripped).expect("read meta").expect("meta exists");
    meta.encryption = None;
    backend_stripped
        .write(
            "fuyu-sync/meta.json",
            &codec::encode_plain("fuyu-sync/meta.json", &meta).expect("encode stripped meta"),
        )
        .expect("write stripped meta");

    let stripped_status = svc_stripped.run_round_blocking().expect("round on stripped meta");
    assert_eq!(stripped_status.phase, SyncPhase::NeedsConfirm);
    assert_eq!(
        stripped_status.confirm.as_ref().map(|c| c.reason),
        Some(ConfirmReason::EncryptionRemoved)
    );
    assert!(all_device_files_are_sealed(&backend_stripped));
}

#[test]
fn case_distinct_folders_do_not_share_sync_state_while_loose_encrypted_lookup_still_asks() {
    let upper = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Folder),
        folder: Some("/Volumes/CaseSensitive/Sync".into()),
        webdav: None,
        categories: vec![SyncCategory::Todos],
        optional_groups: Vec::new(),
        plugin_secrets: false,
    };
    let lower = SyncConfig {
        folder: Some("/Volumes/CaseSensitive/sync".into()),
        ..upper.clone()
    };
    assert_ne!(
        upper.target_key(),
        lower.target_key(),
        "case-distinct Unix folder paths must not collapse to the same target_key"
    );

    let root = temp("crypto-case-and-unc");
    let home = root.join("home-loose");
    std::fs::create_dir_all(&home).expect("home");
    std::fs::write(
        home.join(base::ENCRYPTED_TARGETS_FILE),
        serde_json::to_vec_pretty(&json!({
            "folder:/Volumes/CaseSensitive/Sync": "casekey1"
        }))
        .expect("json"),
    )
    .expect("write targets");
    base::retarget(&home, None, lower.target_key().as_deref()).expect("retarget offline loose match");
    assert_eq!(
        base::load_state(&home.join(base::DIR_NAME)).encrypted_key_id.as_deref(),
        Some("casekey1")
    );

    let real_dir = root.join("MixedCaseFolder");
    std::fs::create_dir_all(&real_dir).expect("real dir");
    let platform = std::sync::Arc::new(TestServicePlatform::new("Case check", "a1b2c3d4e5f60718"));
    let (svc_home, service) = make_sync_service(&root, "realcase", platform);
    let exact_str = real_dir.to_string_lossy().into_owned();
    service
        .configure(Some(exact_str.clone()), vec![SyncCategory::Todos], Vec::new())
        .expect("configure exact");
    assert_eq!(service.run_round_blocking().expect("sync exact").phase, SyncPhase::Idle);
    assert!(base::load_state(&svc_home.join(base::DIR_NAME)).synced_once);

    let flipped_str = if exact_str.contains("MixedCaseFolder") {
        exact_str.replace("MixedCaseFolder", "mixedcasefolder")
    } else {
        exact_str.clone()
    };
    if std::path::Path::new(&flipped_str).is_dir() {
        let same_inode = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let m1 = std::fs::metadata(&exact_str).expect("m1");
                let m2 = std::fs::metadata(&flipped_str).expect("m2");
                (m1.dev(), m1.ino()) == (m2.dev(), m2.ino())
            }
            #[cfg(not(unix))]
            {
                std::fs::canonicalize(&exact_str).ok() == std::fs::canonicalize(&flipped_str).ok()
            }
        };
        if same_inode {
            service
                .configure(
                    Some(flipped_str),
                    vec![SyncCategory::Todos, SyncCategory::Links],
                    Vec::new(),
                )
                .expect("reconfigure same directory with different case");
            assert!(
                base::load_state(&svc_home.join(base::DIR_NAME)).synced_once,
                "same underlying directory on a case-insensitive volume must keep sync-state"
            );
        }
    }
}

#[test]
fn unreadable_sync_state_stops_the_round_and_folder_identity_decides_whether_two_paths_are_one() {
    use crate::sync::target::{may_be_same_target, same_target, FolderIds};

    let root = temp("crypto-state-unreadable");
    let folder = root.join("cloud");
    std::fs::create_dir_all(&folder).expect("cloud");
    let platform = std::sync::Arc::new(TestServicePlatform::new("Private note", "a1b2c3d4e5f60718"));
    let (home, service) = make_sync_service(&root, "state", platform);
    service
        .configure(Some(folder.to_string_lossy().into_owned()), vec![SyncCategory::Todos], Vec::new())
        .expect("configure");
    std::fs::create_dir_all(home.join(base::DIR_NAME).join("state.json")).expect("block state file");
    assert_eq!(service.run_round_blocking().expect("round").phase, SyncPhase::Error);
    assert!(!folder.join("fuyu-sync").exists(), "nothing is uploaded while the record cannot be read");

    let other = root.join("other");
    std::fs::create_dir_all(&other).expect("other");
    let key = |path: &std::path::Path| crate::sync::target::folder_key(&path.to_string_lossy());
    let (one, two) = (key(&folder), key(&other));
    let flipped = one.replace("cloud", "CLOUD");
    let ids = FolderIds::probe([one.as_str(), two.as_str(), flipped.as_str()]);
    assert!(!same_target(&one, &two, &ids));
    assert_eq!(same_target(&one, &flipped, &ids), std::path::Path::new(&folder.to_string_lossy().replace("cloud", "CLOUD")).is_dir());
    assert!(may_be_same_target(&one, &flipped, &ids));
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink(&folder, &link).expect("link");
        let linked = key(&link);
        assert!(same_target(&one, &linked, &FolderIds::probe([one.as_str(), linked.as_str()])));
    }
}
