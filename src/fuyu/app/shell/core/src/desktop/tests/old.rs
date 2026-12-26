use std::collections::BTreeMap;

use super::{frame, two};
use crate::desktop::{cards::Cards, frame::Frame, old::OldDesktop, plan::plan};

fn read(text: &str) -> OldDesktop {
    serde_json::from_str(text).unwrap_or_default()
}

fn brought(old: &OldDesktop) -> (Cards, BTreeMap<String, String>, usize) {
    let (mut cards, mut came) = Default::default();
    let waiting = old.bring(&mut cards, &mut came, owner);
    (cards, came, waiting)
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
    let old = read(text);
    assert!(old.settings().on && old.settings().locked && old.was_used());
    let (cards, came, waiting) = brought(&old);
    assert_eq!(waiting, 1);
    let ids: Vec<_> = came.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();
    assert_eq!(ids, [("card", "3"), ("todos", "1"), ("todos#2", "2")]);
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
fn a_card_that_waited_comes_later_without_the_others_coming_again() {
    let old = read(
        r#"{"monitorKey":"a","widgets":[{"id":"todos","size":"m","x":16,"y":16},
        {"id":"battery","size":"s","x":400,"y":16},{"id":"network","size":"s","x":800,"y":16}]}"#,
    );
    let (mut cards, mut came, waiting) = brought(&old);
    assert_eq!(waiting, 2);
    let todos = cards.items[0].id.clone();
    cards.remove(&todos);
    let user = cards.add("@a/clock", "card", crate::desktop::ground::Home { id: String::new(), key: "a".into() }, frame(800.0, 16.0, 208.0, 144.0));
    assert!(user.is_some());
    let now = |widget: &str, _: Option<&str>| Some(("@a/new".to_owned(), widget.to_owned()));
    assert_eq!(old.bring(&mut cards, &mut came, now), 0);
    let seen: Vec<_> = cards.items.iter().map(|card| (card.widget.as_str(), card.frame)).collect();
    let battery = frame(400.0, 16.0, 208.0, 144.0);
    let taken = Frame::default();
    assert_eq!(seen[1..], [("battery", battery), ("network", taken)]);
    assert_eq!(old.bring(&mut cards, &mut came, now), 0);
    assert_eq!(cards.items.len(), 3);
}

#[test]
fn an_old_desktop_that_was_never_used_or_cannot_be_read_brings_nothing() {
    for text in ["not json", r#"{"widgets":5}"#, r#"{"enabled":true}"#] {
        let old = read(text);
        assert_eq!(brought(&old), Default::default(), "{text}");
        assert!(!old.was_used());
    }
    assert!(read(r#"{"enabled":true}"#).settings().on);
    assert!(read(r#"{"widgets":[]}"#).was_used());
}
