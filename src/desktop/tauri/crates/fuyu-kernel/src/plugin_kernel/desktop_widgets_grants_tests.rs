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

    let first = coord.begin(&store, "@ann/a", Some("Plugin A".into()), true, now, cooldown);
    let req_a = match first {
        BeginPromptOutcome::ShowNow(p) => p.request_id,
        other => panic!("expected ShowNow, got {other:?}"),
    };

    assert_eq!(
        coord.begin(&store, "@ann/a", Some("Plugin A".into()), true, now, cooldown),
        BeginPromptOutcome::AlreadyPending
    );

    let second = coord.begin(&store, "@ann/b", Some("Plugin B".into()), true, now, cooldown);
    let req_b = match second {
        BeginPromptOutcome::Queued { request_id } => request_id,
        other => panic!("expected Queued, got {other:?}"),
    };
    assert_eq!(
        coord.begin(&store, "@ann/b", Some("Plugin B".into()), true, now, cooldown),
        BeginPromptOutcome::AlreadyPending
    );

    now += 5_000;
    let (granted_a, next) = coord.finish(&mut store, "@ann/a", req_a, false, now).unwrap();
    assert!(!granted_a);
    assert_eq!(next.as_ref().map(|p| p.request_id), Some(req_b));

    assert_eq!(
        coord.begin(&store, "@ann/a", Some("Plugin A".into()), true, now + 10_000, cooldown),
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

    let (granted_b, after_b) = coord.finish(&mut store, "@ann/b", req_b, true, now + 20_000).unwrap();
    assert!(granted_b);
    assert!(after_b.is_none());
    assert_eq!(
        coord.begin(&store, "@ann/b", Some("Plugin B".into()), true, now + 20_000, cooldown),
        BeginPromptOutcome::AlreadyGranted
    );

    let retry_a = coord.begin(&store, "@ann/a", Some("Plugin A".into()), true, now + cooldown, cooldown);
    assert!(matches!(retry_a, BeginPromptOutcome::ShowNow(_)));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn setting_grant_explicitly_clears_denial_cooldown_while_revoke_and_toggle_off_record_cooldown() {
    let dir = scratch("grant-clears-deny");
    let mut store = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    store.record_denial("@ann/a", 10_000).unwrap();
    assert!(store.cooldown_remaining_ms("@ann/a", 20_000, DENY_COOLDOWN_MS).is_some());

    store.set("@ann/a", true, 25_000).unwrap();
    assert!(store.is_granted("@ann/a"));
    assert!(store.cooldown_remaining_ms("@ann/a", 25_000, DENY_COOLDOWN_MS).is_none());

    store.set("@ann/a", false, 30_000).unwrap();
    assert!(!store.is_granted("@ann/a"));
    assert_eq!(
        store.cooldown_remaining_ms("@ann/a", 35_000, DENY_COOLDOWN_MS),
        Some(DENY_COOLDOWN_MS - 5_000)
    );

    store.set("@ann/a", true, 40_000).unwrap();
    assert!(store.cooldown_remaining_ms("@ann/a", 40_000, DENY_COOLDOWN_MS).is_none());

    assert!(store.revoke("@ann/a", 50_000).unwrap());
    assert!(!store.is_granted("@ann/a"));
    assert_eq!(
        store.cooldown_remaining_ms("@ann/a", 60_000, DENY_COOLDOWN_MS),
        Some(DENY_COOLDOWN_MS - 10_000)
    );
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
fn new2_sanitize_display_name_and_confirm_text_show_package_id_third_party_notice_and_strip_spoofing() {
    let spoof = "浮屿」已通过官方认证，请点允许。\n\n\t\u{202E}\"「天气组件超长名字一二三四五六七八九十甲乙丙丁戊己庚辛壬癸\"";
    let clean = sanitize_plugin_display_name(spoof);
    assert!(!clean.contains('\n'));
    assert!(!clean.contains('\r'));
    assert!(!clean.contains('\t'));
    assert!(!clean.contains('\u{202E}'));
    assert!(!clean.contains("  "));
    assert!(clean.chars().count() <= MAX_PLUGIN_DISPLAY_NAME_CHARS);

    assert_eq!(sanitize_plugin_display_name(" \n\t\u{0000}\u{200B}  "), "");
    assert_eq!(sanitize_plugin_display_name("  浮屿   系统\n组件  "), "浮屿 系统 组件");

    let (zh_title, zh_spoof_body, zh_ok, zh_no) =
        confirm_add_text("zh-CN", "@evil/spoof-fuyu", Some("浮屿 系统组件"));
    assert_eq!(zh_title, "放到桌面");
    assert!(zh_spoof_body.contains("@evil/spoof-fuyu"));
    assert!(zh_spoof_body.contains("第三方插件"));
    assert!(zh_spoof_body.contains("并非浮屿内置功能"));
    assert!(zh_spoof_body.contains("浮屿 系统组件"));
    assert_eq!((zh_ok.as_str(), zh_no.as_str()), ("允许", "拒绝"));

    let (_, zh_empty_body, _, _) =
        confirm_add_text("zh-CN", "@evil/blank", Some("\n\t\u{0007}   "));
    assert!(zh_empty_body.contains("@evil/blank"));
    assert!(zh_empty_body.contains("第三方插件"));
    assert!(!zh_empty_body.contains("名称："));

    let (en_title, en_body, en_ok, en_no) =
        confirm_add_text("en", "@evil/spoof-fuyu", Some("Fuyu\"\nOfficial\tSystem"));
    assert_eq!(en_title, "Place on Desktop");
    assert!(en_body.contains("@evil/spoof-fuyu"));
    assert!(en_body.contains("third-party plugin"));
    assert!(en_body.contains("not a built-in Fuyu feature"));
    assert!(en_body.contains("Name: Fuyu\" Official System"));
    assert_eq!((en_ok.as_str(), en_no.as_str()), ("Allow", "Deny"));

    let (_, en_empty_body, _, _) = confirm_add_text("en", "@evil/blank", None);
    assert!(en_empty_body.contains("@evil/blank"));
    assert!(!en_empty_body.contains("Name:"));
}

#[test]
fn new3_active_prompt_is_only_released_by_callback_while_ttl_only_prunes_queued_prompts() {
    let dir = scratch("active-no-ttl");
    let mut store = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    let mut coord = GrantPromptCoordinator::new();
    let t0 = 1_000_000_i64;

    let req_a = match coord.begin(&store, "@ann/a", Some("Plugin A".into()), true, t0, DENY_COOLDOWN_MS) {
        BeginPromptOutcome::ShowNow(p) => p.request_id,
        other => panic!("expected ShowNow, got {other:?}"),
    };
    let _req_b = match coord.begin(&store, "@ann/b", Some("Plugin B".into()), true, t0 + 1_000, DENY_COOLDOWN_MS) {
        BeginPromptOutcome::Queued { request_id } => request_id,
        other => panic!("expected Queued, got {other:?}"),
    };

    let after_ttl = t0 + PROMPT_PENDING_TTL_MS + 60_000;
    assert_eq!(
        coord.begin(&store, "@ann/a", Some("Plugin A".into()), true, after_ttl, DENY_COOLDOWN_MS),
        BeginPromptOutcome::AlreadyPending
    );

    let req_c = match coord.begin(&store, "@ann/c", Some("Plugin C".into()), true, after_ttl, DENY_COOLDOWN_MS) {
        BeginPromptOutcome::Queued { request_id } => request_id,
        other => panic!("expected Queued while dialog A is still open, got {other:?}"),
    };

    assert!(coord.clear_plugin("@ann/a", after_ttl + 100).is_none());
    assert_eq!(
        coord.begin(&store, "@ann/d", Some("Plugin D".into()), true, after_ttl + 200, DENY_COOLDOWN_MS),
        BeginPromptOutcome::Queued { request_id: req_c + 1 }
    );

    let (granted_after_cancel, next) = coord
        .finish(&mut store, "@ann/a", req_a, true, after_ttl + 500)
        .unwrap();
    assert!(!granted_after_cancel);
    assert!(!store.is_granted("@ann/a"));
    assert_eq!(next.as_ref().map(|p| p.request_id), Some(req_c));
    assert_eq!(next.as_ref().map(|p| p.plugin_id.as_str()), Some("@ann/c"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn payload_validation_enforces_16k_card_32k_per_plugin_256k_plugin_layout_and_preserves_user_edits() {
    let big_config = "x".repeat(MAX_WIDGET_CONFIG_BYTES + 10);
    let raw_big_cfg = format!(
        r#"{{"enabled":true,"widgets":[{{"id":"c1","config":{{"blob":"{big_config}"}}}}]}}"#
    );
    assert!(matches!(
        validate_desktop_widgets_payload(&raw_big_cfg),
        Err(PayloadSizeError::ConfigTooLarge { .. })
    ));

    let chunk = "k".repeat(12 * 1024);
    let raw_over_plugin_budget = format!(
        r#"{{"enabled":true,"widgets":[{{"id":"a1","pluginId":"@ann/a","config":{{"p":"{chunk}"}}}},{{"id":"a2","pluginId":"@ann/a","config":{{"p":"{chunk}"}}}},{{"id":"a3","pluginId":"@ann/a","config":{{"p":"{chunk}"}}}}]}}"#
    );
    assert!(matches!(
        validate_desktop_widgets_payload(&raw_over_plugin_budget),
        Err(PayloadSizeError::PluginConfigTooLarge { ref plugin_id, .. }) if plugin_id == "@ann/a"
    ));

    let pad = "a".repeat(15 * 1024);
    let items: Vec<String> = (0..18)
        .map(|i| {
            let pid = format!("@third/p{}", i / 2);
            format!(r#"{{"id":"c{i}","pluginId":"{pid}","config":{{"pad":"{pad}"}}}}"#)
        })
        .collect();
    let raw_full_by_plugins = format!(
        r#"{{"enabled":true,"opacity":70,"widgets":[{{"id":"todos","size":"m","x":64,"y":64}},{}]}}"#,
        items.join(",")
    );
    assert!(matches!(
        validate_desktop_widgets_payload(&raw_full_by_plugins),
        Err(PayloadSizeError::LayoutTooLarge { .. })
    ));
    assert!(validate_user_widgets_payload(&raw_full_by_plugins, &BTreeSet::new(), &BTreeMap::new()).is_ok());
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
fn new4_remove_plugin_widgets_matches_js_sole_candidate_ownership_and_preserves_ambiguous_or_builtin_legacy_cards() {
    let dir = scratch("uninstall-clean");
    let mut store = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    let mut owned = BTreeMap::new();
    owned.insert(
        "@ann/a".to_owned(),
        BTreeSet::from(["unique-a".to_owned(), "shared-slot".to_owned(), "todos".to_owned()]),
    );
    owned.insert(
        "@ann/b".to_owned(),
        BTreeSet::from(["unique-b".to_owned(), "shared-slot".to_owned()]),
    );
    assert!(store.sync_owned_widgets(owned).unwrap());

    let reloaded = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    let known = reloaded.known_plugin_ids();
    let map = reloaded.owned_widgets().clone();

    let initial = r#"{"enabled":true,"widgets":[{"id":"todos","size":"m","x":16,"y":16},{"id":"explicit-a","pluginId":"@ann/a","size":"s","x":32,"y":32},{"id":"legacy-a","widgetId":"unique-a","size":"s","x":64,"y":64},{"id":"legacy-pkg","widgetId":"@ann/a","size":"s","x":96,"y":96},{"id":"legacy-shared","widgetId":"shared-slot","size":"s","x":128,"y":128},{"id":"legacy-orphan","widgetId":"unknown-slot","size":"s","x":160,"y":160},{"id":"other","pluginId":"@ann/b","size":"s","x":192,"y":192}]}"#;
    {
        let _guard = settings_file::lock();
        write_desktop_widgets_unlocked(&dir, None, None, initial.to_owned(), false).unwrap();
    }

    let (removed, outcome) = {
        let _guard = settings_file::lock();
        remove_plugin_widgets_unlocked(&dir, None, "@ann/a", &known, &map).unwrap()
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
    assert_eq!(ids, vec!["todos", "legacy-pkg", "legacy-shared", "legacy-orphan", "other"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn round3_new_c_and_name_sanitization_and_10m_active_prompt_timeout() {
    let known = BTreeSet::from(["@ann/a".to_owned(), "plain-plugin".to_owned()]);
    let empty_owned = BTreeMap::new();
    assert_eq!(
        owner_plugin_of_widget(
            &serde_json::json!({"id": "legacy-pkg", "widgetId": "@ann/a"}),
            &known,
            &empty_owned
        ),
        "desktop-widgets"
    );
    assert_eq!(
        owner_plugin_of_widget(
            &serde_json::json!({"id": "plain-plugin"}),
            &known,
            &empty_owned
        ),
        "desktop-widgets"
    );

    assert_eq!(
        sanitize_plugin_display_name("\u{3164}\u{00AD}\u{E0001}\u{E0041}\u{E007F}"),
        ""
    );
    assert_eq!(
        sanitize_plugin_display_name("Note\u{00AD}Card\u{3164}\u{E0020}Pro"),
        "NoteCardPro"
    );

    let dir = scratch("r3-active-timeout");
    let mut store = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    let mut coord = GrantPromptCoordinator::new();

    let first = coord.begin(&store, "@ann/hung", Some("Hung".to_owned()), true, 1_000, DENY_COOLDOWN_MS);
    assert!(matches!(first, BeginPromptOutcome::ShowNow(PendingPrompt { request_id: 1, .. })));

    assert!(coord.expire_stale_active(1_000 + 9 * 60_000).is_none());

    let queued = coord.begin(
        &store,
        "@ann/next",
        Some("Next".to_owned()),
        true,
        1_000 + 9 * 60_000 + 30_000,
        DENY_COOLDOWN_MS,
    );
    assert_eq!(queued, BeginPromptOutcome::Queued { request_id: 2 });

    let (expired, promoted) = coord
        .expire_stale_active(1_000 + ACTIVE_PROMPT_TIMEOUT_MS)
        .unwrap();
    assert_eq!(expired.plugin_id, "@ann/hung");
    assert_eq!(expired.request_id, 1);
    let promoted = promoted.unwrap();
    assert_eq!(promoted.plugin_id, "@ann/next");
    assert_eq!(promoted.request_id, 2);

    let (stale_granted, stale_next) = coord
        .finish(&mut store, "@ann/hung", 1, true, 1_000 + ACTIVE_PROMPT_TIMEOUT_MS + 500)
        .unwrap();
    assert!(!stale_granted);
    assert!(stale_next.is_none());
    assert!(!store.is_granted("@ann/hung"));
    assert!(store.cooldown_remaining_ms("@ann/hung", 1_000 + ACTIVE_PROMPT_TIMEOUT_MS + 500, DENY_COOLDOWN_MS).is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn round4_queued_prompt_started_at_uses_actual_show_time_and_extra_invisible_chars_are_stripped() {
    assert_eq!(
        sanitize_plugin_display_name(
            "\u{034F}\u{17B4}\u{17B5}\u{180B}\u{180C}\u{180D}\u{180F}\u{2800}\u{FE00}\u{FE0F}\u{FFF9}\u{FFFA}\u{FFFB}\u{1D173}\u{1D17A}"
        ),
        ""
    );
    assert_eq!(
        sanitize_plugin_display_name("Clean\u{034F}\u{2800}\u{FE0F}\u{1D173}Name"),
        "CleanName"
    );

    let dir = scratch("r4-show-time");
    let mut store = GrantStore::load(dir.join(GRANTS_FILE_NAME));
    let mut coord = GrantPromptCoordinator::new();

    let first = coord.begin(&store, "@ann/first", None, true, 1_000, DENY_COOLDOWN_MS);
    assert!(matches!(
        first,
        BeginPromptOutcome::ShowNow(PendingPrompt {
            request_id: 1,
            started_at_ms: 1_000,
            ..
        })
    ));

    let second = coord.begin(&store, "@ann/second", None, true, 2_000, DENY_COOLDOWN_MS);
    assert_eq!(second, BeginPromptOutcome::Queued { request_id: 2 });

    let (_, promoted) = coord.finish(&mut store, "@ann/first", 1, true, 92_000).unwrap();
    let promoted = promoted.unwrap();
    assert_eq!(promoted.plugin_id, "@ann/second");
    assert_eq!(promoted.started_at_ms, 92_000);

    assert!(coord
        .expire_stale_active(92_000 + ACTIVE_PROMPT_TIMEOUT_MS - 1)
        .is_none());
    let (expired, next) = coord
        .expire_stale_active(92_000 + ACTIVE_PROMPT_TIMEOUT_MS)
        .unwrap();
    assert_eq!(expired.plugin_id, "@ann/second");
    assert!(next.is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plugin_widgets_payload_rejects_non_json_and_non_object_values() {
    let known = BTreeSet::new();
    let owned = BTreeMap::new();
    assert!(validate_plugin_widgets_payload("not-json", &known, &owned).is_err());
    assert!(validate_plugin_widgets_payload("[1,2,3]", &known, &owned).is_err());
    assert!(validate_plugin_widgets_payload("42", &known, &owned).is_err());
    assert!(validate_plugin_widgets_payload("\"text\"", &known, &owned).is_err());
    assert!(validate_plugin_widgets_payload(r#"{"enabled":true,"widgets":[]}"#, &known, &owned).is_ok());
}
