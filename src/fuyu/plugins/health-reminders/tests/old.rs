use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};

use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use fuyu_system_machine::power::{FakePower, PowerV1};
use health_reminders::HealthReminders;
use health_reminders::model::{DAY_MS, MIN_MS, date_key_from_day, local_day};
use health_reminders::old::BREAKS_KEY;
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const OLD_HOME: &str = "C:/Users/me/AppData/Roaming/com.tixxin.fuyu";
const OLD_CONFIG: &str = "plugins-v3/data/@fuyu/health-reminders/config.json";
const OLD_STATE: &str = "plugins-v3/data/@fuyu/health-reminders/state.json";
const NOW: u64 = 1_800_000_000_000;

struct ImportWorld {
    timer: Arc<FakeTimer>,
    power: Arc<FakePower>,
    fs: Arc<FakeFs>,
    legacy: Arc<FakeLegacy>,
}

impl ImportWorld {
    fn new() -> Self {
        Self {
            timer: Arc::new(FakeTimer::default()),
            power: Arc::new(FakePower::default()),
            fs: Arc::new(FakeFs::default()),
            legacy: Arc::new(FakeLegacy::default()),
        }
    }

    fn start(&self) -> Fake<HealthReminders> {
        Fake::<HealthReminders>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<TimerV1>(self.timer.clone())
            .serve::<PowerV1>(self.power.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .start()
    }
}

fn today_str() -> String {
    date_key_from_day(local_day(NOW, 480))
}

#[test]
fn imports_official_config_state_and_custom_breaks_once() {
    let world = ImportWorld::new();
    world.legacy.set_home(OLD_HOME);
    let config = json!({
        "sedentary": { "enabled": true, "intervalMinutes": 35, "idleResetMinutes": 5, "snoozeMinutes": 8 },
        "water": { "enabled": true, "intervalMinutes": 50, "dailyGoalCups": 6, "cupMl": 300, "snoozeMinutes": 12, "quietAfterGoal": false },
        "eyeCare": { "enabled": true, "intervalMinutes": 25, "restSeconds": 30, "snoozeMinutes": 6 },
        "pauseOnQuiet": false,
        "sound": true,
        "showInBar": true,
        "barMetric": "water"
    });
    let state = json!({
        "date": today_str(),
        "sedentary": { "elapsedMs": 40 * MIN_MS },
        "water": { "elapsedMs": 10 * MIN_MS, "cupsToday": 3 },
        "eyeCare": { "elapsedMs": 15 * MIN_MS },
        "standsToday": 2,
        "eyeRestsToday": 4,
        "manualPaused": false,
        "lastTickAt": NOW - 120 * MIN_MS
    });
    world.fs.put(&format!("{OLD_HOME}/{OLD_CONFIG}"), format!("\u{feff}{config}"));
    world.fs.put(&format!("{OLD_HOME}/{OLD_STATE}"), state.to_string());
    world.legacy.put(
        BREAKS_KEY,
        &json!({
            "enabled": true,
            "items": [
                { "id": "sit", "minutes": 60 },
                { "id": "eyes", "minutes": 20 },
                { "id": "stretch-1", "name": "Stretch neck", "icon": "stretch", "minutes": 30, "enabled": true }
            ]
        })
        .to_string(),
    );

    let fake = world.start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().cups_today, 3);
    assert_eq!(fake.plugin().stands_today, 2);
    assert_eq!(fake.plugin().eye_rests_today, 4);
    assert_eq!(fake.plugin().sedentary.elapsed_ms, 0);
    assert_eq!(fake.plugin().eye.elapsed_ms, 0);
    assert_eq!(fake.plugin().water.elapsed_ms, 10 * MIN_MS);
    assert_eq!(fake.plugin().custom_breaks.len(), 1);
    assert_eq!(fake.plugin().custom_breaks[0].id, "stretch-1");

    let carried = world.legacy.carried();
    assert_eq!(carried.get("sedentaryIntervalMinutes"), Some(&json!(35)));
    assert_eq!(carried.get("waterGoalCups"), Some(&json!(6)));
    assert_eq!(carried.get("waterCupMl"), Some(&json!(300)));
    assert_eq!(carried.get("eyeRestSeconds"), Some(&json!(30)));
    assert_eq!(carried.get("sound"), Some(&json!(true)));
    assert_eq!(carried.get("showInBar"), Some(&json!(true)));
    assert_eq!(carried.get("barMetric"), Some(&json!("water")));
}

#[test]
fn quick_restart_from_old_state_keeps_sitting_time() {
    let world = ImportWorld::new();
    world.legacy.set_home(OLD_HOME);
    let state = json!({
        "date": today_str(),
        "sedentary": { "elapsedMs": 40 * MIN_MS },
        "water": { "elapsedMs": 10 * MIN_MS, "cupsToday": 1 },
        "eyeCare": { "elapsedMs": 12 * MIN_MS },
        "standsToday": 1,
        "eyeRestsToday": 1,
        "lastTickAt": NOW - MIN_MS
    });
    world.fs.put(&format!("{OLD_HOME}/{OLD_STATE}"), state.to_string());
    let fake = world.start();
    assert_eq!(fake.plugin().sedentary.elapsed_ms, 40 * MIN_MS);
    assert_eq!(fake.plugin().eye.elapsed_ms, 12 * MIN_MS);
}

