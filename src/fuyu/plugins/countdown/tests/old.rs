use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use countdown::Countdown;
use countdown::model::{Calendar, Kind, RepeatRule};
use countdown::old::{DAILY_KEY, parse_daily_countdowns};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use serde_json::Value;

const CARGO: &str = include_str!("../Cargo.toml");
const SAMPLE_JSON: &str = include_str!("samples/legacy-countdown.json");
const HOME: &str = "C:/Users/test/.fuyu";
const OLD_PATH: &str = "C:/Users/test/.fuyu/plugins-v3/data/@fuyu/countdown/countdown.json";
const BAK_PATH: &str = "C:/Users/test/.fuyu/plugins-v3/data/@fuyu/countdown/countdown.json.bak";

fn run_with(legacy: Arc<FakeLegacy>, fs: Arc<FakeFs>, image: Arc<FakeImage>, timer: Arc<FakeTimer>) -> Fake<Countdown> {
    Fake::<Countdown>::new()
        .manifest(CARGO)
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<FsV1>(fs)
        .serve::<ImageV1>(image)
        .serve::<TimerV1>(timer)
        .serve::<LegacyV1>(legacy)
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .start()
}

#[test]
fn migrates_legacy_countdown_file_images_settings_and_reminded() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_PATH, SAMPLE_JSON);
    let image = Arc::new(FakeImage::default());
    let timer = Arc::new(FakeTimer::default());

    let fake = run_with(legacy.clone(), fs, image.clone(), timer);
    let book = &fake.plugin().book;
    assert!(book.imported);
    assert!(!book.sample);
    assert_eq!(book.items.len(), 4);
    assert_eq!(book.items[0].id, "old-trip");
    assert_eq!(book.items[0].title, "Spring Trip");
    assert!(book.items[0].pinned);
    assert_eq!(book.items[0].bg_path.as_deref(), Some("backgrounds/old-trip-1.png"));
    assert_eq!(image.runs().len(), 1);

    assert_eq!(book.items[1].id, "old-lunar");
    assert_eq!(book.items[1].calendar, Calendar::Lunar);
    assert!(!book.items[1].pinned);
    assert_eq!(book.items[1].kind, Kind::Anniversary);
    assert!(book.items[1].repeat);

    assert_eq!(book.items[2].repeat_rule, Some(RepeatRule::Month));
    assert_eq!(book.items[3].repeat_rule, Some(RepeatRule::Week { weekdays: vec![1, 5] }));
    assert_eq!(book.items[3].date, "2026-12-25");

    assert!(book.reminded.has("2027-01-15", "old-trip"));

    let carried = legacy.carried();
    assert_eq!(carried.get("order").and_then(|v| v.as_str()), Some("manual"));
    assert_eq!(carried.get("pageRows").and_then(|v| v.as_i64()), Some(10));
    assert_eq!(carried.get("showDate").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(carried.get("pastMode").and_then(|v| v.as_str()), Some("dim"));
    assert_eq!(carried.get("aheadDays").and_then(|v| v.as_i64()), Some(3));
    assert_eq!(carried.get("barStyle").and_then(|v| v.as_str()), Some("title"));
    assert_eq!(carried.get("remindOnDay"), None);
    assert_eq!(carried.get("showInBar"), None);
    assert!(fake.wants_afresh());
}

#[test]
fn falls_back_to_bak_when_primary_file_is_damaged() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_PATH, "{broken json");
    fs.put(BAK_PATH, SAMPLE_JSON);
    let image = Arc::new(FakeImage::default());
    let timer = Arc::new(FakeTimer::default());

    let fake = run_with(legacy, fs, image, timer);
    assert!(fake.plugin().book.imported);
    assert_eq!(fake.plugin().book.items.len(), 4);
    assert!(!fake.plugin().screen.old_failed);
}

#[test]
fn incomplete_legacy_settings_do_not_mark_imported() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    legacy.set_incomplete(true);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_PATH, SAMPLE_JSON);
    let image = Arc::new(FakeImage::default());
    let timer = Arc::new(FakeTimer::default());

    let fake = run_with(legacy, fs, image, timer);
    assert!(!fake.plugin().book.imported);
    assert!(fake.plugin().book.sample);
}

#[test]
fn migrates_daily_widgets_countdowns_solar_and_lunar() {
    let raw = r#"{
      "version": 1,
      "countdowns": [
        { "name": "Launch", "date": "2027-06-01" },
        { "name": "Annual", "date": "10-01" },
        { "name": "Mid-Autumn", "date": "08-15", "calendar": "lunar" },
        { "name": "Leap Day", "date": "2025-06-05", "calendar": "lunar", "leap": true }
      ]
    }"#;
    let parsed = parse_daily_countdowns(raw, "2027-01-15");
    assert_eq!(parsed.len(), 4);
    assert_eq!((parsed[0].title.as_str(), parsed[0].date.as_str(), parsed[0].repeat), ("Launch", "2027-06-01", false));
    assert_eq!((parsed[1].title.as_str(), parsed[1].date.as_str(), parsed[1].repeat), ("Annual", "2027-10-01", true));
    assert_eq!((parsed[2].calendar, parsed[2].repeat), (Calendar::Lunar, true));
    assert_eq!((parsed[3].date.as_str(), parsed[3].lunar.map(|l| l.leap)), ("2025-07-29", Some(true)));

    let legacy = Arc::new(FakeLegacy::default());
    legacy.put(DAILY_KEY, raw);
    let fs = Arc::new(FakeFs::default());
    let image = Arc::new(FakeImage::default());
    let timer = Arc::new(FakeTimer::default());
    let fake = run_with(legacy, fs, image, timer);
    assert!(fake.plugin().book.imported);
    assert!(!fake.plugin().book.sample);
    assert_eq!(fake.plugin().book.items.len(), 4);
    assert!(fake.plugin().book.items[0].pinned);
}

#[test]
fn large_legacy_file_paces_across_turns_and_requests_afresh() {
    let mut entries = Vec::new();
    let payload = "A".repeat(4000);
    for i in 0..80 {
        entries.push(format!(
            r#"{{"id":"big-{i}","title":"Event {i}","date":"2027-06-01","pinned":false,"kind":"countdown","repeat":false,"backgroundDataUrl":"data:image/png;base64,{payload}"}}"#
        ));
    }
    let big = format!(r#"{{"items":[{}]}}"#, entries.join(","));
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_PATH, big);
    let image = Arc::new(FakeImage::default());
    let timer = Arc::new(FakeTimer::default());

    let fake = run_with(legacy, fs, image.clone(), timer.clone());
    assert_eq!(fake.plugin().book.items.len(), 80);
    assert_eq!(image.runs().len(), 80);
    assert!(timer.waits().len() >= 2);
    assert!(fake.wants_afresh());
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
    legacy.inner.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    fs.put(OLD_PATH, SAMPLE_JSON);
    let start = || {
        Fake::<Countdown>::new()
            .manifest(CARGO)
            .serve::<DbV1>(Arc::new(FakeDb::default()))
            .serve::<FsV1>(fs.clone())
            .serve::<ImageV1>(Arc::new(FakeImage::default()))
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
            .serve::<LegacyV1>(legacy.clone())
            .serve::<IslandV1>(Arc::new(FakeIsland::default()))
            .start()
    };

    let first = start();
    assert!(!first.plugin().book.imported);
    assert!(first.plugin().screen.old_failed);

    legacy.refuse.store(false, Ordering::SeqCst);
    let second = start();
    assert!(second.plugin().book.imported);
    assert_eq!(legacy.inner.carried().get("order").and_then(|v| v.as_str()), Some("manual"));
}
