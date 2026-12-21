use std::fs;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Value};

use super::{
    card_key_of, consume_verified_deep_link, drain_pending_requests, ensure_widget_secret, filter_confirmed_commands,
    mark_plugin_uninstalled, parse_widget_link, prepare_card_variants, reconcile_installed_plugins,
    resolve_bound_action, split_opened_urls, write_card_snapshot, write_prepared_card_snapshot, ActionBindingsTable,
    CardSnapshotInput, MacosWidgetVariants, PreparedCardSnapshotInput, ReloadCoalescer, ReloadDecision, ReloadReason,
    RequestDeduplicator, WidgetCardFile, WidgetClickRequestFile, WidgetIndexFile, MAX_TOTAL_CARDS, MAX_WIDGET_ICON_PX,
    RELOAD_COALESCE_WINDOW_MS, widget_bridge_enabled,
};

fn sample_large_png_data_url() -> String {
    let img = RgbaImage::from_pixel(512, 256, Rgba([56, 189, 248, 255]));
    let mut bytes = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
    format!("data:image/png;base64,{}", STANDARD.encode(bytes))
}

fn sample_variants(icon_url: &str) -> MacosWidgetVariants {
    let doc = json!({
        "protocol": "fuyu-view/v1",
        "id": "now",
        "title": { "zh-CN": "北京 · 22°", "en": "Beijing · 22°" },
        "subtitle": "晴",
        "block": {
            "type": "stack",
            "direction": "vertical",
            "children": [
                {
                    "type": "metric",
                    "value": "22°",
                    "label": "北京",
                    "icon": { "url": icon_url }
                },
                {
                    "type": "controls",
                    "items": [
                        {
                            "kind": "toggle",
                            "id": "rain-alert",
                            "label": "下雨提醒",
                            "value": false,
                            "action": {
                                "id": "toggle-rain",
                                "title": "下雨提醒",
                                "dispatch": { "kind": "command", "command": "setRainAlert", "args": { "source": "widget" } }
                            }
                        }
                    ]
                }
            ]
        },
        "actions": [
            {
                "id": "refresh",
                "title": "刷新",
                "dispatch": { "kind": "command", "command": "refresh" }
            },
            {
                "id": "clear-cities",
                "title": "清空城市",
                "confirm": {
                    "title": "确定清空全部城市？",
                    "message": "清空后需要重新添加城市",
                    "confirmLabel": "清空"
                },
                "dispatch": { "kind": "command", "command": "clearCities" }
            },
            {
                "id": "danger-reset",
                "title": "重置配置",
                "destructive": true,
                "dispatch": { "kind": "command", "command": "resetAll" }
            }
        ]
    });
    MacosWidgetVariants {
        small: doc.clone(),
        medium: doc.clone(),
        large: doc,
    }
}

#[test]
fn card_key_rejects_path_traversal_and_unsafe_identifiers() {
    let ok = card_key_of("@fuyu/weather", "now").unwrap();
    assert!(ok.starts_with("fuyu__weather--now-"));
    assert!(!ok.contains('/') && !ok.contains('\\') && !ok.contains(".."));

    for (plugin, card) in [
        ("", "now"),
        ("@fuyu/weather", ""),
        ("@fuyu/weather", "../escape"),
        ("@fuyu/weather", "a/b"),
        ("@fuyu/weather", ".hidden"),
        ("../evil", "now"),
        ("@bad/../evil", "now"),
    ] {
        assert!(card_key_of(plugin, card).is_err(), "expected error for ({plugin}, {card})");
    }
}

#[test]
fn prepare_card_variants_decodes_duplicate_image_once_outside_lock_and_validates_view_ir() {
    let data_url = sample_large_png_data_url();
    let prepared = prepare_card_variants(sample_variants(&data_url)).unwrap();
    assert_eq!(prepared.decoded_image_count, 1);
    assert_eq!(prepared.images.len(), 1);

    let mut invalid = sample_variants(&data_url);
    invalid.small["protocol"] = Value::String("fuyu-view/v99".to_string());
    assert!(prepare_card_variants(invalid).is_err());

    let mut bad_url = sample_variants(&data_url);
    bad_url.large["actions"] = json!([
        {
            "id": "evil-open",
            "title": "Open",
            "dispatch": { "kind": "openUrl", "url": "javascript:alert(1)" }
        }
    ]);
    assert!(prepare_card_variants(bad_url).is_err());
}

