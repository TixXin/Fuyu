#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};

use serde_json::{json, Map, Value};

use fuyu_kernel::{
    builtins::{
        catalog, Background, BuiltinPlugin, CHANGED_EVENT as BUILTINS_CHANGED_EVENT,
        DIR as PLUGINS_DIR, FILE as PLUGINS_FILE,
    },
    events::{EventSink, RecordedEvents, Target},
    foundation::REMINDER_ACTION_EVENT,
    locale::Locale,
    notice_pause::{self, NoticePause},
    outlet::{Desk, IslandReminders, World},
    reminders::{Reminder, ReminderAction, ReminderIcon},
    runtime::{Kernel, KernelEnv, KernelHooks},
    settings::{LOCALE_KEY, MARKET_PLUGINS_KEY, SETTINGS_CHANGED_EVENT, SETTINGS_KEY},
    settings_file::{SyncedChange, DAMAGED_FILE, FILE_NAME as SETTINGS_FILE, ORIGINAL_DIR},
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-kernel-foundation-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct RecordingHooks {
    syncs: AtomicUsize,
    synced_settings: Mutex<Vec<SyncedChange>>,
}

impl RecordingHooks {
    fn new() -> Self {
        Self {
            syncs: AtomicUsize::new(0),
            synced_settings: Mutex::new(Vec::new()),
        }
    }
}

impl KernelHooks for RecordingHooks {
    fn notify_sync_change(&self) {
        self.syncs.fetch_add(1, Ordering::SeqCst);
    }

    fn notify_synced_settings(&self, changes: &[SyncedChange]) {
        self.synced_settings.lock().expect("lock synced").extend_from_slice(changes);
    }
}

#[derive(Default)]
struct FakeBackground {
    running: AtomicBool,
    starts: AtomicUsize,
    stops: AtomicUsize,
    configs: Mutex<Vec<Map<String, Value>>>,
}

impl Background for FakeBackground {
    fn start(&self) -> Result<(), String> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
    }

    fn running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    fn configure(&self, config: &Map<String, Value>) {
        self.configs.lock().expect("lock configs").push(config.clone());
    }
}

struct FakeDeskState {
    world: World,
    published: Vec<IslandReminders>,
    toasts_shown: Vec<Reminder>,
    toasts_closed: Vec<String>,
}

struct FakeDesk {
    state: Arc<(Mutex<FakeDeskState>, Condvar)>,
}

impl Desk for FakeDesk {
    fn world(&self) -> World {
        self.state.0.lock().expect("lock desk").world
    }

    fn publish(&self, view: &IslandReminders) {
        let mut guard = self.state.0.lock().expect("lock desk");
        guard.published.push(view.clone());
        self.state.1.notify_all();
    }

    fn show_toast(&self, reminder: &Reminder) {
        let mut guard = self.state.0.lock().expect("lock desk");
        guard.toasts_shown.push(reminder.clone());
        self.state.1.notify_all();
    }

    fn close_toast(&self, id: &str) {
        let mut guard = self.state.0.lock().expect("lock desk");
        guard.toasts_closed.push(id.to_owned());
        self.state.1.notify_all();
    }
}

