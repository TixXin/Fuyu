use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::Duration,
};

use chrono::{Local, Utc};
use tauri::{AppHandle, Manager};

use super::{
    alerts::{next_wakeup_ms, resolve_join_target, HEALTH_REMINDER_PREFIX, MEETING_REMINDER_PREFIX},
    ics::CalendarEvent,
    prefs::{normalize_remind_minutes, todo_events, CalendarPrefs, TodoInput},
    sources::{self, CalendarSource},
    sync,
};
use crate::{
    kernel::{
        self,
        background::BackgroundSettings,
        events::Target,
        outlet,
        reminders::ReminderAction,
        settings::{Stored, CALENDAR_PREFS_KEY},
        Locale,
    },
    plugin_kernel::builtins,
};
use fuyu_kernel::calendar::{
    evaluate::{evaluate_state, load_state, save_state, todo_calendar_label, EvalContext, PersistedState},
    snapshot::{CalendarSnapshot, REFRESH_AFTER},
};

pub(crate) const EVENTS_UPDATED_EVENT: &str = "calendar-events-updated";
const PLUGIN_ID: &str = "calendar";
const TODOS_PLUGIN_ID: &str = "todos";
const MIN_SLEEP_MS: u64 = 100;
const MAX_SLEEP_MS: u64 = 60_000;

