use std::fs;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Value};

use super::{
    card_key_of, drain_pending_requests, mark_plugin_uninstalled, parse_widget_link, reconcile_installed_plugins,
    resolve_bound_action, split_opened_urls, write_card_snapshot, ActionBindingsTable, CardSnapshotInput,
    MacosWidgetVariants, ReloadCoalescer, ReloadDecision, ReloadReason, RequestDeduplicator, WidgetCardFile,
    WidgetClickRequestFile, WidgetIndexFile, MAX_WIDGET_ICON_PX, RELOAD_COALESCE_WINDOW_MS,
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
fn write_card_snapshot_prescales_data_images_strips_remote_urls_and_updates_index() {
    let temp = std::env::temp_dir().join(format!("fuyu-macos-widgets-test-{}", std::process::id()));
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
            now_ms: 1_700_000_000_000,
        },
    )
    .unwrap();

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
fn action_dispatch_enforces_snapshot_allowlist_for_both_request_files_and_deep_links() {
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

    let resolved = resolve_bound_action(&bindings, &key, "refresh", None).unwrap();
    assert_eq!(resolved.plugin_id, "@fuyu/weather");
    assert_eq!(resolved.command, "refresh");
    assert_eq!(resolved.args, None);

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

    let url_text = format!("fuyu://widget/action?card={key}&action=toggle-rain&toggle=true&req=req-link-1");
    let link = parse_widget_link(&url_text).unwrap();
    assert_eq!(link.card_key, key);
    assert_eq!(link.action_id, "toggle-rain");
    assert_eq!(link.toggle_value, Some(true));
    assert_eq!(link.request_id.as_deref(), Some("req-link-1"));

    let urls = [
        reqwest::Url::parse(&url_text).unwrap(),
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
