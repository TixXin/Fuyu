use serde_json::{json, Value};

use super::plan::{docks, widgets, Applied, Dock, Inputs, Step, Widgets};
use crate::side_dock::geometry::SideDockEdge::{self, Left, Right};

fn cases() -> Value {
    serde_json::from_str(include_str!("cases.json")).unwrap()
}

fn stored(raw: &Value) -> Option<String> {
    (!raw.is_null()).then(|| raw.to_string())
}

fn side(name: &Value) -> Option<SideDockEdge> {
    match name.as_str() {
        Some("left") => Some(Left),
        Some("right") => Some(Right),
        _ => None,
    }
}

fn dock(dock: Dock) -> Value {
    json!({ "enabled": dock.enabled, "width": dock.width, "height": dock.height, "along": dock.along })
}

fn numbers(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.iter().map(|(key, value)| (key.clone(), numbers(value))).collect()),
        Value::Number(number) => json!(number.as_f64()),
        other => other.clone(),
    }
}

#[test]
fn the_docks_match_the_ones_the_page_would_open() {
    for case in cases()["sideDocks"].as_array().unwrap() {
        let read = docks(stored(&case["raw"]).as_deref(), side(&case["islandSide"]));
        let got = json!({ "left": dock(read.left), "right": dock(read.right), "hideInFullscreen": read.hide_in_fullscreen });
        assert_eq!(got, numbers(&case["expect"]), "{}", case["name"]);
    }
}

#[test]
fn the_desktop_canvas_matches_what_the_page_would_ask_for() {
    for case in cases()["desktopWidgets"].as_array().unwrap() {
        let read = widgets(stored(&case["raw"]).as_deref());
        let got = json!({ "open": read.open, "monitorKey": read.monitor_key, "monitorKeys": read.monitor_keys });
        assert_eq!(got, case["expect"], "{}", case["name"]);
    }
}

#[test]
fn damaged_settings_open_nothing() {
    for text in ["not json", "[1]", "null", "\"text\""] {
        let read = docks(Some(text), None);
        assert!(!read.left.enabled && !read.right.enabled, "{text}");
        assert!(!widgets(Some(text)).open, "{text}");
    }
}

