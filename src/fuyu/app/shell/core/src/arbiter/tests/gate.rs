use crate::arbiter::{
    gate::{GAP_MS, Gate, MERGE_MS, Merge, TINT_GAP_MS, WRITES_MAX, WRITES_WINDOW_MS, Writes},
    lane::Lane,
    limits::{Part, cut},
};

fn showing(value: &'static str) -> Gate<&'static str> {
    let mut gate = Gate::new(GAP_MS);
    assert!(gate.ask(Some(value), false, 0.0));
    gate
}

#[test]
fn an_icon_that_alternates_shows_one_change_per_gap_and_ends_on_the_last_value() {
    let mut gate = Gate::new(GAP_MS);
    let mut seen = Vec::new();
    for index in 0..30_usize {
        let now = index as f64 * 340.0;
        gate.ask(Some(["alert", "bell"][index % 2]), false, now);
        if seen.last() != gate.shown() {
            seen.extend(gate.shown().copied());
        }
    }
    assert!(seen.len() <= 3, "{seen:?}");
    gate.tick(false, 30.0 * 340.0 + GAP_MS);
    assert_eq!(gate.shown(), Some(&"bell"));
}

#[test]
fn a_quick_clear_and_set_keeps_what_is_shown() {
    let mut gate = showing("A");
    for index in 0..8 {
        let now = f64::from(index) * 340.0;
        assert!(!gate.ask(None, false, now));
        assert!(!gate.ask(Some("A"), false, now + 170.0));
        assert_eq!(gate.shown(), Some(&"A"));
    }
    assert_eq!(gate.due_at(), None);
}

#[test]
fn changes_while_frozen_wait_and_apply_once() {
    let mut gate = showing("99");
    for index in 1..7 {
        let value = if index % 2 == 0 { "!" } else { "7" };
        assert!(!gate.ask(Some(value), true, f64::from(index) * 6_000.0));
    }
    assert_eq!(gate.shown(), Some(&"99"));
    assert!(gate.tick(false, 37_000.0));
    assert_eq!(gate.shown(), Some(&"!"));
}

#[test]
fn deferred_changes_merge_to_the_last_value() {
    let mut gate = showing("1");
    assert!(!gate.ask(Some("2"), false, 1_000.0));
    assert!(!gate.ask(Some("3"), false, 2_000.0));
    assert_eq!(gate.due_at(), Some(GAP_MS));
    assert!(gate.tick(false, GAP_MS));
    assert_eq!(gate.shown(), Some(&"3"));
    assert!(!gate.ask(Some("4"), false, GAP_MS + 1_000.0));
}

#[test]
fn going_back_to_the_shown_value_cancels_the_pending_change() {
    let mut gate = showing("1");
    gate.ask(Some("2"), false, 500.0);
    gate.ask(Some("1"), false, 1_000.0);
    assert!(!gate.tick(false, 20_000.0));
    assert_eq!(gate.shown(), Some(&"1"));
}

#[test]
fn a_plugin_writes_at_most_thirty_times_in_ten_seconds() {
    let mut writes = Writes::default();
    for _ in 0..WRITES_MAX {
        assert_eq!(writes.allow(0.0), Ok(()));
    }
    assert_eq!(writes.allow(4_000.0), Err(6_000.0));
    assert_eq!(writes.allow(WRITES_WINDOW_MS), Ok(()));
}

#[test]
fn every_part_has_a_usual_and_a_longest_time() {
    let line = |lane, asked| Part::Line.lasts_ms(lane, asked);
    assert_eq!(line(Lane::Ambient, None), None);
    assert_eq!(line(Lane::Ongoing, None), Some(60_000.0));
    assert_eq!(line(Lane::NeedsYou, None), Some(30_000.0));
    assert_eq!(line(Lane::Ongoing, Some(1e9)), Some(3_600_000.0));
    assert_eq!(line(Lane::NeedsYou, Some(1e9)), Some(300_000.0));
    assert_eq!(line(Lane::Ongoing, Some(f64::NAN)), Some(60_000.0));
    let glow = |asked| Part::Glow.lasts_ms(Lane::Ongoing, asked);
    assert_eq!(glow(None), Some(15_000.0));
    assert_eq!(glow(Some(1e9)), Some(300_000.0));
    assert_eq!(Part::Tint.lasts_ms(Lane::Ongoing, None), None);
}

#[test]
fn long_text_is_cut_with_a_mark() {
    assert_eq!(cut("  one\n two  ", 64), "one two");
    assert_eq!(cut("一二三四五", 5), "一二三四五");
    assert_eq!(cut("一二三四五六", 5), "一二三四…");
}

#[test]
fn changes_that_come_close_together_are_told_once() {
    let mut merge = Merge::default();
    for now in [0.0, 100.0, 249.0] {
        merge.changed(now);
        assert!(!merge.tick(now));
    }
    assert_eq!(merge.due_at(), Some(MERGE_MS));
    assert!(merge.tick(MERGE_MS));
    assert!(!merge.tick(MERGE_MS * 2.0));
    merge.changed(1_000.0);
    assert!(merge.tick(1_000.0 + MERGE_MS));
}

#[test]
fn a_plugin_tints_the_island_at_most_once_in_thirty_seconds_even_after_taking_it_back() {
    let mut tint = Gate::new(TINT_GAP_MS);
    assert!(tint.ask(Some("red"), false, 0.0));
    assert!(!tint.ask(Some("black"), false, 1_000.0));
    assert!(!tint.ask(Some("red"), false, 1_000.0));
    assert_eq!((tint.shown(), tint.due_at()), (Some(&"red"), None));
    assert!(!tint.ask(None, false, 2_000.0));
    assert!(!tint.ask(Some("blue"), false, 3_000.0));
    assert!(tint.tick(false, TINT_GAP_MS));
    assert_eq!(tint.shown(), Some(&"blue"));
}
