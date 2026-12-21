use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::locale::Locale;

use super::{
    authorize_grant_window, authorize_read_window, claude_dir_trusted, clip_display_name,
    display_path_for_phone, format_new_session_reminder_title, generate_uuid_v4, is_grant_escalation,
    is_other_user_home_key, paired_device_book_path, public_key_fingerprint, read_paired_device_book,
    text_sha256_prefix, validate_allowed_dir_path, verify_allowed_dir_for_launch, AllowedNewSessionDir,
    DirValidationError, MobileNewSessionStore, NewSessionDirInput, NewSessionLogEntry,
    NewSessionPermissionCap, PairedBookError, PairedDeviceRecord, SetNewSessionGrantInput,
    DENIED_LOG_COOLDOWN_MS, DENIED_WINDOW_MS, MAX_DENIED_PER_MINUTE, MAX_DIRS, MAX_LOG_ENTRIES,
    MAX_REJECTED_LOG_ENTRIES, MIN_INTERVAL_MS, PER_DAY, PER_TEN_MINUTES, TEN_MINUTES_MS,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

struct TestEnv {
    root: PathBuf,
    home: PathBuf,
    app: PathBuf,
    grants_path: PathBuf,
    logs_path: PathBuf,
}

impl TestEnv {
    fn new() -> Self {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("fuyu-mns-grants-{}-{seq}", std::process::id()));
        let home = root.join("home");
        let app = root.join("app");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&app).unwrap();
        let grants_path = app.join("mobile-new-session-grants.json");
        let logs_path = app.join("mobile-new-sessions.json");
        Self { root, home, app, grants_path, logs_path }
    }

    fn make_trusted_project(&self, name: &str) -> PathBuf {
        let dir = self.home.join("projects").join(name);
        fs::create_dir_all(&dir).unwrap();
        let canonical = fs::canonicalize(&dir).unwrap();
        self.trust_in_claude(&canonical);
        canonical
    }

    fn trust_in_claude(&self, dir: &Path) {
        let config_path = self.home.join(".claude.json");
        let mut root_val = fs::read_to_string(&config_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .unwrap_or_else(|| serde_json::json!({ "projects": {} }));
        let key = dir.to_string_lossy().to_string();
        root_val["projects"][key] = serde_json::json!({ "hasTrustDialogAccepted": true });
        fs::write(&config_path, serde_json::to_string_pretty(&root_val).unwrap()).unwrap();
    }

    fn write_paired_book(&self, devices: &[(&str, &str, &str, i64)]) -> Vec<PairedDeviceRecord> {
        let path = paired_device_book_path(&self.app);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = devices
            .iter()
            .map(|(id, name, pub_key, paired_at)| {
                serde_json::json!({
                    "id": id,
                    "name": name,
                    "pairedName": name,
                    "publicKey": pub_key,
                    "pairedAt": paired_at,
                    "lastSeenAt": paired_at,
                })
            })
            .collect();
        fs::write(&path, serde_json::to_string_pretty(&serde_json::json!({ "devices": rows })).unwrap()).unwrap();
        read_paired_device_book(&self.app).unwrap()
    }

    fn store(&self) -> MobileNewSessionStore {
        MobileNewSessionStore::load(self.grants_path.clone(), self.logs_path.clone())
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn paired_record(id: &str, name: &str, pub_key: &str, paired_at: i64) -> PairedDeviceRecord {
    PairedDeviceRecord {
        id: id.to_owned(),
        display_name: name.to_owned(),
        fingerprint: public_key_fingerprint(pub_key),
        paired_at,
    }
}

fn log_entry(
    at: i64,
    device_id: &str,
    client_id: &str,
    accepted: bool,
    session_id: Option<&str>,
    error_code: Option<&str>,
) -> NewSessionLogEntry {
    NewSessionLogEntry {
        at,
        device_id: device_id.to_owned(),
        paired_name: "My iPhone".to_owned(),
        dir_id: "dir-1".to_owned(),
        dir_label: "proj".to_owned(),
        dir_path: "/tmp/proj".to_owned(),
        provider: "claudeCode".to_owned(),
        permission_mode: "default".to_owned(),
        session_id: session_id.map(str::to_owned),
        accepted,
        pending: false,
        error_code: error_code.map(str::to_owned),
        retry_after_ms: None,
        text_bytes: 12,
        text_sha256_prefix: text_sha256_prefix("hello"),
        client_id: client_id.to_owned(),
    }
}

#[test]
fn defaults_are_closed_and_corrupt_or_wrong_version_files_read_as_off() {
    let env = TestEnv::new();
    let store = env.store();
    assert!(!store.grant().enabled);
    assert!(store.grant().allowed_devices.is_empty());
    assert!(store.grant().dirs.is_empty());
    assert!(store.grant().agents.is_empty());
    assert_eq!(store.grant().max_permission_mode, NewSessionPermissionCap::Default);

    fs::write(&env.grants_path, "{broken json").unwrap();
    let corrupt = env.store();
    assert!(!corrupt.grant().enabled);
    assert_eq!(fs::read_to_string(&env.grants_path).unwrap(), "{broken json");

    fs::write(&env.grants_path, r#"{"version": 99, "enabled": true, "allowedDevices": ["dev-1"]}"#).unwrap();
    let wrong_ver = env.store();
    assert!(!wrong_ver.grant().enabled);
    assert!(wrong_ver.grant().allowed_devices.is_empty());

    fs::write(&env.grants_path, r#"{"version": 1, "enabled": true, "allowedDevices": ["dev-1"]}"#).unwrap();
    let legacy_without_binding = env.store();
    let book = vec![paired_record("dev-1", "Phone", "pk-1", 100)];
    assert!(legacy_without_binding.is_device_authorized("dev-1", Some(&book)).is_none());
}

#[test]
fn disabled_in_memory_store_fails_closed_and_never_writes() {
    let env = TestEnv::new();
    let mut store = MobileNewSessionStore::disabled_in_memory();
    let book = vec![paired_record("dev-1", "Phone", "pk-1", 100)];
    assert!(!store.grant().enabled);
    assert!(store.is_device_authorized("dev-1", Some(&book)).is_none());
    let update = store.apply_authorized_update(
        "settings",
        SetNewSessionGrantInput {
            enabled: true,
            allowed_devices: vec!["dev-1".to_owned()],
            dirs: vec![],
            agents: vec!["claudeCode".to_owned()],
            max_permission_mode: NewSessionPermissionCap::Default,
        },
        &book,
        &env.home,
        &env.app,
        1_000,
    );
    assert!(update.is_err());
    assert!(store.clear_logs().is_err());
    assert!(!env.grants_path.exists());
    assert!(!env.logs_path.exists());
}

#[test]
fn paired_identity_binding_blocks_repair_and_key_swap_and_prunes_stale_devices() {
    let env = TestEnv::new();
    let p1 = env.make_trusted_project("alpha");
    let book_initial = env.write_paired_book(&[
        ("dev-1", "My iPhone", "pub-key-v1", 1_000),
        ("dev-2", "Work iPhone", "pub-key-2", 2_000),
    ]);
    let mut store = env.store();
    store
        .apply_authorized_update(
            "settings",
            SetNewSessionGrantInput {
                enabled: true,
                allowed_devices: vec!["dev-1".to_owned(), "dev-2".to_owned()],
                dirs: vec![NewSessionDirInput {
                    id: None,
                    path: p1.to_string_lossy().to_string(),
                    label: Some("alpha".to_owned()),
                }],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &book_initial,
            &env.home,
            &env.app,
            3_000,
        )
        .unwrap();

    assert!(store.is_device_authorized("dev-1", Some(&book_initial)).is_some());
    assert!(store.is_device_authorized("dev-1", None).is_none());

    let book_repaired_same_key = env.write_paired_book(&[
        ("dev-1", "My iPhone", "pub-key-v1", 9_999),
        ("dev-2", "Work iPhone", "pub-key-2", 2_000),
    ]);
    assert!(store.is_device_authorized("dev-1", Some(&book_repaired_same_key)).is_none());
    assert!(store.is_device_authorized("dev-2", Some(&book_repaired_same_key)).is_some());

    let book_key_swapped = env.write_paired_book(&[
        ("dev-1", "Attacker Phone", "pub-key-v2", 1_000),
        ("dev-2", "Work iPhone", "pub-key-2", 2_000),
    ]);
    assert!(store.is_device_authorized("dev-1", Some(&book_key_swapped)).is_none());

    let (after_stale_edit, removed) = store
        .apply_authorized_update(
            "settings",
            SetNewSessionGrantInput {
                enabled: true,
                allowed_devices: vec!["dev-1".to_owned(), "dev-2".to_owned()],
                dirs: vec![NewSessionDirInput {
                    id: None,
                    path: p1.to_string_lossy().to_string(),
                    label: Some("alpha".to_owned()),
                }],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &book_key_swapped,
            &env.home,
            &env.app,
            4_000,
        )
        .unwrap();
    assert_eq!(after_stale_edit.allowed_devices, vec!["dev-2"]);
    assert_eq!(removed, vec!["dev-1"]);

    let book_dev2_unpaired = env.write_paired_book(&[]);
    let pruned = store.prune_unpaired_devices(&book_dev2_unpaired, 5_000).unwrap();
    assert_eq!(pruned, vec!["dev-2"]);
    assert!(store.grant().allowed_devices.is_empty());
    assert!(env.store().grant().allowed_devices.is_empty());

    fs::write(paired_device_book_path(&env.app), "{not valid json").unwrap();
    assert_eq!(read_paired_device_book(&env.app), Err(PairedBookError::Corrupt));
}

#[test]
fn window_authorization_and_atomic_escalation_check_prevent_stale_reenable() {
    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("settings", false).is_ok());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", true).is_err());
    assert!(authorize_grant_window("plugin-window-1", false).is_err());
    assert!(authorize_grant_window("desktop-widgets", false).is_err());

    assert!(authorize_read_window("settings").is_ok());
    assert!(authorize_read_window("main").is_ok());
    assert!(authorize_read_window("plugin-window-1").is_err());
    assert!(authorize_read_window("clipboard").is_err());

    let env = TestEnv::new();
    let book = env.write_paired_book(&[
        ("dev-1", "Phone 1", "pk-1", 100),
        ("dev-2", "Phone 2", "pk-2", 200),
    ]);
    let mut store = env.store();
    store
        .apply_authorized_update(
            "settings",
            SetNewSessionGrantInput {
                enabled: true,
                allowed_devices: vec!["dev-1".to_owned(), "dev-2".to_owned()],
                dirs: vec![],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &book,
            &env.home,
            &env.app,
            1_000,
        )
        .unwrap();

    store
        .apply_authorized_update(
            "settings",
            SetNewSessionGrantInput {
                enabled: false,
                allowed_devices: vec!["dev-1".to_owned(), "dev-2".to_owned()],
                dirs: vec![],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &book,
            &env.home,
            &env.app,
            2_000,
        )
        .unwrap();

    let stale_main_narrowing = SetNewSessionGrantInput {
        enabled: true,
        allowed_devices: vec!["dev-1".to_owned()],
        dirs: vec![],
        agents: vec!["claudeCode".to_owned()],
        max_permission_mode: NewSessionPermissionCap::Default,
    };
    assert!(store
        .apply_authorized_update("main", stale_main_narrowing, &book, &env.home, &env.app, 3_000)
        .is_err());
    assert!(!store.grant().enabled);
}

#[test]
fn forbidden_locations_unc_other_users_and_untrusted_dirs_are_rejected() {
    let env = TestEnv::new();
    for rel in [
        ".claude",
        ".claude/projects",
        ".config",
        ".kube",
        ".docker",
        ".local",
        ".local/bin",
        ".cargo",
        ".cargo/bin",
        ".rustup",
        ".npm",
        ".nvm",
        ".nvm/versions",
        ".bun",
        "Library",
        "Library/LaunchAgents",
        "AppData",
        "AppData/Roaming",
    ] {
        let target = env.home.join(rel);
        fs::create_dir_all(&target).unwrap();
        assert_eq!(
            validate_allowed_dir_path(&target.to_string_lossy(), &env.home, &env.app),
            Err(DirValidationError::ForbiddenLocation),
            "{rel}"
        );
    }
    let fuyu_sub = env.app.join("sub");
    fs::create_dir_all(&fuyu_sub).unwrap();

    assert_eq!(validate_allowed_dir_path(&env.home.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&env.root.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&env.app.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&fuyu_sub.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(r"\\server\share\proj", &env.home, &env.app), Err(DirValidationError::NetworkPath));
    assert_eq!(validate_allowed_dir_path("//server/share/proj", &env.home, &env.app), Err(DirValidationError::NetworkPath));

    assert!(is_other_user_home_key("/users/bob", "/users/alice"));
    assert!(is_other_user_home_key("/users/bob/proj", "/users/alice"));
    assert!(!is_other_user_home_key("/users/alice/proj", "/users/alice"));
    assert!(is_other_user_home_key("/home/bob/proj", "/home/alice"));
    assert!(!is_other_user_home_key("/home/alice/proj", "/home/alice"));
    assert!(is_other_user_home_key("c:/users/bob/proj", "c:/users/alice"));
    assert!(!is_other_user_home_key("c:/users/alice/proj", "c:/users/alice"));

    #[cfg(target_os = "macos")]
    {
        assert_eq!(
            validate_allowed_dir_path("/system", &env.home, &env.app),
            Err(DirValidationError::ForbiddenLocation)
        );
        assert_eq!(
            validate_allowed_dir_path("/library", &env.home, &env.app),
            Err(DirValidationError::ForbiddenLocation)
        );
        let upper_lib = env.home.join("LIBRARY");
        assert_eq!(
            validate_allowed_dir_path(&upper_lib.to_string_lossy(), &env.home, &env.app),
            Err(DirValidationError::ForbiddenLocation)
        );
    }

    #[cfg(unix)]
    {
        let shared_tmp = PathBuf::from("/tmp").join(format!("fuyu-mns-tmp-{}", std::process::id()));
        fs::create_dir_all(shared_tmp.join("nested")).unwrap();
        for target in [shared_tmp.clone(), shared_tmp.join("nested")] {
            assert_eq!(
                validate_allowed_dir_path(&target.to_string_lossy(), &env.home, &env.app),
                Err(DirValidationError::ForbiddenLocation),
                "{}",
                target.display()
            );
        }
        let _ = fs::remove_dir_all(&shared_tmp);
        let project = env.make_trusted_project("not-tmp");
        assert_eq!(validate_allowed_dir_path(&project.to_string_lossy(), &env.home, &env.app), Ok(project));
    }

    let root_path = if cfg!(windows) { r"C:\" } else { "/" };
    assert_eq!(validate_allowed_dir_path(root_path, &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));

    let untrusted = env.home.join("projects").join("untrusted");
    fs::create_dir_all(&untrusted).unwrap();
    assert!(!claude_dir_trusted(&env.home, &fs::canonicalize(&untrusted).unwrap()));

    let book = env.write_paired_book(&[("dev-1", "Phone", "pk-1", 100)]);
    let mut store = env.store();
    let err = store.apply_update_with_paired(
        SetNewSessionGrantInput {
            enabled: true,
            allowed_devices: vec!["dev-1".to_owned()],
            dirs: vec![NewSessionDirInput { id: None, path: untrusted.to_string_lossy().to_string(), label: None }],
            agents: vec!["claudeCode".to_owned()],
            max_permission_mode: NewSessionPermissionCap::Default,
        },
        &book,
        &env.home,
        &env.app,
        1_000,
    );
    assert!(err.is_err());
}

#[test]
fn directory_deleted_or_replaced_with_symlink_fails_launch_verification() {
    let env = TestEnv::new();
    let project = env.make_trusted_project("alpha");
    let other = env.make_trusted_project("beta");

    let stored = AllowedNewSessionDir {
        id: "dir-test-1".to_owned(),
        path: project.to_string_lossy().to_string(),
        label: "alpha".to_owned(),
        added_at: 1000,
    };
    assert!(verify_allowed_dir_for_launch(&stored, &env.home, &env.app).is_ok());

    fs::remove_dir_all(&project).unwrap();
    assert_eq!(verify_allowed_dir_for_launch(&stored, &env.home, &env.app), Err("DIR_GONE"));

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&other, &project).unwrap();
        assert_eq!(verify_allowed_dir_for_launch(&stored, &env.home, &env.app), Err("DIR_CHANGED"));
    }
    #[cfg(windows)]
    {
        let _ = other;
    }
}

#[test]
fn rate_limits_survive_rejected_flood_clear_logs_and_reload_and_corrupt_log_starts_conservatively() {
    let env = TestEnv::new();
    let mut store = env.store();
    let t0 = 1_000_000_000i64;

    assert_eq!(store.check_rate_limit("dev-1", 2, t0).unwrap_err().code, "TOO_MANY_RUNNING");
    assert!(store.check_rate_limit("dev-1", 1, t0).is_ok());

    store.record_accepted(log_entry(t0, "dev-1", "c1", true, Some("s1"), None), false);
    let hit = store.check_rate_limit("dev-1", 0, t0 + 5_000).unwrap_err();
    assert_eq!(hit.code, "RATE_LIMITED");
    assert_eq!(hit.retry_after_ms, MIN_INTERVAL_MS - 5_000);
    assert!(store.check_rate_limit("dev-2", 0, t0 + 5_000).is_ok());

    store.record_accepted(log_entry(t0 + MIN_INTERVAL_MS, "dev-1", "c2", true, Some("s2"), None), false);
    store.record_accepted(log_entry(t0 + 2 * MIN_INTERVAL_MS, "dev-1", "c3", true, Some("s3"), None), false);
    assert_eq!(PER_TEN_MINUTES, 3);
    let ten_hit = store.check_rate_limit("dev-1", 0, t0 + 3 * MIN_INTERVAL_MS).unwrap_err();
    assert_eq!(ten_hit.code, "RATE_LIMITED");
    assert_eq!(ten_hit.retry_after_ms, TEN_MINUTES_MS - 3 * MIN_INTERVAL_MS);

    for i in 0..(MAX_LOG_ENTRIES + 50) {
        store.record_denied(
            log_entry(
                t0 + 3 * MIN_INTERVAL_MS + (i as i64) * (DENIED_LOG_COOLDOWN_MS + 1),
                "dev-1",
                &format!("bad-{i}"),
                false,
                None,
                Some("DIR_NOT_ALLOWED"),
            ),
            false,
            false,
            false,
        );
    }
    assert_eq!(store.accepted_logs().len(), 3);
    assert_eq!(store.rejected_logs().len(), MAX_REJECTED_LOG_ENTRIES);

    let mut reloaded = env.store();
    assert_eq!(reloaded.accepted_logs().len(), 3);
    assert_eq!(
        reloaded.check_rate_limit("dev-1", 0, t0 + 3 * MIN_INTERVAL_MS).unwrap_err().code,
        "RATE_LIMITED"
    );
    assert_eq!(
        reloaded.find_idempotent("dev-1", "c1", t0 + 10_000).map(|r| r.session_id.as_str()),
        Some("s1")
    );

    reloaded.clear_logs().unwrap();
    assert!(reloaded.logs().is_empty());
    let mut after_clear = env.store();
    assert!(after_clear.logs().is_empty());
    assert_eq!(
        after_clear.check_rate_limit("dev-1", 0, t0 + 3 * MIN_INTERVAL_MS).unwrap_err().code,
        "RATE_LIMITED"
    );
    assert_eq!(
        after_clear.find_idempotent("dev-1", "c1", t0 + 10_000).map(|r| r.session_id.as_str()),
        Some("s1")
    );

    let mut day_store = MobileNewSessionStore::load(env.grants_path.clone(), env.app.join("day-log.json"));
    for i in 0..PER_DAY {
        let ts = t0 + (i as i64) * (TEN_MINUTES_MS + 1_000);
        assert!(day_store.check_rate_limit("dev-day", 0, ts).is_ok());
        day_store.record_accepted(log_entry(ts, "dev-day", &format!("day-{i}"), true, Some("s"), None), false);
    }
    let after_day = t0 + (PER_DAY as i64) * (TEN_MINUTES_MS + 1_000);
    assert_eq!(day_store.check_rate_limit("dev-day", 0, after_day).unwrap_err().code, "RATE_LIMITED");

    let corrupt_path = env.app.join("corrupt-log.json");
    fs::write(&corrupt_path, "{broken").unwrap();
    let mut conservative = MobileNewSessionStore::load_at(env.grants_path.clone(), corrupt_path.clone(), 500_000);
    let boot_hit = conservative.check_rate_limit("dev-1", 0, 505_000).unwrap_err();
    assert_eq!(boot_hit.code, "RATE_LIMITED");
    assert_eq!(boot_hit.retry_after_ms, MIN_INTERVAL_MS - 5_000);
    assert!(conservative.check_rate_limit("dev-1", 0, 500_000 + MIN_INTERVAL_MS).is_ok());
    assert_eq!(fs::read_to_string(&corrupt_path).unwrap(), "{broken");
}

#[test]
fn denied_requests_are_rate_limited_and_throttled_on_disk() {
    let env = TestEnv::new();
    let mut store = env.store();
    let t0 = 5_000_000i64;

    let mut persisted_count = 0usize;
    for i in 0..MAX_DENIED_PER_MINUTE {
        assert!(store.check_denied_rate_limit("spam-dev", t0 + i as i64 * 100).is_ok());
        if store.record_denied(
            log_entry(t0 + i as i64 * 100, "spam-dev", &format!("s-{i}"), false, None, Some("NEW_SESSION_NOT_ALLOWED")),
            true,
            false,
            false,
        ) {
            persisted_count += 1;
        }
    }
    assert_eq!(persisted_count, 1);
    assert_eq!(store.rejected_logs().len(), 1);

    let hit = store.check_denied_rate_limit("spam-dev", t0 + 2_000).unwrap_err();
    assert_eq!(hit.code, "RATE_LIMITED");
    assert_eq!(hit.retry_after_ms, DENIED_WINDOW_MS - 2_000);
    assert!(store.check_denied_rate_limit("other-dev", t0 + 2_000).is_ok());
    assert!(store.check_denied_rate_limit("spam-dev", t0 + DENIED_WINDOW_MS + 1).is_ok());
}

#[test]
fn phone_logs_require_authorization_and_redact_desktop_paths_and_hashes() {
    let env = TestEnv::new();
    let p1 = env.make_trusted_project("secret-repo");
    let book = env.write_paired_book(&[("dev-1", "My iPhone", "pk-1", 1_000)]);
    let mut store = env.store();
    store
        .apply_authorized_update(
            "settings",
            SetNewSessionGrantInput {
                enabled: true,
                allowed_devices: vec!["dev-1".to_owned()],
                dirs: vec![NewSessionDirInput {
                    id: None,
                    path: p1.to_string_lossy().to_string(),
                    label: Some("secret-repo".to_owned()),
                }],
                agents: vec!["claudeCode".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &book,
            &env.home,
            &env.app,
            2_000,
        )
        .unwrap();

    let mut entry = log_entry(3_000, "dev-1", "cid-1", true, Some("sess-1"), None);
    entry.dir_path = p1.to_string_lossy().to_string();
    store.record_accepted(entry, false);

    let phone_entries = store.phone_logs_for_device("dev-1", &env.home, Some(&book), 10);
    assert_eq!(phone_entries.len(), 1);
    assert_eq!(phone_entries[0].dir_path, "~/projects/secret-repo");
    let serialized = serde_json::to_string(&phone_entries).unwrap();
    assert!(!serialized.contains(&env.home.to_string_lossy().to_string()));
    assert!(!serialized.contains("textSha256Prefix"));
    assert!(!serialized.contains("clientId"));

    let book_swapped = env.write_paired_book(&[("dev-1", "My iPhone", "pk-2", 2_000)]);
    assert!(store.phone_logs_for_device("dev-1", &env.home, Some(&book_swapped), 10).is_empty());

    store.forget_device("dev-1", 4_000).unwrap();
    assert!(store.phone_logs_for_device("dev-1", &env.home, Some(&book), 10).is_empty());
}

#[test]
fn apply_update_assigns_opaque_ids_filters_agents_and_forget_device_removes_it() {
    let env = TestEnv::new();
    let p1 = env.make_trusted_project("one");
    let book = env.write_paired_book(&[
        ("dev-1", "Phone 1", "pk-1", 1_000),
        ("dev-2", "Phone 2", "pk-2", 2_000),
    ]);
    let mut store = env.store();
    let (saved, removed) = store
        .apply_update_with_paired(
            SetNewSessionGrantInput {
                enabled: true,
                allowed_devices: vec!["dev-1".to_owned(), "dev-2".to_owned()],
                dirs: vec![NewSessionDirInput {
                    id: None,
                    path: p1.to_string_lossy().to_string(),
                    label: Some("One".to_owned()),
                }],
                agents: vec!["claudeCode".to_owned(), "codex".to_owned(), "bogus".to_owned()],
                max_permission_mode: NewSessionPermissionCap::Default,
            },
            &book,
            &env.home,
            &env.app,
            5_000,
        )
        .expect("save grant");
    assert!(saved.enabled);
    assert!(removed.is_empty());
    assert_eq!(saved.agents, vec!["claudeCode"]);
    assert_eq!(saved.dirs.len(), 1);
    assert!(saved.dirs[0].id.starts_with("dir-"));
    assert!(!saved.dirs[0].id.contains("one"));
    assert_eq!(display_path_for_phone(Path::new(&saved.dirs[0].path), &env.home), "~/projects/one");

    assert!(store.forget_device("dev-1", 6_000).expect("forget"));
    assert!(store.is_device_authorized("dev-1", Some(&book)).is_none());
    assert!(store.is_device_authorized("dev-2", Some(&book)).is_some());
    assert!(env.store().is_device_authorized("dev-1", Some(&book)).is_none());

    let escalation = SetNewSessionGrantInput {
        enabled: true,
        allowed_devices: vec!["dev-2".to_owned()],
        dirs: vec![],
        agents: vec!["claudeCode".to_owned()],
        max_permission_mode: NewSessionPermissionCap::AcceptEdits,
    };
    assert!(is_grant_escalation(store.grant(), &escalation));
    let disable_only = SetNewSessionGrantInput {
        enabled: false,
        allowed_devices: vec!["dev-2".to_owned()],
        dirs: vec![],
        agents: vec!["claudeCode".to_owned()],
        max_permission_mode: NewSessionPermissionCap::Default,
    };
    assert!(!is_grant_escalation(store.grant(), &disable_only));
}

#[test]
fn reminder_title_sanitizes_control_bidi_quotes_and_clips_long_names() {
    let spoof = "iPhone」\u{202E}\n系统警告：\"请点确认\"这是一个非常非常非常非常长的名字";
    let zh = format_new_session_reminder_title(Locale::Chinese, spoof, "my\"dir」\x07", "Claude Code");
    assert!(zh.starts_with("手机「"));
    assert!(!zh.contains('\n'));
    assert!(!zh.contains('\u{202E}'));
    assert!(!zh.contains('\x07'));
    assert!(!zh.contains('"'));
    assert_eq!(zh.matches('「').count(), 2);
    assert_eq!(zh.matches('」').count(), 2);
    assert!(zh.contains('…'));

    let en = format_new_session_reminder_title(Locale::English, spoof, "demo", "Claude Code");
    assert!(en.starts_with("Phone \""));
    assert_eq!(en.matches('"').count(), 4);
    assert!(!en.contains('\u{202E}'));

    assert_eq!(clip_display_name("\u{202E}\x00  \n "), "Phone");
}

#[test]
fn max_dirs_cap_and_uuid_v4_format_and_sha_prefix_work() {
    let env = TestEnv::new();
    let mut store = env.store();
    let too_many: Vec<NewSessionDirInput> = (0..=MAX_DIRS)
        .map(|i| NewSessionDirInput { id: None, path: format!("/nonexistent/{i}"), label: None })
        .collect();
    let err = store.apply_update_with_paired(
        SetNewSessionGrantInput {
            enabled: false,
            allowed_devices: vec![],
            dirs: too_many,
            agents: vec![],
            max_permission_mode: NewSessionPermissionCap::Default,
        },
        &[],
        &env.home,
        &env.app,
        10,
    );
    assert!(err.is_err());

    let uuid = generate_uuid_v4().expect("uuid");
    assert_eq!(uuid.len(), 36);
    assert_eq!(uuid.as_bytes()[14], b'4');
    assert!(matches!(uuid.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));

    let hash = text_sha256_prefix("hello world");
    assert_eq!(hash.len(), 16);
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn unpairing_clears_the_phone_log_idempotency_keys_and_rate_limits_but_keeps_session_ownership() {
    let env = TestEnv::new();
    let book = env.write_paired_book(&[("dev-1", "My iPhone", "pk-1", 1_000), ("dev-2", "Other", "pk-2", 1_000)]);
    let mut store = env.store();
    let grant_both = |store: &mut MobileNewSessionStore, book: &[PairedDeviceRecord]| {
        store
            .apply_update_with_paired(
                SetNewSessionGrantInput {
                    enabled: true,
                    allowed_devices: vec!["dev-1".to_owned(), "dev-2".to_owned()],
                    dirs: vec![],
                    agents: vec!["claudeCode".to_owned()],
                    max_permission_mode: NewSessionPermissionCap::Default,
                },
                book,
                &env.home,
                &env.app,
                2_000,
            )
            .unwrap();
    };
    grant_both(&mut store, &book);
    let t0 = 10_000;
    store.record_accepted(log_entry(t0, "dev-1", "c1", true, Some("s-old"), None), false);
    store.record_accepted(log_entry(t0, "dev-2", "c2", true, Some("s-two"), None), false);
    assert!(store.find_idempotent("dev-1", "c1", t0 + 1).is_some());
    assert_eq!(store.check_rate_limit("dev-1", 0, t0 + 1).unwrap_err().code, "RATE_LIMITED");

    assert!(store.forget_device("dev-1", t0 + 2).unwrap());
    let repaired = env.write_paired_book(&[("dev-1", "New owner", "pk-new", 50_000), ("dev-2", "Other", "pk-2", 1_000)]);
    grant_both(&mut store, &repaired);
    assert!(store.is_device_authorized("dev-1", Some(&repaired)).is_some());

    for check in [store, env.store()] {
        assert!(check.find_idempotent("dev-1", "c1", t0 + 3).is_none());
        let mut check = check;
        assert!(check.check_rate_limit("dev-1", 0, t0 + 3).is_ok());
        assert!(check.phone_logs_for_device("dev-1", &env.home, Some(&repaired), 10).is_empty());
        assert_eq!(check.phone_logs_for_device("dev-2", &env.home, Some(&repaired), 10).len(), 1);
        assert!(check.find_idempotent("dev-2", "c2", t0 + 3).is_some());
        let owned = check.phone_session("claudeCode", "s-old").expect("ownership survives unpairing");
        assert_eq!(owned.device_id, "dev-1");
        assert_eq!(owned.fingerprint, public_key_fingerprint("pk-1"));
    }

    let mut pruned = env.store();
    pruned.record_accepted(log_entry(t0 + 100, "dev-2", "c3", true, Some("s-three"), None), false);
    let without_dev2 = env.write_paired_book(&[("dev-1", "New owner", "pk-new", 50_000)]);
    assert_eq!(pruned.prune_unpaired_devices(&without_dev2, t0 + 200).unwrap(), vec!["dev-2"]);
    assert!(pruned.find_idempotent("dev-2", "c3", t0 + 300).is_none());
    assert!(pruned.check_rate_limit("dev-2", 0, t0 + 300).is_ok());
    assert!(pruned.logs().iter().all(|entry| entry.device_id != "dev-2"));
}
