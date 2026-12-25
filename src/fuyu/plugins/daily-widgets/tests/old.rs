use std::sync::Arc;

use daily_widgets::days::{day_key_from_days, days_from_civil, streak_length};
use daily_widgets::old::DAILY_WIDGETS_KEY;
use daily_widgets::{
    DailyWidgets, WIDGET_HABITS, WIDGET_NOTE, WIDGET_STREAK, WIDGET_SUN, WIDGET_WATER,
};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Point, Surface};
use fuyu_system_base::timer::{FakeTimer, TURN_BYTES, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;

const CARGO: &str = include_str!("../Cargo.toml");
const SAMPLE: &str = include_str!("samples/old-daily-widgets.json");
const NOW: u64 = 1_800_000_000_000;

fn surface(id: &str) -> Surface {
    Surface::new(Point::Widget, id)
}

fn shows(fake: &mut Fake<DailyWidgets>, id: &str, needle: &str) -> bool {
    fake.texts(&surface(id))
        .iter()
        .any(|text| text.contains(needle))
}

#[test]
fn sample_legacy_data_imports_once_prunes_old_days_and_keeps_all_checkins() {
    let legacy = Arc::new(FakeLegacy::default());
    let timer = Arc::new(FakeTimer::default());
    legacy.put(DAILY_WIDGETS_KEY, &format!("\u{feff}{SAMPLE}"));

    let mut fake = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<LegacyV1>(legacy.clone())
        .serve::<TimerV1>(timer)
        .start();

    let state = fake.plugin();
    assert!(state.imported);
    assert!(!state.water.contains_key("2026-09-01"));
    assert_eq!(state.water.get("2027-01-14"), Some(&5));
    assert_eq!(state.water.get("2027-01-15"), Some(&3));
    assert_eq!(state.water_goal, 10);

    assert!(!state.habits.contains_key("2026-09-01"));
    assert_eq!(state.habits.get("2027-01-14"), Some(&vec![0, 2, 3]));
    assert_eq!(state.habits.get("2027-01-15"), Some(&vec![1, 3]));
    assert_eq!(
        state.habit_names.as_deref(),
        Some(&["阅读".into(), "运动".into(), "早睡".into(), "冥想".into()][..])
    );
    assert!(state.checkins.contains("2026-10-01"));
    assert_eq!(streak_length(&state.checkins, days_from_civil(2027, 1, 15)), 2);
    assert_eq!(state.note, "早起喝一杯温水");
    assert_eq!(state.sun_city.as_deref(), Some("tokyo"));

    assert!(shows(&mut fake, WIDGET_WATER, "3/10"));
    assert!(shows(&mut fake, WIDGET_HABITS, "冥想"));
    assert!(shows(&mut fake, WIDGET_NOTE, "早起喝一杯温水"));
    assert!(shows(&mut fake, WIDGET_SUN, "东京"));

    fake.click(&surface(WIDGET_WATER), "喝了一杯");
    let saved = fake.stop();

    legacy.put(
        DAILY_WIDGETS_KEY,
        &json!({ "version": 1, "note": "不该再盖回来", "waterGoal": 6 }).to_string(),
    );
    let again = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .state(saved)
        .serve::<LegacyV1>(legacy)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    assert_eq!(again.plugin().note, "早起喝一杯温水");
    assert_eq!(again.plugin().water.get("2027-01-15"), Some(&4));
    assert_eq!(again.plugin().water_goal, 10);
}

#[test]
fn clean_computer_marks_imported_without_errors() {
    let legacy = Arc::new(FakeLegacy::default());
    let mut fake = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<LegacyV1>(legacy)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    assert!(fake.plugin().imported);
    assert!(!shows(&mut fake, WIDGET_WATER, "旧版"));
}

#[test]
fn incomplete_or_failed_legacy_read_shows_error_and_retries_cleanly() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_incomplete(true);
    let mut fake = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<LegacyV1>(legacy.clone())
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();

    assert!(!fake.plugin().imported);
    assert!(shows(&mut fake, WIDGET_WATER, "旧版日常数据尚未读全"));

    legacy.set_incomplete(false);
    legacy.put(
        DAILY_WIDGETS_KEY,
        &json!({ "version": 1, "water": { "2027-01-15": 6 }, "waterGoal": 12 }).to_string(),
    );
    fake.click(&surface(WIDGET_WATER), "重试");
    assert!(fake.plugin().imported);
    assert!(!shows(&mut fake, WIDGET_WATER, "旧版日常数据尚未读全"));
    assert!(shows(&mut fake, WIDGET_WATER, "6/12"));

    let mut unserved = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    let call_id = unserved
        .calls()
        .iter()
        .find(|call| call.service == "legacy/v1")
        .expect("legacy call")
        .id;
    unserved.fail(call_id, "io", "disk busy");
    assert!(!unserved.plugin().imported);
    assert!(shows(&mut unserved, WIDGET_STREAK, "读取旧版日常数据失败：disk busy"));
    unserved.click(&surface(WIDGET_STREAK), "知道了");
    assert!(!shows(&mut unserved, WIDGET_STREAK, "读取旧版日常数据失败"));
}

