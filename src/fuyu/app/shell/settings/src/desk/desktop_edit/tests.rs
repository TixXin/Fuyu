use std::sync::mpsc;

use super::{DESKTOP, Preferences, Saved, Value, json};
use crate::{Desk, DesktopSave, Source};
use app_shell_core::desktop::{frame::Frame, ground::Home};

fn setup() -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn notifications(kept: &Preferences) -> mpsc::Receiver<String> {
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    heard
}

#[test]
fn a_source_without_edit_support_never_falls_back_to_replacing_the_desktop() {
    let source = crate::tests::source::Told::default();
    let mut proposed = Saved::default();
    proposed.settings.on = true;
    assert!(source.set_desktop_from(&Saved::default(), &proposed).is_err());
    assert!(source.take().is_empty());
    assert_eq!(source.desktop().0, Saved::default());
}

#[test]
fn a_delayed_drag_preserves_the_switch_reordered_cards_and_unrecognized_fields_on_disk() {
    let (home, kept, desk) = setup();
    let source: &dyn Source = &desk;
    let other = json!({"items":[{"id":"2","widget":"clock"}]});
    kept.set("layout", &other).unwrap();
    let mut raw = json!({
        "on":true, "made":2, "future":{"keep":1},
        "items":[
            {"id":"1","plugin":"p","widget":"clock","click_through":true,"color":"auto"},
            {"id":"2","plugin":"p","widget":"clock","home":{"id":"main","extra":5},
             "left":16,"top":32,"width":208,"height":144,"extra":"here"}
        ]
    });
    kept.set(DESKTOP, &raw).unwrap();
    let before = source.desktop().0;
    let mut drag = before.clone();
    drag.cards.items[1].home.id = "side".into();
    drag.cards.items[1].frame.left = 320.0;
    let mut switch = before.clone();
    switch.cards.set_click_through("1", false);
    switch.cards.items.reverse();
    switch.settings.locked = true;
    let heard = notifications(&kept);
    assert_eq!(source.set_desktop_from(&before, &switch), Ok(DesktopSave::Saved));
    assert_eq!(source.set_desktop_from(&before, &drag), Ok(DesktopSave::Saved));
    assert_eq!(source.set_desktop_from(&before, &drag), Ok(DesktopSave::Unchanged));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [DESKTOP, DESKTOP]);

    raw["locked"] = json!(true);
    raw["items"][0].as_object_mut().unwrap().remove("click_through");
    raw["items"][1]["home"]["id"] = json!("side");
    raw["items"][1]["left"] = json!(320.0);
    raw["items"].as_array_mut().unwrap().reverse();
    let again = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(again.get::<Value>(DESKTOP).unwrap(), Some(raw));
    assert_eq!(again.get::<Value>("layout").unwrap(), Some(other));
}

#[test]
fn old_cards_without_numbers_or_revision_get_stable_ids_before_another_card_is_added() {
    let (_home, kept, desk) = setup();
    let raw = json!({"items":[{"plugin":"p","widget":"w","settings":{"city":"Paris"}}]});
    kept.set(DESKTOP, &raw).unwrap();
    let before = desk.desktop().0;
    let mut switched = before.clone();
    switched.cards.set_click_through("1", true);
    assert_eq!(desk.set_desktop_from(&before, &switched), Ok(DesktopSave::Saved));
    let mut expected = raw;
    expected["items"][0]["click_through"] = json!(true);
    assert_eq!(kept.get::<Value>(DESKTOP).unwrap(), Some(expected));
    assert_eq!(desk.set_desktop_from(&switched, &before), Ok(DesktopSave::Saved));
    let mut next = before.clone();
    next.cards.add("p", "w", Home::default(), Frame::default()).unwrap();
    assert_eq!(desk.set_desktop_from(&before, &next), Ok(DesktopSave::Saved));
    assert_eq!(desk.desktop().0, next);
    let mut edited = before.clone();
    edited.cards.items[0].settings.clear();
    edited.cards.items[0].revision = 1;
    assert_eq!(desk.set_desktop_from(&before, &edited), Ok(DesktopSave::Saved));
    let saved = kept.get::<Value>(DESKTOP).unwrap().unwrap();
    assert_eq!(saved["items"][0]["id"], "1");
    assert_eq!(saved["items"][0]["revision"], 1);
    assert!(saved["items"][0].get("settings").is_none());
    assert_eq!(saved["items"][1]["id"], "2");
    assert_eq!(saved["made"], 2);
}

#[test]
fn conflicts_and_no_ops_do_not_send_false_save_notifications() {
    let (_home, kept, desk) = setup();
    let before = Saved::default();
    let mut first = before.clone();
    first.cards.add("p", "w", Home::default(), Frame::new(16.0, 16.0, 208.0, 144.0)).unwrap();
    assert_eq!(desk.set_desktop_from(&before, &first), Ok(DesktopSave::Saved));
    let mut moved = first.clone();
    moved.cards.items[0].frame.left = 96.0;
    let mut late = first.clone();
    late.cards.items[0].frame.left = 128.0;
    assert_eq!(desk.set_desktop_from(&first, &moved), Ok(DesktopSave::Saved));
    let heard = notifications(&kept);
    assert_eq!(desk.set_desktop_from(&first, &late), Ok(DesktopSave::Conflict));
    assert_eq!(desk.set_desktop_from(&first, &first), Ok(DesktopSave::Unchanged));
    assert_eq!(desk.desktop().0, moved);
    assert!(heard.try_recv().is_err());
    let mut removed = moved.clone();
    removed.cards.remove("1");
    assert_eq!(desk.set_desktop_from(&moved, &removed), Ok(DesktopSave::Saved));
    assert_eq!(desk.set_desktop_from(&first, &late), Ok(DesktopSave::Conflict));
    assert_eq!(desk.desktop().0, removed);
}

