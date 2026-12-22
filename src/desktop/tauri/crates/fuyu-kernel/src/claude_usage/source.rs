use super::{UsageErrorKind, UsageWindow};
use crate::agent_status::{parse_timestamp_ms, usage::ResetCredit};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage?cedar_ember=1";
const CLAUDE_REDEEM_URL: &str = "https://clau.de/reset";
const MAX_GRANT_RESETS: u32 = 100;
const OAUTH_BETA: &str = "oauth-2025-04-20";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Default, PartialEq)]
pub(super) struct Limits {
    pub five_hour: Option<UsageWindow>,
    pub seven_day: Option<UsageWindow>,
    pub reset_credits: Vec<ResetCredit>,
}

#[derive(Debug, PartialEq)]
pub(super) struct FetchError {
    pub kind: UsageErrorKind,
    pub message: String,
    pub retry_after: Option<Duration>,
}

impl FetchError {
    pub(super) fn new(kind: UsageErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            retry_after: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OAuthCredentials {
    access_token: Option<String>,
    expires_at: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialsFile {
    claude_ai_oauth: Option<OAuthCredentials>,
}

fn credentials_path() -> Option<PathBuf> {
    let non_empty = |key: &str| std::env::var_os(key).filter(|value| !value.is_empty());
    let dir = crate::agent_status::config_dirs::override_for("claudeCode")
        .or_else(|| non_empty("CLAUDE_CONFIG_DIR").map(PathBuf::from).filter(|dir| dir.is_absolute()))
        .or_else(|| {
            non_empty("USERPROFILE")
                .or_else(|| non_empty("HOME"))
                .map(|home| PathBuf::from(home).join(".claude"))
        })?;
    Some(dir.join(".credentials.json"))
}

pub(super) fn credentials_changed_at() -> Option<SystemTime> {
    std::fs::metadata(credentials_path()?).ok()?.modified().ok()
}

#[cfg(target_os = "macos")]
static KEYCHAIN_GAVE_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "macos")]
pub(super) fn allow_keychain_again() {
    KEYCHAIN_GAVE_UP.store(false, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(not(target_os = "macos"))]
pub(super) fn allow_keychain_again() {}

#[cfg(target_os = "macos")]
async fn keychain_credentials() -> Option<String> {
    use std::sync::atomic::Ordering;
    if KEYCHAIN_GAVE_UP.load(Ordering::SeqCst) {
        return None;
    }
    let user = std::env::var("USER").ok().filter(|user| !user.is_empty());
    let text = match user {
        Some(user) => tokio::task::spawn_blocking(move || crate::shell_hooks::current().read_usage_secret(super::UsageSecret::ClaudeKeychain, &user).ok().flatten())
            .await
            .ok()
            .flatten(),
        None => None,
    };
    if text.is_none() {
        KEYCHAIN_GAVE_UP.store(true, Ordering::SeqCst);
    }
    text
}

#[cfg(not(target_os = "macos"))]
async fn keychain_credentials() -> Option<String> {
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Keychain {
    Read,
    Skip,
}

async fn read_credentials(keychain: Keychain) -> Result<String, FetchError> {
    let path = credentials_path().ok_or_else(|| {
        FetchError::new(
            UsageErrorKind::NoCredentials,
            "The user profile folder is unknown.",
        )
    })?;
    let error = match std::fs::read_to_string(&path) {
        Ok(text) => return Ok(text),
        Err(error) => error,
    };
    let missing = || {
        FetchError::new(
            UsageErrorKind::NoCredentials,
            format!("Could not read {}: {error}", path.display()),
        )
    };
    if !cfg!(target_os = "macos") {
        return Err(missing());
    }
    if keychain == Keychain::Skip {
        return Err(FetchError::new(
            UsageErrorKind::NoCredentials,
            "Claude Code keeps its login in the macOS Keychain, which the stale check never reads; turn on asking Anthropic directly to allow it.",
        ));
    }
    keychain_credentials().await.ok_or_else(missing)
}

pub(super) fn parse_access_token(text: &str, now_ms: u64) -> Result<String, FetchError> {
    let missing = || {
        FetchError::new(
            UsageErrorKind::NoCredentials,
            "Claude Code has no saved login (claudeAiOauth.accessToken).",
        )
    };
    let file: CredentialsFile = serde_json::from_str(text).map_err(|_| missing())?;
    let oauth = file.claude_ai_oauth.ok_or_else(missing)?;
    let token = oauth
        .access_token
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(missing)?;
    if oauth
        .expires_at
        .is_some_and(|expires| expires < now_ms as f64)
    {
        return Err(FetchError::new(
            UsageErrorKind::TokenExpired,
            "The Claude Code login has expired; Claude Code renews it when it runs.",
        ));
    }
    Ok(token)
}

pub(super) fn resolve_proxy(configured: Option<&str>) -> Option<String> {
    if let Some(configured) = configured.map(str::trim).filter(|proxy| !proxy.is_empty()) {
        return Some(configured.to_string());
    }
    if let Some(global) = crate::system::proxy::effective_proxy_url() {
        if proxy_url(&global).is_ok() {
            return Some(global);
        }
    }
    let env = ["HTTPS_PROXY", "https_proxy"]
        .iter()
        .find_map(|key| std::env::var(key).ok());
    pick_proxy(None, env.as_deref(), system_proxy().as_deref())
}

pub(super) fn pick_proxy(configured: Option<&str>, env: Option<&str>, system: Option<&str>) -> Option<String> {
    [configured, env, system]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|proxy| !proxy.is_empty())
        .map(str::to_string)
}

#[cfg(windows)]
const INTERNET_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

#[cfg(not(any(windows, target_os = "macos")))]
fn system_proxy() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn system_proxy() -> Option<String> {
    let output = std::process::Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    scutil_https_proxy(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn scutil_https_proxy(text: &str) -> Option<String> {
    let field = |key: String| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            (name.trim() == key).then(|| value.trim().to_string()).filter(|value| !value.is_empty())
        })
    };
    let entry = |scheme: &str| {
        if field(format!("{scheme}Enable"))? != "1" {
            return None;
        }
        Some(format!("http://{}:{}", field(format!("{scheme}Proxy"))?, field(format!("{scheme}Port"))?))
    };
    entry("HTTPS").or_else(|| entry("HTTP"))
}

#[cfg(windows)]
fn system_proxy() -> Option<String> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    let enabled = fuyu_platform::win32::registry::read_u32(HKEY_CURRENT_USER, INTERNET_SETTINGS, "ProxyEnable")?;
    let server = fuyu_platform::win32::registry::read_string(HKEY_CURRENT_USER, INTERNET_SETTINGS, "ProxyServer")?;
    (enabled != 0).then(|| https_entry(&server)).flatten()
}

