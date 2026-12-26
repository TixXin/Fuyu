use std::{
    future::Future,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;
use tokio::sync::watch;

use super::{
    background::PLUGIN_ID,
    cached, cli, is_credential_error,
    source::{self, FetchError, Limits},
    turn::{finished, Turn, Undo},
    ClaudeUsage, UsageError, UsageErrorKind,
};

const GAP: Duration = Duration::from_secs(15 * 60);
const MANUAL_GAP: Duration = Duration::from_secs(60);
const MAX_GAP: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Login {
    pub credentials_changed_at: Option<SystemTime>,
    pub account: Option<String>,
}

impl Login {
    fn read() -> Self {
        Self {
            credentials_changed_at: source::credentials_changed_at(),
            account: super::home_dir().and_then(|home| cached::signed_in_account(&home)),
        }
    }
}

#[derive(Default)]
pub(super) struct Fallback {
    pub usage: Option<ClaudeUsage>,
    pub next_try: Option<Instant>,
    pub last_try: Option<Instant>,
    pub failures: u32,
    pub turn: Turn,
    pub error: Option<UsageError>,
    pub login: Login,
}

fn shared() -> &'static Mutex<Fallback> {
    static STATE: OnceLock<Mutex<Fallback>> = OnceLock::new();
    STATE.get_or_init(Mutex::default)
}

pub(super) fn lock(shared: &Mutex<Fallback>) -> MutexGuard<'_, Fallback> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn wait_after(failures: u32, retry_after: Option<Duration>) -> Duration {
    let backoff = GAP.saturating_mul(1 << failures.min(3)).min(MAX_GAP);
    retry_after.map_or(backoff, |after| after.max(GAP).min(MAX_GAP))
}

pub(super) fn allowed(config: &serde_json::Map<String, Value>) -> bool {
    config.get("askWhenStale").and_then(Value::as_bool).unwrap_or(true)
}

fn login_changed(state: &Fallback, login: &Login) -> bool {
    is_credential_error(state.error.as_ref()) && state.login != *login
}

fn left(until: Option<Instant>, now: Instant) -> Duration {
    until.map(|until| until.saturating_duration_since(now)).unwrap_or_default()
}

pub(super) fn auto_wait(state: &Fallback, now: Instant, login: &Login) -> Duration {
    if login_changed(state, login) {
        return Duration::ZERO;
    }
    left(state.next_try, now)
}

pub(super) fn manual_wait(state: &Fallback, now: Instant, login: &Login) -> Duration {
    if login_changed(state, login) {
        return Duration::ZERO;
    }
    left(state.last_try.map(|last| last + MANUAL_GAP), now)
}

pub(super) fn begin(state: &mut Fallback, now: Instant, login: Login) -> watch::Sender<()> {
    if login_changed(state, &login) {
        state.failures = 0;
    }
    state.last_try = Some(now);
    state.login = login;
    state.turn.start()
}

fn settle(state: &mut Fallback, now: Instant, now_ms: u64, result: Result<Limits, FetchError>) {
    match result {
        Ok(limits) => {
            state.failures = 0;
            state.error = None;
            state.next_try = Some(now + GAP);
            state.usage = Some(ClaudeUsage {
                five_hour: limits.five_hour,
                seven_day: limits.seven_day,
                updated_at: Some(now_ms),
                error: None,
                reset_credits: limits.reset_credits,
            });
        }
        Err(error) => {
            state.next_try = Some(now + wait_after(state.failures, error.retry_after));
            state.failures = state.failures.saturating_add(1);
            state.error = Some(UsageError { kind: error.kind, message: error.message });
        }
    }
}

type Wait = fn(&Fallback, Instant, &Login) -> Duration;

