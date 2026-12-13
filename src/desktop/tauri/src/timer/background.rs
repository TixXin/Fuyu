use std::{
    collections::BTreeMap,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde_json::json;

use super::{
    breaks::{self, BreakClock, BreakSettings, Presence},
    pomodoro::{self, Finished, Pomodoro, PomodoroRound},
    texts::{self, POMODORO_SOURCE},
};
use crate::{
    kernel::{
        self,
        events::Target,
        outlet,
        reminders::{Reminder, ReminderAction},
    },
    plugin_kernel::notice_services,
};

const TICK_MS: i64 = 15_000;
const LONGEST_WAIT_MS: i64 = 60_000;
const POMODORO_FINISHED_EVENT: &str = "pomodoro-finished";

struct Runtime {
    breaks_on: bool,
    clock: BreakClock,
    last_tick: Option<i64>,
    shown: Vec<Reminder>,
    pomodoro: Pomodoro,
    rung: bool,
}

static RUNTIME: Mutex<Runtime> = Mutex::new(Runtime {
    breaks_on: false,
    clock: BreakClock::new(),
    last_tick: None,
    shown: Vec::new(),
    pomodoro: Pomodoro::new(),
    rung: false,
});
static BELL: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, Runtime> {
    RUNTIME.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ring(mut runtime: MutexGuard<'static, Runtime>) {
    runtime.rung = true;
    drop(runtime);
    BELL.notify_one();
}

fn break_settings() -> BreakSettings {
    BreakSettings::parse(kernel::settings().text(breaks::SETTINGS_KEY))
}

fn presence() -> Presence {
    Presence { idle_seconds: crate::platform::session::idle_seconds(), locked: crate::platform::session::is_locked() }
}

fn save(pomodoro: &Pomodoro) {
    let saved = crate::home_dir::current().map_or(Ok(()), |home| pomodoro::save(home, pomodoro));
    if let Err(error) = saved {
        eprintln!("could not save the pomodoro: {error}");
    }
}

impl Runtime {
    fn breaks(&mut self, settings: &BreakSettings, presence: Presence, now: i64) -> Vec<Reminder> {
        if !self.breaks_on {
            self.clock.clear();
            self.last_tick = None;
            return Vec::new();
        }
        let step = self.last_tick.map_or(0, |last| now - last);
        self.last_tick = settings.running().then_some(now);
        let locale = kernel::locale();
        self.clock.advance(settings, step, presence).into_iter().map(|item| breaks::reminder_of(item, locale)).collect()
    }

    fn next_wait(&self, now: i64) -> Option<Duration> {
        let tick = self.last_tick.map(|_| TICK_MS);
        let pomodoro = self.pomodoro.ends_at().map(|at| (at - now).clamp(0, LONGEST_WAIT_MS));
        tick.into_iter().chain(pomodoro).min().map(|wait| Duration::from_millis(wait.unsigned_abs()))
    }
}

fn announce(finished: &Finished) {
    kernel::send(Target::Everywhere, POMODORO_FINISHED_EVENT, json!({ "endsAt": finished.round.ends_at, "minutes": finished.round.minutes, "announce": finished.announce }));
    if !finished.announce {
        return;
    }
    outlet::replace_source(POMODORO_SOURCE, vec![texts::pomodoro_done(&finished.round, kernel::locale())]);
    notice_services::play_complete();
}

fn run() {
    loop {
        lock().rung = false;
        let settings = break_settings();
        let now = chrono::Utc::now().timestamp_millis();
        let mut runtime = lock();
        let presence = if runtime.breaks_on && settings.running() { presence() } else { Presence::default() };
        let due = runtime.breaks(&settings, presence, now);
        let changed = (due != runtime.shown).then(|| due.clone());
        runtime.shown = due;
        let finished = runtime.pomodoro.settle(now);
        if finished.is_some() {
            save(&runtime.pomodoro);
        }
        let wait = runtime.next_wait(now);
        drop(runtime);
        if let Some(reminders) = changed {
            outlet::replace_source(breaks::SOURCE, reminders);
        }
        if let Some(finished) = &finished {
            announce(finished);
        }
        let runtime = lock();
        match wait {
            Some(wait) => drop(BELL.wait_timeout_while(runtime, wait, |runtime| !runtime.rung).unwrap_or_else(PoisonError::into_inner)),
            None => drop(BELL.wait_while(runtime, |runtime| !runtime.rung).unwrap_or_else(PoisonError::into_inner)),
        }
    }
}

pub(super) fn start() {
    if let Some(home) = crate::home_dir::current() {
        lock().pomodoro = pomodoro::load(home);
    }
    if let Err(error) = std::thread::Builder::new().name("fuyu-timer".into()).spawn(run) {
        eprintln!("break reminders and the pomodoro will not run: {error}");
    }
}

pub(super) fn switch_breaks(on: bool) {
    let mut runtime = lock();
    runtime.breaks_on = on;
    ring(runtime);
}

pub(super) fn breaks_on() -> bool {
    lock().breaks_on
}

pub(super) fn refresh() {
    ring(lock());
}

pub(super) fn break_acted(id: &str, action: ReminderAction) {
    let settings = break_settings();
    let mut runtime = lock();
    if runtime.clock.acted(&settings, id, action) {
        ring(runtime);
    }
}

#[tauri::command]
pub async fn get_break_progress() -> BTreeMap<String, i64> {
    lock().clock.progress().clone()
}

#[tauri::command]
pub async fn reset_break_progress(id: String) {
    let mut runtime = lock();
    runtime.clock.reset(&id);
    ring(runtime);
}

#[tauri::command]
pub async fn report_pomodoro(round: Option<PomodoroRound>) {
    let started = round.is_some();
    let mut runtime = lock();
    if !runtime.pomodoro.report(round) {
        return;
    }
    save(&runtime.pomodoro);
    ring(runtime);
    if started {
        outlet::replace_source(POMODORO_SOURCE, Vec::new());
    }
}

#[tauri::command]
pub async fn get_finished_pomodoros() -> Vec<PomodoroRound> {
    lock().pomodoro.finished().to_vec()
}

#[tauri::command]
pub async fn forget_finished_pomodoros(ends_at: Vec<i64>) {
    let mut runtime = lock();
    if runtime.pomodoro.recorded(&ends_at) {
        save(&runtime.pomodoro);
    }
}
