use super::{clear, command_id, knows, listed, resolve_action, set, set_view, tidy, CardAction, CardBody, CardButton, CardItem, MAX_CARDS};
use crate::plugin_kernel::view_ir::{ViewActionDispatch, ViewBlock, ViewDocument, VIEW_PROTOCOL_VERSION};
use serde_json::json;
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

fn item(id: &str, title: &str, command: Option<&str>) -> CardItem {
    CardItem { id: id.to_string(), title: title.to_string(), caption: None, action: command.map(|command| CardAction { command: command.to_string(), label: "Open".to_string() }) }
}

fn status(value: &str) -> CardBody {
    CardBody::Status { title: None, value: value.to_string(), caption: None, tone: None }
}

#[test]
fn a_status_card_needs_a_value_and_trims_what_it_keeps() {
    assert!(tidy(status("  ")).is_err());
    let kept = tidy(CardBody::Status { title: Some(" Focus ".to_string()), value: " 12:30 ".to_string(), caption: Some(" ".to_string()), tone: None });
    assert_eq!(kept, Ok(CardBody::Status { title: Some("Focus".to_string()), value: "12:30".to_string(), caption: None, tone: None }));
}

#[test]
fn a_list_keeps_five_distinct_named_items_and_drops_broken_actions() {
    let mut items = vec![item("a", "One", Some("open")), item("a", "Again", None), item("", "No id", None), item("b", " ", None), item("c", "Bad action", Some("x\ny"))];
    items.extend((0..8).map(|at| item(&format!("n{at}"), "More", None)));
    let Ok(CardBody::List { items, .. }) = tidy(CardBody::List { title: None, items }) else { panic!("a list card is kept") };
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].action.as_ref().map(|action| action.command.as_str()), Some("open"));
    assert_eq!(items[1].id, "c");
    assert!(items[1].action.is_none());
}

#[test]
fn controls_keep_only_buttons_that_can_run_a_command() {
    let button = |id: &str, label: &str, command: &str| CardButton { id: id.to_string(), label: label.to_string(), command: command.to_string() };
    let kept = tidy(CardBody::Controls { title: None, controls: vec![button("go", "Go", "run"), button("go", "Twice", "run"), button("x", "", "run"), button("y", "Y", "")] });
    assert_eq!(kept, Ok(CardBody::Controls { title: None, controls: vec![button("go", "Go", "run")] }));
    assert!(tidy(CardBody::Controls { title: None, controls: vec![button("", "", "")] }).is_err());
}

#[test]
fn the_tray_keeps_one_card_per_plugin_and_four_in_all() {
    let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    clear(None);
    assert_eq!(set("@ann/pomodoro", "Pomodoro", status("12:30")), Ok(true));
    assert_eq!(set("@ann/pomodoro", "Pomodoro", status("12:30")), Ok(false));
    assert_eq!(set("@ann/pomodoro", "Pomodoro", status("12:29")), Ok(true));
    for at in 0..MAX_CARDS - 1 {
        assert_eq!(set(&format!("@ann/p{at}"), "P", status("1")), Ok(true));
    }
    assert!(set("@ann/one-too-many", "P", status("1")).is_err());
    assert_eq!(listed().len(), MAX_CARDS);
    assert_eq!(set("@ann/p0", "P", status("2")), Ok(true));
    assert!(clear(Some("@ann/pomodoro")));
    assert!(!clear(Some("@ann/pomodoro")));
    assert_eq!(listed().len(), MAX_CARDS - 1);
    assert!(clear(None));
    assert!(listed().is_empty());
}

#[test]
fn only_commands_named_on_a_card_may_run_from_it() {
    let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    clear(None);
    set("@ann/give", "Give", CardBody::List { title: None, items: vec![item("a", "One", Some("open")), item("b", "Two", None)] }).unwrap();
    assert!(knows(&command_id("@ann/give", "open")));
    assert!(!knows(&command_id("@ann/give", "delete-everything")));
    assert!(!knows(&command_id("@bob/give", "open")));
    clear(None);
    assert!(!knows(&command_id("@ann/give", "open")));
}

#[test]
fn fuyu_view_v1_tray_cards_adapt_to_tray_limits_and_whitelist_copy_and_open_url() {
    let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    clear(None);
    let doc: ViewDocument = serde_json::from_value(json!({
        "protocol": VIEW_PROTOCOL_VERSION,
        "id": "weather",
        "title": { "zh-CN": "天气", "en": "Weather" },
        "block": {
            "type": "stack",
            "direction": "vertical",
            "children": [
                {
                    "type": "controls",
                    "items": [
                        {
                            "kind": "toggle",
                            "id": "t1",
                            "label": "Skip toggle",
                            "value": true,
                            "action": { "id": "t", "title": "T", "dispatch": { "kind": "callback", "action": "toggle" } }
                        },
                        {
                            "kind": "button",
                            "id": "refresh",
                            "label": { "zh-CN": "刷新", "en": "Refresh" },
                            "action": { "id": "r", "title": "Refresh", "dispatch": { "kind": "command", "command": "weather.refresh", "args": { "city": "shanghai" } } }
                        },
                        {
                            "kind": "button",
                            "id": "copy",
                            "label": "Copy",
                            "action": { "id": "c", "title": "Copy", "dispatch": { "kind": "copy", "text": "24C" } }
                        },
                        {
                            "kind": "button",
                            "id": "docs",
                            "label": "Docs",
                            "action": { "id": "d", "title": "Docs", "dispatch": { "kind": "openUrl", "url": "https://fuyu.ing" } }
                        }
                    ]
                }
            ]
        }
    }))
    .unwrap();
    assert_eq!(set_view("@ann/weather", "Weather", doc, "zh-CN"), Ok(true));
    let cards = listed();
    assert_eq!(cards.len(), 1);
    let view = cards[0].view.as_ref().expect("tray card includes adapted fuyu-view/v1 document");
    let ViewBlock::Controls { items } = &view.block else { panic!("expected controls block") };
    assert_eq!(items.len(), 3);
    assert!(knows(&command_id("@ann/weather", "weather.refresh")));
    assert_eq!(
        resolve_action("@ann/weather", "ctrl:refresh"),
        Some(ViewActionDispatch::Command { command: "weather.refresh".to_string(), args: Some(json!({ "city": "shanghai" })) })
    );
    assert_eq!(resolve_action("@ann/weather", "ctrl:copy"), Some(ViewActionDispatch::Copy { text: "24C".to_string() }));
    assert_eq!(resolve_action("@ann/weather", "ctrl:docs"), Some(ViewActionDispatch::OpenUrl { url: "https://fuyu.ing".to_string() }));
    assert_eq!(resolve_action("@ann/weather", "ctrl:t1"), None);
    clear(None);
}

#[test]
fn unsupported_fuyu_view_v1_blocks_downgrade_to_metric_summary_on_tray() {
    let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    clear(None);
    let doc: ViewDocument = serde_json::from_value(json!({
        "protocol": VIEW_PROTOCOL_VERSION,
        "title": "Report",
        "block": {
            "type": "detail",
            "markdown": "# Full report",
            "actions": [
                { "id": "open", "title": "Open", "primary": true, "dispatch": { "kind": "command", "command": "report.open" } }
            ]
        }
    }))
    .unwrap();
    assert_eq!(set_view("@ann/report", "Report", doc, "en"), Ok(true));
    let cards = listed();
    assert!(matches!(cards[0].card, CardBody::Status { .. }));
    assert_eq!(resolve_action("@ann/report", "open"), Some(ViewActionDispatch::Command { command: "report.open".to_string(), args: None }));
    clear(None);
}
