use std::{
    fs,
    io::Read,
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use reqwest::header::{HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT};
use serde_json::Value;

use super::{
    codex_usage,
    sessions::parse_timestamp_ms,
    usage::{AgentUsage, ResetCredit, UsageSource, UsageWindow},
};

const DEFAULT_BASE_URL: &str = "https://chatgpt.com/backend-api";
const CODEX_REDEEM_URL: &str = "https://chatgpt.com/codex/settings/usage";
const MAX_FILE_BYTES: u64 = 64 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const REFRESH_MIN_GAP: Duration = Duration::from_secs(30);
const ERROR_BACKOFF: Duration = Duration::from_secs(15 * 60);
const SHORT_SECONDS: i64 = 6 * 60 * 60;
const DAY_SECONDS: i64 = 24 * 60 * 60;
const MONTH_SECONDS: i64 = 10 * 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexAuth {
    pub access_token: String,
    pub account_id: Option<String>,
}

#[derive(Default)]
struct OAuthCache {
    usage: Option<AgentUsage>,
    last_ok: Option<Instant>,
    error_until: Option<Instant>,
}

fn cache() -> &'static Mutex<OAuthCache> {
    static CACHE: OnceLock<Mutex<OAuthCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(OAuthCache::default()))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn read_bounded(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= MAX_FILE_BYTES).then_some(text)
}

pub fn parse_auth_json(text: &str) -> Option<CodexAuth> {
    let root = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}').trim()).ok()?;
    let tokens = root.get("tokens").filter(|value| value.is_object()).unwrap_or(&root);
    let access_token = tokens["access_token"]
        .as_str()
        .or_else(|| tokens["accessToken"].as_str())
        .map(str::trim)
        .filter(|token| !token.is_empty() && token.bytes().all(|byte| (0x21..=0x7e).contains(&byte)))?
        .to_string();
    let account_id = tokens["account_id"]
        .as_str()
        .or_else(|| tokens["accountId"].as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| (0x21..=0x7e).contains(&byte)))
        .map(str::to_string);
    Some(CodexAuth { access_token, account_id })
}

fn strip_toml_inline_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_double {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '#' && !in_single && !in_double {
            return &line[..index];
        }
    }
    line
}

fn is_local_http(url: &reqwest::Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

fn chatgpt_base_url(config_toml: &str) -> Option<&str> {
    for raw_line in config_toml.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = strip_toml_inline_comment(trimmed).trim();
        let Some((key, value)) = cleaned.split_once('=') else {
            continue;
        };
        if key.trim() != "chatgpt_base_url" {
            continue;
        }
        let value = value.trim();
        let unquoted = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')))
            .unwrap_or(value)
            .trim();
        if !unquoted.is_empty() {
            return Some(unquoted);
        }
    }
    None
}

fn resolve_base_url(config_toml: Option<&str>) -> Option<String> {
    let Some(address) = config_toml.and_then(chatgpt_base_url) else {
        return Some(DEFAULT_BASE_URL.to_string());
    };
    let address = address.trim_end_matches('/');
    let url = reqwest::Url::parse(address).ok()?;
    ((url.scheme() == "https" && url.host_str().is_some()) || is_local_http(&url)).then(|| address.to_string())
}

fn parse_time_field(value: &Value) -> Option<i64> {
    if let Some(secs) = value.as_i64().filter(|secs| *secs > 0) {
        return Some(if secs > 1_000_000_000_000 { secs } else { secs * 1000 });
    }
    if let Some(secs) = value.as_f64().filter(|secs| secs.is_finite() && *secs > 0.0) {
        return Some(if secs > 1e12 { secs.round() as i64 } else { (secs * 1000.0).round() as i64 });
    }
    value.as_str().and_then(parse_timestamp_ms)
}

