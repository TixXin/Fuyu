use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Surface};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use serde_json::{Value, json};
use world_clock::{BAR_TRAIL_ID, PAGE_ID, WorldClock};

const CARGO: &str = include_str!("../Cargo.toml");
const OLD_HOME: &str = "C:/Users/demo/.fuyu";
const OLD_FILE: &str = "C:/Users/demo/.fuyu/plugins-v3/data/@fuyu/world-clock/world-clock.json";
const OLD_BAK: &str = "C:/Users/demo/.fuyu/plugins-v3/data/@fuyu/world-clock/world-clock.json.bak";

fn start_with(legacy: Arc<FakeLegacy>, fs: Arc<FakeFs>) -> Fake<WorldClock> {
    Fake::<WorldClock>::new()
        .manifest(CARGO)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<LegacyV1>(legacy)
        .serve::<FsV1>(fs)
        .start()
}

#[test]
fn imports_legacy_world_clock_v1_and_clock_prefs() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    legacy.put(
        "fuyu-clock-prefs",
        r#"{"format":"12h","showSeconds":true,"dateMode":"dateWeekday","clickAction":"none","periodSize":"small"}"#,
    );
    let fs = Arc::new(FakeFs::default());
    fs.put(
        OLD_FILE,
        r#"{
            "showInBar": false,
            "timeFormat": "12",
            "barStyle": "weird",
            "showLocal": true,
            "cities": [
                {"id":"a","timeZone":"Asia/Tokyo","labelZh":"东京","labelEn":"Tokyo","shortCode":"TYO","pinned":true,"name":"工作地"},
                {"id":"b","timeZone":"Not/AZone","labelZh":"坏","labelEn":"Bad","shortCode":"BAD","pinned":false},
                {"id":"c","timeZone":"Europe/Berlin","pinned":true}
            ]
        }"#,
    );

    let fake = start_with(legacy.clone(), fs);
    assert!(fake.plugin().imported);
    let ids: Vec<&str> = fake.plugin().cities.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["a", "c"]);
    assert_eq!(fake.plugin().cities[0].name.as_deref(), Some("工作地"));
    assert!(fake.plugin().cities[0].pinned);
    assert_eq!(fake.plugin().cities[1].label_en, "Berlin");
    assert!(!fake.plugin().cities[1].pinned);

    let carried = legacy.carried();
    assert_eq!(carried.get("showInBar"), Some(&json!(false)));
    assert_eq!(carried.get("timeFormat"), Some(&json!("12")));
    assert_eq!(carried.get("showLocal"), Some(&json!(true)));
    assert_eq!(carried.get("barStyle"), None);
    assert_eq!(carried.get("clockFormat"), Some(&json!("12h")));
    assert_eq!(carried.get("clockShowSeconds"), Some(&json!(true)));
    assert_eq!(carried.get("clockDateMode"), Some(&json!("dateWeekday")));
    assert_eq!(carried.get("clockClickAction"), Some(&json!("none")));
    assert_eq!(carried.get("clockPeriodSize"), Some(&json!("small")));
}

#[test]
fn preserves_intentionally_emptied_legacy_city_list() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_FILE, r#"{"cities":[],"showPage":false}"#);

    let fake = start_with(legacy.clone(), fs);
    assert!(fake.plugin().imported);
    assert!(fake.plugin().cities.is_empty());
    assert_eq!(fake.trail(BAR_TRAIL_ID), None);
    assert_eq!(legacy.carried().get("showPage"), Some(&json!(false)));
}

#[test]
fn falls_back_to_bak_when_main_file_is_damaged() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_FILE, "{broken json");
    fs.put(
        OLD_BAK,
        r#"{"cities":[{"id":"syd","timeZone":"Australia/Sydney","labelZh":"悉尼","labelEn":"Sydney","shortCode":"SYD","pinned":true}]}"#,
    );

    let fake = start_with(legacy, fs);
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().cities.len(), 1);
    assert_eq!(fake.plugin().cities[0].id, "syd");
    assert!(fake.plugin().screen.error.is_none());
}

