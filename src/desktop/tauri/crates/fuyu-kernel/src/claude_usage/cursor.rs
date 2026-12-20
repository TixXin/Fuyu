use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use reqwest::header::{HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;

use super::{cursor_token, AgentUsage, UsageError, UsageErrorKind};
use crate::agent_status::{
    parse_timestamp_ms,
    usage::{UsageSource, UsageWindow},
};

const USAGE_URL: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_MS: i64 = 5 * 60_000;
const REFRESH_GAP_MS: i64 = 60_000;
const MONTH: &str = "month";
const AUTO: &str = "cursorAuto";
const API: &str = "cursorApi";
const TOKEN_KEY: &str = "cursorAuth/accessToken";
const MEMBERSHIP_KEY: &str = "cursorAuth/stripeMembershipType";

pub(super) struct Login {
    token: String,
    raw_hash: [u8; 32],
    plan: Option<String>,
}

fn error(kind: UsageErrorKind, message: impl Into<String>) -> UsageError {
    UsageError { kind, message: message.into() }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn empty() -> AgentUsage {
    AgentUsage {
        updated_at: None,
        five_hour: None,
        seven_day: None,
        models: Vec::new(),
        plan: None,
        source: UsageSource::Cursor,
        error: None,
        reset_credits: Vec::new(),
    }
}

#[derive(Clone)]
struct CachedEntry {
    asked_at: i64,
    token_hash: Option<[u8; 32]>,
    usage: AgentUsage,
}

fn cache() -> &'static Mutex<Option<CachedEntry>> {
    static CACHE: OnceLock<Mutex<Option<CachedEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn read_raw_token_hash() -> Option<[u8; 32]> {
    let path = state_db().filter(|path| path.is_file())?;
    let conn = open_read_only(&path)?;
    let raw = item(&conn, TOKEN_KEY)?;
    (!raw.trim().is_empty()).then(|| super::sha256_parts(&[raw.as_bytes()]))
}

pub(super) fn cached_with(now: i64, current_hash: impl FnOnce() -> Option<[u8; 32]>) -> Option<AgentUsage> {
    let entry = cache().lock().unwrap_or_else(PoisonError::into_inner).clone()?;
    let valid_age = super::is_cache_fresh(now, entry.asked_at, entry.usage.updated_at, true);
    let valid_error = !super::is_credential_error(entry.usage.error.as_ref());
    let valid_key = entry.token_hash.is_none_or(|expected| current_hash() == Some(expected));
    if !valid_age || !valid_error || !valid_key {
        let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|cur| cur.asked_at == entry.asked_at && cur.token_hash == entry.token_hash) {
            *guard = None;
        }
        return None;
    }
    Some(entry.usage)
}

pub(super) fn cached() -> Option<AgentUsage> {
    cached_with(now_ms(), read_raw_token_hash)
}

#[cfg(test)]
pub(crate) fn set_cache_for_test(usage: Option<AgentUsage>) {
    set_cache_entry_for_test(now_ms(), None, usage);
}

#[cfg(test)]
pub(super) fn set_cache_entry_for_test(asked_at: i64, token_hash: Option<[u8; 32]>, usage: Option<AgentUsage>) {
    *cache().lock().unwrap_or_else(PoisonError::into_inner) = usage.map(|usage| CachedEntry { asked_at, token_hash, usage });
}

pub(super) async fn read(refresh: bool) -> AgentUsage {
    let now = now_ms();
    let previous = cache().lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(entry) = &previous {
        let ttl = if refresh { REFRESH_GAP_MS } else { CACHE_MS };
        if now.saturating_sub(entry.asked_at) < ttl {
            return entry.usage.clone();
        }
    }
    let (token_hash, usage) = match fetch(now).await {
        Ok((raw_hash, usage)) => (Some(raw_hash), usage),
        Err(failure) => {
            let mut base = previous
                .filter(|_| !super::is_credential_error(Some(&failure)))
                .map(|entry| entry.usage)
                .unwrap_or_else(empty);
            base.error = Some(failure);
            (None, base)
        }
    };
    *cache().lock().unwrap_or_else(PoisonError::into_inner) = Some(CachedEntry {
        asked_at: now,
        token_hash,
        usage: usage.clone(),
    });
    usage
}

async fn fetch(now: i64) -> Result<([u8; 32], AgentUsage), UsageError> {
    let login = tokio::task::spawn_blocking(read_login)
        .await
        .map_err(|_| error(UsageErrorKind::NoCredentials, "Could not inspect the Cursor login."))??;
    let body = request(&login.token).await?;
    let value: Value = serde_json::from_str(&body)
        .map_err(|_| error(UsageErrorKind::InvalidResponse, "Cursor's usage answer is not JSON."))?;
    let models = parse_usage(&value)
        .ok_or_else(|| error(UsageErrorKind::InvalidResponse, "Cursor's usage answer has no plan usage."))?;
    Ok((
        login.raw_hash,
        AgentUsage {
            updated_at: Some(now),
            five_hour: None,
            seven_day: None,
            models,
            plan: login.plan,
            source: UsageSource::Cursor,
            error: None,
            reset_credits: Vec::new(),
        },
    ))
}

async fn request(token: &str) -> Result<String, UsageError> {
    let network = |message: String| error(UsageErrorKind::Network, message);
    let mut bearer = HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| error(UsageErrorKind::LoginRequired, "The saved Cursor login is not a usable token."))?;
    bearer.set_sensitive(true);
    let builder = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none());
    let client = crate::system::proxy::apply_reqwest(builder)
        .map_err(|failure| network(failure.to_string()))?
        .build()
        .map_err(|failure| network(format!("Could not create the HTTP client: {failure}")))?;
    let response = client
        .post(USAGE_URL)
        .header(AUTHORIZATION, bearer)
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT, "application/json")
        .header("Connect-Protocol-Version", "1")
        .header(USER_AGENT, concat!("Fuyu/", env!("CARGO_PKG_VERSION")))
        .body("{}")
        .send()
        .await
        .map_err(|failure| network(format!("The request to api2.cursor.sh failed: {}", failure.without_url())))?;
    let status = response.status().as_u16();
    if let Some(failure) = status_error(status) {
        return Err(failure);
    }
    response
        .text()
        .await
        .map_err(|failure| network(format!("Could not read Cursor's answer: {}", failure.without_url())))
}

