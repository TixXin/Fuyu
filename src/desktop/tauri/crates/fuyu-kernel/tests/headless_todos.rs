use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

use chrono::{FixedOffset, TimeZone};
use serde_json::json;

use fuyu_kernel::{
    commands::CommandContext,
    events::{RecordedEvents, Target},
    locale::Locale,
    outlet::{OutletRunner, World},
    reminders::{RecordedReminders, ReminderAction},
    runtime::{Kernel, KernelEnv, KernelHooks},
    settings::{MemorySettings, SETTINGS_KEY},
    todos::{
        merge::TodosChange,
        migration::LocalTodoKeys,
        model::TodosData,
        reminder_state::FixedOffsetClock,
        service::{CHANGED_EVENT, CHANGED_HOST_EVENT, EVENT_GROUP, TODO_PREFS_KEY, TODO_SAVE_DIRECTORY_KEY},
        worker::TodoWorkerState,
    },
};

fn temp_dir(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("fuyu-kernel-headless-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn host_notice(date: &str) -> (Target, String, serde_json::Value) {
    (Target::PluginHost, CHANGED_HOST_EVENT.to_owned(), json!({ "date": date }))
}

struct CountingHooks {
    sounds: AtomicUsize,
    syncs: AtomicUsize,
    shortcut_problem: Option<&'static str>,
}

impl CountingHooks {
    fn new(shortcut_problem: Option<&'static str>) -> Self {
        Self {
            sounds: AtomicUsize::new(0),
            syncs: AtomicUsize::new(0),
            shortcut_problem,
        }
    }
}

impl KernelHooks for CountingHooks {
    fn notify_sync_change(&self) {
        self.syncs.fetch_add(1, Ordering::SeqCst);
    }

    fn play_completion_sound(&self) {
        self.sounds.fetch_add(1, Ordering::SeqCst);
    }

    fn shortcut_problem(&self) -> Option<&'static str> {
        self.shortcut_problem
    }
}

