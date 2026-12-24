use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

use calendar::Calendar;
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{FakeNet, NetV1};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const OLD: &str = include_str!("samples/calendar-sources.json");
const PLUGIN: &str = "test-plugin";
const SOURCES: &str = "C:/old-home/calendar-sources.json";
const BACKGROUND: &str = "C:/old-home/calendar-background.json";
const IDS: [&str; 3] = ["cal-1700000000001", "cal-1700000000002", "cal-1700000000003"];

struct World {
    fs: Arc<FakeFs>,
    legacy: Arc<FakeLegacy>,
    secrets: Arc<FakeSecrets>,
}

impl World {
    fn new() -> Self {
        let legacy = Arc::<FakeLegacy>::default();
        legacy.set_home("C:\\old-home");
        legacy.put_secret(PLUGIN, IDS[0]);
        Self { fs: Arc::default(), legacy, secrets: Arc::default() }
    }

    fn fake(&self) -> Fake<Calendar> {
        Fake::<Calendar>::new()
            .manifest(CARGO)
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<NetV1>(Arc::<FakeNet>::default())
            .serve::<TimerV1>(Arc::<FakeTimer>::default())
    }

    fn waiting(&self) -> Vec<String> {
        let caller = Caller::of(&Arc::from(PLUGIN));
        let asked = std::pin::pin!(self.legacy.adopt_secrets(caller, ()));
        match asked.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(names) => names.unwrap(),
            Poll::Pending => Vec::new(),
        }
    }
}

fn held(fake: &Fake<Calendar>) -> Value {
    fake.saved().cloned().unwrap_or_default()
}

fn ids(state: &Value) -> Vec<String> {
    state["sources"].as_array().into_iter().flatten().filter_map(|source| source["id"].as_str().map(str::to_owned)).collect()
}

fn imported(state: &Value) -> bool {
    state["imported"] == json!(true)
}

#[test]
fn the_old_calendars_their_secrets_and_what_was_chosen_come_over_once() {
    let world = World::new();
    world.fs.put(SOURCES, OLD);
    world.fs.put(BACKGROUND, r#"{"eveReminded":"2026-09-30","healthDismissed":{}}"#);
    let prefs = json!({ "agendaRange": "week", "hiddenCalendars": ["排期"], "noCountdownCalendars": ["值班"] });
    world.legacy.put("fuyu-calendar-prefs", &prefs.to_string());
    let fake = world.fake().start();
    let state = held(&fake);
    assert_eq!(ids(&state), IDS);
    assert_eq!(state["sources"][1]["calendars"][0]["color"], json!("#3366ff"));
    assert_eq!((&state["range"], &state["hidden"]), (&json!("week"), &json!(["排期"])));
    assert_eq!((&state["quiet"], &state["eve_reminded"]), (&json!(["值班"]), &json!("2026-09-30")));
    assert!(imported(&state));
    assert!(world.waiting().is_empty());
    assert_eq!(world.fs.file(SOURCES).as_deref(), Some(OLD.as_bytes()));

    let again = world.fake().state(state).start();
    assert_eq!(ids(&held(&again)), IDS);
}

#[test]
fn old_choices_become_settings_with_the_types_the_manifest_has() {
    let world = World::new();
    let prefs = json!({
        "countdownScope": "meetingsOnly", "countdownFormat": "clock", "holdMinutes": -1, "bannerMinutes": 2,
        "bannerEnabled": false, "weekStartsOn": "monday", "customMeetingDomain": "meet.example.com",
        "pauseMediaOnJoin": true,
    });
    world.legacy.put("fuyu-calendar-prefs", &prefs.to_string());
    world.legacy.put("fuyu-settings", r#"{"calendarRemindMinutes":30,"calendarShowTitle":false,"opacity":90}"#);
    let _fake = world.fake().start();
    let told = serde_json::to_value(world.legacy.carried()).unwrap();
    let expected = json!({
        "countdownScope": "meetingsOnly", "holdMinutes": -1, "bannerEnabled": false, "weekStartsOn": "monday",
        "customMeetingDomain": "meet.example.com", "remindMinutes": 30, "showTitle": false,
    });
    assert_eq!(told, expected);
}

#[test]
fn what_was_already_added_or_chosen_here_stays() {
    let world = World::new();
    world.fs.put(SOURCES, OLD);
    world.legacy.put("fuyu-calendar-prefs", &json!({ "agendaRange": "week", "hiddenCalendars": ["排期"] }).to_string());
    let mine = json!({ "id": IDS[0], "kind": "ics", "name": "我改过的名字", "url": "", "host": "example.com", "username": "" });
    let state = json!({ "sources": [mine], "range": "month", "hidden": ["值班"] });
    let fake = world.fake().state(state).start();
    let state = held(&fake);
    assert_eq!(ids(&state), IDS);
    assert_eq!(state["sources"][0]["name"], json!("我改过的名字"));
    assert_eq!((&state["range"], &state["hidden"]), (&json!("month"), &json!(["值班"])));
}

#[test]
fn a_damaged_or_unknown_list_marks_nothing_and_leaves_the_secrets_alone() {
    for text in ["[{", r#"{"version":2}"#, r#"[{"id":"cal-1","kind":"exchange","name":"","url":"","host":"","username":""}]"#] {
        let world = World::new();
        world.fs.put(SOURCES, text);
        let fake = world.fake().start();
        let state = held(&fake);
        assert!(!imported(&state) && ids(&state).is_empty(), "{text}");
        assert_eq!(world.waiting(), [IDS[0]], "{text}");
        assert_eq!(world.fs.file(SOURCES).as_deref(), Some(text.as_bytes()));
    }
}

struct NoKeys {
    inner: Arc<FakeLegacy>,
    asked: AtomicUsize,
}

impl Legacy for NoKeys {
    fn home(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, ())
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(Failure::new(Failure::BAD_PARAMS, "the credential store is not available")) })
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_settings(caller, values)
    }
}