#[test]
fn write_card_snapshot_prescales_data_images_strips_remote_urls_and_skips_unchanged_bindings() {
    let temp = std::env::temp_dir().join(format!("fuyu-macos-widgets-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).unwrap();

    let mut bindings = ActionBindingsTable::new();
    let data_url = sample_large_png_data_url();
    let prepared1 = prepare_card_variants(sample_variants(&data_url)).unwrap();
    let (key, changed1) = write_prepared_card_snapshot(
        &temp,
        &mut bindings,
        PreparedCardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "now",
            locale: "zh-CN",
            prepared: prepared1,
            now_ms: 1_700_000_000_000,
        },
    )
    .unwrap();
    assert!(changed1);

    let prepared2 = prepare_card_variants(sample_variants(&data_url)).unwrap();
    let (_, changed2) = write_prepared_card_snapshot(
        &temp,
        &mut bindings,
        PreparedCardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "now",
            locale: "zh-CN",
            prepared: prepared2,
            now_ms: 1_700_000_010_000,
        },
    )
    .unwrap();
    assert!(!changed2);

    let index_raw = fs::read_to_string(temp.join("index.json")).unwrap();
    let index: WidgetIndexFile = serde_json::from_str(&index_raw).unwrap();
    assert_eq!(index.cards.len(), 1);
    assert_eq!(index.cards[0].key, key);
    assert_eq!(index.cards[0].plugin_id, "@fuyu/weather");
    assert_eq!(index.cards[0].title, "北京 · 22°");
    assert!(!index.cards[0].removed);

    let card_raw = fs::read_to_string(temp.join("cards").join(format!("{key}.json"))).unwrap();
    let card: WidgetCardFile = serde_json::from_str(&card_raw).unwrap();
    assert_eq!(card.status, "active");
    let local_path = card.variants.small["block"]["children"][0]["icon"]["localPath"]
        .as_str()
        .expect("expected prescaled localPath icon");
    assert!(local_path.starts_with("images/") && local_path.ends_with(".png"));

    let img_bytes = fs::read(temp.join(local_path)).unwrap();
    let decoded = image::load_from_memory(&img_bytes).unwrap();
    assert!(decoded.width() <= MAX_WIDGET_ICON_PX);
    assert!(decoded.height() <= MAX_WIDGET_ICON_PX);

    let remote_key = write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "remote-icon",
            locale: "zh-CN",
            variants: sample_variants("https://evil.example/tracker.png"),
            now_ms: 1_700_000_001_000,
        },
    )
    .unwrap();
    let remote_raw = fs::read_to_string(temp.join("cards").join(format!("{remote_key}.json"))).unwrap();
    let remote_card: WidgetCardFile = serde_json::from_str(&remote_raw).unwrap();
    assert_eq!(remote_card.variants.small["block"]["children"][0].get("icon"), None);

    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn reload_coalescer_merges_updates_within_five_minutes_and_bypasses_for_clicks_and_uninstall() {
    let mut coalescer = ReloadCoalescer::new();
    let key = "fuyu__weather--now-1234abcd";
    let t0 = 1_000_000;

    assert_eq!(coalescer.record_update(key, t0, ReloadReason::PluginPush), ReloadDecision::ReloadNow);
    assert_eq!(
        coalescer.record_update(key, t0 + 60_000, ReloadReason::PluginPush),
        ReloadDecision::DeferUntil(t0 + RELOAD_COALESCE_WINDOW_MS)
    );
    assert_eq!(
        coalescer.record_update(key, t0 + 120_000, ReloadReason::PluginPush),
        ReloadDecision::DeferUntil(t0 + RELOAD_COALESCE_WINDOW_MS)
    );
    assert!(coalescer.drain_due(t0 + 299_999).is_empty());

    let due = coalescer.drain_due(t0 + RELOAD_COALESCE_WINDOW_MS);
    assert_eq!(due, vec![key.to_string()]);
    assert_eq!(coalescer.next_deadline_ms(), None);

    assert_eq!(
        coalescer.record_update(key, t0 + RELOAD_COALESCE_WINDOW_MS + 10_000, ReloadReason::UserInteraction),
        ReloadDecision::ReloadNow
    );
    assert_eq!(
        coalescer.record_update(key, t0 + RELOAD_COALESCE_WINDOW_MS + 20_000, ReloadReason::PluginRemoved),
        ReloadDecision::ReloadNow
    );
}

