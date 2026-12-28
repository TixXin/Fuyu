mod reply;
mod saved;
#[cfg(test)]
mod tests;
mod trace;
mod wbipc;

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use fuyu_base::home_dir;
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::task::AbortHandle;

use self::{reply::Reading, trace::Trace};
use crate::{agent_status::workbuddy::china_app_running, builtins};

const SWITCH: &str = "workbuddyBalance";
const AGENTS_PLUGIN: &str = "agents";
const CACHE_MS: i64 = 5 * 60_000;
const SHORT_GAP_MS: i64 = 60_000;
const MAX_BACKOFF_MS: i64 = 60 * 60_000;
const MAX_READING_AGE_MS: i64 = 24 * 60 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fail {
    NotRunning,
    NotConnected,
    SignedOut,
    AccessDenied,
    RateLimited,
    Unrecognized,
    Untrusted,
    Unreported,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BalanceState {
    Ready,
    Saved,
    NotRunning,
    NotConnected,
    SignedOut,
    AccessDenied,
    RateLimited,
    Unrecognized,
    Untrusted,
    Unreported,
    Failed,
}

impl BalanceState {
    const fn name(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Saved => "saved",
            Self::NotRunning => "not-running",
            Self::NotConnected => "not-connected",
            Self::SignedOut => "signed-out",
            Self::AccessDenied => "access-denied",
            Self::RateLimited => "rate-limited",
            Self::Unrecognized => "unrecognized",
            Self::Untrusted => "untrusted",
            Self::Unreported => "unreported",
            Self::Failed => "failed",
        }
    }
}

