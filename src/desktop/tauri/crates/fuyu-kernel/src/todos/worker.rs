use std::{path::PathBuf, sync::Arc, time::Duration};

use super::{
    markdown::resolve_save_directory,
    prefs::TodoPrefs,
    reminder_state::{LocalClock, ReminderSeenStore, SystemLocalClock, SEEN_FILE_NAME},
    reminders::{collect_due_scheduled_reminders, evaluate_cycle, ALL_TODO_REMINDER_SOURCES},
    service::{TodoService, TODO_PREFS_KEY, TODO_SAVE_DIRECTORY_KEY},
};

const PLUGIN_ID: &str = "todos";
const MAX_WAIT_MS: i64 = 60_000;
const MIN_WAIT_MS: i64 = 250;

struct WorkerGuard {
    service: Arc<TodoService>,
    generation: u64,
    armed: bool,
}

impl WorkerGuard {
    fn new(service: &Arc<TodoService>, generation: u64) -> Self {
        Self { service: Arc::clone(service), generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        if self.armed {
            self.service.mark_worker_stopped(self.generation);
        }
    }
}

pub fn start(service: Arc<TodoService>) {
    if !service.env().hooks.is_feature_enabled(PLUGIN_ID) {
        return;
    }
    let Some(generation) = service.claim_worker_start() else {
        return;
    };
    let worker_service = Arc::clone(&service);
    let spawned = std::thread::Builder::new()
        .name("fuyu-todos".into())
        .spawn(move || run(&worker_service, generation));
    if let Err(error) = spawned {
        service.mark_worker_stopped(generation);
        eprintln!("todo background worker could not start: {error}");
    }
}

pub fn stop(service: &TodoService) {
    let running = service.request_worker_stop();
    if !running {
        clear_outlet_sources(service);
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn clear_outlet_sources(service: &TodoService) {
    for source in ALL_TODO_REMINDER_SOURCES {
        service.env().reminders.replace_source(source, Vec::new());
    }
}

pub struct TodoWorkerState {
    booted_at_ms: i64,
    wrap_up_key: String,
    wrap_up_armed_at_ms: i64,
    was_enabled: bool,
    seen: ReminderSeenStore,
    seen_path: PathBuf,
}

impl TodoWorkerState {
    pub fn new(service: &TodoService, now: i64) -> Self {
        let (dir, _, _) = service.paths();
        let seen_path = dir.join(SEEN_FILE_NAME);
        let seen = ReminderSeenStore::load(&seen_path);
        Self {
            booted_at_ms: now,
            wrap_up_key: String::new(),
            wrap_up_armed_at_ms: now,
            was_enabled: true,
            seen,
            seen_path,
        }
    }

    fn save_seen(&mut self) {
        if let Err(error) = self.seen.save_if_dirty(&self.seen_path) {
            eprintln!("failed to save todo reminder seen store: {error}");
        }
    }

    pub fn step(&mut self, service: &TodoService, now: i64) -> Option<Duration> {
        self.step_with_clock(service, &SystemLocalClock, now)
    }

    pub fn step_with_clock(&mut self, service: &TodoService, clock: &impl LocalClock, now: i64) -> Option<Duration> {
        let env = service.env();
        if !env.hooks.is_feature_enabled(PLUGIN_ID) {
            if self.was_enabled {
                self.was_enabled = false;
                clear_outlet_sources(service);
            }
            return None;
        }
        self.was_enabled = true;

        let prefs = TodoPrefs::from_raw(env.settings.text(TODO_PREFS_KEY).as_deref());
        let carry_over = env.settings.carry_over_incomplete_todos();
        let locale = env.settings.locale();
        let live_date = clock.logical_date(now, prefs.day_start_hour);

        let (_, legacy, default) = service.paths();
        let save_dir = resolve_save_directory(
            env.settings.text(TODO_SAVE_DIRECTORY_KEY).as_deref(),
            legacy.as_deref(),
            default.as_deref(),
        );

        let now_u64 = u64::try_from(now.max(0)).unwrap_or(0);
        match service.run_background_rollover(&live_date, carry_over, &prefs, save_dir.as_deref(), now_u64) {
            Ok(Some(promoted_due)) => {
                if !promoted_due.is_empty() {
                    for reminder in
                        collect_due_scheduled_reminders(&live_date, &promoted_due, &prefs, &mut self.seen, locale)
                    {
                        env.reminders.push(reminder);
                    }
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("todo background rollover failed: {error}"),
        }

        match service.promote_due_scheduled(&live_date) {
            Ok(due) if !due.is_empty() => {
                for reminder in collect_due_scheduled_reminders(&live_date, &due, &prefs, &mut self.seen, locale) {
                    env.reminders.push(reminder);
                }
            }
            Ok(_) => {}
            Err(error) => eprintln!("todo background due promotion failed: {error}"),
        }

        let next_wake_ms = if let Some((current_date, todos)) = service.snapshot_for_reminders() {
            let wrap_up_key = format!(
                "{}:{}:{current_date}",
                if prefs.wrap_up_reminder_enabled { "1" } else { "0" },
                prefs.wrap_up_reminder_time,
            );
            if self.wrap_up_key != wrap_up_key {
                self.wrap_up_key = wrap_up_key;
                self.wrap_up_armed_at_ms = now;
            }
            let cycle = evaluate_cycle(
                clock,
                &current_date,
                &todos,
                now,
                self.booted_at_ms,
                self.wrap_up_armed_at_ms,
                &prefs,
                &mut self.seen,
                locale,
            );
            for reminder in cycle.reminders {
                env.reminders.push(reminder);
            }
            cycle.next_wake_ms
        } else {
            clock.next_day_boundary_ms(now, prefs.day_start_hour)
        };

        self.save_seen();
        let delay = (next_wake_ms - now + 50).clamp(MIN_WAIT_MS, MAX_WAIT_MS);
        Some(Duration::from_millis(delay.unsigned_abs()))
    }
}

fn run(service: &Arc<TodoService>, generation: u64) {
    let mut guard = WorkerGuard::new(service, generation);
    let mut state = TodoWorkerState::new(service, now_ms());
    loop {
        let desired = service.begin_worker_iteration();
        if !desired || !service.env().hooks.is_feature_enabled(PLUGIN_ID) {
            if state.was_enabled {
                state.was_enabled = false;
                clear_outlet_sources(service);
            }
            if service.finish_worker_if_stopped(generation, service.env().hooks.is_feature_enabled(PLUGIN_ID)) {
                guard.disarm();
                return;
            }
            continue;
        }
        let Some(wait) = state.step(service, now_ms()) else {
            if service.finish_worker_if_stopped(generation, service.env().hooks.is_feature_enabled(PLUGIN_ID)) {
                guard.disarm();
                return;
            }
            continue;
        };
        service.wait_worker_signal(wait);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::{
        events::RecordedEvents,
        reminders::RecordedReminders,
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
}