pub(super) fn status_error(status: u16) -> Option<UsageError> {
    match status {
        200..=299 => None,
        401 => Some(error(UsageErrorKind::LoginRequired, "api2.cursor.sh refused the login (HTTP 401).")),
        403 => Some(error(UsageErrorKind::Forbidden, "api2.cursor.sh refused to show the usage (HTTP 403).")),
        404 => Some(error(UsageErrorKind::EndpointChanged, "Cursor's usage endpoint is gone (HTTP 404).")),
        429 => Some(error(UsageErrorKind::RateLimited, "api2.cursor.sh asked to slow down (HTTP 429).")),
        _ => Some(error(UsageErrorKind::Http, format!("api2.cursor.sh answered HTTP {status}."))),
    }
}

fn state_db() -> Option<PathBuf> {
    let home = super::home_dir()?;
    #[cfg(target_os = "macos")]
    let path = home.join("Library/Application Support/Cursor/User/globalStorage/state.vscdb");
    #[cfg(windows)]
    let path = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Roaming"))
        .join("Cursor")
        .join("User")
        .join("globalStorage")
        .join("state.vscdb");
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let path = home.join(".config/Cursor/User/globalStorage/state.vscdb");
    Some(path)
}

fn read_login() -> Result<Login, UsageError> {
    let missing = || error(UsageErrorKind::NoCredentials, "Cursor is not installed or not signed in.");
    let path = state_db().filter(|path| path.is_file()).ok_or_else(missing)?;
    let conn = open_read_only(&path).ok_or_else(missing)?;
    let raw = item(&conn, TOKEN_KEY).ok_or_else(missing)?;
    let raw_hash = super::sha256_parts(&[raw.as_bytes()]);
    let stored = cursor_token::classify(&raw).ok_or_else(missing)?;
    let plan = item(&conn, MEMBERSHIP_KEY).and_then(|raw| plan_label(&raw));
    drop(conn);
    let token = cursor_token::reveal(stored)
        .ok_or_else(|| error(UsageErrorKind::NoCredentials, "Could not unlock the Cursor login saved in Safe Storage."))?;
    Ok(Login { token, raw_hash, plan })
}

fn open_read_only(path: &Path) -> Option<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(200));
    let _ = conn.pragma_update(None, "query_only", "ON");
    Some(conn)
}

fn item(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |row| row.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
}

pub(super) fn plan_label(raw: &str) -> Option<String> {
    let raw = serde_json::from_str::<String>(raw.trim()).unwrap_or_else(|_| raw.trim().to_string());
    let words: Vec<String> = raw
        .split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect())
                .unwrap_or_default()
        })
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
        .filter(|number| number.is_finite())
}

fn reset_ms(value: &Value) -> Option<i64> {
    if let Some(at) = value.as_str().filter(|text| text.trim().parse::<f64>().is_err()).and_then(parse_timestamp_ms) {
        return Some(at);
    }
    let number = number(value).filter(|number| *number > 0.0)?;
    let ms = if number < 10_000_000_000.0 { number * 1000.0 } else { number };
    Some(ms as i64)
}

fn window(name: &str, used: f64, resets_at: Option<i64>) -> UsageWindow {
    UsageWindow { name: name.to_string(), used: used.clamp(0.0, 100.0), resets_at }
}

pub(super) fn parse_usage(value: &Value) -> Option<Vec<UsageWindow>> {
    if value["usesPooledEnterpriseAllowance"].as_bool() == Some(true) || value["enabled"].as_bool() == Some(false) {
        return None;
    }
    if let Some(used) = number(&value["usagePercent"]) {
        return Some(vec![window(MONTH, used, reset_ms(&value["nextResetTimestampUtc"]))]);
    }
    let plan = value.get("planUsage")?;
    let resets_at = reset_ms(&value["billingCycleEnd"]);
    let total = number(&plan["totalPercentUsed"]).or_else(|| {
        let limit = number(&plan["limit"]).filter(|limit| *limit > 0.0)?;
        let spent = ["used", "includedSpend", "totalSpend"]
            .into_iter()
            .find_map(|key| number(&plan[key]))
            .or_else(|| number(&plan["remaining"]).map(|remaining| limit - remaining))?;
        Some(spent / limit * 100.0)
    })?;
    let mut windows = vec![window(MONTH, total, resets_at)];
    for (name, key) in [(AUTO, "autoPercentUsed"), (API, "apiPercentUsed")] {
        if let Some(used) = number(&plan[key]) {
            windows.push(window(name, used, None));
        }
    }
    Some(windows)
}

#[cfg(test)]
#[path = "cursor_tests.rs"]
mod tests;