#[test]
fn settings_commands_persist_merge_update_hub_and_guard_damaged_files() {
    let dir = temp_dir("settings");
    let events = Arc::new(RecordedEvents::default());
    let hooks = Arc::new(RecordingHooks::new());
    let mut env = KernelEnv::headless_with_foundation(events.clone());
    env.hooks = hooks.clone();
    let hub = env.settings_hub.clone().expect("settings hub");
    let locales_seen = Arc::new(Mutex::new(Vec::new()));
    {
        let locales_seen = Arc::clone(&locales_seen);
        hub.on_locale(move |locale| locales_seen.lock().expect("lock locales").push(locale));
    }

    let kernel = Kernel::headless(dir.clone(), env).expect("create headless kernel");

    assert_eq!(kernel.call("read_settings_file", json!({})).expect("read missing"), Value::Null);
    let mirror_err = kernel
        .call("settings.readKey", json!({ "key": MARKET_PLUGINS_KEY }))
        .expect_err("missing file must error for host mirror");
    assert_eq!(mirror_err.code, "failed");

    fs::write(dir.join(SETTINGS_FILE), "{ broken json").expect("write broken settings");
    let write_err = kernel
        .call(
            "settings.writeKey",
            json!({ "key": MARKET_PLUGINS_KEY, "after": "[]" }),
        )
        .expect_err("damaged file must refuse partial write");
    assert_eq!(write_err.code, "failed");
    assert_eq!(fs::read_to_string(dir.join(SETTINGS_FILE)).expect("still broken"), "{ broken json");

    let partial = kernel
        .call(
            "save_settings_changes",
            json!({
                "changes": [{ "key": LOCALE_KEY, "after": "en" }],
                "complete": false
            }),
        )
        .expect("partial save on damaged file");
    assert!(partial["keys"].is_null());
    assert_eq!(fs::read_to_string(dir.join(SETTINGS_FILE)).expect("untouched"), "{ broken json");

    let saved = kernel
        .call(
            "save_settings_changes",
            json!({
                "changes": [
                    { "key": LOCALE_KEY, "after": "en" },
                    { "key": SETTINGS_KEY, "after": json!({ "carryOverIncompleteTodos": false, "opacity": 80 }).to_string() }
                ],
                "complete": true
            }),
        )
        .expect("complete recovery save");
    assert_eq!(saved["keys"][LOCALE_KEY], "en");
    assert_eq!(fs::read_to_string(dir.join(DAMAGED_FILE)).expect("damaged backup"), "{ broken json");
    assert!(dir.join(ORIGINAL_DIR).is_dir());
    assert_eq!(hub.locale(), Locale::English);
    assert_eq!(*locales_seen.lock().expect("locales"), vec![Locale::English]);

    let bg = kernel.call("settings.background", json!({})).expect("background settings");
    assert_eq!(bg["carryOverIncompleteTodos"], false);

    let host_events = events.take();
    assert!(host_events.iter().any(|(target, name, payload)| {
        *target == Target::PluginHost
            && name == SETTINGS_CHANGED_EVENT
            && payload["keys"].as_array().is_some_and(|keys| keys.contains(&json!(LOCALE_KEY)))
    }));

    let forbidden = kernel
        .call("settings.writeKey", json!({ "key": SETTINGS_KEY, "after": "{}" }))
        .expect_err("non-mirror key forbidden");
    assert_eq!(forbidden.code, "forbidden");

    let written = kernel
        .call(
            "settings.writeKey",
            json!({ "key": MARKET_PLUGINS_KEY, "after": "[{\"id\":\"demo\"}]" }),
        )
        .expect("write mirror key");
    assert_eq!(written["value"], "[{\"id\":\"demo\"}]");
    let read_back = kernel
        .call("settings.readKey", json!({ "key": MARKET_PLUGINS_KEY }))
        .expect("read mirror key");
    assert_eq!(read_back["value"], "[{\"id\":\"demo\"}]");
    assert_eq!(hooks.synced_settings.lock().expect("synced").len(), 1);
    assert!(hooks.syncs.load(Ordering::SeqCst) >= 2);

    kernel
        .call(
            "keep_original_settings",
            json!({ "localStorage": "{\"fuyu-locale\":\"en\"}" }),
        )
        .expect("keep original page");
    assert!(dir.join(ORIGINAL_DIR).join("local-storage.json").is_file());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn builtins_commands_persist_switches_run_background_and_mirror_into_settings() {
    let dir = temp_dir("builtins");
    let plugins_file = dir.join(PLUGINS_DIR).join(PLUGINS_FILE);
    let events = Arc::new(RecordedEvents::default());
    let env = KernelEnv::headless_with_foundation(events.clone());
    let changed_snapshots: Arc<Mutex<Vec<Vec<BuiltinPlugin>>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let changed_snapshots = Arc::clone(&changed_snapshots);
        let events_for_hook = Arc::clone(&events);
        env.builtins.init_from_file(
            Some(plugins_file.clone()),
            Some(Arc::new(move |plugins| {
                changed_snapshots
                    .lock()
                    .expect("lock snapshots")
                    .push(plugins.to_vec());
                events_for_hook.send(Target::Everywhere, BUILTINS_CHANGED_EVENT, json!(plugins));
            })),
        );
    }

    let bg = Arc::new(FakeBackground::default());
    env.builtins
        .register("timer", "shortcuts", bg.clone())
        .expect("register timer shortcuts background");
    assert!(bg.running());

    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");
    kernel
        .call(
            "save_settings_changes",
            json!({
                "changes": [{ "key": SETTINGS_KEY, "after": json!({ "opacity": 90 }).to_string() }],
                "complete": true
            }),
        )
        .expect("seed settings.json");
    let _ = events.take();

    let listed = kernel.call("get_builtin_plugins", json!({})).expect("list builtins");
    assert_eq!(listed.as_array().expect("plugins array").len(), catalog().len());

    let after_off = kernel
        .call("set_builtin_plugin_enabled", json!({ "id": "timer", "enabled": false }))
        .expect("disable timer");
    let timer_entry = after_off
        .as_array()
        .expect("array")
        .iter()
        .find(|item| item["id"] == "timer")
        .expect("timer entry");
    assert_eq!(timer_entry["enabled"], false);
    assert!(!bg.running());
    assert_eq!(bg.stops.load(Ordering::SeqCst), 1);
    assert!(fs::read_to_string(&plugins_file).expect("plugins.yml").contains("disabled: true"));

    let essential_err = kernel
        .call("set_builtin_plugin_enabled", json!({ "id": "updater", "enabled": false }))
        .expect_err("essential plugin cannot be disabled");
    assert_eq!(essential_err.code, "pluginsV3.builtinEssential");

    kernel
        .call(
            "set_builtin_plugin_config",
            json!({ "id": "timer", "key": "shortcut", "value": "Ctrl+Alt+T" }),
        )
        .expect("configure timer");
    assert_eq!(
        bg.configs.lock().expect("configs").last().cloned(),
        Some(BTreeMap::from([("shortcut".to_owned(), json!("Ctrl+Alt+T"))]).into_iter().collect())
    );

    kernel
        .call("set_builtin_plugin_enabled", json!({ "id": "todos", "enabled": false }))
        .expect("disable todos");
    let settings_text = kernel
        .call("read_settings_file", json!({}))
        .expect("read settings")
        .as_str()
        .expect("settings string")
        .to_owned();
    let parsed: Value = serde_json::from_str(&settings_text).expect("parse settings.json");
    let fuyu_settings: Value =
        serde_json::from_str(parsed["keys"][SETTINGS_KEY].as_str().expect("fuyu-settings"))
            .expect("parse fuyu-settings");
    assert_eq!(fuyu_settings["todoEnabled"], false);
    assert!(!changed_snapshots.lock().expect("snapshots").is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn outlet_commands_route_to_island_or_toast_persist_pause_and_complete_todos() {
    let dir = temp_dir("outlet");
    let events = Arc::new(RecordedEvents::default());
    let env = KernelEnv::headless_with_foundation(events.clone());
    let outlet = env.outlet.clone().expect("outlet runner");

    let desk_state = Arc::new((
        Mutex::new(FakeDeskState {
            world: World {
                island_open: false,
                covered: false,
                quiet: false,
            },
            published: Vec::new(),
            toasts_shown: Vec::new(),
            toasts_closed: Vec::new(),
        }),
        Condvar::new(),
    ));
    outlet.start(
        None,
        FakeDesk {
            state: Arc::clone(&desk_state),
        },
    );

    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");
    kernel.todos().open_or_create("2026-12-13").expect("open todos");
    let added = kernel
        .call("todos.add", json!({ "title": "Headless outlet todo" }))
        .expect("add todo");
    let todo_id = added["id"].as_str().expect("todo id").to_owned();
    let reminder_id = format!("todos:2026-12-13:{todo_id}:09:00");

    kernel
        .call(
            "push_island_reminder",
            json!({
                "reminder": {
                    "id": reminder_id,
                    "source": "todos",
                    "icon": ReminderIcon::Bell,
                    "title": "Headless outlet todo",
                    "detail": "Due now",
                    "completable": true,
                    "snoozable": true
                }
            }),
        )
        .expect("push reminder");

    {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut guard = desk_state.0.lock().expect("lock desk");
        while guard.toasts_shown.is_empty() && Instant::now() < deadline {
            let wait = deadline.saturating_duration_since(Instant::now());
            guard = desk_state.1.wait_timeout(guard, wait).expect("wait toast").0;
        }
        assert_eq!(guard.toasts_shown.len(), 1);
        assert_eq!(guard.toasts_shown[0].id, reminder_id);
    }

    let pause: NoticePause =
        serde_json::from_value(json!({ "choice": "always", "until": null })).expect("always pause");
    kernel
        .call("set_notice_pause", json!({ "pause": pause }))
        .expect("pause notices");
    assert_eq!(notice_pause::load(&dir), Some(pause));
    assert!(outlet.paused());

    kernel
        .call("set_notice_pause", json!({ "pause": null }))
        .expect("unpause notices");
    assert_eq!(notice_pause::load(&dir), None);
    assert!(!outlet.paused());

    let view = kernel
        .call("get_island_reminders", json!({ "islandOpen": true }))
        .expect("get island reminders");
    assert_eq!(view["reminders"].as_array().expect("reminders").len(), 1);

    let acted = kernel
        .call(
            "act_on_island_reminder",
            json!({ "id": reminder_id, "action": ReminderAction::Complete }),
        )
        .expect("complete reminder via command");
    assert_eq!(acted, json!(true));

    let state = kernel.call("get_todos_state", json!({})).expect("todos state");
    assert_eq!(state["data"]["todos"][0]["completed"], true);
    let recorded = events.take();
    assert!(recorded.iter().any(|(target, name, payload)| {
        *target == Target::Window("main") && name == REMINDER_ACTION_EVENT && payload["id"] == reminder_id
    }));

    let _ = fs::remove_dir_all(&dir);
}