#[cfg(any(windows, test))]
pub(super) fn https_entry(server: &str) -> Option<String> {
    let server = server.trim();
    if !server.contains('=') {
        return (!server.is_empty()).then(|| server.to_string());
    }
    let entry = |scheme: &str| {
        server.split(';').find_map(|part| {
            let (key, value) = part.split_once('=')?;
            (key.trim().eq_ignore_ascii_case(scheme) && !value.trim().is_empty()).then(|| value.trim().to_string())
        })
    };
    entry("https").or_else(|| entry("http"))
}

pub(super) fn proxy_url(raw: &str) -> Result<reqwest::Url, FetchError> {
    let with_scheme = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    reqwest::Url::parse(&with_scheme)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .ok_or_else(|| {
            FetchError::new(
                UsageErrorKind::Network,
                "The proxy must be an http:// or https:// address.",
            )
        })
}

pub(super) fn proxy_label(url: &reqwest::Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port_or_known_default() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    }
}

fn request_error(error: reqwest::Error, proxy: &str) -> String {
    let what = if error.is_timeout() {
        "timed out"
    } else if error.is_connect() {
        "could not connect"
    } else {
        "failed"
    };
    format!(
        "The request to api.anthropic.com through {proxy} {what}: {}",
        error.without_url()
    )
}

pub(super) async fn fetch_api(proxy: Option<&str>, keychain: Keychain, now_ms: u64) -> Result<Limits, FetchError> {
    let network = UsageErrorKind::Network;
    let proxy = proxy.ok_or_else(|| {
        FetchError::new(
            UsageErrorKind::NoProxy,
            "No proxy: set one in the plugin, HTTPS_PROXY or the system proxy settings.",
        )
    })?;
    let text = read_credentials(keychain).await?;
    let token = parse_access_token(&text, now_ms)?;
    let proxy = proxy_url(proxy)?;
    let label = proxy_label(&proxy);
    let proxy_setting = reqwest::Proxy::all(proxy)
        .map_err(|error| FetchError::new(network, format!("Invalid proxy {label}: {error}")))?;
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .proxy(proxy_setting)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Fuyu/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| {
            FetchError::new(
                network,
                format!("Could not create the HTTP client: {error}"),
            )
        })?;
    let response = client
        .get(USAGE_URL)
        .bearer_auth(token)
        .header("anthropic-beta", OAUTH_BETA)
        .send()
        .await
        .map_err(|error| FetchError::new(network, request_error(error, &label)))?;
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    if let Some(error) = status_error(status, retry_after.as_deref()) {
        return Err(error);
    }
    let body = response
        .text()
        .await
        .map_err(|error| FetchError::new(network, request_error(error, &label)))?;
    parse_api_usage(&body)
}

pub(super) fn status_error(status: u16, retry_after: Option<&str>) -> Option<FetchError> {
    match status {
        200..=299 => None,
        401 => Some(FetchError::new(
            UsageErrorKind::LoginRequired,
            "api.anthropic.com refused the login (HTTP 401).",
        )),
        403 => Some(FetchError::new(
            UsageErrorKind::Forbidden,
            "api.anthropic.com refused to show the usage (HTTP 403).",
        )),
        429 => Some(FetchError {
            retry_after: retry_after.and_then(parse_retry_after),
            ..FetchError::new(
                UsageErrorKind::RateLimited,
                "api.anthropic.com asked to slow down (HTTP 429).",
            )
        }),
        _ => Some(FetchError::new(
            UsageErrorKind::Http,
            format!("api.anthropic.com answered HTTP {status}."),
        )),
    }
}

