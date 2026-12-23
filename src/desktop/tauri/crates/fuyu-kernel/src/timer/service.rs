use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use fuyu_platform::elapsed::{Clock, Moment, SystemClock};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    breaks::{self, BreakClock, BreakSettings, Presence},
    pomodoro::{self, Finished, Pomodoro, PomodoroRound},
    standby::{self, Now, RingingTimer, Rung, Standby, StandbyRecord, StandbyTimer},
    texts::{self, POMODORO_SOURCE, TIMER_PREFIX, TIMER_SOURCE},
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

    fn timers_file(&self) -> Option<PathBuf> {
        None
    }

    fn countdowns_on(&self) -> bool {
        true
    }

    fn sound_on(&self) -> bool {
        true
    }

    fn clock(&self) -> Moment {
        SystemClock.now()
    }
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
    standby: Standby,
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

    fn clear_breaks(&mut self) -> bool {
        self.clock.clear();
        self.last_tick = None;
        let had_shown = !self.shown.is_empty();
        self.shown.clear();
        had_shown
    }

    fn sync_desired(&mut self) -> bool {
        self.desired = self.breaks_on || self.pomodoro.ends_at().is_some() || self.standby.next().is_some();
        self.desired
    }

    fn next_wait(&self, now: i64, clock: Moment) -> Option<Duration> {
        let tick = self.last_tick.map(|_| TICK_MS);
        let pomodoro = self.pomodoro.ends_at().map(|at| (at - now).clamp(0, LONGEST_WAIT_MS));
        let standby = self.standby.next().map(|due| {
            let left = i64::try_from(due.saturating_sub(clock.real).as_millis()).unwrap_or(i64::MAX);
            left.saturating_add(1).min(LONGEST_WAIT_MS)
        });
        tick.into_iter().chain(pomodoro).chain(standby).min().map(|wait| Duration::from_millis(wait.unsigned_abs()))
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
                standby: Standby::default(),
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
            let countdowns_on = self.host.countdowns_on();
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
            let clock = self.now();
            if !countdowns_on && runtime.standby.next().is_some_and(|due| due <= clock.clock.real) {
                runtime.standby.forget();
            }
            let rung = runtime.standby.ring(clock);
            if let Some(rung) = &rung {
                self.show_rung(&runtime.standby, rung);
            }
            runtime.sync_desired();
            let wait = runtime.next_wait(now, clock.clock);
            let pushed_breaks = changed.as_ref().is_some_and(|reminders| !reminders.is_empty());
            drop(runtime);
            if let Some(reminders) = changed {
                self.env.reminders.replace_source(breaks::SOURCE, reminders);
            }
            if let Some(finished) = &finished {
                self.announce(finished);
            }
            if rung.is_some_and(|rung| rung.aloud) && self.host.sound_on() {
                self.host.play_complete();
            }
            let mut runtime = self.lock();
            if !runtime.desired {
                let need_clear = runtime.clear_breaks() || pushed_breaks;
                if need_clear {
                    drop(runtime);
                    self.env.reminders.replace_source(breaks::SOURCE, Vec::new());
                    runtime = self.lock();
                    if runtime.desired {
                        continue;
                    }
                }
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
        self.ensure_pomodoro_loaded(&mut runtime);
        if !runtime.sync_desired() {
            return;
        }
        runtime.rung = true;
        self.spawn_locked(runtime);
    }

    fn now(&self) -> Now {
        Now { clock: self.host.clock(), wall: chrono::Utc::now().timestamp_millis() }
    }

    fn show_rung(&self, standby: &Standby, rung: &Rung) {
        let locale = self.env.settings.locale();
        self.save_standby(standby);
        self.env.reminders.draw_here(standby.drawn_here());
        self.env.reminders.replace_source(TIMER_SOURCE, rung.timers.iter().map(|timer| texts::time_up(&timer.id, timer.duration_ms, locale)).collect());
    }

    fn save_standby(&self, standby: &Standby) {
        let Some(path) = self.host.home().map(|home| home.join(standby::FILE_NAME)) else { return };
        if let Err(error) = standby.write_records(&path) {
            eprintln!("could not save {}: {error}", path.display());
        }
    }

    fn wake_for_standby(self: &Arc<Self>, mut runtime: MutexGuard<'_, Runtime>) {
        if runtime.sync_desired() {
            runtime.rung = true;
            self.spawn_locked(runtime);
        }
    }

    pub fn watch_countdowns(self: &Arc<Self>) {
        let now = self.now();
        let mut runtime = self.lock();
        if let Some(home) = self.host.home() {
            runtime.standby.read_records(&home.join(standby::FILE_NAME));
        }
        if let Some(saved) = self.host.timers_file().and_then(|path| std::fs::read_to_string(path).ok()) {
            runtime.standby.load(&saved, now);
        }
        runtime.standby.plugin_away(now);
        self.wake_for_standby(runtime);
    }

    pub fn plugin_host_down(self: &Arc<Self>) {
        let now = self.now();
        let mut runtime = self.lock();
        runtime.standby.plugin_away(now);
        self.wake_for_standby(runtime);
    }

    pub fn plugin_host_ready(self: &Arc<Self>) {
        let now = self.now();
        let mut runtime = self.lock();
        runtime.standby.host_ready(now);
        self.wake_for_standby(runtime);
    }

    pub fn countdown_plugin_checked_in(&self, timers: Vec<StandbyTimer>, merged: &[String]) -> Vec<StandbyRecord> {
        let now = self.now();
        let mut runtime = self.lock();
        let kept = runtime.standby.record_count();
        let records = runtime.standby.check_in(timers, merged, now);
        if runtime.standby.record_count() != kept {
            self.save_standby(&runtime.standby);
        }
        self.env.reminders.draw_here(runtime.standby.drawn_here());
        records
    }

    pub fn countdown_plugin_rings(&self, timers: Vec<RingingTimer>, fresh: bool) {
        let locale = self.env.settings.locale();
        let mut runtime = self.lock();
        let rung = runtime.standby.plugin_rings(timers, fresh);
        self.env.reminders.draw_here(runtime.standby.drawn_here());
        self.env.reminders.replace_source(TIMER_SOURCE, rung.timers.iter().map(|timer| texts::time_up(&timer.id, timer.duration_ms, locale)).collect());
        drop(runtime);
        if rung.aloud && self.host.sound_on() {
            self.host.play_complete();
        }
    }

    pub fn countdown_acted(self: &Arc<Self>, reminder_id: &str, action: ReminderAction) -> bool {
        let Some(id) = reminder_id.strip_prefix(TIMER_PREFIX) else { return false };
        let now = self.now();
        let mut runtime = self.lock();
        if !runtime.standby.acted(id, action, now) {
            return false;
        }
        self.save_standby(&runtime.standby);
        self.env.reminders.draw_here(runtime.standby.drawn_here());
        self.wake_for_standby(runtime);
        true
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn standby_rings_in(&self) -> Option<Duration> {
        let clock = self.host.clock();
        Some(self.lock().standby.next()?.saturating_sub(clock.real))
    }

    pub fn worker_running(&self) -> bool {
        self.lock().running
    }

    pub fn switch_breaks(self: &Arc<Self>, on: bool) {
        let mut runtime = self.lock();
        runtime.breaks_on = on;
        if !on {
            runtime.clock.clear();
            runtime.last_tick = None;
        }
        let desired = runtime.sync_desired();
        runtime.rung = true;
        if desired {
            self.spawn_locked(runtime);
            return;
        }
        let clear_now = if !runtime.running { runtime.clear_breaks() } else { false };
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

    pub fn report_pomodoro(self: &Arc<Self>, round: Option<PomodoroRound>) {
        let started = round.is_some();
        let mut runtime = self.lock();
        self.ensure_pomodoro_loaded(&mut runtime);
        let changed = runtime.pomodoro.report(round);
        if changed {
            self.save(&runtime.pomodoro);
        }
        if runtime.sync_desired() {
            if changed || !runtime.running {
                runtime.rung = true;
                self.spawn_locked(runtime);
            } else {
                drop(runtime);
            }
        } else if changed || runtime.running {
            self.ring(runtime);
        } else {
            drop(runtime);
        }
        if changed && started {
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
#[path = "service_tests.rs"]
mod tests;
