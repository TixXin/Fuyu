//! `pomodoro/v1`: current focus or break phase and today's completed rounds, meant for the
//! pomodoro or timer plugin to provide. No plugin provides it yet, so outside tests every call fails
//! with `not-ready`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "pomodoro/v1";

/// Which stage a pomodoro round is in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Phase {
    /// A focus work session.
    #[default]
    Focus,
    /// A short break between focus rounds.
    Short,
    /// A long break after a cycle of focus rounds.
    Long,
    /// A phase from a newer version.
    #[serde(other)]
    Unknown,
}

/// Which break is owed next after a completed focus round.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum BreakKind {
    /// A short break.
    #[default]
    Short,
    /// A long break.
    Long,
    /// A break kind from a newer version.
    #[serde(other)]
    Unknown,
}

/// Why a focus session was automatically paused while the user was away.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum AwayReason {
    /// The screen was locked.
    #[default]
    Lock,
    /// The computer went to sleep.
    Sleep,
    /// A reason from a newer version.
    #[serde(other)]
    Unknown,
}

/// Whether the pomodoro timer is idle, counting, paused or ringing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum RunState {
    /// No round is in progress.
    #[default]
    Idle,
    /// Counting down.
    Running,
    /// Paused by the user or while away.
    Paused,
    /// Reached zero and waiting to be acknowledged.
    Ringing,
    /// A state from a newer version.
    #[serde(other)]
    Unknown,
}

/// Current pomodoro phase, countdown state, linked todo and daily progress.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Status {
    /// `true` when [`Status::state`] is not [`RunState::Idle`].
    pub active: bool,
    /// Current run state.
    pub state: RunState,
    /// Current phase while [`Status::active`] is `true`.
    pub phase: Option<Phase>,
    /// Milliseconds left at [`Status::at_ms`] while [`Status::active`] is `true`.
    pub remaining_ms: Option<u64>,
    /// Planned duration of the active round in milliseconds.
    pub planned_ms: Option<u64>,
    /// When a running round will finish, milliseconds since the Unix epoch; `None` unless running.
    pub ends_at: Option<i64>,
    /// Linked todo id from `todos/v1`, if any.
    pub active_todo_id: Option<String>,
    /// Title of the linked todo; empty when none is linked.
    pub active_label: String,
    /// Break owed after a finished focus round when breaks do not start automatically.
    pub break_due: Option<BreakKind>,
    /// Set while a focus round is paused because of screen lock or sleep.
    pub away_paused: Option<AwayReason>,
    /// Focus rounds completed today.
    pub rounds: u32,
    /// Daily target in focus rounds; `0` means no goal is set.
    pub daily_goal: u32,
    /// When this snapshot was taken, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Status {
    /// An idle pomodoro status snapshot.
    pub fn new() -> Self {
        Self::default()
    }

    /// Remaining milliseconds at `now_ms`, projecting from [`Status::ends_at`] while running.
    pub fn remaining_at(&self, now_ms: i64) -> Option<u64> {
        if self.state == RunState::Running
            && let Some(ends_at) = self.ends_at
        {
            return Some(ends_at.saturating_sub(now_ms).max(0) as u64);
        }
        self.remaining_ms
    }
}

fuyu_api::setters!(Status {
    with_active => active: bool,
    with_state => state: RunState,
    with_phase => phase: Option<Phase>,
    with_remaining_ms => remaining_ms: Option<u64>,
    with_planned_ms => planned_ms: Option<u64>,
    with_ends_at => ends_at: Option<i64>,
    with_active_todo_id => active_todo_id: Option<String>,
    with_active_label => active_label: String,
    with_break_due => break_due: Option<BreakKind>,
    with_away_paused => away_paused: Option<AwayReason>,
    with_rounds => rounds: u32,
    with_daily_goal => daily_goal: u32,
    with_at_ms => at_ms: i64,
});

/// Today's completed focus rounds, goal and configured durations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Today {
    /// Today's local date as `YYYY-MM-DD`.
    pub date: String,
    /// Focus rounds completed today.
    pub rounds: u32,
    /// Daily target in focus rounds; `0` means no goal is set.
    pub daily_goal: u32,
    /// Configured focus duration in minutes.
    pub focus_minutes: u32,
    /// Configured short break duration in minutes.
    pub short_break_minutes: u32,
    /// Configured long break duration in minutes.
    pub long_break_minutes: u32,
    /// Focus rounds before a long break is scheduled.
    pub rounds_before_long: u32,
    /// When this snapshot was taken, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Today {
    /// Default daily pomodoro summary.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Today {
    with_date => date: String,
    with_rounds => rounds: u32,
    with_daily_goal => daily_goal: u32,
    with_focus_minutes => focus_minutes: u32,
    with_short_break_minutes => short_break_minutes: u32,
    with_long_break_minutes => long_break_minutes: u32,
    with_rounds_before_long => rounds_before_long: u32,
    with_at_ms => at_ms: i64,
});

service! {
    /// Read-only status and daily summary of the user's pomodoro timer.
    pub trait Pomodoro as PomodoroV1 = "pomodoro/v1" {
        /// Current phase, timer state, linked todo and today's round count.
        async fn status(()) -> Status;
        /// Today's completed rounds, daily goal and configured durations.
        async fn today(()) -> Today;
        /// Fired when the phase, run state, linked todo or daily rounds change (not every second).
        event changed -> Status;
    }
}

#[derive(Default)]
struct Held {
    status: Status,
    today: Today,
}

/// In-memory [`Pomodoro`] implementation for plugin tests.
#[derive(Default)]
pub struct FakePomodoro(Mutex<Held>);

impl FakePomodoro {
    /// Set what [`Pomodoro::status`] answers from now on.
    pub fn set_status(&self, status: Status) {
        self.lock().status = status;
    }

    /// Set what [`Pomodoro::today`] answers from now on.
    pub fn set_today(&self, today: Today) {
        self.lock().today = today;
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Pomodoro for FakePomodoro {
    fn status(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Status, Failure>> {
        let status = self.lock().status.clone();
        Box::pin(std::future::ready(Ok(status)))
    }

    fn today(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Today, Failure>> {
        let today = self.lock().today.clone();
        Box::pin(std::future::ready(Ok(today)))
    }
}
