use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    breaks::{self, BreakClock, BreakSettings, Presence},
    pomodoro::{self, Finished, Pomodoro, PomodoroRound},
    texts::{self, POMODORO_SOURCE},
};
use crate::{
    commands::{CommandError, CommandTable},
    events::Target,
    reminders::{Reminder, ReminderAction},
    runtime::KernelEnv,
};

const TICK_MS: i64 = 15_000;
const LONGEST_WAIT_MS: i64 = 60_000;
const POMODORO_FINISHED_EVENT: &str = "pomodoro-finished";

pub trait TimerHost: Send + Sync {
    fn presence(&self) -> Presence;
    fn play_complete(&self);
    fn home(&self) -> Option<PathBuf>;
}

struct Runtime {
    breaks_on: bool,
    pomodoro_loaded: bool,
    desired: bool,
    running: bool,
    generation: u64,
    clock: BreakClock,
    last_tick: Option<i64>,
    shown: Vec<Reminder>,
    pomodoro: Pomodoro,
    rung: bool,
}

struct WorkerGuard {
    service: Arc<TimerService>,
    generation: u64,
    armed: bool,
}

impl WorkerGuard {
    fn new(service: &Arc<TimerService>, generation: u64) -> Self {
        Self { service: Arc::clone(service), generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut runtime = self.service.lock();
        if runtime.generation == self.generation {
            runtime.running = false;
            self.service.bell.notify_all();
        }
    }
}

pub struct TimerService {
    env: KernelEnv,
    host: Arc<dyn TimerHost>,
    runtime: Mutex<Runtime>,
    bell: Condvar,
}

impl Runtime {
    fn breaks(&mut self, settings: &BreakSettings, presence: Presence, now: i64, locale: crate::locale::Locale) -> Vec<Reminder> {
        if !self.breaks_on {
            self.clock.clear();
            self.last_tick = None;
            return Vec::new();
        }
        let step = self.last_tick.map_or(0, |last| now - last);
        self.last_tick = settings.running().then_some(now);
        self.clock.advance(settings, step, presence).into_iter().map(|item| breaks::reminder_of(item, locale)).collect()
    }

