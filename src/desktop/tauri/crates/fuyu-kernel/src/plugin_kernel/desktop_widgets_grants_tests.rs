use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "fuyu-dw-grants-{}-{}-{id}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn grant_store_persists_revokes_and_rejects_invalid_ids() {
    let dir = scratch("store");
    let path = dir.join(GRANTS_FILE_NAME);
    let mut store = GrantStore::load(path.clone());
    assert!(!store.is_granted("@fuyu/demo"));
    assert!(store.set("not a plugin id!", true, 100).is_err());

    let added = store.set("@fuyu/demo", true, 1234).unwrap();
    assert_eq!(
        added,
        Some(PluginDesktopWidgetGrant {
            plugin_id: "@fuyu/demo".to_owned(),
            updated_at: 1234,
        })
    );
    assert!(store.is_granted("@fuyu/demo"));

    let reloaded = GrantStore::load(path);
    assert!(reloaded.is_granted("@fuyu/demo"));
    assert_eq!(reloaded.list().len(), 1);

    assert!(store.clear("@fuyu/demo").unwrap());
    assert!(!store.is_granted("@fuyu/demo"));
    assert!(!store.clear("@fuyu/demo").unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn prompt_coordinator_deduplicates_per_plugin_serializes_queue_and_enforces_injectable_clock_cooldown() {
    let dir = scratch("cooldown");
    let path = dir.join(GRANTS_FILE_NAME);
    let mut store = GrantStore::load(path.clone());
    let mut coord = GrantPromptCoordinator::new();
    let cooldown = 300_000_i64;
    let mut now = 1_000_000_i64;

    let first = coord.begin(&store, "@ann/a", "Plugin A".into(), true, now, cooldown);
    let req_a = match first {
        BeginPromptOutcome::ShowNow(p) => p.request_id,
        other => panic!("expected ShowNow, got {other:?}"),
    };

    assert_eq!(
        coord.begin(&store, "@ann/a", "Plugin A".into(), true, now, cooldown),
        BeginPromptOutcome::AlreadyPending
    );

    let second = coord.begin(&store, "@ann/b", "Plugin B".into(), true, now, cooldown);
    let req_b = match second {
        BeginPromptOutcome::Queued { request_id } => request_id,
        other => panic!("expected Queued, got {other:?}"),
    };
    assert_eq!(
        coord.begin(&store, "@ann/b", "Plugin B".into(), true, now, cooldown),
        BeginPromptOutcome::AlreadyPending
    );

    now += 5_000;
    let next = coord.finish(&mut store, "@ann/a", req_a, false, now).unwrap();
    assert_eq!(next.as_ref().map(|p| p.request_id), Some(req_b));

    assert_eq!(
        coord.begin(&store, "@ann/a", "Plugin A".into(), true, now + 10_000, cooldown),
        BeginPromptOutcome::Cooldown { retry_after_ms: cooldown - 10_000 }
    );

    let reloaded = GrantStore::load(path);
    assert_eq!(
        reloaded.cooldown_remaining_ms("@ann/a", now + 10_000, cooldown),
        Some(cooldown - 10_000)
    );
    assert_eq!(
        reloaded.cooldown_remaining_ms("@ann/a", now + cooldown, cooldown),
        None
    );

    let after_b = coord.finish(&mut store, "@ann/b", req_b, true, now + 20_000).unwrap();
    assert!(after_b.is_none());
    assert_eq!(
        coord.begin(&store, "@ann/b", "Plugin B".into(), true, now + 20_000, cooldown),
        BeginPromptOutcome::AlreadyGranted
    );

    let retry_a = coord.begin(&store, "@ann/a", "Plugin A".into(), true, now + cooldown, cooldown);
    assert!(matches!(retry_a, BeginPromptOutcome::ShowNow(_)));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn setting_grant_explicitly_clears_denial_cooldown() {
    let dir = scratch("grant-clears-deny");
    let mut store = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    store.record_denial("@ann/a", 10_000).unwrap();
    assert!(store.cooldown_remaining_ms("@ann/a", 20_000, DENY_COOLDOWN_MS).is_some());

    store.set("@ann/a", true, 25_000).unwrap();
    assert!(store.is_granted("@ann/a"));
    assert!(store.cooldown_remaining_ms("@ann/a", 25_000, DENY_COOLDOWN_MS).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn window_authorization_blocks_plugin_windows_and_limits_main_granting() {
    assert!(authorize_settings_window("main").is_ok());
    assert!(authorize_settings_window("settings").is_ok());
    assert!(authorize_settings_window("desktop-widgets").is_ok());
    assert!(authorize_settings_window("desktop-widgets-0").is_ok());
    assert!(authorize_settings_window("plugin-window-demo").is_err());
    assert!(authorize_settings_window("side-left").is_err());

    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("settings", false).is_ok());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("desktop-widgets-0", false).is_err());
    assert!(authorize_grant_window("plugin-window-demo", false).is_err());

    assert!(authorize_read_window("settings").is_ok());
    assert!(authorize_read_window("main").is_ok());
    assert!(authorize_read_window("plugin-window-demo").is_err());
}

#[test]
fn confirm_prompt_text_adapts_to_locale() {
    let (zh_title, zh_body, zh_ok, zh_no) = confirm_add_text("zh-CN", "示例组件");
    assert_eq!(zh_title, "放到桌面");
    assert!(zh_body.contains("示例组件"));
    assert_eq!((zh_ok.as_str(), zh_no.as_str()), ("允许", "拒绝"));

    let (en_title, en_body, en_ok, en_no) = confirm_add_text("en", "Demo Widget");
    assert_eq!(en_title, "Place on Desktop");
    assert!(en_body.contains("Demo Widget"));
    assert_eq!((en_ok.as_str(), en_no.as_str()), ("Allow", "Deny"));
}

#[test]
fn payload_validation_rejects_oversized_config_and_oversized_layout() {
    let big_config = "x".repeat(MAX_WIDGET_CONFIG_BYTES + 10);
    let raw_big_cfg = format!(
        r#"{{"enabled":true,"widgets":[{{"id":"c1","config":{{"blob":"{big_config}"}}}}]}}"#
    );
    assert!(matches!(
        validate_desktop_widgets_payload(&raw_big_cfg),
        Err(PayloadSizeError::ConfigTooLarge { .. })
    ));

    let pad = "a".repeat(14 * 1024);
    let items: Vec<String> = (0..22)
        .map(|i| format!(r#"{{"id":"c{i}","config":{{"pad":"{pad}"}}}}"#))
        .collect();
    let raw_big_layout = format!(r#"{{"enabled":true,"widgets":[{}]}}"#, items.join(","));
    assert!(matches!(
        validate_desktop_widgets_payload(&raw_big_layout),
        Err(PayloadSizeError::LayoutTooLarge { .. })
    ));
}

#[test]
fn headless_read_and_cas_mutate_bootstrap_and_detect_conflicts() {
    let dir = scratch("cas");
    assert_eq!(read_desktop_widgets_in(&dir).unwrap(), None);

    let conflict_missing = {
        let _guard = settings_file::lock();
        mutate_desktop_widgets_unlocked(
            &dir,
            None,
            Some(r#"{"enabled":true}"#.to_owned()),
            r#"{"enabled":false}"#.to_owned(),
            true,
        )
        .unwrap()
    };
    assert!(conflict_missing.conflict);
    assert_eq!(conflict_missing.current, None);
    assert!(!dir.join(settings_file::FILE_NAME).exists());

    let first = {
        let _guard = settings_file::lock();
        mutate_desktop_widgets_unlocked(
            &dir,
            None,
            None,
            r#"{"enabled":true,"widgets":[]}"#.to_owned(),
            true,
        )
        .unwrap()
    };
    assert!(!first.conflict);
    assert_eq!(first.current.as_deref(), Some(r#"{"enabled":true,"widgets":[]}"#));
    assert!(first.written.is_some());
    assert_eq!(
        read_desktop_widgets_in(&dir).unwrap().as_deref(),
        Some(r#"{"enabled":true,"widgets":[]}"#)
    );

    let stale = {
        let _guard = settings_file::lock();
        mutate_desktop_widgets_unlocked(
            &dir,
            None,
            None,
            r#"{"enabled":false,"widgets":[]}"#.to_owned(),
            true,
        )
        .unwrap()
    };
    assert!(stale.conflict);
    assert_eq!(stale.current.as_deref(), Some(r#"{"enabled":true,"widgets":[]}"#));

    let forced = {
        let _guard = settings_file::lock();
        mutate_desktop_widgets_unlocked(
            &dir,
            None,
            None,
            r#"{"enabled":false,"widgets":[]}"#.to_owned(),
            false,
        )
        .unwrap()
    };
    assert!(!forced.conflict);
    assert_eq!(forced.current.as_deref(), Some(r#"{"enabled":false,"widgets":[]}"#));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn remove_plugin_widgets_cleans_uninstalled_plugin_cards_without_touching_others() {
    let dir = scratch("uninstall-clean");
    let initial = r#"{"enabled":true,"widgets":[{"id":"todos","size":"m","x":16,"y":16},{"id":"card","pluginId":"@ann/a","size":"s","x":32,"y":32},{"id":"card#2","widgetId":"card","pluginId":"@ann/a","size":"s","x":64,"y":64},{"id":"other","pluginId":"@ann/b","size":"s","x":96,"y":96}]}"#;
    {
        let _guard = settings_file::lock();
        mutate_desktop_widgets_unlocked(&dir, None, None, initial.to_owned(), false).unwrap();
    }

    let (removed, outcome) = {
        let _guard = settings_file::lock();
        remove_plugin_widgets_unlocked(&dir, None, "@ann/a").unwrap()
    };
    assert_eq!(removed, 2);
    assert!(outcome.written.is_some());
    let stored = read_desktop_widgets_in(&dir).unwrap().unwrap();
    let parsed: Value = serde_json::from_str(&stored).unwrap();
    let ids: Vec<&str> = parsed["widgets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["todos", "other"]);
    let _ = fs::remove_dir_all(&dir);
}
