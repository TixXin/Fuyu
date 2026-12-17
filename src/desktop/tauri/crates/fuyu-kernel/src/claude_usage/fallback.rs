use std::{
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime},
};

use serde_json::Value;

use super::{
    background::PLUGIN_ID,
    cli,
    source::{self, FetchError, Limits},
    ClaudeUsage, UsageError,
};

const GAP: Duration = Duration::from_secs(15 * 60);
const MANUAL_GAP: Duration = Duration::from_secs(60);
const MAX_GAP: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Default)]
struct Fallback {
    usage: Option<ClaudeUsage>,
    next_try: Option<Instant>,
    last_try: Option<Instant>,
    failures: u32,
    in_flight: bool,
    error: Option<UsageError>,
}

fn state() -> MutexGuard<'static, Fallback> {
    static STATE: OnceLock<Mutex<Fallback>> = OnceLock::new();
    STATE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn wait_after(failures: u32, retry_after: Option<Duration>) -> Duration {
    let backoff = GAP.saturating_mul(1 << failures.min(3)).min(MAX_GAP);
    retry_after.map_or(backoff, |after| after.max(GAP).min(MAX_GAP))
}

pub(super) fn allowed(config: &serde_json::Map<String, Value>) -> bool {
    config.get("askWhenStale").and_then(Value::as_bool).unwrap_or(true)
}

fn may_try(state: &Fallback, now: Instant) -> bool {
    !state.in_flight && state.next_try.is_none_or(|next| next <= now)
}

fn may_try_manual(state: &Fallback, now: Instant) -> bool {
    !state.in_flight
        && state
            .last_try
            .is_none_or(|last| now.saturating_duration_since(last) >= MANUAL_GAP)
}

pub async fn force_refresh() {
    let config = crate::builtins::config(PLUGIN_ID);
    if !allowed(&config) {
        return;
    }
    let now = Instant::now();
    let go = {
        let mut state = state();
        let go = may_try_manual(&state, now);
        if go {
            state.in_flight = true;
            state.last_try = Some(now);
        }
        go
    };
    if !go {
        return;
    }
    let configured = config
        .get("proxy")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|proxy| !proxy.is_empty())
        .map(str::to_string);
    let proxy = source::resolve_proxy(configured.as_deref());
    let now_ms = source::unix_ms(SystemTime::now());
    let result = ask(proxy, now_ms).await;
    let mut state = state();
    state.in_flight = false;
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

pub async fn usage(stale: bool) -> Option<ClaudeUsage> {
    if let Some(current) = super::current() {
        return Some(current);
    }
    let config = crate::builtins::config(PLUGIN_ID);
    if !allowed(&config) {
        return None;
    }
    let now = Instant::now();
    let go = {
        let mut state = state();
        let go = stale && may_try(&state, now);
        if go {
            state.in_flight = true;
            state.last_try = Some(now);
        }
        go
    };
    if go {
        let configured = config
            .get("proxy")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|proxy| !proxy.is_empty())
            .map(str::to_string);
        let proxy = source::resolve_proxy(configured.as_deref());
        let now_ms = source::unix_ms(SystemTime::now());
        let result = ask(proxy, now_ms).await;
        let mut state = state();
        state.in_flight = false;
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
    let state = state();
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
