use serde_json::json;

use super::{is_safe_http_url, is_safe_view_url, is_view_document, SafetyLevel, SurfaceId, ViewAction, ViewActionDispatch, ViewBlock, ViewDocument, ViewIcon, ViewText, ViewTone, VIEW_PROTOCOL_VERSION};

#[test]
fn parses_and_validates_all_seven_primitives_and_normalizes_legacy_tone() {
    let raw = json!({
        "protocol": VIEW_PROTOCOL_VERSION,
        "id": "dashboard",
        "title": { "zh-CN": "仪表盘", "en": "Dashboard" },
        "block": {
            "type": "stack",
            "direction": "vertical",
            "children": [
                {
                    "type": "metric",
                    "value": "24°C",
                    "label": { "zh-CN": "上海", "en": "Shanghai" },
                    "tone": "default",
                    "progress": 0.6,
                    "icon": { "name": "cloud-sun" },
                    "actions": [
                        { "id": "copy", "title": "Copy", "dispatch": { "kind": "copy", "text": "24°C" } }
                    ]
                },
                {
                    "type": "list",
                    "items": [
                        { "id": "a", "title": "Refresh", "actions": [{ "id": "r", "title": "Go", "dispatch": { "kind": "command", "command": "refresh", "args": { "force": true } } }] }
                    ]
                },
                {
                    "type": "controls",
                    "items": [
                        { "kind": "button", "id": "b1", "label": "Open", "action": { "id": "open", "title": "Open", "dispatch": { "kind": "openUrl", "url": "https://fuyu.ing" } } },
                        { "kind": "toggle", "id": "t1", "label": "Auto", "value": true, "action": { "id": "toggle", "title": "Auto", "dispatch": { "kind": "callback", "action": "setAuto" } } }
                    ]
                },
                { "type": "grid", "columns": 4, "items": [] },
                { "type": "detail", "markdown": "# Hello" },
                { "type": "form", "fields": [] }
            ]
        }
    });
    assert!(is_view_document(&raw));
    let doc: ViewDocument = serde_json::from_value(raw).unwrap();
    assert!(doc.validate().is_ok());
    assert_eq!(doc.title.as_ref().map(|t| t.resolve("zh-CN")), Some("仪表盘".to_string()));
    assert_eq!(doc.title.as_ref().map(|t| t.resolve("en")), Some("Dashboard".to_string()));
    let ViewBlock::Stack { children, .. } = &doc.block else { panic!("expected stack") };
    let ViewBlock::Metric { tone, .. } = &children[0] else { panic!("expected metric") };
    assert_eq!(*tone, Some(ViewTone::Neutral));
}

#[test]
fn unknown_block_type_deserializes_gracefully_for_forward_compatibility() {
    let raw = json!({
        "protocol": VIEW_PROTOCOL_VERSION,
        "block": { "type": "sparkline", "points": [1, 2, 3] }
    });
    let doc: ViewDocument = serde_json::from_value(raw).unwrap();
    assert_eq!(doc.block, ViewBlock::Unknown);
    assert!(doc.validate().is_ok());
}

#[test]
fn rejects_unsafe_urls_and_excessive_stack_depth() {
    assert!(is_safe_http_url("https://fuyu.ing/docs"));
    assert!(!is_safe_http_url("javascript:alert(1)"));
    assert!(!is_safe_http_url("file:///etc/passwd"));
    assert!(is_safe_view_url("assets/icon.png", true, true));
    assert!(is_safe_view_url("data:image/png;base64,AAAA", true, true));
    assert!(!is_safe_view_url("data:image/svg+xml;base64,AAAA", true, true));
    assert!(!is_safe_view_url("../secret.png", true, true));

    let bad_url: ViewDocument = serde_json::from_value(json!({
        "protocol": VIEW_PROTOCOL_VERSION,
        "block": {
            "type": "metric",
            "value": "1",
            "label": "X",
            "actions": [{ "id": "bad", "title": "Bad", "dispatch": { "kind": "openUrl", "url": "javascript:alert(1)" } }]
        }
    }))
    .unwrap();
    assert!(bad_url.validate().is_err());

    let mut deep = json!({ "type": "metric", "value": "1", "label": "leaf" });
    for _ in 0..5 {
        deep = json!({ "type": "stack", "direction": "vertical", "children": [deep] });
    }
    let deep_doc: ViewDocument = serde_json::from_value(json!({ "protocol": VIEW_PROTOCOL_VERSION, "block": deep })).unwrap();
    assert!(deep_doc.validate().is_err());
}

#[test]
fn action_safety_level_and_surface_limits_match_protocol_matrix() {
    let copy = ViewAction {
        id: "c".into(),
        title: ViewText::Plain("Copy".into()),
        icon: Some(ViewIcon::Named { name: "copy".into() }),
        tone: None,
        primary: None,
        destructive: None,
        shortcut: None,
        confirm: None,
        safety_level: None,
        dispatch: ViewActionDispatch::Copy { text: "hi".into() },
    };
    assert_eq!(copy.inferred_safety_level(), SafetyLevel::Read);

    let danger = ViewAction {
        destructive: Some(true),
        dispatch: ViewActionDispatch::Command { command: "rm".into(), args: None },
        ..copy
    };
    assert_eq!(danger.inferred_safety_level(), SafetyLevel::Control);

    assert_eq!(SurfaceId::Tray.limits().max_list_items, 5);
    assert_eq!(SurfaceId::Tray.limits().max_controls, 4);
    assert_eq!(SurfaceId::Mobile.limits().max_list_items, 50);
    assert_eq!(SurfaceId::IslandGpui.limits().max_list_items, 200);
    assert_eq!(SurfaceId::IslandGpui.limits().max_stack_depth, 4);
}