#[test]
fn a_conflict_keeps_the_winning_frame_and_stores_independent_switches() {
    let (home, _kept, desk) = setup();
    let mut before = Saved::default();
    before.cards.add("p", "w", Home::default(), Frame::new(16.0, 16.0, 208.0, 144.0)).unwrap();
    desk.set_desktop(&before).unwrap();
    let mut latest = before.clone();
    latest.cards.items[0].frame.top = 80.0;
    assert_eq!(desk.set_desktop_from(&before, &latest), Ok(DesktopSave::Saved));
    let mut late = before.clone();
    late.cards.items[0].frame.top = 112.0;
    late.cards.set_click_through("1", true);
    assert_eq!(desk.set_desktop_from(&before, &late), Ok(DesktopSave::Conflict));
    latest.cards.set_click_through("1", true);
    assert_eq!(desk.desktop(), (latest.clone(), None));
    let again = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    assert_eq!(again.desktop(), (latest, None));
}

#[test]
fn rejected_data_does_not_turn_into_a_new_empty_desktop() {
    let (_home, kept, desk) = setup();
    let card = json!({"id":"1","plugin":"p","widget":"w"});
    let mut proposed = Saved::default();
    proposed.settings.on = true;
    for bad in [
        Value::Null, json!(false), json!({"items":null}), json!({"locked":0}),
        json!({"items":[card, null]}), json!({"items":[card, card]}),
        json!({"items":[{"plugin":"p"}]}),
        json!({"items":[{"plugin":"p","widget":"w","click_through":123}]}),
        json!({"items":[{"plugin":"p","widget":"w","settings":{"name":[]}}]}),
        json!({"items":[{"plugin":"p","widget":"w","revision":"bad"}]}),
        json!({"items":[{"plugin":"p","widget":"w","home":[]}]}),
    ] {
        kept.set(DESKTOP, &bad).unwrap();
        assert!(desk.set_desktop_from(&Saved::default(), &proposed).is_err());
        assert_eq!(kept.get::<Value>(DESKTOP).unwrap(), Some(bad));
    }
}

#[test]
fn invalid_drafts_cannot_partially_change_the_stored_desktop() {
    let (_home, kept, desk) = setup();
    let before = Saved::default();
    let mut draft = before.clone();
    draft.settings.on = true;
    draft.cards.add("p", "w", Home::default(), Frame::default()).unwrap();
    draft.cards.items.push(draft.cards.items[0].clone());
    assert!(desk.set_desktop_from(&before, &draft).is_err());
    draft.cards.items.pop();
    draft.cards.items[0].frame.top = f64::NAN;
    assert!(desk.set_desktop_from(&before, &draft).is_err());
    assert_eq!(kept.get::<Value>(DESKTOP).unwrap(), None);
}

#[test]
fn a_failed_write_leaves_the_snapshot_and_notification_stream_untouched() {
    let (home, kept, desk) = setup();
    let heard = notifications(&kept);
    let mut proposed = Saved::default();
    proposed.settings.on = true;
    let path = home.path().join("settings.json");
    assert_eq!(desk.set_desktop_from(&proposed, &proposed), Ok(DesktopSave::Unchanged));
    assert!(!path.exists());
    std::fs::create_dir(&path).unwrap();
    assert!(desk.set_desktop_from(&Saved::default(), &proposed).is_err());
    assert!(heard.try_recv().is_err());
    assert_eq!(kept.get::<Value>(DESKTOP).unwrap(), None);
    std::fs::remove_dir(path).unwrap();
    assert_eq!(desk.set_desktop_from(&Saved::default(), &proposed), Ok(DesktopSave::Saved));
    assert_eq!(desk.desktop().0, proposed);
}

fn card(saved: &Saved, plugin: &str) -> Saved {
    let mut next = saved.clone();
    next.cards.add(plugin, "card", Home::default(), Frame::new(40.0, 56.0, 208.0, 144.0)).unwrap();
    next
}

#[test]
fn an_undo_puts_back_a_card_where_it_was_and_takes_only_the_one_named() {
    let empty = Saved::default();
    let placed = card(&empty, "tea");
    assert!(matches!(super::WidgetEdit::undoing(&empty, &placed), Some(super::WidgetEdit::Back(cards)) if cards == placed.cards.items));
    let two = card(&placed, "tea");
    let mut one = two.clone();
    one.cards.remove("2");
    assert!(matches!(super::WidgetEdit::undoing(&two, &one), Some(super::WidgetEdit::Take(card)) if card.id == "2"));
    assert!(super::WidgetEdit::undoing(&placed, &two).is_none());
}

#[test]
fn an_undo_refuses_a_widget_that_was_put_back_elsewhere() {
    let empty = Saved::default();
    let proposed = card(&empty, "tea");
    let edit = super::WidgetEdit::undoing(&empty, &proposed).unwrap();
    assert!(edit.accepts(&empty, &empty, None));
    assert!(!edit.accepts(&empty, &proposed, None));
}
