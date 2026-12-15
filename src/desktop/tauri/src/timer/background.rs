use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use fuyu_kernel::{
    commands::{CommandError, CommandTable},
    reminders::ReminderAction,
    runtime::DefaultHooks,
    timer::{
        breaks::Presence,
        pomodoro::PomodoroRound,
        service::{register, TimerHost, TimerService},
    },
};
use serde_json::{json, Value};

use crate::plugin_kernel::notice_services;

struct ShellTimerHost;

impl TimerHost for ShellTimerHost {
    fn presence(&self) -> Presence {
        Presence { idle_seconds: crate::platform::session::idle_seconds(), locked: crate::platform::session::is_locked() }
    }

    fn play_complete(&self) {
        notice_services::play_complete();
    }

    fn home(&self) -> Option<PathBuf> {
        crate::home_dir::current().map(std::path::Path::to_path_buf)
    }
}

struct Timers {
    service: Arc<TimerService>,
    table: CommandTable,
}

static TIMERS: OnceLock<Timers> = OnceLock::new();

fn timers() -> &'static Timers {
    TIMERS.get_or_init(|| {
        let service = TimerService::new(crate::todos::shell_env(Arc::new(DefaultHooks)), Arc::new(ShellTimerHost));
        let mut table = CommandTable::new();
        if let Err(error) = register(&mut table, Arc::clone(&service)) {
            eprintln!("the timer commands are unavailable: {error}");
        }
        Timers { service, table }
    })
}

fn forward(name: &str, params: Value) -> Result<Value, CommandError> {
    timers().table.call(name, params)
}

pub(super) fn start() {
    timers().service.start();
}

pub(super) fn switch_breaks(on: bool) {
    timers().service.switch_breaks(on);
}

pub(super) fn breaks_on() -> bool {
    timers().service.breaks_on()
}

pub(super) fn refresh() {
    timers().service.refresh();
}

pub(super) fn break_acted(id: &str, action: ReminderAction) {
    timers().service.break_acted(id, action);
}

#[tauri::command]
pub async fn get_break_progress() -> Value {
    forward("get_break_progress", json!({})).unwrap_or_else(|_| json!({}))
}

#[tauri::command]
pub async fn reset_break_progress(id: String) {
    let _ = forward("reset_break_progress", json!({ "id": id }));
}

#[tauri::command]
pub async fn report_pomodoro(round: Option<PomodoroRound>) {
    let _ = forward("report_pomodoro", json!({ "round": round }));
}

#[tauri::command]
pub async fn get_finished_pomodoros() -> Value {
    forward("get_finished_pomodoros", json!({})).unwrap_or_else(|_| json!([]))
}

#[tauri::command]
pub async fn forget_finished_pomodoros(ends_at: Vec<i64>) {
    let _ = forward("forget_finished_pomodoros", json!({ "endsAt": ends_at }));
}