    fn next_wait(&self, now: i64) -> Option<Duration> {
        let tick = self.last_tick.map(|_| TICK_MS);
        let pomodoro = self.pomodoro.ends_at().map(|at| (at - now).clamp(0, LONGEST_WAIT_MS));
        tick.into_iter().chain(pomodoro).min().map(|wait| Duration::from_millis(wait.unsigned_abs()))
    }
}

impl TimerService {
    pub fn new(env: KernelEnv, host: Arc<dyn TimerHost>) -> Arc<Self> {
        Arc::new(Self {
            env,
            host,
            runtime: Mutex::new(Runtime {
                breaks_on: false,
                pomodoro_loaded: false,
                desired: false,
                running: false,
                generation: 0,
                clock: BreakClock::new(),
                last_tick: None,
                shown: Vec::new(),
                pomodoro: Pomodoro::new(),
                rung: false,
            }),
            bell: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Runtime> {
        self.runtime.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ring(&self, mut runtime: MutexGuard<'_, Runtime>) {
        runtime.rung = true;
        drop(runtime);
        self.bell.notify_all();
    }

    fn ensure_pomodoro_loaded(&self, runtime: &mut Runtime) {
        if runtime.pomodoro_loaded {
            return;
        }
        runtime.pomodoro_loaded = true;
        if let Some(home) = self.host.home() {
            runtime.pomodoro = pomodoro::load(&home);
        }
    }

    fn spawn_locked(self: &Arc<Self>, mut runtime: MutexGuard<'_, Runtime>) {
        if !runtime.desired || runtime.running {
            drop(runtime);
            self.bell.notify_all();
            return;
        }
        self.ensure_pomodoro_loaded(&mut runtime);
        runtime.generation = runtime.generation.wrapping_add(1);
        let generation = runtime.generation;
        runtime.running = true;
        drop(runtime);
        let service = Arc::clone(self);
        if let Err(error) = std::thread::Builder::new().name("fuyu-timer".into()).spawn(move || service.run(generation)) {
            let mut runtime = self.lock();
            if runtime.generation == generation {
                runtime.running = false;
            }
            drop(runtime);
            self.bell.notify_all();
            eprintln!("break reminders and the pomodoro will not run: {error}");
        }
    }

    fn break_settings(&self) -> BreakSettings {
        BreakSettings::parse(self.env.settings.text(breaks::SETTINGS_KEY).as_deref())
    }

    fn save(&self, pomodoro: &Pomodoro) {
        let saved = self.host.home().map_or(Ok(()), |home| pomodoro::save(&home, pomodoro));
        if let Err(error) = saved {
            eprintln!("could not save the pomodoro: {error}");
        }
    }

    fn announce(&self, finished: &Finished) {
        self.env.events.send(
            Target::Everywhere,
            POMODORO_FINISHED_EVENT,
            json!({ "endsAt": finished.round.ends_at, "minutes": finished.round.minutes, "announce": finished.announce }),
        );
        if !finished.announce {
            return;
        }
        self.env.reminders.replace_source(POMODORO_SOURCE, vec![texts::pomodoro_done(&finished.round, self.env.settings.locale())]);
        self.host.play_complete();
    }

    fn run(self: &Arc<Self>, generation: u64) {
        let mut guard = WorkerGuard::new(self, generation);
        loop {
            self.lock().rung = false;
            let settings = self.break_settings();
            let now = chrono::Utc::now().timestamp_millis();
            let mut runtime = self.lock();
            let presence = if runtime.breaks_on && settings.running() { self.host.presence() } else { Presence::default() };
            let due = runtime.breaks(&settings, presence, now, self.env.settings.locale());
            let changed = (due != runtime.shown).then(|| due.clone());
            runtime.shown = due;
            let finished = runtime.pomodoro.settle(now);
            if finished.is_some() {
                self.save(&runtime.pomodoro);
            }
            let wait = runtime.next_wait(now);
            drop(runtime);
            if let Some(reminders) = changed {
                self.env.reminders.replace_source(breaks::SOURCE, reminders);
            }
            if let Some(finished) = &finished {
                self.announce(finished);
            }
            let mut runtime = self.lock();
            if !runtime.desired {
                if runtime.generation == generation {
                    runtime.running = false;
                }
                guard.disarm();
                drop(runtime);
                self.bell.notify_all();
                return;
            }
            if runtime.rung {
                continue;
            }
            match wait {
                Some(wait) => drop(self.bell.wait_timeout_while(runtime, wait, |runtime| !runtime.rung && runtime.desired).unwrap_or_else(PoisonError::into_inner)),
                None => drop(self.bell.wait_while(runtime, |runtime| !runtime.rung && runtime.desired).unwrap_or_else(PoisonError::into_inner)),
            }
        }
    }

    pub fn start(self: &Arc<Self>) {
        let mut runtime = self.lock();
        runtime.desired = true;
        runtime.rung = true;
        self.spawn_locked(runtime);
    }

    pub fn worker_running(&self) -> bool {
        self.lock().running
    }

    pub fn switch_breaks(self: &Arc<Self>, on: bool) {
        let mut runtime = self.lock();
        runtime.breaks_on = on;
        runtime.desired = on;
        runtime.rung = true;
        if on {
            self.spawn_locked(runtime);
            return;
        }
        let clear_now = if !runtime.running {
            runtime.clock.clear();
            runtime.last_tick = None;
            let had_shown = !runtime.shown.is_empty();
            runtime.shown.clear();
            had_shown
        } else {
            false
        };
        drop(runtime);
        self.bell.notify_all();
        if clear_now {
            self.env.reminders.replace_source(breaks::SOURCE, Vec::new());
        }
    }

    pub fn breaks_on(&self) -> bool {
        self.lock().breaks_on
    }

    pub fn refresh(&self) {
        self.ring(self.lock());
    }

    pub fn break_acted(&self, id: &str, action: ReminderAction) {
        let settings = self.break_settings();
        let mut runtime = self.lock();
        if runtime.clock.acted(&settings, id, action) {
            self.ring(runtime);
        }
    }

    pub fn break_progress(&self) -> BTreeMap<String, i64> {
        self.lock().clock.progress().clone()
    }

    pub fn reset_break_progress(&self, id: &str) {
        let mut runtime = self.lock();
        runtime.clock.reset(id);
        self.ring(runtime);
    }

    pub fn report_pomodoro(&self, round: Option<PomodoroRound>) {
        let started = round.is_some();
        let mut runtime = self.lock();
        self.ensure_pomodoro_loaded(&mut runtime);
        if !runtime.pomodoro.report(round) {
            return;
        }
        self.save(&runtime.pomodoro);
        self.ring(runtime);
        if started {
            self.env.reminders.replace_source(POMODORO_SOURCE, Vec::new());
        }
    }

    pub fn finished_pomodoros(&self) -> Vec<PomodoroRound> {
        let mut runtime = self.lock();
        self.ensure_pomodoro_loaded(&mut runtime);
        runtime.pomodoro.finished().to_vec()
    }

    pub fn forget_finished_pomodoros(&self, ends_at: &[i64]) {
        let mut runtime = self.lock();
        self.ensure_pomodoro_loaded(&mut runtime);
        if runtime.pomodoro.recorded(ends_at) {
            self.save(&runtime.pomodoro);
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReportParams {
    #[serde(default)]
    round: Option<PomodoroRound>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ForgetParams {
    ends_at: Vec<i64>,
}

pub fn register(table: &mut CommandTable, service: Arc<TimerService>) -> Result<(), String> {
    let svc = Arc::clone(&service);
    table.register_typed("get_break_progress", move |_: EmptyParams, _| Ok::<Value, CommandError>(json!(svc.break_progress())))?;
    let svc = Arc::clone(&service);
    table.register_typed("reset_break_progress", move |params: ResetParams, _| {
        svc.reset_break_progress(&params.id);
        Ok::<(), CommandError>(())
    })?;
    let svc = Arc::clone(&service);
    table.register_typed("report_pomodoro", move |params: ReportParams, _| {
        svc.report_pomodoro(params.round);
        Ok::<(), CommandError>(())
    })?;
    let svc = Arc::clone(&service);
    table.register_typed("get_finished_pomodoros", move |_: EmptyParams, _| Ok::<Value, CommandError>(json!(svc.finished_pomodoros())))?;
    let svc = service;
    table.register_typed("forget_finished_pomodoros", move |params: ForgetParams, _| {
        svc.forget_finished_pomodoros(&params.ends_at);
        Ok::<(), CommandError>(())
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::{register, TimerHost, TimerService};
    use crate::{
        commands::CommandTable,
        events::RecordedEvents,
        reminders::RecordedReminders,
        runtime::KernelEnv,
        settings::MemorySettings,
        timer::breaks::Presence,
    };

    struct Host(std::path::PathBuf);

    impl TimerHost for Host {
        fn presence(&self) -> Presence {
            Presence::default()
        }

        fn play_complete(&self) {}

        fn home(&self) -> Option<std::path::PathBuf> {
            Some(self.0.clone())
        }
    }

    #[test]
    fn the_timer_commands_keep_a_round_until_the_page_has_recorded_it() {
        let home = std::env::temp_dir().join(format!("fuyu-timer-service-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let env = KernelEnv::headless(Arc::new(RecordedEvents::default()), Arc::new(MemorySettings::new()), Arc::new(RecordedReminders::default()));
        let service = TimerService::new(env, Arc::new(Host(home.clone())));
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
        let wait_until = |predicate: &dyn Fn() -> bool| -> bool {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while std::time::Instant::now() < deadline {
                if predicate() {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            predicate()
        };

        let home = std::env::temp_dir().join(format!("fuyu-timer-worker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let env = KernelEnv::headless(Arc::new(RecordedEvents::default()), Arc::new(MemorySettings::new()), Arc::new(RecordedReminders::default()));
        let service = TimerService::new(env, Arc::new(Host(home.clone())));
        assert!(!service.worker_running());

        service.switch_breaks(true);
        assert!(wait_until(&|| service.worker_running()));

        service.switch_breaks(false);
        assert!(wait_until(&|| !service.worker_running()));

        service.switch_breaks(true);
        assert!(wait_until(&|| service.worker_running()));

        service.switch_breaks(false);
        assert!(wait_until(&|| !service.worker_running()));
        let _ = std::fs::remove_dir_all(&home);
    }
}
