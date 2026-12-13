mod parse;
mod state;
pub mod types;

use std::{
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use reqwest::header::{ACCEPT, USER_AGENT};
use tauri::{AppHandle, Manager};

pub use types::{
    OfficialResetEvent, ResetFeedCheckResult, ResetFeedSnapshot, ResetProvider,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const MANUAL_MIN_GAP: Duration = Duration::from_secs(60);
const MAX_BACKOFF_SECS: u64 = 60 * 60;
const BASE_BACKOFF_SECS: u64 = 120;

const ALLRESETS_STATUS_URL: &str = "https://allresets.com/api/v1/status";
const CODEX_FALLBACK_URL: &str = "https://didcodexreset.com/api/status.json";
const AGY_FALLBACK_URL: &str = "https://agyreset.com/api/status.json";
const CLAUDE_FALLBACK_URL: &str = "https://claude-reset.com/api/v1/status";

#[derive(Default)]
struct RuntimeState {
    last_attempt: Option<Instant>,
    failures: u32,
    next_allowed: Option<Instant>,
}

fn runtime() -> &'static Mutex<RuntimeState> {
    static STATE: OnceLock<Mutex<RuntimeState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(RuntimeState::default()))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn build_client() -> Result<reqwest::Client, String> {
    let builder = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(3));
    let configured_proxy = crate::plugin_kernel::builtins::config("claude-usage")
        .get("proxy")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let builder = if let Some(raw_proxy) = configured_proxy {
        let normalized = if raw_proxy.contains("://") {
            raw_proxy
        } else {
            format!("http://{raw_proxy}")
        };
        match reqwest::Url::parse(&normalized)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h"))
            .and_then(|url| reqwest::Proxy::all(url).ok())
        {
            Some(proxy) => builder.proxy(proxy),
            None => crate::system::proxy::apply_reqwest(builder)
                .map_err(|error| error.to_string())?,
        }
    } else {
        crate::system::proxy::apply_reqwest(builder).map_err(|error| error.to_string())?
    };
    builder
        .build()
        .map_err(|error| format!("Could not build HTTP client for reset feed: {error}"))
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let response = client
        .get(url)
        .header(ACCEPT, "application/json")
        .header(USER_AGENT, "Fuyu/reset-feed")
        .send()
        .await
        .map_err(|error| format!("Request failed: {}", error.without_url()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    response
        .text()
        .await
        .map_err(|error| format!("Reading body failed: {}", error.without_url()))
}

async fn fetch_fallback(
    client: &reqwest::Client,
    provider: ResetProvider,
) -> Result<(Vec<OfficialResetEvent>, &'static str), String> {
    match provider {
        ResetProvider::Codex => {
            let body = fetch_text(client, CODEX_FALLBACK_URL).await?;
            parse::parse_schema_v1_status(&body, ResetProvider::Codex, "didcodexreset.com")
                .map(|events| (events, "didcodexreset.com"))
        }
        ResetProvider::Antigravity => {
            let body = fetch_text(client, AGY_FALLBACK_URL).await?;
            parse::parse_schema_v1_status(&body, ResetProvider::Antigravity, "agyreset.com")
                .map(|events| (events, "agyreset.com"))
        }
        ResetProvider::Claude => {
            let body = fetch_text(client, CLAUDE_FALLBACK_URL).await?;
            parse::parse_claude_reset_status(&body).map(|events| (events, "claude-reset.com"))
        }
    }
}

async fn fetch_all_events(
    client: &reqwest::Client,
) -> Result<(Vec<OfficialResetEvent>, String), String> {
    let mut events = Vec::new();
    let mut sources: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    let fallback_providers = match fetch_text(client, ALLRESETS_STATUS_URL)
        .await
        .and_then(|body| parse::parse_allresets_status(&body))
    {
        Ok(primary) => {
            events.extend(primary.events);
            sources.push("allresets.com".to_string());
            primary.stale_providers
        }
        Err(error) => {
            errors.push(format!("allresets.com: {error}"));
            vec![
                ResetProvider::Codex,
                ResetProvider::Antigravity,
                ResetProvider::Claude,
            ]
        }
    };

    for provider in fallback_providers {
        match fetch_fallback(client, provider).await {
            Ok((extra, source_name)) => {
                events.extend(extra);
                if !sources.iter().any(|existing| existing == source_name) {
                    sources.push(source_name.to_string());
                }
            }
            Err(error) => {
                errors.push(format!("{}: {error}", provider.as_str()));
            }
        }
    }

    let merged = parse::merge_and_dedup(events);
    if sources.is_empty() {
        return Err(errors.join("; "));
    }
    Ok((merged, sources.join(" + ")))
}

#[tauri::command]
pub async fn get_official_reset_feed(app: AppHandle) -> Result<ResetFeedSnapshot, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let persisted = tauri::async_runtime::spawn_blocking(move || state::load(&home))
        .await
        .map_err(|error| format!("Could not read reset feed cache: {error}"))?;
    Ok(persisted.snapshot)
}

pub(crate) async fn check_in_background(home: &std::path::Path) -> Result<ResetFeedCheckResult, String> {
    check_in_home(home.to_path_buf(), false).await
}

#[tauri::command]
pub async fn check_official_reset_feed(
    app: AppHandle,
    force: Option<bool>,
) -> Result<ResetFeedCheckResult, String> {
    let manual = force.unwrap_or(false);
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    check_in_home(home, manual).await
}

async fn check_in_home(
    home: std::path::PathBuf,
    manual: bool,
) -> Result<ResetFeedCheckResult, String> {
    let now_instant = Instant::now();
    let throttled = {
        let guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
        if manual {
            guard
                .last_attempt
                .is_some_and(|at| now_instant.saturating_duration_since(at) < MANUAL_MIN_GAP)
        } else {
            guard.next_allowed.is_some_and(|until| until > now_instant)
        }
    };
    if throttled {
        let persisted = tauri::async_runtime::spawn_blocking(move || state::load(&home))
            .await
            .map_err(|error| format!("Could not read reset feed cache: {error}"))?;
        return Ok(ResetFeedCheckResult {
            snapshot: persisted.snapshot,
            fresh_events: Vec::new(),
            baseline_initialized: false,
        });
    }

    {
        let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
        guard.last_attempt = Some(now_instant);
    }

    let now = now_ms();
    let client = build_client()?;
    let fetched = fetch_all_events(&client).await;

    match fetched {
        Ok((events, source_label)) => {
            {
                let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
                guard.failures = 0;
                guard.next_allowed = None;
            }
            let result = tauri::async_runtime::spawn_blocking(move || {
                let mut persisted = state::load(&home);
                let (fresh_events, baseline_initialized) =
                    state::evaluate_fresh_events(&mut persisted, &events, now);
                persisted.snapshot = ResetFeedSnapshot {
                    events,
                    checked_at: Some(now),
                    last_ok_at: Some(now),
                    source: Some(source_label),
                    error: None,
                };
                let _ = state::save(&home, &persisted);
                ResetFeedCheckResult {
                    snapshot: persisted.snapshot,
                    fresh_events,
                    baseline_initialized,
                }
            })
            .await
            .map_err(|error| format!("Could not update reset feed state: {error}"))?;
            Ok(result)
        }
        Err(error) => {
            {
                let mut guard = runtime().lock().unwrap_or_else(PoisonError::into_inner);
                guard.failures = guard.failures.saturating_add(1);
                let shift = guard.failures.saturating_sub(1).min(5);
                let delay = (BASE_BACKOFF_SECS << shift).min(MAX_BACKOFF_SECS);
                guard.next_allowed = Some(Instant::now() + Duration::from_secs(delay));
            }
            let error_copy = error.clone();
            let snapshot = tauri::async_runtime::spawn_blocking(move || {
                let mut persisted = state::load(&home);
                persisted.snapshot.checked_at = Some(now);
                persisted.snapshot.error = Some(error_copy);
                let _ = state::save(&home, &persisted);
                persisted.snapshot
            })
            .await
            .map_err(|join_err| format!("Could not persist reset feed error: {join_err}"))?;
            Ok(ResetFeedCheckResult {
                snapshot,
                fresh_events: Vec::new(),
                baseline_initialized: false,
            })
        }
    }
}

macro_rules! tauri_commands {
    ($cb:ident [$($done:tt)*] $($rest:ident);*) => {
        $cb!([$($done)*
            crate::reset_feed::get_official_reset_feed,
            crate::reset_feed::check_official_reset_feed,
        ] $($rest);*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
