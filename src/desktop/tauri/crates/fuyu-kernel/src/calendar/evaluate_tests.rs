use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::Local;

use super::{evaluate_state, load_state, save_state, EvalContext, PersistedState};
use crate::{background::BackgroundSettings, calendar::{ics::CalendarEvent, prefs::CalendarPrefs}, locale::Locale, settings::Settings};

#[test]
fn load_state_migrates_legacy_settings_keys_and_prefers_saved_file() {
    let dir = std::env::temp_dir().join(format!("fuyu-cal-bg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let raw_settings = serde_json::json!({
        "app": "fuyu",
        "version": 1,
        "keys": {
            "fuyu-calendar-eve-reminded": "\"2026-10-01\"",
            "fuyu-integration-health-dismissed": "{\"calendar:c1\":\"sig1\",\"mail:m1\":\"sig2\"}"
        }
    })
    .to_string();
    let settings = Settings::parse(&raw_settings);
    let migrated = load_state(&dir, &settings);
    assert_eq!(migrated.eve_reminded, "2026-10-01");
    assert_eq!(migrated.health_dismissed.get("calendar:c1").map(String::as_str), Some("sig1"));
    assert!(!migrated.health_dismissed.contains_key("mail:m1"));

    let updated = PersistedState {
        eve_reminded: "2026-10-02".into(),
        health_dismissed: BTreeMap::from([("calendar:c2".into(), "sig3".into())]),
    };
    save_state(&dir, &updated).unwrap();
    assert_eq!(load_state(&dir, &settings), updated);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn evaluate_state_deduplicates_meetings_and_holiday_eve_and_clears_when_disabled() {
    let local_now = Local::now();
    let now = local_now.timestamp_millis();
    let event = CalendarEvent {
        uid: "m1".into(),
        title: "Standup".into(),
        start_ms: now + 60_000,
        end_ms: now + 1_860_000,
        all_day: false,
        location: None,
        meeting_link: Some("https://meet.google.com/abc-defg-hij".into()),
        calendar: "Work".into(),
        declined: false,
        free: false,
    };
    let bg = BackgroundSettings::default();
    let prefs = CalendarPrefs::default();
    let mut reminded = HashSet::new();
    let mut links = HashMap::new();
    let mut persisted = PersistedState::default();

    let empty_health = BTreeMap::new();
    let ctx1 = EvalContext { enabled: true, events: std::slice::from_ref(&event), sources: &[], health: &empty_health, bg: &bg, prefs: &prefs, locale: Locale::Chinese, now, local_now };
    let first = evaluate_state(&ctx1, &mut reminded, &mut links, &mut persisted);
    assert_eq!(first.push.len(), 1);
    assert!(links.contains_key(&first.push[0].id));

    let ctx2 = EvalContext { now: now + 10_000, ..ctx1 };
    let second = evaluate_state(&ctx2, &mut reminded, &mut links, &mut persisted);
    assert!(second.push.is_empty());

    let ctx3 = EvalContext { enabled: false, now: now + 20_000, ..ctx1 };
    let disabled = evaluate_state(&ctx3, &mut reminded, &mut links, &mut persisted);
    assert!(disabled.clear_all);
}