#[test]
fn keys_that_cannot_be_moved_hold_nothing_else_back_and_are_asked_for_until_moved() {
    let world = World::new();
    world.fs.put(SOURCES, OLD);
    world.legacy.put("fuyu-settings", r#"{"calendarRemindMinutes":30}"#);
    let broken = Arc::new(NoKeys { inner: world.legacy.clone(), asked: AtomicUsize::new(0) });
    let state = held(&world.fake().serve::<LegacyV1>(broken.clone()).start());
    assert_eq!(ids(&state), IDS);
    assert!(imported(&state));
    assert_eq!(state["keys_owed"], json!(true));
    assert_eq!(serde_json::to_value(world.legacy.carried()).unwrap(), json!({ "remindMinutes": 30 }));

    let still = held(&world.fake().serve::<LegacyV1>(broken.clone()).state(state).start());
    assert_eq!(still["keys_owed"], json!(true));
    assert_eq!(broken.asked.load(Ordering::SeqCst), 2);

    let moved = held(&world.fake().state(still).start());
    assert_ne!(moved["keys_owed"], json!(true));
    assert!(world.waiting().is_empty());

    world.legacy.put_secret(PLUGIN, IDS[0]);
    let later = held(&world.fake().state(moved).start());
    assert_eq!(ids(&later), IDS);
    assert_eq!(world.waiting(), [IDS[0]]);
}

#[test]
fn an_unfinished_answer_is_tried_again_and_nothing_old_is_not_a_failure() {
    let world = World::new();
    world.fs.put(SOURCES, OLD);
    world.legacy.set_incomplete(true);
    assert!(!imported(&held(&world.fake().start())));

    let empty = World::new();
    let state = held(&empty.fake().start());
    assert!(imported(&state) && ids(&state).is_empty());
    assert_eq!(empty.waiting(), [IDS[0]]);

    let nothing = World::new();
    assert!(!imported(&held(&nothing.fake().serve::<LegacyV1>(Arc::<FakeLegacy>::default()).start())));
}