#[test]
fn deep_link_origin_verification_and_action_confirmation_cannot_be_bypassed() {
    let temp = std::env::temp_dir().join(format!("fuyu-macos-widgets-req-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(temp.join("requests")).unwrap();

    let mut bindings = ActionBindingsTable::new();
    let data_url = sample_large_png_data_url();
    let now_ms = 2_000_000_000;
    let key = write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "now",
            locale: "zh-CN",
            variants: sample_variants(&data_url),
            now_ms,
        },
    )
    .unwrap();
    let secret = ensure_widget_secret(&temp).unwrap();

    let resolved = resolve_bound_action(&bindings, &key, "refresh", None).unwrap();
    assert_eq!(resolved.plugin_id, "@fuyu/weather");
    assert_eq!(resolved.command, "refresh");
    assert_eq!(resolved.confirm, None);

    let confirm_cmd = resolve_bound_action(&bindings, &key, "clear-cities", None).unwrap();
    assert_eq!(confirm_cmd.confirm.as_ref().unwrap().title, "确定清空全部城市？");
    assert_eq!(confirm_cmd.confirm.as_ref().unwrap().confirm_label.as_deref(), Some("清空"));

    let destructive_cmd = resolve_bound_action(&bindings, &key, "danger-reset", None).unwrap();
    assert!(destructive_cmd.confirm.is_some());

    let denied = filter_confirmed_commands(vec![resolved.clone(), confirm_cmd.clone(), destructive_cmd.clone()], |_| false);
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0].command, "refresh");

    let approved = filter_confirmed_commands(vec![confirm_cmd, destructive_cmd], |cmd| cmd.command == "clearCities");
    assert_eq!(approved.len(), 1);
    assert_eq!(approved[0].command, "clearCities");

    let toggled = resolve_bound_action(&bindings, &key, "toggle-rain", Some(true)).unwrap();
    assert_eq!(toggled.command, "setRainAlert");
    assert_eq!(toggled.args, Some(json!({ "source": "widget", "value": true })));

    assert!(resolve_bound_action(&bindings, &key, "unregistered-cmd", None).is_none());
    assert!(resolve_bound_action(&bindings, "unknown-card", "refresh", None).is_none());

    let valid_req = WidgetClickRequestFile {
        id: "req-1".into(),
        card_key: key.clone(),
        action_id: "refresh".into(),
        toggle_value: None,
        created_at_ms: now_ms + 500,
    };
    let expired_req = WidgetClickRequestFile {
        id: "req-expired".into(),
        card_key: key.clone(),
        action_id: "refresh".into(),
        toggle_value: None,
        created_at_ms: now_ms - 400_000,
    };
    let forged_req = WidgetClickRequestFile {
        id: "req-forged".into(),
        card_key: key.clone(),
        action_id: "evil.exec".into(),
        toggle_value: None,
        created_at_ms: now_ms + 500,
    };
    fs::write(temp.join("requests/01-valid.json"), serde_json::to_vec(&valid_req).unwrap()).unwrap();
    fs::write(temp.join("requests/02-dup.json"), serde_json::to_vec(&valid_req).unwrap()).unwrap();
    fs::write(temp.join("requests/03-expired.json"), serde_json::to_vec(&expired_req).unwrap()).unwrap();
    fs::write(temp.join("requests/04-forged.json"), serde_json::to_vec(&forged_req).unwrap()).unwrap();

    let mut dedup = RequestDeduplicator::new();
    let commands = drain_pending_requests(&temp, &bindings, &mut dedup, now_ms + 1_000);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].plugin_id, "@fuyu/weather");
    assert_eq!(commands[0].command, "refresh");
    assert_eq!(fs::read_dir(temp.join("requests")).unwrap().count(), 0);

    let url_without_token = format!("fuyu://widget/action?card={key}&action=toggle-rain&toggle=true&req=req-link-1");
    assert!(parse_widget_link(&url_without_token).is_none());
    let url_without_req = format!("fuyu://widget/action?card={key}&action=toggle-rain&token={secret}");
    assert!(parse_widget_link(&url_without_req).is_none());

    let forged_no_file_url = format!("fuyu://widget/action?card={key}&action=clear-cities&req=req-no-file&token={secret}");
    let forged_no_file_link = parse_widget_link(&forged_no_file_url).unwrap();
    assert!(consume_verified_deep_link(&temp, &bindings, &mut dedup, &forged_no_file_link, now_ms + 1_000).is_none());

    let appex_req = WidgetClickRequestFile {
        id: "req-appex-1".into(),
        card_key: key.clone(),
        action_id: "clear-cities".into(),
        toggle_value: None,
        created_at_ms: now_ms + 800,
    };
    fs::write(temp.join("requests/req-appex-1.json"), serde_json::to_vec(&appex_req).unwrap()).unwrap();

    let wrong_token_url = format!(
        "fuyu://widget/action?card={key}&action=clear-cities&req=req-appex-1&token=00000000000000000000000000000000"
    );
    let wrong_token_link = parse_widget_link(&wrong_token_url).unwrap();
    assert!(consume_verified_deep_link(&temp, &bindings, &mut dedup, &wrong_token_link, now_ms + 1_000).is_none());
    assert!(temp.join("requests/req-appex-1.json").exists());

    let mismatch_action_url =
        format!("fuyu://widget/action?card={key}&action=refresh&req=req-appex-1&token={secret}");
    let mismatch_link = parse_widget_link(&mismatch_action_url).unwrap();
    assert!(consume_verified_deep_link(&temp, &bindings, &mut dedup, &mismatch_link, now_ms + 1_000).is_none());

    fs::write(temp.join("requests/req-appex-1.json"), serde_json::to_vec(&appex_req).unwrap()).unwrap();
    let authentic_url =
        format!("fuyu://widget/action?card={key}&action=clear-cities&req=req-appex-1&token={secret}");
    let authentic_link = parse_widget_link(&authentic_url).unwrap();
    let verified_cmd =
        consume_verified_deep_link(&temp, &bindings, &mut dedup, &authentic_link, now_ms + 1_000).unwrap();
    assert_eq!(verified_cmd.command, "clearCities");
    assert!(verified_cmd.confirm.is_some());
    assert_eq!(filter_confirmed_commands(vec![verified_cmd.clone()], |_| false).len(), 0);
    assert_eq!(filter_confirmed_commands(vec![verified_cmd], |_| true).len(), 1);

    assert!(consume_verified_deep_link(&temp, &bindings, &mut dedup, &authentic_link, now_ms + 1_000).is_none());

    let urls = [
        reqwest::Url::parse(&authentic_url).unwrap(),
        reqwest::Url::parse("fuyu://market/install/@fuyu/weather").unwrap(),
    ];
    let (widget_links, rest) = split_opened_urls(&urls);
    assert_eq!(widget_links.len(), 1);
    assert_eq!(rest.len(), 1);

    assert!(parse_widget_link("fuyu://widget/action?card=../bad&action=refresh").is_none());
    assert!(parse_widget_link("fuyu://plugin/fuyu/weather").is_none());

    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn card_count_image_dimension_orphan_cleanup_and_write_size_limits_are_enforced() {
    let temp = std::env::temp_dir().join(format!("fuyu-macos-widgets-limits-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).unwrap();

    let mut bindings = ActionBindingsTable::new();
    let oversized_img = RgbaImage::from_pixel(1500, 1500, Rgba([12, 34, 56, 255]));
    let mut oversized_bytes = Vec::new();
    oversized_img
        .write_to(&mut std::io::Cursor::new(&mut oversized_bytes), ImageFormat::Png)
        .unwrap();
    let oversized_url = format!("data:image/png;base64,{}", STANDARD.encode(oversized_bytes));

    let first_key = write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "card-0",
            locale: "zh-CN",
            variants: sample_variants(&oversized_url),
            now_ms: 1_000,
        },
    )
    .unwrap();
    let first_raw = fs::read_to_string(temp.join("cards").join(format!("{first_key}.json"))).unwrap();
    let first_card: WidgetCardFile = serde_json::from_str(&first_raw).unwrap();
    assert_eq!(first_card.variants.small["block"]["children"][0].get("icon"), None);

    for idx in 1..8 {
        write_card_snapshot(
            &temp,
            &mut bindings,
            CardSnapshotInput {
                plugin_id: "@fuyu/weather",
                plugin_name: "天气",
                card_id: &format!("card-{idx}"),
                locale: "zh-CN",
                variants: sample_variants(&sample_large_png_data_url()),
                now_ms: 1_000 + idx,
            },
        )
        .unwrap();
    }
    assert!(write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "card-8",
            locale: "zh-CN",
            variants: sample_variants(&sample_large_png_data_url()),
            now_ms: 2_000,
        },
    )
    .is_err());

    let alt_img = RgbaImage::from_pixel(64, 64, Rgba([240, 80, 80, 255]));
    let mut alt_bytes = Vec::new();
    alt_img.write_to(&mut std::io::Cursor::new(&mut alt_bytes), ImageFormat::Png).unwrap();
    let alt_url = format!("data:image/png;base64,{}", STANDARD.encode(alt_bytes));
    for idx in 0..8 {
        write_card_snapshot(
            &temp,
            &mut bindings,
            CardSnapshotInput {
                plugin_id: "@fuyu/weather",
                plugin_name: "天气",
                card_id: &format!("card-{idx}"),
                locale: "zh-CN",
                variants: sample_variants(&alt_url),
                now_ms: 3_000 + idx,
            },
        )
        .unwrap();
    }
    let retained_images = fs::read_dir(temp.join("images")).unwrap().count();
    assert_eq!(retained_images, 1);

    let huge_text = "x".repeat(90_000);
    let mut huge_variants = sample_variants(&alt_url);
    huge_variants.small["subtitle"] = Value::String(huge_text.clone());
    huge_variants.medium["subtitle"] = Value::String(huge_text.clone());
    huge_variants.large["subtitle"] = Value::String(huge_text);
    assert!(write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "card-0",
            locale: "zh-CN",
            variants: huge_variants,
            now_ms: 4_000,
        },
    )
    .is_err());

    for p in 1..8 {
        for idx in 0..8 {
            write_card_snapshot(
                &temp,
                &mut bindings,
                CardSnapshotInput {
                    plugin_id: &format!("@ann/plugin-{p}"),
                    plugin_name: "P",
                    card_id: &format!("card-{idx}"),
                    locale: "zh-CN",
                    variants: sample_variants("https://example.com/none.png"),
                    now_ms: 5_000 + (p * 10 + idx) as u64,
                },
            )
            .unwrap();
        }
    }
    let full_index: WidgetIndexFile =
        serde_json::from_str(&fs::read_to_string(temp.join("index.json")).unwrap()).unwrap();
    assert_eq!(full_index.cards.len(), MAX_TOTAL_CARDS);

    assert!(write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@ann/plugin-extra",
            plugin_name: "Extra",
            card_id: "card-0",
            locale: "zh-CN",
            variants: sample_variants("https://example.com/none.png"),
            now_ms: 9_000,
        },
    )
    .is_err());

    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn uninstalling_plugin_writes_removed_placeholder_and_revokes_bound_actions() {
    let temp = std::env::temp_dir().join(format!("fuyu-macos-widgets-uninstall-{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).unwrap();

    let mut bindings = ActionBindingsTable::new();
    let data_url = sample_large_png_data_url();
    let key = write_card_snapshot(
        &temp,
        &mut bindings,
        CardSnapshotInput {
            plugin_id: "@fuyu/weather",
            plugin_name: "天气",
            card_id: "now",
            locale: "zh-CN",
            variants: sample_variants(&data_url),
            now_ms: 3_000_000_000,
        },
    )
    .unwrap();
    assert!(resolve_bound_action(&bindings, &key, "refresh", None).is_some());

    let affected = reconcile_installed_plugins(&temp, &mut bindings, &["@fuyu/pomodoro".to_string()], "zh-CN", 3_000_010_000).unwrap();
    assert_eq!(affected, vec![key.clone()]);
    assert!(resolve_bound_action(&bindings, &key, "refresh", None).is_none());
    assert_eq!(fs::read_dir(temp.join("images")).unwrap().count(), 0);

    let card_raw = fs::read_to_string(temp.join("cards").join(format!("{key}.json"))).unwrap();
    let card: WidgetCardFile = serde_json::from_str(&card_raw).unwrap();
    assert_eq!(card.status, "removed");
    assert_eq!(card.variants.small["block"]["value"], Value::String("已移除".to_string()));

    let index_raw = fs::read_to_string(temp.join("index.json")).unwrap();
    let index: WidgetIndexFile = serde_json::from_str(&index_raw).unwrap();
    assert!(index.cards[0].removed);

    let affected_again = mark_plugin_uninstalled(&temp, &mut bindings, "@fuyu/weather", "en", 3_000_020_000).unwrap();
    assert!(affected_again.is_empty());

    let _ = fs::remove_dir_all(&temp);
}

#[test]
fn widget_bridge_requires_bundled_appex_or_explicit_flag() {
    let root = std::env::temp_dir().join(format!("fuyu-widget-bridge-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let exe = root.join("Fuyu.app/Contents/MacOS/fuyu");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    assert!(!widget_bridge_enabled(&exe, None));
    assert!(!widget_bridge_enabled(&exe, Some("0")));
    assert!(!widget_bridge_enabled(&exe, Some("")));
    assert!(widget_bridge_enabled(&exe, Some("1")));
    fs::create_dir_all(root.join("Fuyu.app/Contents/PlugIns/FuyuWidgets.appex")).unwrap();
    assert!(widget_bridge_enabled(&exe, None));
    assert!(!widget_bridge_enabled(std::path::Path::new("fuyu"), None));
    let _ = fs::remove_dir_all(&root);
}