pub(super) fn parse_retry_after(value: &str) -> Option<Duration> {
    value
        .trim()
        .parse::<u64>()
        .ok()
        .map(|seconds| Duration::from_secs(seconds).min(MAX_RETRY_AFTER))
}

fn window(value: Option<&Value>, keys: &[&str]) -> Option<UsageWindow> {
    let value = value?;
    let percent = keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_f64)
            .filter(|percent| percent.is_finite() && *percent >= 0.0)
    })?;
    Some(UsageWindow {
        percent: percent.min(100.0),
        resets_at: value.get("resets_at").and_then(reset_time),
    })
}

fn reset_time(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_string());
    }
    let number = value
        .as_f64()
        .filter(|number| number.is_finite() && *number > 0.0)?;
    let seconds = if number > 1e12 {
        number / 1000.0
    } else {
        number
    } as i64;
    Some(iso_from_unix_seconds(seconds))
}

pub(super) fn iso_from_unix_seconds(seconds: i64) -> String {
    let (days, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

pub(super) fn parse_api_usage(body: &str) -> Result<Limits, FetchError> {
    let invalid = |message: &str| FetchError::new(UsageErrorKind::InvalidResponse, message);
    let value: Value =
        serde_json::from_str(body).map_err(|_| invalid("The usage answer is not JSON."))?;
    let mut limits = Limits::default();
    for entry in value
        .get("limits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let slot = match entry.get("kind").and_then(Value::as_str) {
            Some("session") => &mut limits.five_hour,
            Some("weekly_all") => &mut limits.seven_day,
            _ => continue,
        };
        if slot.is_none() {
            *slot = window(Some(entry), &["percent", "utilization"]);
        }
    }
    limits.five_hour = limits
        .five_hour
        .or_else(|| window(value.get("five_hour"), &["utilization"]));
    limits.seven_day = limits
        .seven_day
        .or_else(|| window(value.get("seven_day"), &["utilization"]));
    limits.reset_credits = parse_cedar_ember(value.get("cedar_ember"));
    if limits.five_hour.is_none() && limits.seven_day.is_none() {
        return Err(invalid("The usage answer has no 5-hour or 7-day limit."));
    }
    Ok(limits)
}

fn valid_grant_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-'))
}

fn parse_grant_count(value: &Value) -> Option<u32> {
    let raw = value.as_u64()?;
    let count = u32::try_from(raw).ok()?;
    (count <= MAX_GRANT_RESETS).then_some(count)
}

fn parse_grant_time(value: &Value) -> Option<Option<i64>> {
    if value.is_null() {
        return Some(None);
    }
    if let Some(text) = value.as_str() {
        if text.trim().is_empty() {
            return Some(None);
        }
        return parse_timestamp_ms(text).map(Some);
    }
    if let Some(number) = value.as_f64().filter(|n| n.is_finite() && *n > 0.0) {
        let ms = if number > 1e12 { number } else { number * 1000.0 };
        return Some(Some(ms.round() as i64));
    }
    None
}

pub(super) fn parse_cedar_ember(value: Option<&Value>) -> Vec<ResetCredit> {
    let Some(block) = value.and_then(Value::as_object) else {
        return Vec::new();
    };
    if block.get("eligible").and_then(Value::as_bool).is_none() {
        return Vec::new();
    }
    let grants = match block.get("grants") {
        None | Some(Value::Null) => return Vec::new(),
        Some(Value::Array(items)) => items,
        Some(_) => return Vec::new(),
    };
    let mut seen = HashSet::new();
    let mut parsed = Vec::new();
    for item in grants {
        let Some(obj) = item.as_object() else {
            return Vec::new();
        };
        let Some(id) = obj.get("id").and_then(Value::as_str).filter(|id| valid_grant_id(id)) else {
            return Vec::new();
        };
        if !seen.insert(id.to_string()) {
            return Vec::new();
        }
        let Some(total) = obj.get("resets_total").and_then(parse_grant_count) else {
            return Vec::new();
        };
        let Some(left) = obj.get("resets_left").and_then(parse_grant_count) else {
            return Vec::new();
        };
        if left > total {
            return Vec::new();
        }
        let Some(expires_at) = obj.get("ends_at").map_or(Some(None), parse_grant_time) else {
            return Vec::new();
        };
        if obj.get("starts_at").is_some_and(|starts| parse_grant_time(starts).is_none()) {
            return Vec::new();
        }
        let paused = obj.get("paused").and_then(Value::as_bool).unwrap_or(false);
        if paused || left == 0 {
            continue;
        }
        parsed.push(ResetCredit {
            id: id.to_string(),
            remaining: left,
            total,
            expires_at,
            redeem_url: Some(CLAUDE_REDEEM_URL.to_string()),
        });
    }
    parsed.sort_by(|a, b| a.expires_at.cmp(&b.expires_at).then_with(|| a.id.cmp(&b.id)));
    parsed
}

pub(super) fn unix_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}
