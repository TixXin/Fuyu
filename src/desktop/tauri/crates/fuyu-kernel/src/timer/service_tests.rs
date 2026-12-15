use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, PoisonError,
    },
    time::{Duration, Instant},
};

use serde_json::json;

use super::{register, TimerHost, TimerService, POMODORO_FINISHED_EVENT};
use crate::{
    commands::CommandTable,
    events::RecordedEvents,
    reminders::{RecordedReminders, Reminder, ReminderSink},
    runtime::KernelEnv,
    settings::MemorySettings,
    timer::{
        breaks::{self, Presence},
        pomodoro::{self, Pomodoro, PomodoroRound},
        texts::POMODORO_SOURCE,
    },
};

struct Host {
    home: std::path::PathBuf,
    played: Arc<AtomicUsize>,
}

impl Host {
    fn new(home: std::path::PathBuf) -> (Arc<Self>, Arc<AtomicUsize>) {
        let played = Arc::new(AtomicUsize::new(0));
        (Arc::new(Self { home, played: Arc::clone(&played) }), played)
    }
}

impl TimerHost for Host {
    fn presence(&self) -> Presence {
        Presence::default()
    }

    fn play_complete(&self) {
        self.played.fetch_add(1, Ordering::SeqCst);
    }

    fn home(&self) -> Option<std::path::PathBuf> {
        Some(self.home.clone())
    }
}

fn wait_until(predicate: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if predicate() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    predicate()
}

