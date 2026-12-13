use serde_json::json;

use super::{reminder_of, BreakClock, BreakItem, BreakSettings, Presence, AWAY_AFTER_SECONDS, MAX_STEP_MS};
use crate::{
    locale::Locale,
    reminders::{ReminderAction, ReminderIcon, SNOOZE_MS},
};

const MINUTE: i64 = 60_000;
const HERE: Presence = Presence { idle_seconds: Some(0), locked: false };

fn settings(value: serde_json::Value) -> BreakSettings {
    BreakSettings::parse(Some(&value.to_string()))
}

fn on() -> BreakSettings {
    settings(json!({ "enabled": true }))
}

fn run(settings: &BreakSettings, minutes: usize, presence: Presence) -> (BreakClock, Vec<String>) {
    let mut clock = BreakClock::new();
    let mut due = Vec::new();
    for _ in 0..minutes {
        due = clock.advance(settings, MINUTE, presence).into_iter().map(|item| item.id.clone()).collect();
    }
    (clock, due)
}

fn elapsed(clock: &BreakClock) -> Vec<(&str, i64)> {
    clock.progress().iter().map(|(id, elapsed)| (id.as_str(), *elapsed)).collect()
}

#[test]
fn defaults_are_off_with_a_60_minute_sit_and_a_20_minute_eye_reminder() {
    for raw in [None, Some("broken"), Some("\"text\""), Some("{}")] {
        let read = BreakSettings::parse(raw);
        assert!(!read.running(), "{raw:?}");
        assert_eq!(read.items.iter().map(|item| (item.id.as_str(), item.minutes)).collect::<Vec<_>>(), [("sit", 60), ("eyes", 20)]);
    }
}

#[test]
fn bad_fields_fall_back_and_repeated_or_nameless_items_are_dropped() {
    let read = settings(json!({
        "enabled": true,
        "items": [
            { "id": "a", "name": "x".repeat(60), "icon": "rocket", "minutes": 0 },
            { "id": "a", "minutes": 5 },
            { "id": "", "minutes": 5 },
            { "id": "b", "icon": "water", "minutes": 900.4, "enabled": false },
            { "id": "c", "icon": "flag", "minutes": "ten" },
        ],
    }));
    let items: Vec<_> = read.items.iter().map(|item| (item.id.as_str(), item.name.len(), item.icon, item.minutes, item.enabled)).collect();
    assert_eq!(items, [("a", 40, ReminderIcon::Bell, 1, true), ("b", 0, ReminderIcon::Water, 480, false), ("c", 0, ReminderIcon::Bell, 60, true)]);
    assert!(settings(json!({ "enabled": true, "items": [] })).items.is_empty());
    assert!(!settings(json!({ "enabled": "yes" })).enabled);
    let many: Vec<_> = (0..12).map(|index| json!({ "id": index.to_string() })).collect();
    assert_eq!(settings(json!({ "items": many })).items.len(), 8);
}

#[test]
fn each_reminder_comes_due_after_its_own_interval_and_stays_due() {
    assert_eq!(run(&on(), 19, HERE).1, Vec::<String>::new());
    assert_eq!(run(&on(), 20, HERE).1, ["eyes"]);
    let (clock, due) = run(&on(), 61, HERE);
    assert_eq!(due, ["sit", "eyes"]);
    assert_eq!(elapsed(&clock), [("eyes", 20 * MINUTE), ("sit", 60 * MINUTE)]);
}

#[test]
fn being_away_or_locked_does_not_count() {
    let away = |idle: u32, locked: bool| run(&on(), 30, Presence { idle_seconds: Some(idle), locked }).0;
    assert_eq!(elapsed(&away(AWAY_AFTER_SECONDS, false)), [("eyes", 0), ("sit", 0)]);
    assert_eq!(elapsed(&away(0, true)), [("eyes", 0), ("sit", 0)]);
    assert_eq!(elapsed(&away(AWAY_AFTER_SECONDS - 1, false))[1], ("sit", 30 * MINUTE));
    assert_eq!(elapsed(&run(&on(), 5, Presence::default()).0)[1], ("sit", 5 * MINUTE));
}

#[test]
fn a_long_gap_such_as_sleep_counts_as_one_minute_and_a_clock_set_back_as_none() {
    let mut clock = BreakClock::new();
    clock.advance(&on(), 3 * 60 * MINUTE, HERE);
    assert_eq!(clock.progress()["sit"], MAX_STEP_MS);
    clock.advance(&on(), -1_000, HERE);
    assert_eq!(clock.progress()["sit"], MAX_STEP_MS);
}

#[test]
fn turned_off_and_removed_reminders_drop_their_progress() {
    let (mut clock, _) = run(&on(), 10, HERE);
    clock.advance(&settings(json!({ "enabled": true, "items": [{ "id": "sit", "minutes": 60, "enabled": false }] })), MINUTE, HERE);
    assert_eq!(elapsed(&clock), []);
    let (mut clock, _) = run(&on(), 10, HERE);
    clock.advance(&settings(json!({ "enabled": false })), MINUTE, HERE);
    assert_eq!(elapsed(&clock), []);
}

#[test]
fn snoozing_brings_it_back_after_five_minutes_and_skipping_starts_over() {
    let on = on();
    let (mut clock, _) = run(&on, 20, HERE);
    assert!(clock.acted(&on, "break:eyes", ReminderAction::Snooze));
    assert_eq!(clock.progress()["eyes"], 20 * MINUTE - SNOOZE_MS);
    for _ in 0..4 {
        assert!(clock.advance(&on, MINUTE, HERE).is_empty());
    }
    assert_eq!(clock.advance(&on, MINUTE, HERE).len(), 1);
    assert!(clock.acted(&on, "break:eyes", ReminderAction::Dismiss));
    assert_eq!(clock.progress()["eyes"], 0);
    assert_eq!(clock.progress()["sit"], 25 * MINUTE);
    assert!(!clock.acted(&on, "todos:eyes", ReminderAction::Dismiss));

    let short = settings(json!({ "enabled": true, "items": [{ "id": "a", "minutes": 2 }] }));
    let (mut clock, _) = run(&short, 2, HERE);
    clock.acted(&short, "break:a", ReminderAction::Snooze);
    assert_eq!(clock.progress()["a"], 0);
}

#[test]
fn the_reminder_uses_the_users_name_or_one_in_the_interface_language() {
    let item = |id: &str, name: &str, icon| BreakItem { id: id.into(), name: name.into(), icon, minutes: 45, enabled: true };
    let sit = reminder_of(&item("sit", " ", ReminderIcon::Stand), Locale::Chinese);
    assert_eq!((sit.id.as_str(), sit.title.as_str(), sit.detail.as_deref()), ("break:sit", "久坐", Some("坐了 45 分钟，起来走走")));
    assert!(sit.owner_snoozes && sit.snoozable);
    assert_eq!(reminder_of(&item("sit", "", ReminderIcon::Stand), Locale::English).title, "Stand up");
    assert_eq!(reminder_of(&item("x", "", ReminderIcon::Water), Locale::English).title, "Drink water");
    assert_eq!(reminder_of(&item("x", " 遛狗 ", ReminderIcon::Bell), Locale::English).title, "遛狗");
}