pub(super) async fn query<F>(shared: &Mutex<Fallback>, login: Login, wait: Wait, ask: impl FnOnce(u64) -> F) -> Duration
where
    F: Future<Output = Result<Limits, FetchError>>,
{
    let now = Instant::now();
    let turn = {
        let mut state = lock(shared);
        match state.turn.running() {
            Some(running) => Err(running),
            None => {
                let left = wait(&state, now, &login);
                if !left.is_zero() {
                    return left;
                }
                let before = (state.last_try, state.login.clone(), state.failures);
                Ok((begin(&mut state, now, login), before))
            }
        }
    };
    match turn {
        Ok((done, before)) => {
            let given_up = Undo::new(|| {
                let mut state = lock(shared);
                (state.last_try, state.login, state.failures) = before;
            });
            let now_ms = source::unix_ms(SystemTime::now());
            let result = ask(now_ms).await;
            settle(&mut lock(shared), now, now_ms, result);
            given_up.settled();
            drop(done);
        }
        Err(running) => finished(running).await,
    }
    Duration::ZERO
}

async fn query_claude(config: &serde_json::Map<String, Value>, wait: Wait) -> Duration {
    let configured = config
        .get("proxy")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|proxy| !proxy.is_empty())
        .map(str::to_string);
    query(shared(), Login::read(), wait, |now_ms| async move {
        ask(source::resolve_proxy(configured.as_deref()), now_ms).await
    })
    .await
}

pub async fn force_refresh() -> Duration {
    let config = crate::builtins::config(PLUGIN_ID);
    if !allowed(&config) {
        return Duration::ZERO;
    }
    query_claude(&config, manual_wait).await
}

pub(super) fn idle(state: &Fallback, now: Instant, login: &Login) -> bool {
    state.turn.running().is_none() && auto_wait(state, now, login).is_zero()
}

fn ask_in_background(config: serde_json::Map<String, Value>) {
    let login = Login::read();
    if !idle(&lock(shared()), Instant::now(), &login) {
        return;
    }
    let started = thread::Builder::new()
        .name("claude-usage-check".into())
        .spawn(move || super::block_on(query_claude(&config, auto_wait)));
    if let Err(error) = started {
        eprintln!("the Claude usage check could not start: {error}");
    }
}

pub fn usage(stale: bool) -> Option<ClaudeUsage> {
    if let Some(current) = super::current() {
        return Some(current);
    }
    let config = crate::builtins::config(PLUGIN_ID);
    if !allowed(&config) {
        return None;
    }
    if stale {
        ask_in_background(config);
    }
    let state = lock(shared());
    answer(state.usage.clone(), state.error.clone(), stale)
}

async fn ask(proxy: Option<String>, now_ms: u64) -> Result<Limits, FetchError> {
    let cli = match super::home_dir() {
        Some(home) => {
            let proxy = proxy.clone();
            tokio::task::spawn_blocking(move || cli::fetch(&home, proxy.as_deref())).await.ok().flatten()
        }
        None => None,
    };
    let cli_error = match cli {
        Some(Ok(limits)) => return Ok(limits),
        Some(Err(error)) => Some(error),
        None => None,
    };
    if cli_error.is_none() && !cfg!(target_os = "macos") && source::credentials_changed_at().is_none() {
        return Err(FetchError::new(UsageErrorKind::NoCredentials, "Claude Code is not installed or has no saved login."));
    }
    let api = source::fetch_api(proxy.as_deref(), source::Keychain::Skip, now_ms).await;
    pick(cli_error, api)
}

pub(super) fn pick(cli_error: Option<FetchError>, api: Result<Limits, FetchError>) -> Result<Limits, FetchError> {
    match (cli_error, api) {
        (_, Ok(limits)) => Ok(limits),
        (Some(cli_error), Err(api_error)) if api_error.kind.is_local() => Err(cli_error),
        (_, Err(api_error)) => Err(api_error),
    }
}

pub(super) fn answer(usage: Option<ClaudeUsage>, error: Option<UsageError>, stale: bool) -> Option<ClaudeUsage> {
    match error.filter(|_| stale) {
        Some(error) => Some(ClaudeUsage { error: Some(error), ..usage.unwrap_or_default() }),
        None => usage,
    }
}
