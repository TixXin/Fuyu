use std::sync::mpsc;

use app_shell_core::bar::items::Zone;

use super::{Placement, Preferences, Value, json};
use crate::{BarItemsSave::{Conflict, Saved, Unchanged}, Desk, Source};

pub(super) fn setup() -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

pub(super) fn notifications(kept: &Preferences) -> mpsc::Receiver<String> {
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    heard
}

#[test]
fn moves_and_single_resets_keep_later_sizes_absent_items_and_extra_fields_by_id() {
    let (home, kept, desk) = setup();
    let items = json!([
        {"id":"rust#bar", "zone":"left", "extra":{"mark":1}},
        {"id":"node#bar", "zone":"left"},
        {"id":"away#bar", "zone":"right", "hidden":true, "in_more":true},
        {"id":"other#bar", "zone":"right", "in_more":true}
    ]);
    kept.set("island", &json!({"bar_items":items})).unwrap();
    let source: &dyn Source = &desk;
    let original = source.island().0.bar_items;
    let mut proposed = original.clone();
    proposed.swap(0, 1);
    proposed[1].zone = Zone::Center;
    let mut latest = json!({
        "bar_items":items, "bar_mode":"fixed", "bar_fixed_width":631,
        "panel":{"width":900, "height":400},
        "page_sizes":{"other#page":{"width":710, "height":330}},
        "layout":{"order":["other#page"]}, "future":{"enabled":true}
    });
    latest["bar_items"][0]["extra"]["mark"] = json!(2);
    kept.set("island", &latest).unwrap();
    let heard = notifications(&kept);
    assert_eq!(source.set_bar_items(&original, &proposed), Ok(Saved));
    assert_eq!(source.set_bar_items(&original, &proposed), Ok(Unchanged));
    let id = "node#bar";
    assert_eq!(source.reset_bar_item(&original, id), Ok(Conflict));
    assert_eq!(source.reset_all_bar_items(&original), Ok(Conflict));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    assert_eq!(source.undo_bar_item_move(&proposed, &original, "rust#bar"), Ok(Saved));
    assert_eq!(source.set_bar_items(&original, &proposed), Ok(Saved));
    latest["bar_items"].as_array_mut().unwrap().swap(0, 1);
    latest["bar_items"][1]["zone"] = json!("center");
    let again = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(again.get::<Value>("island").unwrap(), Some(latest.clone()));
    let reopened = Desk::new(again.clone());
    latest["bar_items"].as_array_mut().unwrap().remove(0);
    assert_eq!(reopened.reset_bar_item(&proposed, id), Ok(Saved));
    assert_eq!(reopened.reset_bar_item(&proposed, id), Ok(Unchanged));
    assert_eq!(again.get::<Value>("island").unwrap(), Some(latest.clone()));
    let before = reopened.island().0.bar_items;
    assert_eq!(reopened.set_bar_items(&before, &proposed), Ok(Saved));
    let heard = notifications(&again);
    assert!(reopened.undo_bar_item_move(&proposed, &[], id).is_err());
    assert_eq!(reopened.undo_bar_item_move(&proposed, &before, id), Ok(Saved));
    assert_eq!(reopened.undo_bar_item_move(&proposed, &before, id), Ok(Unchanged));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    assert_eq!(again.get::<Value>("island").unwrap(), Some(latest));
    let mut visible = before.clone();
    visible[1].hidden = false;
    visible[2].in_more = false;
    assert_eq!(reopened.set_bar_items(&before, &visible), Ok(Saved));
    assert_eq!(reopened.undo_bar_item_move(&proposed, &before, id), Ok(Conflict));
    assert_eq!(reopened.island().0.bar_items, visible);
}

#[test]
fn several_items_are_cleared_in_one_write_and_come_back_where_they_were() {
    let (_home, kept, desk) = setup();
    let ids = ["one#bar", "two#bar", "three#bar", "four#bar"];
    let items = ids.map(|id| Placement::new(id, Zone::Left));
    kept.set("island", &json!({"bar_items":items})).unwrap();
    let heard = notifications(&kept);
    let gone = ["one#bar".to_owned(), "three#bar".to_owned()];
    let crate::BarMoveSave::Saved(mut receipt) = desk.clear_bar_items(&items, &gone).unwrap() else { panic!() };
    assert_eq!(desk.island().0.bar_items, [items[1].clone(), items[3].clone()]);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    assert!(matches!(desk.clear_bar_items(&items[..2], &gone), Ok(crate::BarMoveSave::Conflict)));
    assert_eq!(receipt.undo(), Ok(Saved));
    assert_eq!(desk.island().0.bar_items, items);
}

