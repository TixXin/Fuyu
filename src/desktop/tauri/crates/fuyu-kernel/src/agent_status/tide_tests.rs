use serde_json::json;

use super::*;

fn session<'a>(provider: &'a str, session_id: &'a str, phase: &'a str) -> TideSessionInput<'a> {
    TideSessionInput { provider, session_id, phase }
}

fn tide_minutes(tide: &TideDay, group: TideGroup) -> usize {
    let counts = match group {
        TideGroup::Claude => &tide.slots.claude,
        TideGroup::Codex => &tide.slots.codex,
        TideGroup::Other => &tide.slots.other,
    };
    counts.iter().filter(|count| **count > 0).count() * TIDE_SLOT_MINUTES
}

#[test]
fn counts_running_sessions_per_quarter_hour_and_starts_over_next_day() {
    let day = "2026-11-23";
    let slot_9_20 = (9 * 60 + 20) / TIDE_SLOT_MINUTES;
    let nine_twenty_ms = 1_795_425_600_000_i64;
    let (first, changed) = record_tide_at(
        &empty_tide(day),
        &[
            session("claudeCode", "a", "running"),
            session("claudeCode", "b", "running"),
            session("codex", "c", "completed"),
            session("cursor", "d", "running"),
        ],
        day,
        slot_9_20,
        nine_twenty_ms,
    );
    assert!(changed);
    assert_eq!(first.slots.claude[slot_9_20], 2);
    assert_eq!(first.slots.codex[slot_9_20], 0);
    assert_eq!(first.slots.other[slot_9_20], 1);
    assert_eq!(first.sessions.claude, ["a", "b"]);
    assert_eq!(first.sessions.other, ["d"]);
    assert_eq!(tide_minutes(&first, TideGroup::Claude), 15);

    let (same_min, changed_same_min) = record_tide_at(
        &first,
        &[session("claudeCode", "a", "running")],
        day,
        slot_9_20,
        nine_twenty_ms + 1_000,
    );
    assert!(!changed_same_min);
    assert_eq!(same_min, first);

    let (empty_tick, changed_empty) = record_tide_at(&first, &[], day, (10 * 60) / TIDE_SLOT_MINUTES, nine_twenty_ms + 40 * 60_000);
    assert!(!changed_empty);
    assert_eq!(empty_tick, first);

    let slot_9_50 = (9 * 60 + 50) / TIDE_SLOT_MINUTES;
    let (later, changed_later) = record_tide_at(
        &first,
        &[session("claudeCode", "a", "running")],
        day,
        slot_9_50,
        nine_twenty_ms + 30 * 60_000,
    );
    assert!(changed_later);
    assert_eq!(later.slots.claude[slot_9_50], 1);
    assert_eq!(tide_minutes(&later, TideGroup::Claude), 30);

    let (tomorrow, changed_tomorrow) = record_tide_at(
        &later,
        &[session("codex", "e", "running")],
        "2026-11-24",
        0,
        nine_twenty_ms + 15 * 3_600_000,
    );
    assert!(changed_tomorrow);
    assert_eq!(tomorrow.day, "2026-11-24");
    assert!(tomorrow.sessions.claude.is_empty());
    assert_eq!(tomorrow.sessions.codex, ["e"]);
}

#[test]
fn saved_tide_from_another_day_or_broken_shape_reads_as_empty_day() {
    let today = "2026-11-23";
    assert_eq!(normalize_tide_value(None, today), empty_tide(today));
    let other_day = json!({ "day": "2026-11-22", "lastActiveAt": 5 });
    assert_eq!(normalize_tide_value(Some(&other_day), today), empty_tide(today));

    let broken = json!({
        "day": today,
        "slots": { "claude": [1, -2, "x", 2.6] },
        "sessions": { "codex": ["a", "a", 7] },
        "lastActiveAt": "soon",
    });
    let normalized = normalize_tide_value(Some(&broken), today);
    assert_eq!(normalized.slots.claude[..4], [1, 0, 0, 3]);
    assert_eq!(normalized.slots.claude.len(), TIDE_SLOTS);
    assert_eq!(normalized.sessions.codex, ["a"]);
    assert_eq!(normalized.last_active_at, None);
}

#[test]
fn persists_and_reloads_tide_file_atomically() {
    let dir = std::env::temp_dir().join(format!("fuyu-tide-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let day = "2026-12-13";
    let (tide, _) = record_tide_at(
        &empty_tide(day),
        &[session("claudeCode", "s1", "running"), session("codex", "s2", "running")],
        day,
        12,
        1_797_150_000_000,
    );
    save_tide(&dir, &tide).unwrap();
    let loaded = load_tide(&dir, day);
    assert_eq!(loaded, tide);
    assert_eq!(load_tide(&dir, "2026-12-14"), empty_tide("2026-12-14"));
    let _ = fs::remove_dir_all(&dir);
}