impl From<Fail> for BalanceState {
    fn from(fail: Fail) -> Self {
        match fail {
            Fail::NotRunning => Self::NotRunning,
            Fail::NotConnected => Self::NotConnected,
            Fail::SignedOut => Self::SignedOut,
            Fail::AccessDenied => Self::AccessDenied,
            Fail::RateLimited => Self::RateLimited,
            Fail::Unrecognized => Self::Unrecognized,
            Fail::Untrusted => Self::Untrusted,
            Fail::Unreported => Self::Unreported,
            Fail::Failed => Self::Failed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceParts {
    pub base: f64,
    pub gift: f64,
    pub purchased: f64,
    pub reward: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyBalance {
    pub state: BalanceState,
    pub remaining: Option<f64>,
    pub total: Option<f64>,
    pub used: Option<f64>,
    pub unlimited: bool,
    pub parts: Option<BalanceParts>,
    pub plan: Option<String>,
    pub updated_at: Option<i64>,
}

struct Memory {
    epoch: u64,
    state: Option<BalanceState>,
    noted: Option<(BalanceState, Trace)>,
    recalled: bool,
    asked_at: i64,
    failures: u32,
    reading: Option<(i64, Reading)>,
    running: Option<AbortHandle>,
}

impl Memory {
    const fn new() -> Self {
        Self { epoch: 0, state: None, noted: None, recalled: false, asked_at: 0, failures: 0, reading: None, running: None }
    }

    fn gap(&self, manual: bool) -> i64 {
        let gap = match self.state {
            None => return 0,
            Some(BalanceState::Ready) => CACHE_MS,
            Some(BalanceState::NotRunning | BalanceState::NotConnected | BalanceState::AccessDenied | BalanceState::SignedOut) => SHORT_GAP_MS,
            Some(_) => CACHE_MS.saturating_mul(1 << self.failures.saturating_sub(1).min(4)).min(MAX_BACKOFF_MS),
        };
        if manual && self.state != Some(BalanceState::RateLimited) {
            gap.min(SHORT_GAP_MS)
        } else {
            gap
        }
    }

    fn rests(&self, now: i64, manual: bool) -> bool {
        (0..self.gap(manual)).contains(&now.saturating_sub(self.asked_at))
    }

    fn settle(&mut self, outcome: Result<Reading, Fail>, now: i64) {
        self.asked_at = now;
        match outcome {
            Ok(reading) => {
                self.state = Some(BalanceState::Ready);
                self.failures = 0;
                self.reading = Some((now, reading));
            }
            Err(fail) => {
                self.state = Some(fail.into());
                self.failures = if matches!(fail, Fail::NotRunning | Fail::NotConnected | Fail::AccessDenied | Fail::SignedOut) { 0 } else { self.failures.saturating_add(1) };
                if matches!(fail, Fail::SignedOut | Fail::Untrusted) {
                    self.reading = None;
                }
            }
        }
    }

    fn recall(&mut self, home: Option<&Path>, now: i64) {
        let Some(home) = home else { return };
        if !self.recalled {
            self.recalled = true;
            if self.reading.is_none() {
                self.reading = saved::load(home, now);
            }
        }
        if self.reading.as_ref().is_some_and(|(at, _)| now.saturating_sub(*at) > MAX_READING_AGE_MS) {
            self.reading = None;
            saved::discard(home);
        }
    }

    fn keep(&self, home: Option<&Path>) {
        let Some(home) = home else { return };
        match (self.state, &self.reading) {
            (Some(BalanceState::Ready), Some((at, reading))) => saved::save(home, *at, reading),
            (_, None) => saved::discard(home),
            _ => {}
        }
    }

    fn changed(&mut self, trace: &Trace) -> Option<BalanceState> {
        let state = self.state?;
        let now = (state, if state == BalanceState::Ready { Trace::default() } else { trace.clone() });
        if self.noted.as_ref() == Some(&now) {
            return None;
        }
        self.noted = Some(now);
        Some(state)
    }

    fn shown(&self, now: i64) -> Option<WorkbuddyBalance> {
        let kept = self.reading.as_ref().filter(|(at, _)| now.saturating_sub(*at) <= MAX_READING_AGE_MS);
        let state = self.state.or_else(|| kept.map(|_| BalanceState::Saved))?;
        let reading = kept.map(|(_, reading)| reading.clone()).unwrap_or_default();
        Some(WorkbuddyBalance {
            state,
            remaining: reading.remaining,
            total: reading.total,
            used: reading.used,
            unlimited: reading.unlimited,
            parts: reading.parts.map(|parts| BalanceParts { base: parts.base, gift: parts.gift, purchased: parts.purchased, reward: parts.reward }),
            plan: reading.plan,
            updated_at: kept.map(|(at, _)| *at),
        })
    }

    fn forget(&mut self) {
        if let Some(running) = self.running.take() {
            running.abort();
        }
        *self = Self { epoch: self.epoch.wrapping_add(1), ..Self::new() };
    }
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory::new());
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct AbortOnDrop(AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn memory() -> MutexGuard<'static, Memory> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn allowed_by(config: &Map<String, Value>) -> bool {
    config.get(SWITCH).is_none_or(|value| value == true)
}

pub(super) fn switched_on() -> bool {
    builtins::is_feature_enabled(AGENTS_PLUGIN) && builtins::settled_config(super::PLUGIN_ID).is_some_and(|config| allowed_by(&config))
}

fn surely_off() -> bool {
    builtins::settled_config(super::PLUGIN_ID).is_some() && !switched_on()
}

fn forget(home: Option<&Path>, for_good: bool) {
    let mut memory = memory();
    memory.forget();
    if let Some(home) = home.filter(|_| for_good) {
        saved::discard(home);
    }
}

pub(super) fn configure(config: &Map<String, Value>) {
    configure_in(config, home_dir::current());
}

fn configure_in(config: &Map<String, Value>, home: Option<&Path>) {
    if !allowed_by(config) {
        forget(home, true);
    }
}

pub(super) fn cached() -> Option<WorkbuddyBalance> {
    cached_with(switched_on, home_dir::current())
}

fn cached_with(on: impl Fn() -> bool, home: Option<&Path>) -> Option<WorkbuddyBalance> {
    if !on() {
        forget(home, surely_off());
        return None;
    }
    let now = super::workbuddy::now_ms();
    let mut memory = memory();
    memory.recall(home, now);
    memory.shown(now)
}

pub(super) async fn ask(root: &Path, manual: bool) -> Option<WorkbuddyBalance> {
    ask_with(root, manual, wbipc::SESSION_TIMEOUT, switched_on, china_app_running, home_dir::current()).await
}

async fn look(root: &Path, limit: Duration, app_running: fn() -> bool) -> (Result<Reading, Fail>, Trace) {
    let mut trace = Trace::default();
    let outcome = match wbipc::read(root, limit, &mut trace).await {
        Err(Fail::NotRunning) if tokio::task::spawn_blocking(app_running).await.unwrap_or(false) => Err(Fail::NotConnected),
        outcome => outcome,
    };
    (outcome, trace)
}

async fn ask_with(root: &Path, manual: bool, limit: Duration, on: impl Fn() -> bool, app_running: fn() -> bool, home: Option<&Path>) -> Option<WorkbuddyBalance> {
    let _turn = TURN.lock().await;
    let now = super::workbuddy::now_ms();
    let epoch = memory().epoch;
    if !on() {
        forget(home, surely_off());
        return None;
    }
    {
        let mut memory = memory();
        memory.recall(home, now);
        if memory.rests(now, manual) {
            return memory.shown(now);
        }
    }
    let root = root.to_path_buf();
    let query = tokio::spawn(async move { look(&root, limit, app_running).await });
    let _stop = AbortOnDrop(query.abort_handle());
    {
        let mut memory = memory();
        if memory.epoch != epoch {
            return None;
        }
        memory.running = Some(query.abort_handle());
    }
    let (outcome, trace) = query.await.ok()?;
    if !on() {
        forget(home, surely_off());
        return None;
    }
    let mut memory = memory();
    if memory.epoch != epoch {
        return None;
    }
    memory.running = None;
    let now = super::workbuddy::now_ms();
    memory.settle(outcome, now);
    memory.keep(home);
    let news = memory.changed(&trace);
    let shown = memory.shown(now);
    drop(memory);
    if let Some(state) = news {
        trace::record(home, state, &trace);
    }
    shown
}