fn inputs(side_docks: Option<&'static str>) -> Inputs<'static> {
    Inputs {
        side_docks,
        desktop_widgets: None,
        desktop_widgets_builtin: true,
        island_side: None,
        quiet: false,
        taskbar_lyrics: false,
    }
}

const LEFT_DOCK: &str = r#"{"version":1,"left":{"enabled":true}}"#;
const LEFT_DOCK_STAYS: &str = r#"{"version":1,"left":{"enabled":true},"hideInFullscreen":false}"#;

fn sync(edge: SideDockEdge, enabled: bool) -> Step {
    Step::SyncDock { edge, enabled, width: 23.0, height: 108.0, along: 0.5 }
}

#[test]
fn a_dock_is_opened_once_and_then_only_hidden_and_shown() {
    let mut applied = Applied::default();
    assert_eq!(applied.steps(&inputs(Some(LEFT_DOCK))), vec![sync(Left, true), Step::ShowDock { edge: Left, visible: true }]);
    assert_eq!(applied.steps(&inputs(Some(LEFT_DOCK))), vec![]);
    let quiet = Inputs { quiet: true, ..inputs(Some(LEFT_DOCK)) };
    assert_eq!(applied.steps(&quiet), vec![Step::ShowDock { edge: Left, visible: false }]);
    let kept = Inputs { quiet: true, ..inputs(Some(LEFT_DOCK_STAYS)) };
    assert_eq!(applied.steps(&kept), vec![Step::ShowDock { edge: Left, visible: true }]);
}

#[test]
fn docking_the_island_to_that_side_closes_the_dock_and_leaving_brings_it_back() {
    let mut applied = Applied::default();
    applied.steps(&inputs(Some(LEFT_DOCK)));
    let docked = Inputs { island_side: Some(Left), ..inputs(Some(LEFT_DOCK)) };
    assert_eq!(applied.steps(&docked), vec![sync(Left, false)]);
    assert_eq!(applied.steps(&inputs(Some(LEFT_DOCK))), vec![sync(Left, true), Step::ShowDock { edge: Left, visible: true }]);
}

#[test]
fn the_canvas_is_left_alone_until_it_has_been_wanted() {
    let mut applied = Applied::default();
    let off = Inputs { desktop_widgets: Some(r#"{"enabled":false}"#), ..inputs(None) };
    assert_eq!(applied.steps(&off), vec![]);
    let on = Inputs { desktop_widgets: Some(r#"{"enabled":true}"#), ..inputs(None) };
    let opened = Widgets { open: true, monitor_key: None, monitor_keys: vec![String::new()] };
    assert_eq!(
        applied.steps(&on),
        vec![Step::Widgets(opened), Step::DesktopLayer { enabled: true }]
    );
    assert_eq!(applied.steps(&on), vec![]);
    let closed = Widgets { open: false, monitor_key: None, monitor_keys: vec![String::new()] };
    assert_eq!(applied.steps(&inputs(None)), vec![Step::Widgets(closed)]);
    assert_eq!(
        applied.steps(&off),
        vec![Step::DesktopLayer { enabled: false }]
    );
}

#[test]
fn desktop_layer_switch_stays_enabled_when_unconfigured_and_follows_explicit_off_or_builtin_disable() {
    let mut applied = Applied::default();
    assert_eq!(applied.steps(&inputs(None)), vec![]);

    let enabled_empty = Inputs {
        desktop_widgets: Some(r#"{"enabled":true,"widgets":[]}"#),
        ..inputs(None)
    };
    let closed_empty = Widgets { open: false, monitor_key: None, monitor_keys: vec![] };
    assert_eq!(applied.steps(&enabled_empty), vec![Step::Widgets(closed_empty)]);

    let disabled_empty = Inputs {
        desktop_widgets: Some(r#"{"enabled":false,"widgets":[]}"#),
        ..inputs(None)
    };
    assert_eq!(applied.steps(&disabled_empty), vec![Step::DesktopLayer { enabled: false }]);
    assert_eq!(applied.steps(&disabled_empty), vec![]);

    assert_eq!(applied.steps(&enabled_empty), vec![Step::DesktopLayer { enabled: true }]);

    let builtin_off = Inputs {
        desktop_widgets: None,
        desktop_widgets_builtin: false,
        ..inputs(None)
    };
    let closed = Widgets { open: false, monitor_key: None, monitor_keys: vec![String::new()] };
    assert_eq!(
        applied.steps(&builtin_off),
        vec![Step::Widgets(closed), Step::DesktopLayer { enabled: false }]
    );

    assert_eq!(applied.steps(&inputs(None)), vec![Step::DesktopLayer { enabled: true }]);
}

#[test]
fn hidden_widgets_do_not_keep_the_desktop_canvas_open() {
    let all_hidden = r#"{"enabled":true,"monitorKey":"main","widgets":[{"id":"todos","hidden":true}]}"#;
    assert_eq!(
        widgets(Some(all_hidden)),
        Widgets { open: false, monitor_key: Some("main".to_owned()), monitor_keys: vec!["main".to_owned()] }
    );
    let mixed = r#"{"enabled":true,"monitorKey":"main","widgets":[{"id":"todos","hidden":true,"monitorKey":"left"},{"id":"clock","monitorKey":"right"}]}"#;
    assert_eq!(
        widgets(Some(mixed)),
        Widgets { open: true, monitor_key: Some("main".to_owned()), monitor_keys: vec!["right".to_owned()] }
    );
}

#[test]
fn the_taskbar_lyrics_window_follows_its_switch() {
    let mut applied = Applied::default();
    assert_eq!(applied.steps(&inputs(None)), vec![]);
    let on = Inputs { taskbar_lyrics: true, ..inputs(None) };
    assert_eq!(applied.steps(&on), vec![Step::TaskbarLyrics { open: true }]);
    assert_eq!(applied.steps(&on), vec![]);
    assert_eq!(applied.steps(&inputs(None)), vec![Step::TaskbarLyrics { open: false }]);
}
