use crate::{
    board::layout::Setting,
    desktop::{
        MOST,
        cards::{Card, Cards},
        frame::Frame,
        ground::Home,
    },
};

const H: u64 = u64::MAX / 2;

fn copies(made: u64, ids: &[&str]) -> Cards {
    let items = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Card {
            id: (*id).into(),
            plugin: "p".into(),
            widget: "clock".into(),
            settings: [("city".into(), Setting::Text(format!("city-{i}")))].into(),
            revision: i as u64 + 1,
            click_through: i == 0,
            ..Card::default()
        })
        .collect();
    Cards { made, items }
}

fn add(cards: &mut Cards) -> Option<String> {
    cards.add("p", "clock", Home::default(), Frame::default())
}

fn exhausted(mut cards: Cards) {
    let before = cards.clone();
    assert!(cards.is_full());
    for _ in 0..2 {
        assert_eq!(add(&mut cards), None);
        assert_eq!(cards, before);
    }
}

#[test]
fn adding_uses_the_highest_saved_number_even_before_cleanup() {
    let raw = copies(40, &["41", "42"]);
    for mut cards in [raw.clone(), raw.clone().cleaned()] {
        assert_eq!(add(&mut cards).as_deref(), Some("43"));
        assert_eq!(cards.made, 43);
        assert_eq!(cards.items[..2], raw.items);
        assert!(cards.get("43").unwrap().settings.is_empty());
    }
    let mut last = copies(40, &[&(H - 1).to_string()]);
    assert_eq!(add(&mut last), Some(H.to_string()));
    assert_eq!(last.made, H);
    exhausted(last.clone());
    last.remove(&H.to_string()).unwrap();
    exhausted(last.cleaned());
}

#[test]
fn a_reserved_last_number_or_an_excessive_counter_never_wraps() {
    let raw = copies(H - 1, &["41", &H.to_string()]);
    exhausted(raw.clone());
    let clean = raw.clone().cleaned();
    assert_eq!(clean.items, raw.items);
    assert_eq!(clean.made, H);
    exhausted(clean);

    for made in [H, H + 1, u64::MAX] {
        let raw = copies(made, &["42"]);
        exhausted(raw.clone());
        let clean = raw.clone().cleaned();
        assert_eq!(clean.items, raw.items);
        assert_eq!(clean.made, H);
        assert_eq!(clean.clone().cleaned(), clean);
        exhausted(clean);
    }
}

#[test]
fn out_of_range_ids_are_preserved_without_using_them_as_counters() {
    let high = (H + 1).to_string();
    let max = u64::MAX.to_string();
    let raw = copies(H - 1, &[&high, "custom", &max]);
    let mut cards = raw.clone().cleaned();
    assert_eq!(cards, raw);
    assert_eq!(add(&mut cards), Some(H.to_string()));
    assert_eq!(cards.items[..3], raw.items);
    assert_eq!(cards.clone().cleaned(), cards);
    exhausted(cards);
}

#[test]
fn repairs_reserve_all_original_ids_before_filling_gaps() {
    let last = H.to_string();
    let high = (H + 1).to_string();
    let max = u64::MAX.to_string();
    for (ids, repairs) in [
        (["", "41", "41", &last, "recovered-1", "custom"], &[0, 2][..]),
        (["custom", "recovered-1", &last, "41", "41", ""], &[4, 5][..]),
        (["", &last, &last, "recovered-1", "custom", " "], &[0, 2, 5][..]),
        (["", &high, &high, &last, "recovered-1", &max], &[0, 2][..]),
    ] {
        let raw = copies(H - 1, &ids);
        let clean = raw.clone().cleaned();
        assert_eq!(clean.made, H);
        assert_eq!(clean.items.len(), raw.items.len());
        for (index, (old, card)) in raw.items.iter().zip(&clean.items).enumerate() {
            assert!(!card.id.trim().is_empty());
            assert_eq!(clean.get(&card.id), Some(card));
            let mut expected = old.clone();
            if repairs.contains(&index) {
                assert!(card.id.parse::<u64>().is_err());
                expected.id.clone_from(&card.id);
            }
            assert_eq!(card, &expected);
        }
        assert_eq!(clean.clone().cleaned(), clean);
        exhausted(clean);
    }
}

#[test]
fn the_last_free_recovery_id_can_repair_a_full_layout() {
    let mut raw = copies(u64::MAX, &[""; MOST]);
    for (i, card) in raw.items.iter_mut().enumerate().skip(1) {
        card.id = format!("recovered-{i}");
    }
    let clean = raw.clone().cleaned();
    let first = &clean.items[0];
    assert!(!first.id.is_empty() && first.id.parse::<u64>().is_err());
    assert!(raw.get(&first.id).is_none());
    raw.items[0].id.clone_from(&first.id);
    raw.made = H;
    assert_eq!(clean, raw);
    assert_eq!(clean.clone().cleaned(), clean);
}

#[test]
fn cleanup_uses_the_last_number_only_once() {
    for (ids, first_gap) in [(["", "41", "41"], 0), (["41", "41", ""], 1)] {
        let mut expected = copies(H - 1, &ids);
        let clean = expected.clone().cleaned();
        expected.items[first_gap].id = H.to_string();
        let other = &clean.items[2].id;
        assert!(!other.is_empty() && other.parse::<u64>().is_err());
        expected.items[2].id.clone_from(other);
        expected.made = H;
        assert_eq!(clean, expected);
        assert_eq!(clean.clone().cleaned(), clean);
        exhausted(clean);
    }
}
