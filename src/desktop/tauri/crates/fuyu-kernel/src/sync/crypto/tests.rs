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

fn fast_kdf() -> KdfStrength {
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

fn all_device_files_are_sealed(backend: &dyn Backend) -> bool {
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

    base::forget(&a.state);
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

struct TestServicePlatform {
    todos: std::sync::Arc<std::sync::Mutex<Value>>,
    webdav_password: std::sync::Mutex<Option<String>>,
    data_key: std::sync::Mutex<Option<DataKey>>,
    delete_pw_gate: Option<std::sync::Arc<DeletePwGate>>,
}

impl TestServicePlatform {
    fn new(secret_title: &str, device_id: &str) -> Self {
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
}

fn make_sync_service(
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
    assert_eq!(folder_a.target_key(), folder_b.target_key());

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