#[test]
fn headless_kernel_adds_updates_and_removes_todos_with_change_events() {
    let dir = temp_dir("crud").expect("create temp dir");
    let events = Arc::new(RecordedEvents::default());
    let settings = Arc::new(MemorySettings::new());
    let reminders = Arc::new(RecordedReminders::default());
    let hooks = Arc::new(CountingHooks::new(None));
    let env = KernelEnv::new(events.clone(), settings, reminders, hooks.clone());
    let kernel = Kernel::headless(dir.clone(), env).expect("create headless kernel");

    kernel.todos().open_or_create("2026-12-13").expect("open empty todos");

    let added = kernel
        .call("todos.add", json!({ "title": "Verify headless kernel" }))
        .expect("add todo");
    let id = added["id"].as_str().expect("todo id").to_owned();
    assert_eq!(added["title"], "Verify headless kernel");

    let add_events = events.take();
    assert_eq!(add_events.len(), 2);
    assert_eq!(add_events[1], host_notice("2026-12-13"));
    assert_eq!(
        add_events[0].0,
        Target::Group {
            name: EVENT_GROUP,
            exclude: None
        }
    );
    assert_eq!(add_events[0].1, CHANGED_EVENT);
    assert_eq!(add_events[0].2["reason"], "add");
    assert_eq!(add_events[0].2["revision"], 1);

    let listed = kernel.call("todos.list", json!({})).expect("list todos");
    assert_eq!(listed["todos"].as_array().expect("todos array").len(), 1);

    let updated = kernel
        .call("todos.update", json!({ "id": id, "completed": true }))
        .expect("complete todo");
    assert_eq!(updated["completed"], true);
    let update_events = events.take();
    assert_eq!(update_events.len(), 2);
    assert_eq!(update_events[1], host_notice("2026-12-13"));
    assert_eq!(update_events[0].2["reason"], "update");
    assert_eq!(update_events[0].2["revision"], 2);

    let removed = kernel
        .call("todos.remove", json!({ "id": id }))
        .expect("remove todo");
    assert_eq!(removed["id"], id);
    let remove_events = events.take();
    assert_eq!(remove_events.len(), 2);
    assert_eq!(remove_events[1], host_notice("2026-12-13"));
    assert_eq!(remove_events[0].1, CHANGED_EVENT);
    assert_eq!(remove_events[0].2["reason"], "remove");
    assert_eq!(remove_events[0].2["revision"], 3);

    let state = kernel.call("get_todos_state", json!({})).expect("get state");
    assert_eq!(state["revision"], 3);
    assert_eq!(state["data"]["todos"].as_array().expect("empty todos").len(), 0);
    assert_eq!(hooks.syncs.load(Ordering::SeqCst), 3);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn window_commands_preserve_caller_exclusion_and_tristate_active_todo_id() {
    let dir = temp_dir("window-commands").expect("create temp dir");
    let events = Arc::new(RecordedEvents::default());
    let settings = Arc::new(MemorySettings::new());
    let reminders = Arc::new(RecordedReminders::default());
    let hooks = Arc::new(CountingHooks::new(Some("taken")));
    let env = KernelEnv::new(events.clone(), settings, reminders, hooks);
    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");

    let initial = TodosData {
        date: "2026-12-13".to_owned(),
        ..TodosData::default()
    };
    let migrated = kernel
        .call(
            "migrate_todos",
            json!({ "keys": LocalTodoKeys::default(), "normalized": initial }),
        )
        .expect("migrate");
    assert_eq!(migrated["revision"], 0);

    let set_active = TodosChange {
        active_todo_id: Some(Some("t-1".to_owned())),
        ..TodosChange::default()
    };
    kernel
        .call_with(
            "apply_todos_change",
            json!({ "change": set_active }),
            &CommandContext::with_caller("main"),
        )
        .expect("set active");
    let captured = events.take();
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[1], host_notice("2026-12-13"));
    assert_eq!(
        captured[0].0,
        Target::Group {
            name: EVENT_GROUP,
            exclude: Some("main".to_owned()),
        }
    );
    assert_eq!(captured[0].2["data"]["activeTodoId"], "t-1");

    let note_only = TodosChange {
        daily_note: Some("keep active".to_owned()),
        ..TodosChange::default()
    };
    let encoded_note_only = serde_json::to_value(&note_only).expect("encode note_only");
    assert!(encoded_note_only.get("activeTodoId").is_none());
    kernel
        .call("apply_todos_change", json!({ "change": note_only }))
        .expect("apply note_only");
    let note_events = events.take();
    assert_eq!(note_events[1].0, Target::PluginHost);
    assert_eq!(note_events[1].2, json!({ "date": "2026-12-13", "noteOnly": true }));
    let after_note = kernel.call("get_todos_state", json!({})).expect("state after note");
    assert_eq!(after_note["data"]["activeTodoId"], "t-1");
    assert_eq!(after_note["data"]["dailyNote"], "keep active");

    let clear_active = TodosChange {
        active_todo_id: Some(None),
        ..TodosChange::default()
    };
    let encoded_clear = serde_json::to_value(&clear_active).expect("encode clear");
    assert_eq!(encoded_clear.get("activeTodoId"), Some(&serde_json::Value::Null));
    kernel
        .call("apply_todos_change", json!({ "change": clear_active }))
        .expect("clear active");
    let after_clear = kernel.call("get_todos_state", json!({})).expect("state after clear");
    assert!(after_clear["data"]["activeTodoId"].is_null());

    let _ = events.take();
    let mut notes = after_clear["data"]["notes"].as_array().cloned().unwrap_or_default();
    notes.push(json!({ "id": "n-1", "content": "notebook only", "createdAt": 1, "modifiedAt": 1 }));
    kernel
        .call("apply_todos_change", json!({ "change": { "notes": notes } }))
        .expect("apply notes only");
    let notebook_events = events.take();
    assert_eq!(notebook_events.len(), 1);
    assert_eq!(notebook_events[0].1, CHANGED_EVENT);
    assert_eq!(notebook_events[0].2["fields"], json!(["notes"]));

    let problem = kernel
        .call("get_todo_shortcut_problem", json!({}))
        .expect("shortcut problem");
    assert_eq!(problem, json!("taken"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_worker_emits_reminders_completes_todos_and_rolls_over_with_export() {
    let dir = temp_dir("worker").expect("create temp dir");
    let export_dir = dir.join("md");
    let events = Arc::new(RecordedEvents::default());
    let settings = Arc::new(MemorySettings::new());
    settings.set_locale(Locale::English);
    settings.set(SETTINGS_KEY, json!({ "carryOverIncompleteTodos": true }).to_string());
    settings.set(
        TODO_PREFS_KEY,
        json!({
            "completionSound": true,
            "timedReminderEnabled": true,
            "dueAlertLevel": "strong",
            "approachingAlertLevel": "off",
            "overdueAlertLevel": "off"
        })
        .to_string(),
    );
    settings.set(TODO_SAVE_DIRECTORY_KEY, export_dir.to_string_lossy().to_string());

    let reminders = Arc::new(RecordedReminders::default());
    let hooks = Arc::new(CountingHooks::new(None));
    let env = KernelEnv::new(events.clone(), settings, reminders.clone(), hooks.clone());
    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");
    kernel.todos().open_or_create("2026-12-13").expect("open todos");

    let first = kernel
        .call("todos.add", json!({ "title": "09:00 Standup" }))
        .expect("add timed todo");
    let first_id = first["id"].as_str().expect("first id").to_owned();
    let _second = kernel
        .call("todos.add", json!({ "title": "Carry me over" }))
        .expect("add carry over todo");
    let _ = events.take();

    let offset = FixedOffset::east_opt(8 * 3600).expect("utc+8");
    let at = |day: u32, hour: u32, minute: u32| {
        offset
            .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
            .single()
            .expect("valid timestamp")
            .timestamp_millis()
    };
    let clock = FixedOffsetClock(8 * 3600);
    let mut worker = TodoWorkerState::new(kernel.todos(), at(13, 8, 55));

    worker.step_with_clock(kernel.todos(), &clock, at(13, 9, 0));
    let pushed = reminders.take_pushed();
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].title, "09:00 Standup");
    assert_eq!(pushed[0].detail.as_deref(), Some("Due now"));

    assert!(kernel.todos().complete_from_reminder(&pushed[0].id));
    assert_eq!(hooks.sounds.load(Ordering::SeqCst), 1);
    let completed_events = events.take();
    assert_eq!(completed_events.len(), 2);
    assert_eq!(completed_events[1], host_notice("2026-12-13"));
    assert_eq!(completed_events[0].2["completed"], json!([first_id]));

    let third = kernel
        .call("todos.add", json!({ "title": "10:00 Muted check" }))
        .expect("add muted todo");
    let third_id = third["id"].as_str().expect("third id").to_owned();
    let _ = events.take();
    worker.step_with_clock(kernel.todos(), &clock, at(13, 10, 0));
    let muted_pushed = reminders.take_pushed();
    assert_eq!(muted_pushed.len(), 1);
    reminders.set_paused(true);
    assert!(kernel.todos().complete_from_reminder(&muted_pushed[0].id));
    assert_eq!(hooks.sounds.load(Ordering::SeqCst), 1);
    assert_eq!(events.take()[0].2["completed"], json!([third_id]));

    worker.step_with_clock(kernel.todos(), &clock, at(14, 0, 5));
    let rollover_events = events.take();
    assert!(rollover_events.iter().any(|(_, name, payload)| name == CHANGED_EVENT && payload["reason"] == "dayChanged"));
    assert!(rollover_events.contains(&host_notice("2026-12-14")));
    let next_state = kernel.call("get_todos_state", json!({})).expect("next day state");
    assert_eq!(next_state["data"]["date"], "2026-12-14");
    assert_eq!(next_state["data"]["todos"].as_array().expect("carried todos").len(), 1);
    assert_eq!(next_state["data"]["todos"][0]["title"], "Carry me over");
    assert!(export_dir.join("2026-12-13.md").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_worker_takes_back_reminders_of_todos_finished_or_deleted_elsewhere() {
    let dir = temp_dir("settled").expect("create temp dir");
    let settings = Arc::new(MemorySettings::new());
    settings.set(
        TODO_PREFS_KEY,
        json!({ "timedReminderEnabled": true, "dueAlertLevel": "strong", "approachingAlertLevel": "off", "overdueAlertLevel": "off" }).to_string(),
    );
    let outlet = Arc::new(OutletRunner::new());
    let env = KernelEnv::new(Arc::new(RecordedEvents::default()), settings, outlet.clone(), Arc::new(CountingHooks::new(None)));
    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");
    kernel.todos().open_or_create("2026-12-13").expect("open todos");
    let mut ids = Vec::new();
    for title in ["09:00 Finished", "09:00 Deleted", "09:00 Still open"] {
        let added = kernel.call("todos.add", json!({ "title": title })).expect("add");
        ids.push(added["id"].as_str().expect("id").to_owned());
    }
    let at = |minute: u32| {
        let offset = FixedOffset::east_opt(8 * 3600).expect("utc+8");
        offset.with_ymd_and_hms(2026, 12, 13, 9, minute, 0).single().expect("valid timestamp").timestamp_millis()
    };
    let clock = FixedOffsetClock(8 * 3600);
    let mut worker = TodoWorkerState::new(kernel.todos(), at(0));
    worker.step_with_clock(kernel.todos(), &clock, at(0));
    let shown = || outlet.view(World::default()).reminders.into_iter().map(|reminder| reminder.title).collect::<Vec<_>>();
    assert_eq!(shown().len(), 3);

    kernel.call("todos.update", json!({ "id": ids[0], "completed": true })).expect("complete");
    kernel.call("todos.remove", json!({ "id": ids[1] })).expect("remove");
    worker.step_with_clock(kernel.todos(), &clock, at(1));
    assert_eq!(shown(), ["09:00 Still open"]);
    let left = outlet.view(World::default()).reminders.remove(0);
    assert!(outlet.act(&left.id, ReminderAction::Dismiss));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_todo_file_is_restored_before_any_window_opens_and_every_window_hears_of_it() {
    let dir = temp_dir("restore").expect("create temp dir");
    let kernel_on = |dir: &PathBuf| {
        let env = KernelEnv::new(
            Arc::new(RecordedEvents::default()),
            Arc::new(MemorySettings::new()),
            Arc::new(RecordedReminders::default()),
            Arc::new(CountingHooks::new(None)),
        );
        Kernel::headless(dir.clone(), env).expect("create headless kernel")
    };
    let kernel = kernel_on(&dir);
    kernel.todos().open_or_create("2026-12-13").expect("open todos");
    kernel.call("todos.add", json!({ "title": "Keep me" })).expect("add todo");
    drop(kernel);
    fs::write(dir.join("todos.json"), "{ half").expect("damage");

    let kernel = kernel_on(&dir);
    let listed = kernel.call("todos.list", json!({})).expect("list without a window");
    assert_eq!(listed["todos"][0]["title"], "Keep me");
    let params = json!({ "keys": {}, "normalized": { "date": "2026-12-13", "todos": [], "scheduled": [], "archives": [], "dailyNote": "", "activeTodoId": null } });
    for _ in 0..2 {
        let seen = kernel.call_with("migrate_todos", params.clone(), &CommandContext::default()).expect("window opens");
        assert_eq!(seen["notice"], "restoredBackup");
        assert!(seen["backupAt"].is_u64());
        assert_eq!(fs::read_to_string(seen["keptFile"].as_str().expect("kept file")).expect("read"), "{ half");
    }
    drop(kernel);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn reminders_of_overdue_todos_and_of_a_finished_day_are_taken_back() {
    let dir = temp_dir("settled-overdue").expect("create temp dir");
    let file = json!({
        "version": 1,
        "revision": 1,
        "date": "2026-12-09",
        "todos": [],
        "scheduled": [
            { "id": "gone", "title": "Deleted", "date": "2026-12-10", "createdAt": 0 },
            { "id": "open", "title": "Still open", "date": "2026-12-11", "createdAt": 0 }
        ],
        "archives": [],
        "dailyNote": "",
        "activeTodoId": null
    });
    fs::write(dir.join("todos.json"), file.to_string()).expect("write todos");
    let settings = Arc::new(MemorySettings::new());
    settings.set(TODO_PREFS_KEY, json!({ "dueReminderScope": "all", "wrapUpReminderEnabled": true, "wrapUpReminderTime": "21:00" }).to_string());
    let outlet = Arc::new(OutletRunner::new());
    let env = KernelEnv::new(Arc::new(RecordedEvents::default()), settings, outlet.clone(), Arc::new(CountingHooks::new(None)));
    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");
    kernel.todos().open_or_create("2026-12-13").expect("open todos");
    let at = |day: u32, hour: u32, minute: u32| {
        let offset = FixedOffset::east_opt(8 * 3600).expect("utc+8");
        offset.with_ymd_and_hms(2026, 12, day, hour, minute, 0).single().expect("valid timestamp").timestamp_millis()
    };
    let clock = FixedOffsetClock(8 * 3600);
    let mut worker = TodoWorkerState::new(kernel.todos(), at(13, 20, 59));
    let shown = || outlet.view(World::default()).reminders.into_iter().map(|reminder| reminder.id).collect::<Vec<_>>();
    worker.step_with_clock(kernel.todos(), &clock, at(13, 20, 59));
    assert_eq!(shown(), ["todo-due:2026-12-10:gone", "todo-due:2026-12-11:open"]);

    kernel.call("todos.remove", json!({ "id": "gone" })).expect("remove");
    worker.step_with_clock(kernel.todos(), &clock, at(13, 21, 0));
    assert_eq!(shown(), ["todo-due:2026-12-11:open", "todo-wrap-up:2026-12-13"]);
    kernel.call("todos.update", json!({ "id": "open", "completed": true })).expect("complete");
    worker.step_with_clock(kernel.todos(), &clock, at(13, 21, 1));
    assert_eq!(shown(), Vec::<String>::new());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn todos_that_could_not_be_read_at_the_start_are_opened_and_not_replaced() {
    let dir = temp_dir("late-todos").expect("create temp dir");
    let path = dir.join("todos.json");
    fs::create_dir(&path).expect("a folder cannot be read as a file");
    let env = KernelEnv::new(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(OutletRunner::new()),
        Arc::new(CountingHooks::new(None)),
    );
    let kernel = Kernel::headless(dir.clone(), env).expect("create kernel");
    assert!(kernel.todos().open_or_create("2026-12-13").is_err());
    fs::remove_dir(&path).expect("clear");
    let file = json!({
        "version": 2,
        "revision": 4,
        "date": "2026-12-13",
        "todos": [{ "id": "mine", "title": "mine", "completed": false, "createdAt": 1 }],
        "scheduled": [],
        "archives": [],
        "dailyNote": "",
        "activeTodoId": null
    });
    fs::write(&path, file.to_string()).expect("write todos");
    let opened = kernel.todos().open_or_create("2026-12-13").expect("open todos");
    assert_eq!((opened.revision, opened.data.todos.len()), (4, 1));
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
    assert_eq!(saved["todos"][0]["title"], "mine");
    let _ = fs::remove_dir_all(&dir);
}