#[derive(Default)]
struct Runtime {
    home: Option<PathBuf>,
    snapshot: CalendarSnapshot,
    sources: Vec<CalendarSource>,
    last_refresh_at_ms: i64,
    reminded_meetings: HashSet<String>,
    meeting_links: HashMap<String, String>,
    persisted: PersistedState,
    cleared_when_disabled: bool,
    refresh_requested: bool,
    desired: bool,
    running: bool,
    generation: u64,
    rung: bool,
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
static BELL: Condvar = Condvar::new();
static SETTINGS_LISTENING: AtomicBool = AtomicBool::new(false);

struct RunningGuard {
    generation: u64,
    armed: bool,
}

impl RunningGuard {
    fn new(generation: u64) -> Self {
        Self { generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = lock();
        if state.generation == self.generation {
            state.running = false;
            BELL.notify_all();
        }
    }
}

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
}

fn lock() -> MutexGuard<'static, Runtime> {
    runtime().lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn combined_events(base: &[CalendarEvent], prefs: &CalendarPrefs, locale: Locale, now: i64) -> Vec<CalendarEvent> {
    let mut events = base.to_vec();
    if prefs.include_timed_todos && builtins::is_enabled(TODOS_PLUGIN_ID) {
        if let Some((_, data)) = crate::todos::for_sync() {
            let inputs: Vec<TodoInput<'_>> = data
                .todos
                .iter()
                .map(|item| TodoInput { id: item.id.as_str(), title: item.title.as_str(), completed: item.completed })
                .collect();
            let extra = todo_events(&inputs, now, todo_calendar_label(locale));
            if !extra.is_empty() {
                events.extend(extra);
                events.sort_by_key(|event| event.start_ms);
            }
        }
    }
    events
}

pub(crate) fn wake() {
    let mut state = lock();
    state.rung = true;
    drop(state);
    BELL.notify_all();
}

pub(crate) fn is_running() -> bool {
    lock().running
}

fn spawn_locked(mut state: MutexGuard<'static, Runtime>) {
    if !state.desired || state.running {
        drop(state);
        BELL.notify_all();
        return;
    }
    let Some(home) = state.home.clone() else {
        drop(state);
        return;
    };
    state.generation = state.generation.wrapping_add(1);
    let generation = state.generation;
    state.running = true;
    drop(state);
    let spawned = std::thread::Builder::new()
        .name("fuyu-calendar".into())
        .spawn(move || run_loop(&home, generation));
    if let Err(error) = spawned {
        let mut state = lock();
        if state.generation == generation {
            state.running = false;
        }
        drop(state);
        eprintln!("calendar background worker did not start: {error}");
    }
}

fn clear_disabled_state() {
    let should_clear = {
        let mut state = lock();
        let was_cleared = state.cleared_when_disabled;
        state.last_refresh_at_ms = 0;
        state.cleared_when_disabled = true;
        !was_cleared
    };
    if should_clear {
        outlet::replace_source("calendar", Vec::new());
        outlet::replace_source("calendar.health", Vec::new());
    }
}

pub(crate) fn start() {
    let mut state = lock();
    state.desired = true;
    state.rung = true;
    spawn_locked(state);
}

pub(crate) fn stop() {
    let running = {
        let mut state = lock();
        state.desired = false;
        state.rung = true;
        state.running
    };
    BELL.notify_all();
    if !running {
        clear_disabled_state();
    }
}

pub(crate) fn notify_sources_changed() {
    let mut state = lock();
    state.refresh_requested = true;
    state.rung = true;
    drop(state);
    BELL.notify_all();
}

pub(crate) fn on_snapshot_updated(snapshot: &CalendarSnapshot, sources: &[CalendarSource]) {
    let mut state = lock();
    state.snapshot = snapshot.clone();
    state.sources = sources.to_vec();
    state.last_refresh_at_ms = now_ms();
    state.rung = true;
    drop(state);
    BELL.notify_all();
}

fn join_meeting(link: String, pause_media: bool) {
    tauri::async_runtime::spawn_blocking(move || {
        if pause_media {
            crate::media_control::pause_if_playing();
        }
        if let Err(error) = tauri_plugin_opener::open_url(&link, None::<&str>) {
            eprintln!("failed to open calendar meeting link: {error}");
        }
    });
}

pub(crate) fn join_shortcut_pressed() {
    if !builtins::is_enabled(PLUGIN_ID) {
        return;
    }
    let settings = kernel::settings();
    let bg = settings.read::<BackgroundSettings>();
    let prefs = settings.read::<CalendarPrefs>().normalized();
    let remind_minutes = normalize_remind_minutes(bg.calendar_remind_minutes);
    let locale = kernel::locale();
    let now = now_ms();
    let base = lock().snapshot.events.clone();
    let events = combined_events(&base, &prefs, locale, now);
    if let Some(target) = resolve_join_target(true, &events, now, remind_minutes, &prefs) {
        join_meeting(target.link, target.pause_media);
    }
}

pub(crate) fn handle_reminder_action(app: &AppHandle, id: &str, action: ReminderAction) {
    if action != ReminderAction::Complete {
        return;
    }
    if id.starts_with(HEALTH_REMINDER_PREFIX) {
        if let Err(error) = crate::settings_window::open_section(app, "calendar") {
            eprintln!("failed to open calendar settings: {error}");
        }
        return;
    }
    if id.starts_with(MEETING_REMINDER_PREFIX) {
        let link = lock().meeting_links.get(id).cloned();
        if let Some(link) = link {
            let prefs = kernel::settings().read::<CalendarPrefs>().normalized();
            join_meeting(link, prefs.pause_media_on_join);
        }
    }
}

fn run_loop(home: &Path, generation: u64) {
    let mut guard = RunningGuard::new(generation);
    let refresh_every_ms = REFRESH_AFTER.as_millis() as i64;
    loop {
        let (enabled, need_refresh) = {
            let mut state = lock();
            state.rung = false;
            let enabled = state.desired;
            let now = now_ms();
            let due = state.refresh_requested
                || state.last_refresh_at_ms == 0
                || now.saturating_sub(state.last_refresh_at_ms) >= refresh_every_ms;
            if enabled && due {
                state.refresh_requested = false;
            }
            (enabled, enabled && due)
        };

        if !enabled {
            clear_disabled_state();
            let mut state = lock();
            if state.desired {
                continue;
            }
            if state.generation == generation {
                state.running = false;
            }
            guard.disarm();
            drop(state);
            BELL.notify_all();
            return;
        }

        if need_refresh {
            match sources::read(home) {
                Ok(saved_sources) if saved_sources.is_empty() => {
                    let mut state = lock();
                    let had_events = !state.snapshot.events.is_empty() || !state.sources.is_empty();
                    state.snapshot = CalendarSnapshot::default();
                    state.sources.clear();
                    state.last_refresh_at_ms = now_ms();
                    drop(state);
                    if had_events {
                        kernel::send(Target::Everywhere, EVENTS_UPDATED_EVENT, serde_json::Value::Null);
                    }
                }
                Ok(saved_sources) => {
                    let fetched = tauri::async_runtime::block_on(sync::read_events(home, false));
                    let mut state = lock();
                    state.last_refresh_at_ms = now_ms();
                    if let Ok(snapshot) = fetched {
                        state.snapshot = snapshot;
                        state.sources = saved_sources;
                        drop(state);
                        kernel::send(Target::Everywhere, EVENTS_UPDATED_EVENT, serde_json::Value::Null);
                    }
                }
                Err(_) => {
                    lock().last_refresh_at_ms = now_ms();
                }
            }
        }

        let settings = kernel::settings();
        let bg = settings.read::<BackgroundSettings>();
        let prefs = settings.read::<CalendarPrefs>().normalized();
        let locale = kernel::locale();
        let now = now_ms();
        let local_now = Local::now();

        let (base_events, sources_clone, health_clone, next_refresh_at_ms) = {
            let state = lock();
            (
                state.snapshot.events.clone(),
                state.sources.clone(),
                state.snapshot.health.clone(),
                (state.last_refresh_at_ms > 0).then_some(state.last_refresh_at_ms + refresh_every_ms),
            )
        };
        let events = combined_events(&base_events, &prefs, locale, now);

        let (eval, persisted_to_save) = {
            let mut state = lock();
            let Runtime { reminded_meetings, meeting_links, persisted, .. } = &mut *state;
            let ctx = EvalContext {
                enabled: true,
                events: &events,
                sources: &sources_clone,
                health: &health_clone,
                bg: &bg,
                prefs: &prefs,
                locale,
                now,
                local_now,
            };
            let eval = evaluate_state(&ctx, reminded_meetings, meeting_links, persisted);
            let to_save = eval.persisted_changed.then(|| persisted.clone());
            state.cleared_when_disabled = false;
            (eval, to_save)
        };

        for id in &eval.dismiss {
            outlet::act(id, ReminderAction::Dismiss);
        }
        for reminder in eval.push {
            outlet::push(reminder);
        }
        if let Some(saved) = persisted_to_save {
            if let Err(error) = save_state(home, &saved) {
                eprintln!("could not save calendar background state: {error}");
            }
        }

        let wake_at = next_wakeup_ms(&events, now, &prefs, next_refresh_at_ms, local_now);
        let wait_ms = (wake_at - now).clamp(MIN_SLEEP_MS as i64, MAX_SLEEP_MS as i64) as u64;
        let state = lock();
        drop(
            BELL.wait_timeout_while(state, Duration::from_millis(wait_ms), |s| !s.rung && s.desired)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

pub(crate) fn init(app: &AppHandle) {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return;
    };
    let initial = load_state(&home, &kernel::settings());
    if !SETTINGS_LISTENING.swap(true, Ordering::SeqCst) {
        kernel::on_settings(|_, change| {
            if change.keys.contains(BackgroundSettings::KEY) || change.keys.contains(CALENDAR_PREFS_KEY) {
                wake();
            }
        });
    }
    let mut state = lock();
    state.persisted = initial;
    state.home = Some(home);
    spawn_locked(state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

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
    fn calendar_worker_starts_on_enable_exits_on_disable_and_restarts() {
        let home = std::env::temp_dir().join(format!("fuyu-calendar-bg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        {
            let mut state = lock();
            state.home = Some(home.clone());
            state.desired = false;
            state.cleared_when_disabled = true;
        }
        assert!(!is_running());

        start();
        assert!(wait_until(is_running));

        stop();
        assert!(wait_until(|| !is_running()));

        start();
        assert!(wait_until(is_running));

        stop();
        assert!(wait_until(|| !is_running()));
        let _ = std::fs::remove_dir_all(&home);
    }
}
