use super::{normalize_webdav_url, secret};
use crate::sync::config::{self, SyncBackendKind, SyncConfig, WebdavConfig};

#[test]
fn legacy_folder_config_loads_compatibly_and_webdav_config_never_writes_password() {
    let dir = std::env::temp_dir().join(format!("fuyu-sync-config-compat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(
        dir.join(config::FILE_NAME),
        r#"{"version":1,"folder":"/Users/demo/Sync","categories":["todos"],"optionalGroups":[]}"#,
    )
    .unwrap();
    let legacy = config::load(&dir).expect("config");
    assert_eq!(legacy.active_backend(), SyncBackendKind::Folder);

    let webdav_cfg = SyncConfig {
        version: 1,
        backend: Some(SyncBackendKind::Webdav),
        folder: legacy.folder.clone(),
        webdav: Some(WebdavConfig {
            url: "https://dav.jianguoyun.com/dav/我的坚果云".into(),
            username: "alice@example.com".into(),
        }),
        categories: legacy.categories.clone(),
        optional_groups: Vec::new(),
        plugin_secrets: false,
    }
    .normalized();
    config::save(&dir, &webdav_cfg).unwrap();
    let raw = std::fs::read_to_string(dir.join(config::FILE_NAME)).unwrap();
    assert!(!raw.contains("password"));
    let loaded = config::load(&dir).expect("config");
    assert_eq!(loaded.active_backend(), SyncBackendKind::Webdav);
    assert_eq!(loaded.webdav.as_ref().unwrap().url, "https://dav.jianguoyun.com/dav/我的坚果云/");

    secret::set_test_password_override(Some(None));
    assert!(!secret::has_password());
    secret::save_password("stored-app-secret").unwrap();
    assert!(secret::has_password());
    assert_eq!(secret::read_password().unwrap().as_deref(), Some("stored-app-secret"));

    let same_target = normalize_webdav_url("https://dav.jianguoyun.com/dav/我的坚果云").unwrap();
    let reused = crate::sync::engine::resolve_webdav_password_for_saved(
        loaded.webdav.as_ref(),
        &same_target,
        "alice@example.com",
        None,
    )
    .unwrap();
    assert_eq!(reused, "stored-app-secret");

    let other_host = normalize_webdav_url("https://evil.example.com/dav/").unwrap();
    let rejected = crate::sync::engine::resolve_webdav_password_for_saved(
        loaded.webdav.as_ref(),
        &other_host,
        "alice@example.com",
        None,
    )
    .unwrap_err();
    assert_eq!(rejected.code(), "sync.webdavNeedPassword");

    secret::delete_password().unwrap();
    assert!(!secret::has_password());
    secret::set_test_password_override(None);
}
