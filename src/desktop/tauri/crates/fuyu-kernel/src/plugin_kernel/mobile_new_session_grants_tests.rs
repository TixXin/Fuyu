use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::{
    authorize_grant_window, authorize_read_window, claude_dir_trusted, display_path_for_phone, generate_uuid_v4,
    is_grant_escalation, text_sha256_prefix, validate_allowed_dir_path, verify_allowed_dir_for_launch,
    AllowedNewSessionDir, DirValidationError, MobileNewSessionStore, NewSessionDirInput, NewSessionLogEntry,
    NewSessionPermissionCap, SetNewSessionGrantInput, MAX_DIRS, MAX_LOG_ENTRIES, MIN_INTERVAL_MS, PER_DAY,
    PER_TEN_MINUTES, TEN_MINUTES_MS,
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

    fn store(&self) -> MobileNewSessionStore {
        MobileNewSessionStore::load(self.grants_path.clone(), self.logs_path.clone())
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn log_entry(at: i64, device_id: &str, client_id: &str, accepted: bool, session_id: Option<&str>, error_code: Option<&str>) -> NewSessionLogEntry {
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
}

#[test]
fn window_authorization_allows_only_settings_to_grant_and_main_only_to_revoke() {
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
}

#[test]
fn forbidden_locations_unc_and_untrusted_dirs_are_rejected() {
    let env = TestEnv::new();
    let claude_cfg = env.home.join(".claude");
    let nested_cfg = claude_cfg.join("projects");
    let fuyu_sub = env.app.join("sub");
    fs::create_dir_all(&nested_cfg).unwrap();
    fs::create_dir_all(&fuyu_sub).unwrap();

    assert_eq!(validate_allowed_dir_path(&env.home.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&env.root.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&claude_cfg.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&nested_cfg.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&env.app.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(&fuyu_sub.to_string_lossy(), &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));
    assert_eq!(validate_allowed_dir_path(r"\\server\share\proj", &env.home, &env.app), Err(DirValidationError::NetworkPath));
    assert_eq!(validate_allowed_dir_path("//server/share/proj", &env.home, &env.app), Err(DirValidationError::NetworkPath));

    let root_path = if cfg!(windows) { r"C:\" } else { "/" };
    assert_eq!(validate_allowed_dir_path(root_path, &env.home, &env.app), Err(DirValidationError::ForbiddenLocation));

    let untrusted = env.home.join("projects").join("untrusted");
    fs::create_dir_all(&untrusted).unwrap();
    assert!(!claude_dir_trusted(&env.home, &fs::canonicalize(&untrusted).unwrap()));

    let mut store = env.store();
    let err = store.apply_update(
        SetNewSessionGrantInput {
            enabled: true,
            allowed_devices: vec!["dev-1".to_owned()],
            dirs: vec![NewSessionDirInput { id: None, path: untrusted.to_string_lossy().to_string(), label: None }],
            agents: vec!["claudeCode".to_owned()],
            max_permission_mode: NewSessionPermissionCap::Default,
        },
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
fn rate_limits_and_concurrency_are_tracked_per_device_id_and_survive_reload() {
    let env = TestEnv::new();
    let mut store = env.store();
    let t0 = 1_000_000_000i64;

    assert_eq!(store.check_rate_limit("dev-1", 2, t0).unwrap_err().code, "TOO_MANY_RUNNING");
    assert!(store.check_rate_limit("dev-1", 1, t0).is_ok());

    store.record_attempt(log_entry(t0, "dev-1", "c1", true, Some("s1"), None), true);
    let hit = store.check_rate_limit("dev-1", 0, t0 + 5_000).unwrap_err();
    assert_eq!(hit.code, "RATE_LIMITED");
    assert_eq!(hit.retry_after_ms, MIN_INTERVAL_MS - 5_000);
    assert!(store.check_rate_limit("dev-2", 0, t0 + 5_000).is_ok());

    store.record_attempt(log_entry(t0 + MIN_INTERVAL_MS, "dev-1", "c2", true, Some("s2"), None), true);
    store.record_attempt(log_entry(t0 + 2 * MIN_INTERVAL_MS, "dev-1", "c3", true, Some("s3"), None), true);
    assert_eq!(PER_TEN_MINUTES, 3);
    let ten_hit = store.check_rate_limit("dev-1", 0, t0 + 3 * MIN_INTERVAL_MS).unwrap_err();
    assert_eq!(ten_hit.code, "RATE_LIMITED");
    assert_eq!(ten_hit.retry_after_ms, TEN_MINUTES_MS - 3 * MIN_INTERVAL_MS);

    let mut reloaded = env.store();
    assert_eq!(reloaded.check_rate_limit("dev-1", 0, t0 + 3 * MIN_INTERVAL_MS).unwrap_err().code, "RATE_LIMITED");

    let mut day_store = MobileNewSessionStore::load(env.grants_path.clone(), env.app.join("day-log.json"));
    for i in 0..PER_DAY {
        let ts = t0 + (i as i64) * (TEN_MINUTES_MS + 1_000);
        assert!(day_store.check_rate_limit("dev-day", 0, ts).is_ok());
        day_store.record_attempt(log_entry(ts, "dev-day", &format!("day-{i}"), true, Some("s"), None), true);
    }
    let after_day = t0 + (PER_DAY as i64) * (TEN_MINUTES_MS + 1_000);
    assert_eq!(day_store.check_rate_limit("dev-day", 0, after_day).unwrap_err().code, "RATE_LIMITED");
}

#[test]
fn idempotency_persists_across_reload_and_log_rolls_at_cap() {
    let env = TestEnv::new();
    let mut store = env.store();
    let now = 2_000_000_000i64;
    store.record_attempt(log_entry(now, "dev-1", "client-a", true, Some("sess-a"), None), true);

    let reloaded = env.store();
    let hit = reloaded.find_idempotent("dev-1", "client-a", now + 10_000).expect("idempotent hit");
    assert_eq!(hit.session_id.as_deref(), Some("sess-a"));
    assert!(reloaded.find_idempotent("dev-2", "client-a", now + 10_000).is_none());
    assert!(reloaded.find_idempotent("dev-1", "client-a", now + 25 * 60 * 60 * 1000).is_none());

    for i in 0..(MAX_LOG_ENTRIES + 25) {
        store.record_attempt(log_entry(now + i as i64, "dev-roll", &format!("c-{i}"), false, None, Some("RATE_LIMITED")), false);
    }
    assert_eq!(store.logs().len(), MAX_LOG_ENTRIES);
}

#[test]
fn apply_update_assigns_opaque_ids_filters_agents_and_forget_device_removes_it() {
    let env = TestEnv::new();
    let p1 = env.make_trusted_project("one");
    let mut store = env.store();
    let saved = store
        .apply_update(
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
            &env.home,
            &env.app,
            5_000,
        )
        .expect("save grant");
    assert!(saved.enabled);
    assert_eq!(saved.agents, vec!["claudeCode"]);
    assert_eq!(saved.dirs.len(), 1);
    assert!(saved.dirs[0].id.starts_with("dir-"));
    assert!(!saved.dirs[0].id.contains("one"));
    assert_eq!(display_path_for_phone(Path::new(&saved.dirs[0].path), &env.home), "~/projects/one");

    assert!(store.forget_device("dev-1", 6_000).expect("forget"));
    assert!(!store.is_device_allowed("dev-1"));
    assert!(store.is_device_allowed("dev-2"));
    assert!(!env.store().is_device_allowed("dev-1"));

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
fn max_dirs_cap_and_uuid_v4_format_and_sha_prefix_work() {
    let env = TestEnv::new();
    let mut store = env.store();
    let too_many: Vec<NewSessionDirInput> = (0..=MAX_DIRS)
        .map(|i| NewSessionDirInput { id: None, path: format!("/nonexistent/{i}"), label: None })
        .collect();
    let err = store.apply_update(
        SetNewSessionGrantInput {
            enabled: false,
            allowed_devices: vec![],
            dirs: too_many,
            agents: vec![],
            max_permission_mode: NewSessionPermissionCap::Default,
        },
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
