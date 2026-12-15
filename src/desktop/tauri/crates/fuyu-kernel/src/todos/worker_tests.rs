use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Instant;

use super::*;
use crate::{
    events::RecordedEvents,
    reminders::{RecordedReminders, Reminder, ReminderSink},
    runtime::{KernelEnv, KernelHooks},
    settings::MemorySettings,
    todos::service::TodoConfig,
};

struct ToggleHooks(AtomicBool);

impl KernelHooks for ToggleHooks {
    fn is_feature_enabled(&self, feature_id: &str) -> bool {
        feature_id != PLUGIN_ID || self.0.load(Ordering::SeqCst)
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

#[test]
fn todo_worker_stays_stopped_when_disabled_and_restarts_on_reenable() {
    let dir = std::env::temp_dir().join(format!("fuyu-todos-worker-life-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let hooks = Arc::new(ToggleHooks(AtomicBool::new(false)));
    let env = KernelEnv::new(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
        Arc::clone(&hooks) as Arc<dyn KernelHooks>,
    );
    let service = Arc::new(TodoService::new(
        TodoConfig {
            dir: dir.clone(),
            legacy_save_dir: None,
            default_save_dir: None,
            app_version: "0.0.0".into(),
        },
        env,
    ));

    start(Arc::clone(&service));
    assert!(!service.worker_running());

    hooks.0.store(true, Ordering::SeqCst);
    start(Arc::clone(&service));
    assert!(wait_until(|| service.worker_running()));

    hooks.0.store(false, Ordering::SeqCst);
    stop(&service);
    assert!(wait_until(|| !service.worker_running()));

    hooks.0.store(true, Ordering::SeqCst);
    start(Arc::clone(&service));
    assert!(wait_until(|| service.worker_running()));

    hooks.0.store(false, Ordering::SeqCst);
    stop(&service);
    assert!(wait_until(|| !service.worker_running()));
    let _ = std::fs::remove_dir_all(&dir);
}

struct RaceReminders(Arc<AtomicBool>);

impl ReminderSink for RaceReminders {
    fn push(&self, _reminder: Reminder) {}

    fn replace_source(&self, _source: &str, _reminders: Vec<Reminder>) {
        self.0.store(true, Ordering::SeqCst);
    }
}

struct RaceHooks {
    enabled: AtomicBool,
    cleared: Arc<AtomicBool>,
    tripped: AtomicBool,
    trigger: mpsc::Sender<()>,
}

impl KernelHooks for RaceHooks {
    fn is_feature_enabled(&self, feature_id: &str) -> bool {
        if feature_id != PLUGIN_ID {
            return true;
        }
        if !self.enabled.load(Ordering::SeqCst)
            && self.cleared.load(Ordering::SeqCst)
            && !self.tripped.swap(true, Ordering::SeqCst)
        {
            self.enabled.store(true, Ordering::SeqCst);
            let _ = self.trigger.send(());
            std::thread::sleep(Duration::from_millis(40));
            return false;
        }
        self.enabled.load(Ordering::SeqCst)
    }
}

#[test]
fn reenable_during_stop_exit_does_not_lose_worker_restart() {
    let dir = std::env::temp_dir().join(format!("fuyu-todos-worker-race-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cleared = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let hooks = Arc::new(RaceHooks {
        enabled: AtomicBool::new(true),
        cleared: Arc::clone(&cleared),
        tripped: AtomicBool::new(false),
        trigger: tx,
    });
    let env = KernelEnv::new(
        Arc::new(RecordedEvents::default()),
        Arc::new(MemorySettings::new()),
        Arc::new(RaceReminders(cleared)),
        Arc::clone(&hooks) as Arc<dyn KernelHooks>,
    );
    let service = Arc::new(TodoService::new(
        TodoConfig {
            dir: dir.clone(),
            legacy_save_dir: None,
            default_save_dir: None,
            app_version: "0.0.0".into(),
        },
        env,
    ));

    start(Arc::clone(&service));
    assert!(wait_until(|| service.worker_running()));

    let restart_service = Arc::clone(&service);
    let restarter = std::thread::spawn(move || {
        rx.recv().unwrap();
        start(restart_service);
    });

    hooks.enabled.store(false, Ordering::SeqCst);
    service.wake_worker();
    restarter.join().unwrap();
    assert!(wait_until(|| service.worker_running()), "worker restart must not be lost when re-enabled during stop");

    hooks.enabled.store(false, Ordering::SeqCst);
    stop(&service);
    assert!(wait_until(|| !service.worker_running()));
    let _ = std::fs::remove_dir_all(&dir);
}