fn parse_window(value: &Value, name: &str, now_ms: i64) -> Option<(Option<i64>, UsageWindow)> {
    let used = value["used_percent"].as_f64().filter(|used| used.is_finite())?;
    let resets_at = parse_time_field(&value["reset_at"])
        .or_else(|| parse_time_field(&value["resets_at"]))
        .or_else(|| {
            value["reset_after_seconds"]
                .as_i64()
                .or_else(|| value["resets_in_seconds"].as_i64())
                .filter(|secs| *secs >= 0)
                .map(|secs| now_ms + secs * 1000)
        });
    let seconds = value["limit_window_seconds"]
        .as_i64()
        .or_else(|| value["window_minutes"].as_i64().map(|minutes| minutes * 60));
    Some((
        seconds,
        UsageWindow {
            name: name.to_string(),
            used: used.clamp(0.0, 100.0),
            resets_at,
        },
    ))
}

fn plan_label(plan: &str) -> Option<String> {
    let mut chars = plan.trim().chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

pub fn parse_wham_usage(text: &str, now_ms: i64) -> Option<AgentUsage> {
    let root = serde_json::from_str::<Value>(text).ok()?;
    let mut usage = AgentUsage {
        updated_at: Some(now_ms),
        five_hour: None,
        seven_day: None,
        models: Vec::new(),
        plan: root["plan_type"].as_str().and_then(plan_label),
        source: UsageSource::Codex,
        error: None,
        reset_credits: Vec::new(),
    };
    let rate_limit = &root["rate_limit"];
    for (slot, fallback_short) in [("primary_window", true), ("secondary_window", false)] {
        let Some((seconds, mut limit)) = parse_window(&rate_limit[slot], "", now_ms) else {
            continue;
        };
        match seconds {
            Some(secs) if secs > MONTH_SECONDS => {
                limit.name = "month".to_string();
                usage.models.push(limit);
            }
            Some(secs) if secs > DAY_SECONDS => {
                usage.seven_day.get_or_insert(limit);
            }
            Some(secs) if secs > SHORT_SECONDS => {
                limit.name = "day".to_string();
                if usage.five_hour.is_none() {
                    usage.five_hour = Some(limit);
                } else {
                    usage.models.push(limit);
                }
            }
            Some(_) => {
                usage.five_hour.get_or_insert(limit);
            }
            None => {
                let target = if fallback_short { &mut usage.five_hour } else { &mut usage.seven_day };
                target.get_or_insert(limit);
            }
        }
    }
    if let Some(extras) = root["additional_rate_limits"].as_array() {
        for extra in extras {
            let label = extra["limit_name"]
                .as_str()
                .or_else(|| extra["metered_feature"].as_str())
                .map(str::trim)
                .filter(|name| !name.is_empty());
            let Some(label) = label else {
                continue;
            };
            let inner = &extra["rate_limit"];
            if let Some((_, limit)) = parse_window(&inner["primary_window"], label, now_ms) {
                usage.models.push(limit);
            }
        }
    }
    (usage.five_hour.is_some() || usage.seven_day.is_some() || !usage.models.is_empty())
        .then_some(usage)
}

pub fn parse_wham_reset_credits(text: &str, now_ms: i64) -> Vec<ResetCredit> {
    let Ok(root) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(credits) = root["credits"].as_array() {
        for (index, item) in credits.iter().enumerate() {
            let status = item["status"].as_str().unwrap_or_default();
            if !status.eq_ignore_ascii_case("available") {
                continue;
            }
            let expires_at = parse_time_field(&item["expires_at"]);
            if expires_at.is_some_and(|exp| exp <= now_ms) {
                continue;
            }
            let id = item["id"]
                .as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("codex-credit-{}", index + 1));
            out.push(ResetCredit {
                id,
                remaining: 1,
                total: 1,
                expires_at,
                redeem_url: Some(CODEX_REDEEM_URL.to_string()),
            });
        }
        out.sort_by(|a, b| a.expires_at.cmp(&b.expires_at).then_with(|| a.id.cmp(&b.id)));
        return out;
    }
    if let Some(count) = root["available_count"].as_u64().and_then(|c| u32::try_from(c).ok()) {
        if count > 0 {
            out.push(ResetCredit {
                id: "codex-banked".to_string(),
                remaining: count,
                total: count,
                expires_at: None,
                redeem_url: Some(CODEX_REDEEM_URL.to_string()),
            });
        }
    }
    out
}

