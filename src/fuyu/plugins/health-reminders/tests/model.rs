use std::collections::BTreeMap;

use health_reminders::chime::gentle_chime_wav;
use health_reminders::model::{
    BreakIcon, CheckOutcome, DAY_MS, MAX_BREAKS, MIN_MS, Target, Tracker, clean_break_name,
    date_key_from_day, is_water_active, is_water_goal_met, local_day, next_midnight_ms,
    parse_break_minutes, parse_date_to_day,
};
use health_reminders::old::{parse_old_breaks, rested_while_off};
use health_reminders::settings::{AwayBehavior, BarMetric, Config};
use serde_json::json;

#[test]
fn tracker_progress_pause_resume_snooze_and_reconcile() {
    let interval = 30 * MIN_MS;
    let snooze = 10 * MIN_MS;
    let t0 = 1_000_000;
    let mut slot = Tracker::default();
    slot.resume(t0);
    assert_eq!(slot.live_elapsed(t0 + 10 * MIN_MS, interval), 10 * MIN_MS);
    assert_eq!(slot.remaining(t0 + 10 * MIN_MS, interval), 20 * MIN_MS);
    assert_eq!(slot.deadline(interval), Some(t0 + interval));
    assert_eq!(slot.span(interval, snooze), Some((t0, t0 + interval)));

    slot.pause(t0 + 10 * MIN_MS, interval);
    assert_eq!(slot.running_since, None);
    assert_eq!(slot.elapsed_ms, 10 * MIN_MS);
    assert_eq!(slot.remaining(t0 + 50 * MIN_MS, interval), 20 * MIN_MS);

    slot.resume(t0 + 50 * MIN_MS);
    assert_eq!(slot.deadline(interval), Some(t0 + 70 * MIN_MS));
    assert_eq!(slot.reconcile(t0 + 69 * MIN_MS, interval), CheckOutcome::Nothing);
    assert_eq!(slot.reconcile(t0 + 70 * MIN_MS, interval), CheckOutcome::BecameDue);
    assert_eq!(slot.reconcile(t0 + 76 * MIN_MS, interval), CheckOutcome::OverdueBy(6 * MIN_MS));

    slot.mark_due(t0 + 70 * MIN_MS, interval);
    assert!(slot.is_due());
    assert_eq!(slot.remaining(t0 + 71 * MIN_MS, interval), 0);

    slot.snooze(t0 + 71 * MIN_MS, interval, snooze);
    assert!(!slot.is_due());
    assert!(slot.is_snoozed());
    assert_eq!(slot.remaining(t0 + 71 * MIN_MS, interval), snooze);
    assert_eq!(slot.reconcile(t0 + 81 * MIN_MS, interval), CheckOutcome::BecameDue);

    slot.reset();
    slot.resume(t0 + 100 * MIN_MS);
    slot.clamp_clock_back(t0 + 90 * MIN_MS);
    assert_eq!(slot.running_since, Some(t0 + 90 * MIN_MS));
}

#[test]
fn date_conversion_and_midnight_calculation_handle_offsets_and_leap_years() {
    let day = parse_date_to_day("2026-12-24").expect("valid date");
    assert_eq!(date_key_from_day(day), "2026-12-24");

    let leap = parse_date_to_day("2024-02-29").expect("leap day");
    assert_eq!(date_key_from_day(leap), "2024-02-29");
    assert_eq!(date_key_from_day(leap + 1), "2024-03-01");
    assert_eq!(parse_date_to_day("not-a-date"), None);
    assert_eq!(parse_date_to_day("2026-13-01"), None);

    let utc_ms = day * DAY_MS + 16 * 3_600_000;
    assert_eq!(local_day(utc_ms, 0), day);
    assert_eq!(local_day(utc_ms, 480), day + 1);
    let mid = next_midnight_ms(utc_ms, 480);
    assert_eq!(local_day(mid, 480), day + 2);
}