#[test]
fn damaged_or_unknown_version_legacy_data_surfaces_error_and_keeps_new_edits() {
    for bad in ["{ broken", "\"nope\"", "[1]", r#"{"version":2,"note":"future"}"#] {
        let legacy = Arc::new(FakeLegacy::default());
        legacy.put(DAILY_WIDGETS_KEY, bad);
        let mut fake = Fake::<DailyWidgets>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<LegacyV1>(legacy)
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .start();
        assert!(!fake.plugin().imported, "{bad}");
        assert!(shows(&mut fake, WIDGET_NOTE, "旧版日常数据损坏或版本不支持"), "{bad}");
        fake.type_into(&surface(WIDGET_NOTE), "note", "新版记下的");
        assert_eq!(fake.plugin().note, "新版记下的");
    }
}

#[test]
fn user_edits_before_delayed_import_merge_without_overwriting() {
    let mut fake = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();

    fake.click(&surface(WIDGET_WATER), "喝了一杯");
    fake.click(&surface(WIDGET_WATER), "每天 8 杯，点一下换目标");
    fake.click(&surface(WIDGET_STREAK), "今天打卡");
    fake.type_into(&surface(WIDGET_NOTE), "note", "已经写好的新便签");
    fake.pick(&surface(WIDGET_SUN), "选择城市", "伦敦");

    let call_id = fake
        .calls()
        .iter()
        .find(|call| call.service == "legacy/v1")
        .expect("legacy call")
        .id;
    let old_payload = json!({
        "version": 1,
        "water": { "2027-01-14": 7, "2027-01-15": 9 },
        "checkins": ["2027-01-13", "2027-01-14"],
        "note": "旧便签",
        "sunCity": "tokyo",
        "waterGoal": 6
    });
    fake.reply(
        call_id,
        &json!({
            "values": { DAILY_WIDGETS_KEY: old_payload.to_string() },
            "complete": true
        }),
    );

    let state = fake.plugin();
    assert!(state.imported);
    assert_eq!(state.water.get("2027-01-14"), Some(&7));
    assert_eq!(state.water.get("2027-01-15"), Some(&1));
    assert_eq!(state.water_goal, 10);
    assert_eq!(state.note, "已经写好的新便签");
    assert_eq!(state.sun_city.as_deref(), Some("london"));
    assert_eq!(streak_length(&state.checkins, days_from_civil(2027, 1, 15)), 3);
}

#[test]
fn large_legacy_payload_is_parsed_in_multiple_paced_turns_and_asks_for_afresh() {
    let today = days_from_civil(2027, 1, 15);
    let checkins: Vec<String> = (0..32_000)
        .map(|back| format!("\"{}\"", day_key_from_days(today - 1 - back)))
        .collect();
    let water: Vec<String> = (0..4_000)
        .map(|back| format!("\"{}\":4", day_key_from_days(today - back)))
        .collect();
    let raw = format!(
        r#"{{"version":1,"water":{{{}}},"checkins":[{}],"note":"大份旧数据"}}"#,
        water.join(","),
        checkins.join(",")
    );
    assert!(raw.len() > 3 * TURN_BYTES);

    let legacy = Arc::new(FakeLegacy::default());
    let timer = Arc::new(FakeTimer::default());
    legacy.put(DAILY_WIDGETS_KEY, &raw);

    let fake = Fake::<DailyWidgets>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<LegacyV1>(legacy)
        .serve::<TimerV1>(timer.clone())
        .start();

    assert!(fake.plugin().imported);
    assert!(fake.wants_afresh());
    assert!(
        timer.waits().len() >= 3,
        "expected multiple paced turns, got {:?}",
        timer.waits()
    );
    assert_eq!(fake.plugin().water.len(), 71);
    assert_eq!(fake.plugin().checkins.len(), 32_000);
    assert_eq!(streak_length(&fake.plugin().checkins, today), 32_000);
}