pub fn merge_codex_usage(local: Option<AgentUsage>, oauth: Option<AgentUsage>) -> Option<AgentUsage> {
    match (local, oauth) {
        (Some(local), Some(oauth)) => {
            let oauth_newer = oauth.updated_at.unwrap_or(0) >= local.updated_at.unwrap_or(0);
            if oauth_newer {
                Some(AgentUsage {
                    plan: oauth.plan.or(local.plan),
                    ..oauth
                })
            } else {
                Some(AgentUsage {
                    reset_credits: if oauth.reset_credits.is_empty() {
                        local.reset_credits
                    } else {
                        oauth.reset_credits
                    },
                    ..local
                })
            }
        }
        (local, oauth) => local.or(oauth),
    }
}

fn build_client(
    base: &str,
    apply_proxy: impl FnOnce(reqwest::ClientBuilder) -> Option<reqwest::ClientBuilder>,
) -> Option<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none());
    let direct = reqwest::Url::parse(base).is_ok_and(|url| is_local_http(&url));
    let builder = if direct { builder.no_proxy() } else { apply_proxy(builder)? };
    builder.build().ok()
}

async fn get_wham(client: &reqwest::Client, url: &str, auth: &CodexAuth) -> Option<String> {
    let mut bearer = HeaderValue::from_str(&format!("Bearer {}", auth.access_token)).ok()?;
    bearer.set_sensitive(true);
    let mut request = client
        .get(url)
        .header(ACCEPT, "application/json")
        .header(USER_AGENT, "Codex Desktop")
        .header("originator", "Codex Desktop")
        .header(AUTHORIZATION, bearer);
    if let Some(account_id) = &auth.account_id {
        if let Ok(header) = HeaderValue::from_str(account_id) {
            request = request.header("ChatGPT-Account-ID", header);
        }
    }
    let response = request.send().await.ok()?;
    response.status().is_success().then_some(response.text().await.ok()?)
}

pub async fn read(home_dir: &Path, force: bool) -> Option<AgentUsage> {
    let now_instant = Instant::now();
    {
        let guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        if guard.error_until.is_some_and(|until| until > now_instant) {
            return guard.usage.clone();
        }
        let ttl = if force { REFRESH_MIN_GAP } else { CACHE_TTL };
        if guard.last_ok.is_some_and(|at| now_instant.saturating_duration_since(at) < ttl) {
            return guard.usage.clone();
        }
    }
    let home = home_dir.to_path_buf();
    let loaded = tokio::task::spawn_blocking(move || {
        let codex_dir = codex_usage::codex_home(&home);
        let auth = read_bounded(&codex_dir.join("auth.json")).as_deref().and_then(parse_auth_json)?;
        let base = resolve_base_url(read_bounded(&codex_dir.join("config.toml")).as_deref())?;
        Some((auth, base))
    })
    .await
    .ok()
    .flatten();
    let (auth, base) = loaded?;
    let client = build_client(&base, super::env::apply_codex_proxy)?;
    let now = now_ms();
    let usage_body = get_wham(&client, &format!("{base}/wham/usage"), &auth).await;
    let Some(mut usage) = usage_body.as_deref().and_then(|body| parse_wham_usage(body, now)) else {
        let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        guard.error_until = Some(Instant::now() + ERROR_BACKOFF);
        return guard.usage.clone();
    };
    if let Some(credits_body) = get_wham(&client, &format!("{base}/wham/rate-limit-reset-credits"), &auth).await {
        usage.reset_credits = parse_wham_reset_credits(&credits_body, now);
    }
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    guard.usage = Some(usage.clone());
    guard.last_ok = Some(Instant::now());
    guard.error_until = None;
    Some(usage)
}

pub async fn read_merged(home_dir: &Path, ask_openai: bool, force: bool) -> Result<Option<AgentUsage>, String> {
    let local_home = home_dir.to_path_buf();
    let local = tokio::task::spawn_blocking(move || codex_usage::read_usage(&local_home))
        .await
        .map_err(|error| format!("Failed to join the Codex usage task: {error}"))?;
    if !ask_openai {
        return Ok(local);
    }
    let oauth = read(home_dir, force).await;
    Ok(merge_codex_usage(local, oauth))
}

#[cfg(test)]
#[path = "codex_oauth_usage_tests.rs"]
mod tests;
