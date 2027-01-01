use super::{Frame, Home, Saved, city, merge, pair};

const H: u64 = u64::MAX / 2;

fn reopen(saved: &Saved) -> Saved {
    let json = serde_json::to_string(saved).unwrap();
    serde_json::from_str::<Saved>(&json).unwrap().cleaned()
}

#[test]
fn restored_copies_keep_separate_settings_after_merge_and_another_edit() {
    let mut raw = pair();
    raw.cards.made = H - 1;
    raw.cards.items[0].id.clear();
    raw.cards.items[1].id = H.to_string();
    city(&mut raw.cards.items[0], "Paris", 5);
    city(&mut raw.cards.items[1], "Rome", 7);
    let before = reopen(&raw);
    let repaired = &before.cards.items[0].id;
    let original = &raw.cards.items[1];
    assert_ne!(repaired, &original.id);
    assert_eq!(before.cards.get(&original.id), Some(original));
    let mut changed = before.clone();
    city(&mut changed.cards.items[0], "Oslo", 6);
    let mut switched = before.clone();
    assert!(switched.cards.set_click_through(&original.id, true));
    let mut expected = changed.clone();
    expected.cards.items[1].click_through = true;
    for (latest, proposed) in [(&changed, &switched), (&switched, &changed)] {
        let merged = merge(&before, latest, proposed).unwrap();
        assert!(!merged.conflict);
        let saved = reopen(&merged.desktop);
        assert_eq!(saved, expected);
        let mut edited = saved.clone();
        city(&mut edited.cards.items[1], "Tokyo", 8);
        let result = merge(&saved, &saved, &edited).unwrap();
        assert!(!result.conflict);
        let restored = reopen(&result.desktop);
        assert_eq!(restored.cards.get(repaired), Some(&changed.cards.items[0]));
        assert_eq!(restored.cards.get(&original.id), Some(&edited.cards.items[1]));
        assert_eq!(restored, edited);
    }
}

#[test]
fn the_last_two_numbers_can_be_merged_in_reverse_display_order() {
    let mut before = pair();
    before.cards.made = H - 2;
    let mut proposed = before.clone();
    for (number, name) in [(H - 1, "Paris"), (H, "Rome")] {
        let id = proposed
            .cards
            .add("p", "clock", Home::default(), Frame::default());
        assert_eq!(id, Some(number.to_string()));
        city(proposed.cards.items.last_mut().unwrap(), name, 1);
    }
    proposed.cards.items.swap(2, 3);
    let merged = merge(&before, &before, &proposed).unwrap();
    assert!(!merged.conflict);
    assert_eq!(reopen(&merged.desktop), proposed);
}

#[test]
fn a_competing_or_removed_last_copy_cannot_be_overwritten_or_reused() {
    let mut before = pair();
    before.cards.made = H - 1;
    let mut proposed = before.clone();
    let id = proposed
        .cards
        .add("p", "clock", Home::default(), Frame::default())
        .unwrap();
    assert_eq!(id, H.to_string());
    city(&mut proposed.cards.items[2], "Paris", 1);
    let mut latest = proposed.clone();
    city(&mut latest.cards.items[2], "Rome", 1);
    let mut removed = latest.clone();
    removed.cards.remove(&id).unwrap();
    for current in [&latest, &removed] {
        let result = merge(&before, current, &proposed).unwrap();
        assert!(result.conflict);
        assert_eq!(&result.desktop, current);
    }
}

#[test]
fn a_stale_counter_cannot_open_a_gap_below_an_existing_last_copy() {
    let mut before = pair();
    before.cards.made = H - 2;
    let mut proposed = before.clone();
    let id = proposed
        .cards
        .add("p", "clock", Home::default(), Frame::default());
    assert_eq!(id, Some((H - 1).to_string()));
    let mut latest = before.clone();
    latest.cards.items[1].id = H.to_string();
    city(&mut latest.cards.items[1], "Rome", 7);
    let result = merge(&before, &latest, &proposed).unwrap();
    assert!(result.conflict);
    assert_eq!(result.desktop, latest);
}

#[test]
fn merge_rejects_a_counter_above_the_limit_in_any_snapshot() {
    let before = pair();
    for made in [H + 1, u64::MAX] {
        let mut bad = before.clone();
        bad.cards.made = made;
        assert!(merge(&bad, &before, &before).is_err());
        assert!(merge(&before, &bad, &before).is_err());
        assert!(merge(&before, &before, &bad).is_err());
    }
}
