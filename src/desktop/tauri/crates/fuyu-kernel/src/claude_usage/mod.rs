mod antigravity;
mod antigravity_login;
mod background;
mod cached;
mod cli;
mod cursor;
mod cursor_token;
mod dsh;
mod dsh_credentials;
mod fallback;
pub mod plan;
mod plan_config;
pub mod relay;
mod source;
mod turn;
mod workbuddy;
mod workbuddy_balance;
mod workbuddy_plan;
#[cfg(test)]
mod cache_tests;
#[cfg(test)]
mod tests;

pub(super) const MAX_CACHED_AGE_MS: i64 = 15 * 60_000;
pub(crate) const MISSING_KEY_CACHE_MS: i64 = 5 * 60_000;

pub(super) fn read_cached_secret<K, T, C, F>(
    cache: &Mutex<std::collections::HashMap<K, C>>,
    key: K,
    now: i64,
    get_state: impl Fn(&C) -> (u64, Option<i64>),
    set_missing: impl Fn(&mut C, Option<i64>),
    read_secret: F,
) -> Result<Option<T>, fuyu_base::user_error::UserError>
where
    K: Eq + std::hash::Hash + Copy,
    C: Default,
    F: FnOnce() -> Result<Option<T>, fuyu_base::user_error::UserError>,
{
    let generation = {
        let guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.get(&key) {
            Some(slot) => {
                let (generation, missing_at) = get_state(slot);
                if missing_at.is_some_and(|at| now >= at && now.saturating_sub(at) < MISSING_KEY_CACHE_MS) {
                    return Ok(None);
                }
                generation
            }
            None => 0,
        }
    };
    let value = read_secret()?;
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(key).or_default();
    if get_state(slot).0 == generation {
        set_missing(slot, value.is_none().then_some(now));
    }
    Ok(value)
}

pub(super) fn sha256_parts(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for (idx, part) in parts.iter().enumerate() {
        if idx > 0 {
            hasher.update(b"\n");
        }
        hasher.update(part);
    }
    hasher.finalize().into()
}

pub(super) fn is_cache_fresh(now: i64, asked_at: i64, updated_at: Option<i64>, check_updated_at: bool) -> bool {
    if now.saturating_sub(asked_at) > MAX_CACHED_AGE_MS {
        return false;
    }
    if check_updated_at {
        if let Some(at) = updated_at {
            if now.saturating_sub(at) > MAX_CACHED_AGE_MS {
                return false;
            }
        }
    }
    true
}

