use super::{Card, Frame, Saved, merge};
use crate::{board::layout::Setting, desktop::ground::Home};

mod number;

fn pair() -> Saved {
    let mut saved = Saved::default();
    for x in [16.0, 256.0] {
        saved.cards.add("p", "clock", Home::default(), Frame::new(x, 16.0, 208.0, 144.0)).unwrap();
    }
    saved.cards.items[0].click_through = true;
    saved
}

fn city(card: &mut Card, name: &str, revision: u64) {
    card.settings.insert("city".to_owned(), Setting::Text(name.to_owned()));
    card.revision = revision;
}

#[test]
fn a_drag_and_a_switch_on_another_copy_work_in_both_orders() {
    let before = pair();
    let mut switched = before.clone();
    switched.cards.set_click_through("1", false);
    switched.settings.locked = true;
    let mut moved = before.clone();
    let home = Home { id: "left".into(), key: "-1920,0:1920x1080".into() };
    let frame = Frame::new(48.0, 96.0, 320.0, 176.0);
    moved.cards.put("2", home.clone(), frame);
    let mut expected = switched.clone();
    expected.cards.put("2", home, frame);
    for (latest, proposed) in [(&switched, &moved), (&moved, &switched)] {
        let result = merge(&before, latest, proposed).unwrap();
        assert!(!result.conflict);
        assert_eq!(result.desktop, expected);
    }
}

#[test]
fn placement_click_through_and_configuration_of_one_instance_survive_each_other() {
    let before = pair();
    let mut moved = before.clone();
    moved.cards.items[0].frame.top = 96.0;
    let mut switched = before.clone();
    switched.cards.items[0].click_through = false;
    let mut latest = moved.clone();
    latest.cards.items[0].click_through = false;
    for (left, right) in [(&switched, &moved), (&moved, &switched)] {
        let result = merge(&before, left, right).unwrap();
        assert!(!result.conflict);
        assert_eq!(result.desktop, latest);
    }
    let mut proposed = before.clone();
    city(&mut proposed.cards.items[0], "Rome", 1);
    let mut expected = latest.clone();
    city(&mut expected.cards.items[0], "Rome", 1);
    for (latest, proposed) in [(&latest, &proposed), (&proposed, &latest)] {
        let result = merge(&before, latest, proposed).unwrap();
        assert!(!result.conflict);
        assert_eq!(result.desktop, expected);
    }
}

#[test]
fn competing_frames_and_configuration_revisions_keep_the_winner_as_a_unit() {
    let mut before = pair();
    city(&mut before.cards.items[0], "Paris", 5);
    let mut latest = before.clone();
    latest.cards.items[0].home.id = "side".into();
    city(&mut latest.cards.items[0], "Rome", 6);
    let mut proposed = before.clone();
    proposed.cards.items[0].frame.width = 320.0;
    city(&mut proposed.cards.items[0], "Oslo", 6);
    proposed.settings.on = true;
    let result = merge(&before, &latest, &proposed).unwrap();
    assert!(result.conflict && result.desktop.settings.on);
    assert_eq!(result.desktop.cards, latest.cards);

    for revision in [4, 5] {
        let mut stale = before.clone();
        city(&mut stale.cards.items[0], "Tokyo", revision);
        let result = merge(&before, &before, &stale).unwrap();
        assert!(result.conflict);
        assert_eq!(result.desktop, before);
    }
    let mut same_config = before.clone();
    same_config.cards.items[0].revision += 1;
    let result = merge(&before, &same_config, &proposed).unwrap();
    assert!(result.conflict);
    assert_eq!(result.desktop.cards.items[0].revision, 6);
    assert_eq!(result.desktop.cards.items[0].settings, before.cards.items[0].settings);
}

#[test]
fn a_late_change_neither_recreates_a_deleted_copy_nor_edits_a_new_owner() {
    let before = pair();
    let mut proposed = before.clone();
    proposed.cards.items[0].frame.left = 64.0;
    city(&mut proposed.cards.items[0], "Oslo", 1);
    let mut deleted = before.clone();
    deleted.cards.remove("1");
    let mut other_plugin = before.clone();
    other_plugin.cards.items[0].plugin = "other".into();
    let mut other_widget = before.clone();
    other_widget.cards.items[0].widget = "other".into();
    for latest in [deleted, other_plugin, other_widget] {
        let result = merge(&before, &latest, &proposed).unwrap();
        assert!(result.conflict);
        assert_eq!(result.desktop, latest);
    }
}

#[test]
fn additions_deletions_and_sorting_preserve_newer_cards_and_never_reuse_numbers() {
    let before = pair();
    let mut latest = before.clone();
    latest.cards.add("q", "other", Home::default(), Frame::default()).unwrap();
    latest.cards.items.swap(1, 2);
    let mut reordered = before.clone();
    reordered.cards.items.reverse();
    let sorted = merge(&before, &latest, &reordered).unwrap();
    assert!(!sorted.conflict);
    let ids: Vec<_> = sorted.desktop.cards.items.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["2", "3", "1"]);

    let mut removed = before.clone();
    removed.cards.remove("1");
    let result = merge(&before, &latest, &removed).unwrap();
    assert!(!result.conflict);
    assert_eq!(result.desktop.cards.items, latest.cards.items[1..]);
    assert_eq!(result.desktop.cards.made, 3);
    let mut collision = before.clone();
    collision.cards.add("p", "clock", Home::default(), Frame::default()).unwrap();
    let mut already_removed = before.clone();
    already_removed.cards.made = 3;
    for current in [&latest, &already_removed] {
        let result = merge(&before, current, &collision).unwrap();
        assert!(result.conflict);
        assert_eq!(&result.desktop, current);
    }
}

#[test]
fn removing_a_card_that_has_changed_is_a_conflict_but_leaving_it_alone_is_safe() {
    let before = pair();
    let mut latest = before.clone();
    latest.cards.items[0].frame.top = 160.0;
    let mut remove = before.clone();
    remove.cards.remove("1");
    let result = merge(&before, &latest, &remove).unwrap();
    assert!(result.conflict);
    assert_eq!(result.desktop, latest);
    let result = merge(&before, &remove, &before).unwrap();
    assert!(!result.conflict);
    assert_eq!(result.desktop, remove);
}
