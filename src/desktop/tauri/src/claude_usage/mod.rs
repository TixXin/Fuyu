mod antigravity;
mod background;
mod cached;
mod cli;
mod cursor;
mod cursor_token;
mod dsh;
mod dsh_credentials;
mod fallback;
mod plan;
mod plan_config;
mod relay;
mod source;
mod workbuddy;
mod workbuddy_plan;
#[cfg(test)]
mod tests;

pub(crate) async fn antigravity_usage(refresh: bool) -> crate::agent_status::usage::AgentUsage {
    antigravity::read(refresh).await
}
pub(crate) use background::init;
pub(crate) use cached::read as cached_usage;
pub(crate) use fallback::usage as fallback_usage;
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
const MANUAL_MIN_GAP: Duration = Duration::from_secs(60);

pub(super) fn home_dir() -> Option<PathBuf> {
    ["USERPROFILE", "HOME"]
        .into_iter()
        .find_map(|key| std::env::var_os(key).filter(|value| !value.is_empty()).map(PathBuf::from))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UsageWindow {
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
    pub error: Option<UsageError>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ClaudeUsage {
    pub five_hour: Option<UsageWindow>,
    pub seven_day: Option<UsageWindow>,
    pub updated_at: Option<u64>,
    pub error: Option<UsageError>,
    pub reset_credits: Vec<crate::agent_status::usage::ResetCredit>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UsageConfig {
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
    in_flight: bool,
    poller: Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn start(config: UsageConfig) -> Result<(), String> {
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

pub(crate) fn stop() {
    let mut state = state();
    state.poller = None;
    state.usage = ClaudeUsage::default();
    state.failures = 0;
}

pub(crate) fn current() -> Option<ClaudeUsage> {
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
            tauri::async_runtime::block_on(refresh(false));
        }
        let wait = wait_before_poll(&state(), Instant::now()).max(MIN_POLL_WAIT);
        if let Err(mpsc::RecvTimeoutError::Disconnected) = wake.recv_timeout(wait) {
            return;
        }
    }
}

struct InFlight;

impl Drop for InFlight {
    fn drop(&mut self) {
        state().in_flight = false;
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
    let Some(last) = state.last_request else {
        return Duration::ZERO;
    };
    let cooldown = state
        .cooldown_until
        .map(|until| until.saturating_duration_since(now))
        .unwrap_or_default();
    backoff(state)
        .saturating_sub(now.saturating_duration_since(last))
        .max(cooldown)
}

fn may_request(state: &State, now: Instant, manual: bool) -> bool {
    let cooling = state.cooldown_until.is_some_and(|until| until > now);
    let recent = manual
        && state
            .last_request
            .is_some_and(|at| now.saturating_duration_since(at) < MANUAL_MIN_GAP);
    !state.in_flight && !cooling && !recent
}

async fn refresh(manual: bool) {
    let now = Instant::now();
    let config = {
        let mut state = state();
        if !may_request(&state, now, manual) {
            return;
        }
        state.in_flight = true;
        state.last_request = Some(now);
        state.config.clone()
    };
    let in_flight = InFlight;
    let now_ms = source::unix_ms(SystemTime::now());
    let proxy = source::resolve_proxy(config.proxy.as_deref());
    let api = source::fetch_api(proxy.as_deref(), source::Keychain::Read, now_ms).await;
    {
        let mut state = state();
        if state.poller.is_some() {
            apply(&mut state, api, now_ms, now);
        }
    }
    drop(in_flight);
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

#[tauri::command]
pub async fn refresh_claude_usage() -> Result<(), String> {
    if current().is_some() {
        refresh(true).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_plan_usage(provider: String, refresh: bool) -> Result<crate::agent_status::usage::AgentUsage, String> {
    let provider = plan::PlanProvider::parse(&provider)?;
    Ok(plan::read(provider, refresh).await)
}

#[tauri::command]
pub async fn get_antigravity_usage(refresh: bool) -> Result<crate::agent_status::usage::AgentUsage, String> {
    Ok(antigravity::read(refresh).await)
}

#[tauri::command]
pub async fn get_cursor_usage(refresh: bool) -> Result<crate::agent_status::usage::AgentUsage, String> {
    Ok(cursor::read(refresh).await)
}

#[tauri::command]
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

#[tauri::command]
pub async fn set_plan_key(provider: String, key: String, platform: Option<String>) -> Result<bool, crate::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tauri::async_runtime::spawn_blocking(move || plan::save_key(provider, &key, platform.as_deref()))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn has_plan_key(provider: String) -> Result<bool, crate::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tauri::async_runtime::spawn_blocking(move || plan::has_key(provider))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn get_plan_key(provider: String) -> Result<plan::PlanKeyState, crate::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tauri::async_runtime::spawn_blocking(move || plan::key_state(provider))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn set_relay_key(
    provider: String,
    key: String,
    url: Option<String>,
    refresh_token: Option<String>,
) -> Result<bool, crate::user_error::UserError> {
    let provider = relay::RelayProvider::parse(&provider)?;
    tauri::async_runtime::spawn_blocking(move || relay::save_key(provider, &key, url.as_deref(), refresh_token.as_deref()))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn get_relay_key(provider: String) -> Result<relay::RelayKeyState, crate::user_error::UserError> {
    let provider = relay::RelayProvider::parse(&provider)?;
    tauri::async_runtime::spawn_blocking(move || relay::key_state(provider))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn has_plan_config_key(provider: String) -> Result<bool, crate::user_error::UserError> {
    let provider = plan::PlanProvider::parse(&provider)?;
    tauri::async_runtime::spawn_blocking(move || plan::has_config_key(provider))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::claude_usage::refresh_claude_usage,
            crate::claude_usage::get_plan_usage,
            crate::claude_usage::get_antigravity_usage,
            crate::claude_usage::get_cursor_usage,
            crate::claude_usage::get_hover_usage,
            crate::claude_usage::set_plan_key,
            crate::claude_usage::has_plan_key,
            crate::claude_usage::get_plan_key,
            crate::claude_usage::has_plan_config_key,
            crate::claude_usage::set_relay_key,
            crate::claude_usage::get_relay_key,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