#[test]
fn damaged_main_and_bak_do_not_mark_imported_and_surface_error() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_FILE, "not json");
    fs.put(OLD_BAK, "still not json");

    let mut fake = start_with(legacy, fs);
    assert!(!fake.plugin().imported);
    assert_eq!(fake.plugin().cities.len(), 3);
    let texts = fake.texts(&Surface::page(PAGE_ID));
    assert!(texts.iter().any(|t| t.contains("旧版世界时钟数据暂时无法读取")));
}

#[test]
fn incomplete_legacy_settings_wait_for_next_start() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_incomplete(true);
    let fs = Arc::new(FakeFs::default());

    let fake = start_with(legacy, fs);
    assert!(!fake.plugin().imported);
}

#[test]
fn user_edits_before_delayed_import_are_not_overwritten() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(
        OLD_FILE,
        r#"{"cities":[{"id":"old","timeZone":"Europe/Paris","labelZh":"巴黎","labelEn":"Paris","shortCode":"PAR","pinned":true}]}"#,
    );
    let mut fake = Fake::<WorldClock>::new()
        .manifest(CARGO)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<FsV1>(fs)
        .start();
    fake.show(&Surface::page(PAGE_ID));
    fake.click(&Surface::page(PAGE_ID), "删除 东京");
    assert!(fake.plugin().user_edited);
    assert_eq!(fake.plugin().cities.len(), 2);

    let settings_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "legacy/v1" && c.method == "settings")
        .expect("legacy settings call")
        .id;
    fake.reply(settings_call, &json!({"values": {}, "complete": true}));
    let home_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "legacy/v1" && c.method == "home")
        .expect("legacy home call")
        .id;
    fake.reply(home_call, &json!({"path": OLD_HOME}));

    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().cities.len(), 2);
    assert!(!fake.plugin().cities.iter().any(|c| c.id == "old"));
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
fn settings_that_were_not_written_are_carried_again_next_start() {
    let legacy = Arc::new(RefusingLegacy { inner: FakeLegacy::default(), refuse: AtomicBool::new(true) });
    legacy.inner.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_FILE, r#"{"showLocal":true,"cities":[{"id":"syd","timeZone":"Australia/Sydney"}]}"#);
    let start = |state: Option<Value>| {
        let fake = Fake::<WorldClock>::new()
            .manifest(CARGO)
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<IslandV1>(Arc::new(FakeIsland::default()))
            .serve::<LegacyV1>(legacy.clone())
            .serve::<FsV1>(fs.clone());
        match state {
            Some(state) => fake.state(state),
            None => fake,
        }
        .start()
    };

    let mut fake = start(None);
    assert!(!fake.plugin().imported);
    assert_eq!(fake.plugin().cities.len(), 1);
    assert!(fake.texts(&Surface::page(PAGE_ID)).iter().any(|t| t.contains("旧版世界时钟数据暂时无法读取")));
    let saved = fake.stop();

    legacy.refuse.store(false, Ordering::SeqCst);
    let fake = start(Some(saved));
    assert!(fake.plugin().imported);
    assert_eq!(legacy.inner.carried().get("showLocal"), Some(&json!(true)));
    assert_eq!(fake.plugin().cities.len(), 1);
}

#[test]
fn an_old_file_with_thousands_of_cities_keeps_the_first_twenty_four() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    let cities: Vec<String> = (0..5_000).map(|at| format!(r#"{{"id":"c{at}","timeZone":"Asia/Tokyo","labelEn":"City {at}"}}"#)).collect();
    fs.put(OLD_FILE, format!(r#"{{"cities":[{}]}}"#, cities.join(",")));

    let fake = start_with(legacy, fs);
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().cities.len(), 24);
    assert_eq!(fake.plugin().cities[23].id, "c23");
}
