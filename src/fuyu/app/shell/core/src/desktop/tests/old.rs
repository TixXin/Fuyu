use super::{frame, two};
use crate::desktop::{
    old::{Brought, OldDesktop},
    plan::plan,
};

fn read(text: &str) -> Brought {
    serde_json::from_str::<OldDesktop>(text)
        .unwrap_or_default()
        .bring(owner)
}

fn owner(widget: &str, plugin: Option<&str>) -> Option<(String, String)> {
    match (widget, plugin) {
        ("todos", _) => Some(("@a/todos".into(), "list".into())),
        (_, Some("@a/weather")) => Some(("@a/weather".into(), "card".into())),
        _ => None,
    }
}

#[test]
fn the_old_desktop_comes_over_with_its_places_sizes_and_screens() {
    let text = r#"{"enabled":true,"locked":true,"opacity":84,"monitorKey":"0,0:3840x2160","widgets":[
        {"id":"todos","size":"m","x":1600,"y":32,"appearance":{"material":"solid"}},
        {"id":"todos#2","widgetId":"todos","size":"s","x":35,"y":50,"width":400,"height":240,"monitorKey":"-1920,0:1920x1080"},
        {"id":"card","pluginId":"@a/weather","size":"xl","x":16,"y":400},
        {"id":"battery","size":"s","x":16,"y":16},
        {"id":"todos","size":"s","x":0,"y":0},
        {"id":"todos#3","widgetId":"todos","size":"s","x":0,"y":0,"hidden":true},
        9]}"#;
    let brought = read(text);
    assert!(brought.saved.settings.on && brought.saved.settings.locked);
    assert_eq!(brought.left_behind, ["battery"]);
    let cards = brought.saved.cards;
    let spots = plan(&cards, &two());
    let seen: Vec<_> = spots.iter().map(|spot| (spot.ground, spot.frame)).collect();
    assert_eq!(
        seen,
        [
            (1, frame(1600.0, 32.0, 320.0, 176.0)),
            (0, frame(32.0, 48.0, 400.0, 240.0)),
            (1, frame(16.0, 400.0, 480.0, 304.0)),
        ]
    );
}

#[test]
fn an_old_desktop_that_was_never_used_or_cannot_be_read_brings_nothing() {
    assert_eq!(read("not json"), Brought::default());
    assert_eq!(read(r#"{"widgets":5}"#), Brought::default());
    let bare = read(r#"{"enabled":true}"#);
    assert!(bare.saved.settings.on && bare.saved.is_untouched());
    assert!(read(r#"{"widgets":[]}"#).saved.cards.items.is_empty());
}