#[test]
fn an_incomplete_answer_is_asked_again_and_a_bak_file_stands_in() {
    let world = ImportWorld::new();
    world.legacy.set_home(OLD_HOME);
    world.legacy.set_incomplete(true);
    let first = world.start();
    assert!(!first.plugin().imported);

    world.legacy.set_incomplete(false);
    world.fs.put(&format!("{OLD_HOME}/{OLD_CONFIG}"), "{ broken");
    world.fs.put(
        &format!("{OLD_HOME}/{OLD_CONFIG}.bak"),
        json!({ "sedentary": { "intervalMinutes": 50 } }).to_string(),
    );
    let second = world.start();
    assert!(second.plugin().imported);
    assert_eq!(world.legacy.carried().get("sedentaryIntervalMinutes"), Some(&json!(50)));
}

#[test]
fn a_file_that_cannot_be_read_as_settings_is_passed_over_instead_of_holding_up_the_rest() {
    for bad in ["{ broken".to_owned(), "[1, 2]".to_owned(), " ".repeat(3 * 1024 * 1024)] {
        let world = ImportWorld::new();
        world.legacy.set_home(OLD_HOME);
        world.fs.put(&format!("{OLD_HOME}/{OLD_CONFIG}"), bad);
        world.legacy.put(
            BREAKS_KEY,
            &json!({ "enabled": true, "items": [{ "id": "tea", "name": "Tea", "minutes": 25 }] }).to_string(),
        );
        let fake = world.start();
        assert!(fake.plugin().imported);
        assert_eq!(fake.plugin().custom_breaks.len(), 1);
        assert!(fake.plugin().problem.is_empty());
    }
}

#[test]
fn only_values_the_user_changed_are_carried_and_wrong_types_are_skipped() {
    let world = ImportWorld::new();
    world.legacy.set_home(OLD_HOME);
    let config = json!({
        "sedentary": { "enabled": true, "intervalMinutes": 45, "idleResetMinutes": 5, "snoozeMinutes": "ten" },
        "water": { "enabled": false, "intervalMinutes": 60, "dailyGoalCups": 8, "cupMl": 250, "snoozeMinutes": 10, "quietAfterGoal": true },
        "eyeCare": { "enabled": true, "intervalMinutes": 20, "restSeconds": 20, "snoozeMinutes": 5 },
        "pauseOnQuiet": true,
        "sound": false,
        "showInBar": false,
        "barMetric": "elsewhere"
    });
    world.fs.put(&format!("{OLD_HOME}/{OLD_CONFIG}"), config.to_string());
    let fake = world.start();
    assert!(fake.plugin().imported);
    assert_eq!(world.legacy.carried(), std::collections::BTreeMap::from([("waterEnabled".to_owned(), json!(false))]));
}

#[test]
fn clean_machine_and_yesterday_old_state_handle_gracefully() {
    let clean = ImportWorld::new();
    let fake = clean.start();
    assert!(fake.plugin().imported);
    assert!(fake.plugin().custom_breaks.is_empty());

    let old_day = ImportWorld::new();
    old_day.legacy.set_home(OLD_HOME);
    let yesterday = date_key_from_day(local_day(NOW - DAY_MS, 480));
    old_day.fs.put(
        &format!("{OLD_HOME}/{OLD_STATE}"),
        json!({
            "date": yesterday,
            "water": { "cupsToday": 7 },
            "standsToday": 5
        })
        .to_string(),
    );
    let fake_old = old_day.start();
    assert!(fake_old.plugin().imported);
    assert_eq!(fake_old.plugin().cups_today, 0);
    assert_eq!(fake_old.plugin().stands_today, 0);
}

struct RefusingLegacy {
    inner: FakeLegacy,
    refuse: AtomicBool,
}

impl Legacy for RefusingLegacy {
    fn home(&self, caller: Caller, params: ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, params)
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, caller: Caller, params: ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_secrets(caller, params)
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        if self.refuse.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("busy", "settings are closing")) });
        }
        self.inner.adopt_settings(caller, values)
    }
}

#[test]
fn refused_settings_are_not_counted_as_imported() {
    let legacy = Arc::new(RefusingLegacy { inner: FakeLegacy::default(), refuse: AtomicBool::new(true) });
    legacy.inner.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(&format!("{OLD_HOME}/{OLD_CONFIG}"), json!({ "sedentary": { "intervalMinutes": 50 } }).to_string());
    let start = || {
        Fake::<HealthReminders>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<PowerV1>(Arc::new(FakePower::default()))
            .serve::<FsV1>(fs.clone())
            .serve::<LegacyV1>(legacy.clone())
            .start()
    };
    assert!(!start().plugin().imported);

    legacy.refuse.store(false, Ordering::SeqCst);
    assert!(start().plugin().imported);
    assert_eq!(legacy.inner.carried().get("sedentaryIntervalMinutes"), Some(&json!(50)));
}

#[test]
fn old_breaks_beyond_eight_are_left_behind() {
    let world = ImportWorld::new();
    let items: Vec<Value> = (0..12).map(|n| json!({ "id": format!("b{n}"), "name": format!("Break {n}"), "minutes": 30 })).collect();
    world.legacy.put(BREAKS_KEY, &json!({ "enabled": true, "items": items }).to_string());
    let fake = world.start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().custom_breaks.len(), 8);
}
