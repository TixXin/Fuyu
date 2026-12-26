use std::sync::Arc;

use devices::model::BatteryCollapsedMode;
use devices::{Act, Devices, PAGE};
use fuyu_plugin::Surface;
use fuyu_plugin::api::UserAct;
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Node, check};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1, Settings};
use fuyu_system_machine::power::{FakePower, PowerV1};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const NOW: u64 = 1_800_000_000_000;

fn page() -> Surface {
    Surface::page(PAGE)
}

#[test]
fn clean_computer_marks_legacy_done_once_and_persists_across_restart() {
    let legacy = Arc::new(FakeLegacy::default());
    let mut fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(legacy)
        .start();

    assert!(fake.plugin().legacy_done);
    let saved = fake.stop();
    assert_eq!(saved["legacy_done"], true);

    let restarted = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .state(saved)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    assert!(restarted.calls().iter().all(|call| call.service != "legacy/v1"));
}

#[test]
fn old_settings_and_prefs_are_adopted_without_overwriting_user_choice() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.put(
        "fuyu-settings",
        r#"{"deviceAlerts":false,"peripheralLowBatteryAlert":false,"peripheralLowBatteryThreshold":37}"#,
    );
    legacy.put("fuyu-battery-prefs", r#"{"showCurve":false,"collapsedMode":"time"}"#);

    let fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(legacy.clone())
        .start();

    assert!(fake.plugin().legacy_done);
    assert_eq!(legacy.carried().get("deviceAlerts"), Some(&Value::from(false)));
    assert!(!fake.plugin().show_curve);
    assert_eq!(fake.plugin().collapsed_mode, BatteryCollapsedMode::Time);
    assert!(!fake.plugin().low_battery_alert);
    assert_eq!(fake.plugin().low_battery_threshold, 35);

    let chosen = Arc::new(FakeLegacy::default());
    chosen.choose("deviceAlerts");
    chosen.put("fuyu-settings", r#"{"deviceAlerts":false}"#);
    let _ = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(chosen.clone())
        .start();
    assert!(chosen.carried().is_empty());
}

#[test]
fn incomplete_legacy_settings_do_not_mark_done_and_retry_with_backoff() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_incomplete(true);
    legacy.put("fuyu-settings", r#"{"deviceAlerts":false}"#);
    let timer = Arc::new(FakeTimer::default());

    let mut fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(timer.clone())
        .serve::<LegacyV1>(legacy.clone())
        .start();

    assert!(!fake.plugin().legacy_done);
    assert_eq!(fake.plugin().legacy_failures, 1);
    assert_eq!(timer.set_for("legacy-retry"), Some(5_000));
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|line| line.contains("旧版设置暂未读全")), "{texts:?}");

    let due = Due { id: "legacy-retry".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
    assert!(!fake.plugin().legacy_done);
    assert_eq!(fake.plugin().legacy_failures, 2);
    assert_eq!(timer.set_for("legacy-retry"), Some(10_000));

    legacy.set_incomplete(false);
    let due2 = Due { id: "legacy-retry".into(), seq: 2, due_ms: 0, fired_ms: 0, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due2), 1);
    assert!(fake.plugin().legacy_done);
    assert_eq!(fake.plugin().legacy_failures, 0);
    assert!(!timer.set_ids().contains(&"legacy-retry".to_owned()));
}

#[test]
fn adopt_settings_failure_does_not_mark_done_and_retries() {
    let timer = Arc::new(FakeTimer::default());
    let mut fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(timer.clone())
        .start();

    let read_call = fake
        .calls()
        .iter()
        .find(|call| call.service == "legacy/v1" && call.method == "settings")
        .expect("settings call")
        .clone();
    let settings = Settings {
        values: [("fuyu-settings".to_owned(), r#"{"deviceAlerts":false}"#.to_owned())].into(),
        complete: true,
    };
    fake.reply(read_call.id, &settings);

    let adopt_call = fake
        .calls()
        .iter()
        .find(|call| call.service == "legacy/v1" && call.method == "adopt_settings")
        .expect("adopt_settings call")
        .clone();
    fake.fail(adopt_call.id, "io", "cannot write settings");

    assert!(!fake.plugin().legacy_done);
    assert_eq!(fake.plugin().legacy_failures, 1);
    assert_eq!(timer.set_for("legacy-retry"), Some(5_000));

    let due = Due { id: "legacy-retry".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
    let retry_read = fake
        .calls()
        .iter()
        .find(|call| call.service == "legacy/v1" && call.method == "settings")
        .expect("retry settings call")
        .clone();
    fake.reply(retry_read.id, &settings);
    let retry_adopt = fake
        .calls()
        .iter()
        .find(|call| call.service == "legacy/v1" && call.method == "adopt_settings")
        .expect("retry adopt call")
        .clone();
    fake.reply(retry_adopt.id, &vec!["deviceAlerts".to_owned()]);

    assert!(fake.plugin().legacy_done);
    assert_eq!(fake.plugin().legacy_failures, 0);
}

#[test]
fn large_legacy_battery_history_is_batched_trimmed_and_interactive() {
    let mut entries = Vec::with_capacity(5_000);
    for i in 0u64..5_000 {
        let at = NOW - (5_000 - i) * 10_000;
        let level = ((i % 80) + 20) as u8;
        entries.push(json!({ "at": at, "level": level, "pluggedIn": i % 2 == 0 }));
    }
    let raw = serde_json::to_string(&entries).expect("json");
    let legacy = Arc::new(FakeLegacy::default());
    legacy.put("fuyu-battery-history", &raw);
    let timer = Arc::new(FakeTimer::default());

    let mut fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .utc_offset(480)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(timer.clone())
        .serve::<LegacyV1>(legacy)
        .start();

    assert!(fake.plugin().legacy_done);
    assert!(!timer.waits().is_empty(), "expected paced waits for 5000 legacy items");
    assert_eq!(fake.plugin().battery_history.len(), 72);
    assert!(fake.wants_afresh());

    let tree = fake.render(&page());
    assert_eq!(check(&tree), Ok(()));
    assert!(has_chart(&tree));
    let before = fake.texts(&page());
    assert!(before.iter().any(|line| line == "点按曲线查看采样点"), "{before:?}");

    fake.act(&page(), UserAct { action: Action::of(&Act::PickCurvePoint), value: Some(0.into()), ..UserAct::default() });
    let after = fake.texts(&page());
    assert!(after.iter().any(|line| line.contains("· ") && line.contains('%')), "{after:?}");
}

#[test]
fn oversized_legacy_history_does_not_crash() {
    let huge = format!("[{}]", vec![r#"{"at":1800000000000,"level":50,"pluggedIn":true}"#; 50_000].join(","));
    assert!(huge.len() > 2 * 1024 * 1024);
    let legacy = Arc::new(FakeLegacy::default());
    legacy.put("fuyu-battery-history", &huge);

    let fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(legacy)
        .start();

    assert!(fake.plugin().legacy_done);
    assert!(fake.plugin().battery_history.is_empty());
}

fn has_chart(node: &Node) -> bool {
    match node {
        Node::Chart(_) => true,
        Node::Stack(stack) => stack.children.iter().any(has_chart),
        _ => false,
    }
}

#[test]
fn a_switch_the_user_never_changed_is_not_carried() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.put("fuyu-settings", r#"{"deviceAlerts":true}"#);
    let fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .at(NOW)
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(legacy.clone())
        .start();
    assert!(fake.plugin().legacy_done);
    assert!(legacy.carried().is_empty());
}
