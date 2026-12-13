use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use super::{
    markdown::resolve_save_directory,
    prefs::TodoPrefs,
    reminder_state::{LocalClock, ReminderSeenStore, SystemLocalClock, SEEN_FILE_NAME},
    reminders::{collect_due_scheduled_reminders, evaluate_cycle, ALL_TODO_REMINDER_SOURCES},
    service,
};
use crate::{
    kernel::{self, outlet},
    plugin_kernel::builtins,
};

const PLUGIN_ID: &str = "todos";
const MAX_WAIT_MS: i64 = 60_000;
const MIN_WAIT_MS: i64 = 250;
pub(crate) const TODO_PREFS_KEY: &str = "fuyu-todo-prefs";
pub(crate) const TODO_SAVE_DIRECTORY_KEY: &str = "fuyu-save-directory";

struct Signal {
    rung: Mutex<bool>,
    bell: Condvar,
}

static SIGNAL: Signal = Signal {
    rung: Mutex::new(false),
    bell: Condvar::new(),
};
static STARTED: OnceLock<()> = OnceLock::new();

pub(crate) fn start() {
    let mut should_spawn = false;
    STARTED.get_or_init(|| {
        should_spawn = true;
    });
    if !should_spawn {
        wake();
        return;
    }
    let spawned = std::thread::Builder::new().name("fuyu-todos".into()).spawn(run);
    if let Err(error) = spawned {
        eprintln!("todo background worker could not start: {error}");
    }
}

pub(crate) fn wake() {
    let mut rung = SIGNAL.rung.lock().unwrap_or_else(PoisonError::into_inner);
    *rung = true;
    drop(rung);
    SIGNAL.bell.notify_one();
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    if keys.contains("fuyu-settings") || keys.contains(TODO_PREFS_KEY) || keys.contains(TODO_SAVE_DIRECTORY_KEY) {
        wake();
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn clear_outlet_sources() {
    for source in ALL_TODO_REMINDER_SOURCES {
        outlet::replace_source(source, Vec::new());
    }
}

struct WorkerState {
    booted_at_ms: i64,
    wrap_up_key: String,
    wrap_up_armed_at_ms: i64,
    was_enabled: bool,
    seen: ReminderSeenStore,
    seen_path: Option<PathBuf>,
}

impl WorkerState {
    fn new(now: i64) -> Self {
        let seen_path = service::paths().map(|(dir, _, _)| dir.join(SEEN_FILE_NAME));
        let seen = seen_path.as_deref().map(ReminderSeenStore::load).unwrap_or_default();
        Self {
            booted_at_ms: now,
            wrap_up_key: String::new(),
            wrap_up_armed_at_ms: now,
            was_enabled: true,
            seen,
            seen_path,
        }
    }

    fn ensure_seen_path(&mut self) {
        if self.seen_path.is_none() {
            if let Some((dir, _, _)) = service::paths() {
                let path = dir.join(SEEN_FILE_NAME);
                self.seen = ReminderSeenStore::load(&path);
                self.seen_path = Some(path);
            }
        }
    }

    fn save_seen(&mut self) {
        if let Some(path) = self.seen_path.as_deref() {
            if let Err(error) = self.seen.save_if_dirty(path) {
                eprintln!("failed to save todo reminder seen store: {error}");
            }
        }
    }

    fn step(&mut self, now: i64) -> Option<Duration> {
        self.ensure_seen_path();
        if !builtins::is_enabled(PLUGIN_ID) {
            if self.was_enabled {
                self.was_enabled = false;
                clear_outlet_sources();
            }
            return None;
        }
        self.was_enabled = true;

        let settings = kernel::settings();
        let prefs = TodoPrefs::from_raw(settings.text(TODO_PREFS_KEY));
        let carry_over = kernel::carry_over_incomplete_todos();
        let locale = kernel::locale();
        let clock = SystemLocalClock;
        let live_date = clock.logical_date(now, prefs.day_start_hour);

        let paths = service::paths();
        let save_dir = paths.as_ref().and_then(|(_, legacy, default)| {
            resolve_save_directory(
                settings.text(TODO_SAVE_DIRECTORY_KEY),
                legacy.as_deref(),
                default.as_deref(),
            )
        });

        let now_u64 = u64::try_from(now.max(0)).unwrap_or(0);
        match service::run_background_rollover(&live_date, carry_over, &prefs, save_dir.as_deref(), now_u64) {
            Ok(Some(promoted_due)) => {
                if !promoted_due.is_empty() {
                    for reminder in collect_due_scheduled_reminders(&live_date, &promoted_due, &prefs, &mut self.seen, locale) {
                        outlet::push(reminder);
                    }
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("todo background rollover failed: {error}"),
        }

        match service::promote_due_scheduled(&live_date) {
            Ok(due) if !due.is_empty() => {
                for reminder in collect_due_scheduled_reminders(&live_date, &due, &prefs, &mut self.seen, locale) {
                    outlet::push(reminder);
                }
            }
            Ok(_) => {}
            Err(error) => eprintln!("todo background due promotion failed: {error}"),
        }

        let next_wake_ms = if let Some((current_date, todos)) = service::snapshot_for_reminders() {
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
                &clock,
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
                outlet::push(reminder);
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

fn run() {
    let mut state = WorkerState::new(now_ms());
    loop {
        {
            let mut rung = SIGNAL.rung.lock().unwrap_or_else(PoisonError::into_inner);
            *rung = false;
        }
        let wait = state.step(now_ms());
        let rung = SIGNAL.rung.lock().unwrap_or_else(PoisonError::into_inner);
        match wait {
            Some(duration) => {
                drop(SIGNAL.bell.wait_timeout_while(rung, duration, |rung| !*rung).unwrap_or_else(PoisonError::into_inner));
            }
            None => {
                drop(SIGNAL.bell.wait_while(rung, |rung| !*rung).unwrap_or_else(PoisonError::into_inner));
            }
        }
    }
}
