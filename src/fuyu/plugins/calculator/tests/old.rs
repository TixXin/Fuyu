use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use calculator::{Act, Calculator};
use calculator::model::{PAGE, Tab};
use calculator::old::{PREFS_FILE, RATES_FILE};
use fuyu_plugin::api::{BoxFuture, Caller, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const HOME: &str = "C:/old-home";

#[test]
fn imports_prefs_rates_and_settings_from_legacy_home() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    let timer = Arc::new(FakeTimer::default());
    let prefs = json!({
        "tab": "loan",
        "settings": {
            "hidden": ["bmi", "nope"],
            "openOn": "tax",
            "digits": 12,
            "ratesHours": 24,
            "insuranceRate": 18.54,
            "keypad": false
        },
        "units": { "length": "km", "weight": "parsec" },
        "history": ["1+1 = 2", "1+1 = 2", 42],
        "fields": { "loan.years": "20", "bad": 9 }
    });
    let rates = json!({
        "base": "USD",
        "rates": { "USD": 1.0, "CNY": 7.25 },
        "updatedAt": 1_700_000_000_000.0,
        "fetchedAt": 1_700_000_100_000.0
    });
    fs.put(&format!("{HOME}/{PREFS_FILE}"), prefs.to_string());
    fs.put(&format!("{HOME}/{RATES_FILE}"), rates.to_string());

    let fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .serve::<LegacyV1>(legacy.clone())
        .serve::<FsV1>(fs)
        .serve::<TimerV1>(timer)
        .start();

    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().tab, Tab::Loan);
    assert_eq!(fake.plugin().units.get("length").map(String::as_str), Some("km"));
    assert!(!fake.plugin().units.contains_key("weight"));
    assert_eq!(fake.plugin().history, ["1+1 = 2"]);
    assert_eq!(fake.plugin().fields.get("loan.years").map(String::as_str), Some("20"));
    assert_eq!(fake.plugin().rates.rates.get("CNY"), Some(&7.25));

    let carried = legacy.carried();
    assert_eq!(carried.get("hidden"), Some(&json!(["bmi"])));
    assert_eq!(carried.get("openOn"), Some(&json!("tax")));
    assert_eq!(carried.get("digits"), Some(&json!(12)));
    assert_eq!(carried.get("ratesHours"), Some(&json!(24)));
    assert_eq!(carried.get("insuranceRate"), Some(&json!(18.5)));
    assert_eq!(carried.get("keypad"), Some(&json!(false)));
}

#[test]
fn damaged_prefs_uses_bak_or_waits_without_overwriting_existing_history() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    let timer = Arc::new(FakeTimer::default());
    fs.put(&format!("{HOME}/{PREFS_FILE}"), "{not-json");
    fs.put(&format!("{HOME}/{RATES_FILE}"), "{broken-rates");

    let mut fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .serve::<LegacyV1>(legacy.clone())
        .serve::<FsV1>(fs.clone())
        .serve::<TimerV1>(timer.clone())
        .start();

    assert!(!fake.plugin().imported);
    let page = Surface::page(PAGE);
    fake.show(&page);
    fake.submit(&page, "calc.expr", "2+3");
    assert_eq!(fake.plugin().history, ["2+3 = 5"]);

    let saved = fake.stop();

    fs.put(
        &format!("{HOME}/{PREFS_FILE}.bak"),
        json!({ "history": ["10+20 = 30"], "fields": { "tax.salary": "30000" } }).to_string(),
    );

    let restarted = Fake::<Calculator>::new()
        .manifest(CARGO)
        .state(saved)
        .serve::<LegacyV1>(legacy)
        .serve::<FsV1>(fs)
        .serve::<TimerV1>(timer)
        .start();

    assert!(restarted.plugin().imported);
    assert_eq!(restarted.plugin().history, ["2+3 = 5", "10+20 = 30"]);
    assert_eq!(
        restarted.plugin().fields.get("tax.salary").map(String::as_str),
        Some("30000")
    );
    assert!(restarted.plugin().rates.rates.is_empty());
}

#[test]
fn large_legacy_file_is_read_in_paced_chunks() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    let timer = Arc::new(FakeTimer::default());
    let mut big_fields = serde_json::Map::new();
    for idx in 0..900 {
        big_fields.insert(format!("extra.{idx:04}"), json!("x".repeat(180)));
    }
    let payload = json!({
        "history": ["7*8 = 56"],
        "fields": big_fields
    })
    .to_string();
    assert!(payload.len() > 140_000);
    fs.put(&format!("{HOME}/{PREFS_FILE}"), payload);

    let fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .serve::<LegacyV1>(legacy)
        .serve::<FsV1>(fs)
        .serve::<TimerV1>(timer.clone())
        .start();

    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().history, ["7*8 = 56"]);
    assert_eq!(fake.plugin().fields.len(), 120);
    assert!(!timer.waits().is_empty());
}

#[derive(Default)]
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

    fn adopt_settings(
        &self,
        caller: Caller,
        values: BTreeMap<String, Value>,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        if self.refuse.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("busy", "settings are closing")) });
        }
        self.inner.adopt_settings(caller, values)
    }
}

#[test]
fn settings_that_were_not_written_are_carried_next_start_without_bringing_data_back() {
    let legacy = Arc::new(RefusingLegacy::default());
    legacy.inner.set_home(HOME);
    legacy.refuse.store(true, Ordering::SeqCst);
    let fs = Arc::new(FakeFs::default());
    let prefs = json!({ "settings": { "digits": 6 }, "history": ["1+1 = 2"] });
    fs.put(&format!("{HOME}/{PREFS_FILE}"), prefs.to_string());
    let start = |state: Option<Value>| {
        let fake = Fake::<Calculator>::new()
            .manifest(CARGO)
            .serve::<LegacyV1>(legacy.clone())
            .serve::<FsV1>(fs.clone())
            .serve::<TimerV1>(Arc::new(FakeTimer::default()));
        match state {
            Some(state) => fake.state(state).start(),
            None => fake.start(),
        }
    };

    let mut first = start(None);
    assert!(!first.plugin().imported);
    assert_eq!(first.plugin().history, ["1+1 = 2"]);
    first.act(&Surface::page(PAGE), UserAct { action: Action::of(&Act::ClearHistory), ..UserAct::default() });
    let saved = first.stop();

    legacy.refuse.store(false, Ordering::SeqCst);
    let mut second = start(Some(saved));
    assert!(second.plugin().imported);
    assert!(second.plugin().history.is_empty());
    assert_eq!(legacy.inner.carried().get("digits"), Some(&json!(6)));

    let saved = second.stop();
    legacy.inner.choose("ratesHours");
    fs.put(&format!("{HOME}/{PREFS_FILE}"), json!({ "settings": { "keypad": false } }).to_string());
    let third = start(Some(saved));
    assert!(third.plugin().imported);
    assert_eq!(legacy.inner.carried().get("keypad"), None);
}

#[test]
fn settings_still_on_their_defaults_are_not_carried() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    let fs = Arc::new(FakeFs::default());
    let prefs = json!({
        "settings": {
            "hidden": [],
            "openOn": "last",
            "digits": 10,
            "ratesHours": 6,
            "insuranceRate": 22.5,
            "keypad": true
        }
    });
    fs.put(&format!("{HOME}/{PREFS_FILE}"), prefs.to_string());
    let fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .serve::<LegacyV1>(legacy.clone())
        .serve::<FsV1>(fs)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .start();
    assert!(fake.plugin().imported);
    assert!(legacy.carried().is_empty());
}