fn temp_home(name: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!("fuyu-timer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

#[test]
fn the_timer_commands_keep_a_round_until_the_page_has_recorded_it() {
    let home = temp_home("service");
    let env = KernelEnv::headless(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
    );
    let (host, _) = Host::new(home.clone());
    let service = TimerService::new(env, host);
    let mut table = CommandTable::new();
    register(&mut table, Arc::clone(&service)).unwrap();
    assert_eq!(table.call("get_finished_pomodoros", json!({})).unwrap(), json!([]));
    assert_eq!(table.call("get_break_progress", json!({})).unwrap(), json!({}));
    table.call("report_pomodoro", json!({ "round": { "endsAt": 1000, "minutes": 25 } })).unwrap();
    service.lock().pomodoro.settle(1000);
    assert_eq!(table.call("get_finished_pomodoros", json!({})).unwrap(), json!([{ "endsAt": 1000, "minutes": 25 }]));
    table.call("forget_finished_pomodoros", json!({ "endsAt": [1000] })).unwrap();
    assert_eq!(table.call("get_finished_pomodoros", json!({})).unwrap(), json!([]));
    assert!(table.call("reset_break_progress", json!({})).is_err());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_timer_worker_starts_on_enable_exits_on_disable_and_restarts() {
    let home = temp_home("worker");
    let env = KernelEnv::headless(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
    );
    let (host, _) = Host::new(home.clone());
    let service = TimerService::new(env, host);
    assert!(!service.worker_running());

    service.switch_breaks(true);
    assert!(wait_until(|| service.worker_running()));

    service.switch_breaks(false);
    assert!(wait_until(|| !service.worker_running()));

    service.switch_breaks(true);
    assert!(wait_until(|| service.worker_running()));

    service.switch_breaks(false);
    assert!(wait_until(|| !service.worker_running()));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn pomodoro_runs_settles_and_exits_even_when_breaks_are_disabled() {
    let home = temp_home("pomodoro-no-breaks");
    let events = Arc::new(RecordedEvents::default());
    let reminders = Arc::new(RecordedReminders::default());
    let env = KernelEnv::headless(Arc::clone(&events) as _, Arc::new(MemorySettings::new()), Arc::clone(&reminders) as _);
    let (host, played) = Host::new(home.clone());
    let service = TimerService::new(env, host);
    assert!(!service.worker_running());

    let ends_at = chrono::Utc::now().timestamp_millis() + 60;
    service.report_pomodoro(Some(PomodoroRound { ends_at, minutes: 25 }));
    assert!(wait_until(|| service.finished_pomodoros().iter().any(|round| round.ends_at == ends_at)));
    assert!(wait_until(|| !service.worker_running()));
    assert_eq!(played.load(Ordering::SeqCst), 1);

    let emitted = events.take();
    assert!(emitted.iter().any(|(_, name, payload)| {
        name == POMODORO_FINISHED_EVENT
            && payload["endsAt"] == ends_at
            && payload["minutes"] == 25
            && payload["announce"] == true
    }));
    let replaced = reminders.take_replaced();
    assert!(replaced.iter().any(|(source, list)| source == POMODORO_SOURCE && !list.is_empty()));

    let future = chrono::Utc::now().timestamp_millis() + 60_000;
    service.report_pomodoro(Some(PomodoroRound { ends_at: future, minutes: 25 }));
    assert!(wait_until(|| service.worker_running()));
    service.switch_breaks(true);
    service.switch_breaks(false);
    assert!(service.worker_running());
    service.report_pomodoro(None);
    assert!(wait_until(|| !service.worker_running()));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn start_resumes_persisted_pomodoro_only_when_a_round_is_running() {
    let home = temp_home("pomodoro-resume");
    let env = KernelEnv::headless(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
    );
    let (host, _) = Host::new(home.clone());
    let idle = TimerService::new(env, host);
    idle.start();
    assert!(!idle.worker_running());

    let ends_at = chrono::Utc::now().timestamp_millis() + 60;
    let mut persisted = Pomodoro::new();
    persisted.report(Some(PomodoroRound { ends_at, minutes: 15 }));
    pomodoro::save(&home, &persisted).unwrap();

    let env = KernelEnv::headless(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
    );
    let (host, played) = Host::new(home.clone());
    let resumed = TimerService::new(env, host);
    resumed.start();
    assert!(wait_until(|| resumed.finished_pomodoros().iter().any(|round| round.ends_at == ends_at)));
    assert!(wait_until(|| !resumed.worker_running()));
    assert_eq!(played.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&home);
}

struct DisableOnBreakReminders {
    service: Mutex<Option<Arc<TimerService>>>,
    triggered: AtomicBool,
    current_breaks: Mutex<Vec<Reminder>>,
}

impl DisableOnBreakReminders {
    fn new() -> Self {
        Self {
            service: Mutex::new(None),
            triggered: AtomicBool::new(false),
            current_breaks: Mutex::new(Vec::new()),
        }
    }

    fn attach(&self, service: Arc<TimerService>) {
        *self.service.lock().unwrap_or_else(PoisonError::into_inner) = Some(service);
    }

    fn breaks(&self) -> Vec<Reminder> {
        self.current_breaks.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl ReminderSink for DisableOnBreakReminders {
    fn push(&self, _reminder: Reminder) {}

    fn replace_source(&self, source: &str, reminders: Vec<Reminder>) {
        if source != breaks::SOURCE {
            return;
        }
        let non_empty = !reminders.is_empty();
        *self.current_breaks.lock().unwrap_or_else(PoisonError::into_inner) = reminders;
        if non_empty && !self.triggered.swap(true, Ordering::SeqCst) {
            if let Some(service) = self.service.lock().unwrap_or_else(PoisonError::into_inner).clone() {
                service.switch_breaks(false);
            }
        }
    }
}

#[test]
fn disabling_breaks_mid_iteration_clears_reminders_progress_and_last_tick() {
    let home = temp_home("mid-iteration-disable");
    let settings = Arc::new(MemorySettings::new());
    settings.set(
        breaks::SETTINGS_KEY,
        r#"{"enabled":true,"items":[{"id":"eyes","icon":"eye","minutes":1,"enabled":true}]}"#,
    );
    let reminders = Arc::new(DisableOnBreakReminders::new());
    let env = KernelEnv::headless(Arc::new(RecordedEvents::default()), settings, Arc::clone(&reminders) as _);
    let (host, _) = Host::new(home.clone());
    let service = TimerService::new(env, host);
    reminders.attach(Arc::clone(&service));

    service.lock().last_tick = Some(chrono::Utc::now().timestamp_millis() - 60_000);
    service.switch_breaks(true);
    assert!(wait_until(|| reminders.triggered.load(Ordering::SeqCst)));
    assert!(wait_until(|| !service.worker_running()));

    assert!(reminders.breaks().is_empty(), "break reminders must be cleared when disabled mid-iteration");
    assert!(service.break_progress().is_empty(), "break progress must be cleared on disable");
    assert!(service.lock().last_tick.is_none(), "last_tick must be cleared on disable");
    let _ = std::fs::remove_dir_all(&home);
}