#[test]
fn break_helpers_and_water_goal_rules_are_bounded() {
    assert_eq!(clean_break_name("  hello  "), "hello");
    assert_eq!(clean_break_name(&"a".repeat(60)).chars().count(), 40);
    assert_eq!(parse_break_minutes("1"), Some(1));
    assert_eq!(parse_break_minutes("480"), Some(480));
    assert_eq!(parse_break_minutes("0"), None);
    assert_eq!(parse_break_minutes("481"), None);
    assert_eq!(parse_break_minutes("abc"), None);

    assert_eq!(AwayBehavior::parse("pause"), AwayBehavior::Pause);
    assert_eq!(AwayBehavior::parse("other"), AwayBehavior::Reset);
    assert_eq!(BarMetric::parse("water"), BarMetric::Water);
    assert_eq!(BarMetric::parse("sedentary"), BarMetric::Sedentary);
    assert_eq!(BarMetric::parse("other"), BarMetric::Next);

    for icon in BreakIcon::ALL {
        assert_eq!(BreakIcon::parse(icon.id()), Some(icon));
    }
    assert_eq!(Target::parse_timer_id("break:b1"), Some(Target::Break("b1".into())));
    assert_eq!(Target::parse_timer_id("break:"), None);

    let cfg = Config { water_goal_cups: 4, water_quiet_after_goal: true, ..Config::default() };
    assert!(!is_water_goal_met(3, &cfg));
    assert!(is_water_active(3, &cfg));
    assert!(is_water_goal_met(4, &cfg));
    assert!(!is_water_active(4, &cfg));
}

#[test]
fn gentle_chime_produces_valid_pcm_wav() {
    let wav = gentle_chime_wav();
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[12..16], b"fmt ");
    assert_eq!(&wav[36..40], b"data");
    assert!(wav.len() > 1000 && wav.len() < 16_000);
}

#[test]
fn old_breaks_sanitization_matches_limits_and_skips_duplicates() {
    let mut settings = BTreeMap::new();
    let raw = json!({
        "enabled": true,
        "items": [
            { "id": "sit", "minutes": 50, "enabled": true },
            { "id": "eyes", "minutes": 25, "enabled": true },
            { "id": "a", "name": "x".repeat(60), "icon": "rocket", "minutes": 0 },
            { "id": "a", "minutes": 10 },
            { "id": "", "minutes": 10 },
            { "id": "b", "name": "Drink tea", "icon": "coffee", "minutes": 900.4, "enabled": false },
            { "id": "c", "name": "Stretch", "icon": "stretch", "minutes": "bad" },
        ]
    })
    .to_string();
    let items = parse_old_breaks(&raw, false, &mut settings);
    assert_eq!(settings.get("awayBehavior"), Some(&json!("pause")));
    assert_eq!(settings.get("sedentaryIntervalMinutes"), Some(&json!(50)));
    assert_eq!(settings.get("eyeIntervalMinutes"), Some(&json!(25)));
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].id, "a");
    assert_eq!(items[0].name.len(), 40);
    assert_eq!(items[0].icon, BreakIcon::Bell);
    assert_eq!(items[0].minutes, 1);
    assert!(items[0].enabled);
    assert_eq!(items[1].id, "b");
    assert_eq!(items[1].icon, BreakIcon::Coffee);
    assert_eq!(items[1].minutes, 480);
    assert!(!items[1].enabled);
    assert_eq!(items[2].minutes, 60);

    let many: Vec<_> = (0..12).map(|i| json!({ "id": format!("k{i}"), "minutes": 15 })).collect();
    let capped = parse_old_breaks(&json!({ "enabled": true, "items": many }).to_string(), true, &mut BTreeMap::new());
    assert_eq!(capped.len(), MAX_BREAKS);

    assert!(rested_while_off(Some(1_000), 1_000 + 5 * MIN_MS, 5));
    assert!(!rested_while_off(Some(1_000), 1_000 + 4 * MIN_MS, 5));
    assert!(!rested_while_off(None, 1_000 + 10 * MIN_MS, 5));
}