pub(super) fn is_credential_error(error: Option<&UsageError>) -> bool {
    error.is_some_and(|err| {
        matches!(
            err.kind,
            UsageErrorKind::NoCredentials
                | UsageErrorKind::TokenExpired
                | UsageErrorKind::LoginRequired
                | UsageErrorKind::Forbidden
                | UsageErrorKind::CustomEndpoint
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageSecret {
    Plan,
    Relay,
    ClaudeKeychain,
    CursorSafeStorage,
}

pub fn block_on<F: std::future::Future>(future: F) -> F::Output {
    match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime.block_on(future),
        Err(error) => panic!("could not start a runtime for the usage poller: {error}"),
    }
}

pub type AgentUsage = crate::agent_status::usage::AgentUsage<UsageError>;

pub async fn antigravity_usage(refresh: bool) -> AgentUsage {
    antigravity::read(refresh, false).await
}

pub fn cached_antigravity_usage() -> Option<AgentUsage> {
    antigravity::cached()
}

pub fn cached_cursor_usage() -> Option<AgentUsage> {
    cursor::cached()
}

pub fn cached_plan_usage(provider: plan::PlanProvider) -> Option<AgentUsage> {
    plan::cached(provider)
}

pub fn cached_hover_usage(provider: &str) -> Option<HoverUsage> {
    match provider {
        "workbuddy" => workbuddy::cached(),
        "dsh" => dsh::cached(),
        "openrouter" => relay::cached(relay::RelayProvider::OpenRouter),
        "newapi" => relay::cached(relay::RelayProvider::NewApi),
        "sub2api" => relay::cached(relay::RelayProvider::Sub2Api),
        _ => None,
    }
}

#[cfg(test)]
#[derive(Default)]
pub(crate) struct ExtraUsageCaches {
    pub antigravity: Option<AgentUsage>,
    pub cursor: Option<AgentUsage>,
    pub glm: Option<AgentUsage>,
    pub kimi: Option<AgentUsage>,
    pub workbuddy: Option<HoverUsage>,
    pub dsh: Option<HoverUsage>,
    pub openrouter: Option<HoverUsage>,
    pub newapi: Option<HoverUsage>,
    pub sub2api: Option<HoverUsage>,
}

#[cfg(test)]
pub(crate) fn cache_test_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
pub(crate) fn set_extra_caches_for_test(caches: ExtraUsageCaches) {
    antigravity::set_cache_for_test(caches.antigravity);
    cursor::set_cache_for_test(caches.cursor);
    plan::set_cache_for_test(plan::PlanProvider::Glm, caches.glm);
    plan::set_cache_for_test(plan::PlanProvider::Kimi, caches.kimi);
    workbuddy::set_cache_for_test(caches.workbuddy);
    dsh::set_cache_for_test(caches.dsh);
    relay::set_cache_for_test(relay::RelayProvider::OpenRouter, caches.openrouter);
    relay::set_cache_for_test(relay::RelayProvider::NewApi, caches.newapi);
    relay::set_cache_for_test(relay::RelayProvider::Sub2Api, caches.sub2api);
}
pub use background::{init, PLUGIN_ID};
pub use cached::{read as cached_usage, signed_in_organization};
pub use fallback::usage as fallback_usage;
pub use workbuddy_balance::{BalanceParts, BalanceState, WorkbuddyBalance};
use serde::Serialize;
use source::{FetchError, Limits};
use std::{
    path::PathBuf,
    sync::{mpsc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

const MIN_INTERVAL_MINUTES: u64 = 5;
const MAX_INTERVAL_MINUTES: u64 = 120;
const MAX_BACKOFF: Duration = Duration::from_secs(60 * 60);
pub const REFRESH_WAIT: Duration = Duration::from_secs(10);
const MANUAL_MIN_GAP: Duration = Duration::from_secs(60);

pub(super) fn home_dir() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"]
        .into_iter()
        .find_map(|key| std::env::var_os(key).filter(|value| !value.is_empty()).map(PathBuf::from))
}

#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    pub percent: f64,
    pub resets_at: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageErrorKind {
    NoCredentials,
    TokenExpired,
    LoginRequired,
    Forbidden,
    RateLimited,
    NoProxy,
    Network,
    Http,
    InvalidResponse,
    EndpointChanged,
    NoSessions,
    CustomEndpoint,
}

impl UsageErrorKind {
    fn is_local(self) -> bool {
        matches!(
            self,
            Self::NoCredentials | Self::TokenExpired | Self::NoProxy | Self::NoSessions | Self::CustomEndpoint
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UsageError {
    pub kind: UsageErrorKind,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbuddyCredits {
    pub today: f64,
    pub seven_day: f64,
    pub total: f64,
    pub total_tokens: u64,
    pub sessions: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DshWallet {
    pub currency: String,
    pub total: String,
    pub topped_up: String,
    pub granted: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoverUsage {
    pub provider: String,
    pub updated_at: Option<i64>,
    pub source: Option<String>,
    pub available: Option<bool>,
    pub credits: Option<WorkbuddyCredits>,
    pub wallets: Vec<DshWallet>,
    pub plan: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub editions: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<WorkbuddyBalance>,
    pub error: Option<UsageError>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClaudeUsage {
    pub five_hour: Option<UsageWindow>,
    pub seven_day: Option<UsageWindow>,
    pub updated_at: Option<u64>,
    pub error: Option<UsageError>,
    pub reset_credits: Vec<crate::agent_status::usage::ResetCredit>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageConfig {
    pub proxy: Option<String>,
    pub interval_minutes: u64,
}

#[derive(Default)]
struct State {
    usage: ClaudeUsage,
    config: UsageConfig,
    failures: u32,
    cooldown_until: Option<Instant>,
    last_request: Option<Instant>,
    turn: turn::Turn,
    poller: Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn start(config: UsageConfig) -> Result<(), String> {
    let mut state = state();
    if state.config != config {
        state.config = config;
        state.failures = 0;
        state.last_request = None;
    }
    if let Some((wake, thread)) = &state.poller {
        if !thread.is_finished() {
            let _ = wake.send(());
            return Ok(());
        }
    }
    source::allow_keychain_again();
    let (sender, receiver) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("claude-usage".into())
        .spawn(move || poll(&receiver))
        .map_err(|error| format!("Could not start the Claude usage poller: {error}"))?;
    state.poller = Some((sender, thread));
    Ok(())
}

pub fn stop() {
    let mut state = state();
    state.poller = None;
    state.usage = ClaudeUsage::default();
    state.failures = 0;
    state.last_request = None;
}

pub fn current() -> Option<ClaudeUsage> {
    let state = state();
    state
        .poller
        .as_ref()
        .is_some_and(|(_, thread)| !thread.is_finished())
        .then(|| state.usage.clone())
}

const MIN_POLL_WAIT: Duration = Duration::from_secs(1);

fn poll(wake: &mpsc::Receiver<()>) {
    loop {
        if wait_before_poll(&state(), Instant::now()).is_zero() {
            crate::claude_usage::block_on(refresh(false));
        }
        let wait = wait_before_poll(&state(), Instant::now()).max(MIN_POLL_WAIT);
        if let Err(mpsc::RecvTimeoutError::Disconnected) = wake.recv_timeout(wait) {
            return;
        }
    }
}

fn backoff(state: &State) -> Duration {
    let minutes = state
        .config
        .interval_minutes
        .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES);
    let interval = Duration::from_secs(60 * minutes);
    interval
        .saturating_mul(1 << state.failures.min(4))
        .min(MAX_BACKOFF.max(interval))
}

fn wait_before_poll(state: &State, now: Instant) -> Duration {
    let cooldown = state
        .cooldown_until
        .map(|until| until.saturating_duration_since(now))
        .unwrap_or_default();
    let Some(last) = state.last_request else {
        return cooldown;
    };
    backoff(state)
        .saturating_sub(now.saturating_duration_since(last))
        .max(cooldown)
}

fn request_wait(state: &State, now: Instant, manual: bool) -> Duration {
    let left = |until: Option<Instant>| until.map(|until| until.saturating_duration_since(now)).unwrap_or_default();
    let recent = state.last_request.filter(|_| manual).map(|at| at + MANUAL_MIN_GAP);
    left(state.cooldown_until).max(left(recent))
}

async fn refresh(manual: bool) -> Duration {
    let now = Instant::now();
    let turn = {
        let mut state = state();
        match state.turn.running() {
            Some(running) => Err(running),
            None => {
                let left = request_wait(&state, now, manual);
                if !left.is_zero() {
                    return left;
                }
                let before = state.last_request.replace(now);
                Ok((state.turn.start(), state.config.clone(), before))
            }
        }
    };
    let (done, config, before) = match turn {
        Ok(started) => started,
        Err(running) => {
            turn::finished(running).await;
            return Duration::ZERO;
        }
    };
    let given_up = turn::Undo::new(|| take_back_request(&mut state(), now, before));
    let now_ms = source::unix_ms(SystemTime::now());
    let proxy = source::resolve_proxy(config.proxy.as_deref());
    let api = source::fetch_api(proxy.as_deref(), source::Keychain::Read, now_ms).await;
    {
        let mut state = state();
        if state.poller.is_some() {
            apply(&mut state, api, now_ms, now);
        }
    }
    given_up.settled();
    drop(done);
    Duration::ZERO
}

fn take_back_request(state: &mut State, now: Instant, before: Option<Instant>) {
    if state.last_request == Some(now) {
        state.last_request = before;
    }
}

fn apply(state: &mut State, api: Result<Limits, FetchError>, now_ms: u64, now: Instant) {
    let error = match api {
        Ok(limits) => {
            state.failures = 0;
            state.cooldown_until = None;
            state.usage = ClaudeUsage {
                five_hour: limits.five_hour,
                seven_day: limits.seven_day,
                updated_at: Some(now_ms),
                error: None,
                reset_credits: limits.reset_credits,
            };
            return;
        }
        Err(error) => error,
    };
    state.failures = if error.kind.is_local() {
        0
    } else {
        state.failures.saturating_add(1)
    };
    state.cooldown_until = error.retry_after.map(|delay| now + delay);
    state.usage.error = Some(UsageError {
        kind: error.kind,
        message: error.message,
    });
}

pub async fn refresh_claude_usage() -> Result<Option<u64>, String> {
    let wait = if current().is_some() {
        refresh(true).await
    } else {
        fallback::force_refresh().await
    };
    Ok(seconds_left(wait))
}

pub async fn refresh_claude_usage_within(limit: Duration) {
    let (done, finished) = tokio::sync::oneshot::channel();
    let started = thread::Builder::new().name("claude-usage-refresh".into()).spawn(move || {
        let _ = block_on(refresh_claude_usage());
        let _ = done.send(());
    });
    if started.is_ok() {
        let _ = tokio::time::timeout(limit, finished).await;
    }
}

fn seconds_left(wait: Duration) -> Option<u64> {
    (!wait.is_zero()).then(|| wait.as_secs_f64().ceil() as u64)
}

pub async fn get_plan_usage(provider: String, refresh: bool) -> Result<AgentUsage, String> {
    let provider = plan::PlanProvider::parse(&provider)?;
    Ok(plan::read(provider, refresh).await)
}

pub async fn get_antigravity_usage(refresh: bool) -> Result<AgentUsage, String> {
    Ok(antigravity::read(refresh, true).await)
}

pub async fn get_cursor_usage(refresh: bool) -> Result<AgentUsage, String> {
    Ok(cursor::read(refresh).await)
}

pub async fn get_hover_usage(provider: String, refresh: bool) -> Result<HoverUsage, String> {
    match provider.as_str() {
        "workbuddy" => Ok(workbuddy::read(refresh).await),
        "dsh" => Ok(dsh::read(refresh).await),
        "openrouter" => Ok(relay::read(relay::RelayProvider::OpenRouter, refresh).await),
        "newapi" => Ok(relay::read(relay::RelayProvider::NewApi, refresh).await),
        "sub2api" => Ok(relay::read(relay::RelayProvider::Sub2Api, refresh).await),
        _ => Err(format!("Unknown hover usage provider {provider}.")),
    }
}

pub async fn get_workbuddy_balance(refresh: bool) -> Option<WorkbuddyBalance> {
    workbuddy::read_balance(refresh).await
}

pub async fn set_plan_key(provider: String, key: String, platform: Option<String>) -> Result<bool, fuyu_base::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tokio::task::spawn_blocking(move || plan::save_key(provider, &key, platform.as_deref()))
        .await
        .map_err(|error| fuyu_base::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub async fn has_plan_key(provider: String) -> Result<bool, fuyu_base::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tokio::task::spawn_blocking(move || plan::has_key(provider))
        .await
        .map_err(|error| fuyu_base::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub async fn get_plan_key(provider: String) -> Result<plan::PlanKeyState, fuyu_base::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tokio::task::spawn_blocking(move || plan::key_state(provider))
        .await
        .map_err(|error| fuyu_base::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub async fn set_relay_key(
    provider: String,
    key: String,
    url: Option<String>,
    refresh_token: Option<String>,
) -> Result<bool, fuyu_base::user_error::UserError> {
    let provider = relay::RelayProvider::parse(&provider)?;
    tokio::task::spawn_blocking(move || relay::save_key(provider, &key, url.as_deref(), refresh_token.as_deref()))
        .await
        .map_err(|error| fuyu_base::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub async fn get_relay_key(provider: String) -> Result<relay::RelayKeyState, fuyu_base::user_error::UserError> {
    let provider = relay::RelayProvider::parse(&provider)?;
    tokio::task::spawn_blocking(move || relay::key_state(provider))
        .await
        .map_err(|error| fuyu_base::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub async fn has_plan_config_key(provider: String) -> Result<bool, fuyu_base::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tokio::task::spawn_blocking(move || plan::has_config_key(provider))
        .await
        .map_err(|error| fuyu_base::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))
}