#[test]
fn missing_settings_are_auto_and_only_an_explicit_reset_clears_the_order() {
    let (home, kept, desk) = setup();
    let first = [Placement::new("one#bar", Zone::Left)];
    let other = [first[0].clone(), Placement::new("two#bar", Zone::Right)];
    assert_eq!(desk.set_bar_items(&[], &[]), Ok(Unchanged));
    assert_eq!(desk.set_bar_items(&first, &other), Ok(Conflict));
    assert!(!home.path().join("settings.json").exists());
    assert_eq!(desk.set_bar_items(&[], &first), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"bar_items":first})));
    assert_eq!(desk.set_bar_items(&[], &other), Ok(Conflict));
    assert!(desk.set_bar_items(&first, &[]).is_err());
    assert_eq!(desk.reset_bar_item(&first, "missing#bar"), Ok(Unchanged));
    assert_eq!(desk.reset_bar_item(&first, "one#bar"), Ok(Saved));
    assert!(desk.island().0.bar_items.is_empty());
    kept.set("island", &json!({"future":42})).unwrap();
    assert_eq!(desk.set_bar_items(&[], &[]), Ok(Unchanged));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"future":42})));
    assert_eq!(desk.set_bar_items(&[], &other), Ok(Saved));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"future":42, "bar_items":other})));
    assert_eq!(desk.reset_all_bar_items(&other), Ok(Saved));
    assert_eq!(desk.reset_all_bar_items(&other), Ok(Unchanged));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(json!({"future":42, "bar_items":[]})));
}

#[test]
fn bad_data_and_incomplete_drafts_never_replace_the_original() {
    let (_home, kept, desk) = setup();
    let item = Placement::new("one#bar", Zone::Left);
    let duplicate = [item.clone(), item.clone()];
    for bad in [
        Value::Null, json!({"bar_items":null}), json!({"bar_items":{}}),
        json!({"bar_items":[["one#bar", "left"]]}),
        json!({"bar_items":[{"zone":"left"}]}),
        json!({"bar_items":[{"id":" ", "zone":"left"}]}),
        json!({"bar_items":[{"id":"one#bar", "zone":"private-value"}]}),
        json!({"bar_items":[{"id":"one#bar", "zone":"left", "hidden":1}]}),
        json!({"bar_items":duplicate}),
    ] {
        kept.set("island", &bad).unwrap();
        let error = desk.set_bar_items(&[], &[]).unwrap_err();
        assert!(!error.contains("private-value"));
        assert_eq!(kept.get::<Value>("island").unwrap(), Some(bad));
    }
    let before = json!({"bar_items":[item, {"id":"away#bar","zone":"right","custom":1}]});
    kept.set("island", &before).unwrap();
    let original = desk.island().0.bar_items;
    let heard = notifications(&kept);
    assert!(desk.set_bar_items(&duplicate, &original).is_err());
    assert!(desk.set_bar_items(&original, &duplicate).is_err());
    assert!(desk.set_bar_items(&original, &original[..1]).is_err());
    assert!(desk.reset_all_bar_items(&duplicate).is_err());
    assert!(desk.reset_all_bar_items(&original).is_err());
    assert!(desk.reset_bar_item(&original, " ").is_err());
    assert!(desk.reset_bar_item(&original, "away#bar").is_err());
    assert!(desk.undo_bar_item_move(&original, &original[..1], "away#bar").is_err());
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(before));
    assert!(heard.try_recv().is_err());
}

#[test]
fn failed_write_leaves_memory_and_listeners_untouched() {
    let (home, kept, desk) = setup();
    let heard = notifications(&kept);
    std::fs::create_dir(home.path().join("settings.json")).unwrap();
    let proposed = [Placement::new("one#bar", Zone::Right)];
    assert!(desk.set_bar_items(&[], &proposed).is_err());
    assert_eq!(kept.get::<Value>("island").unwrap(), None);
    assert!(heard.try_recv().is_err());
}
