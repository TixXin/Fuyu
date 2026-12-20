use fuyu_base::user_error::UserError;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::UsageSecret;
use super::plan_config::{self, ConfigKey};
use super::{UsageError, UsageErrorKind};
use crate::agent_status::parse_timestamp_ms;
use super::AgentUsage;
use crate::agent_status::usage::{UsageSource, UsageWindow};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_MS: i64 = 60_000;
const REFRESH_GAP_MS: i64 = 10_000;
const MONTH: &str = "month";
const MCP_MONTH: &str = "mcpMonth";
const WEEKLY_AFTER_MS: i64 = 12 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlanProvider {
    Glm,
    Kimi,
}

impl PlanProvider {
    pub(super) fn parse(name: &str) -> Result<Self, String> {
        match name {
            "glm" => Ok(Self::Glm),
            "kimi" => Ok(Self::Kimi),
            _ => Err(format!("Unknown coding plan provider {name}.")),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Glm => "glm",
            Self::Kimi => "kimi",
        }
    }

    fn url(self) -> &'static str {
        match self {
            Self::Glm => GlmPlatform::Bigmodel.url(),
            Self::Kimi => "https://api.kimi.com/coding/v1/usages",
        }
    }

    fn authorization(self, key: &str) -> String {
        match self {
            Self::Glm => key.to_string(),
            Self::Kimi => format!("Bearer {key}"),
        }
    }

    fn source(self) -> UsageSource {
        match self {
            Self::Glm => UsageSource::Glm,
            Self::Kimi => UsageSource::Kimi,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GlmPlatform {
    Bigmodel,
    Zai,
}

impl GlmPlatform {
    pub(super) fn parse(name: &str) -> Result<Self, String> {
        match name {
            "bigmodel" => Ok(Self::Bigmodel),
            "zai" => Ok(Self::Zai),
            _ => Err(format!("Unknown GLM platform {name}.")),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Bigmodel => "bigmodel",
            Self::Zai => "zai",
        }
    }

    fn url(self) -> &'static str {
        match self {
            Self::Bigmodel => "https://open.bigmodel.cn/api/monitor/usage/quota/limit",
            Self::Zai => plan_config::ZAI_QUOTA_URL,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct SavedKey {
    key: String,
    platform: Option<GlmPlatform>,
}

#[cfg(test)]
impl SavedKey {
    pub(crate) fn key(&self) -> &str {
        &self.key
    }
}

#[derive(Deserialize)]
struct Stored {
    key: String,
    platform: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanKeyState {
    pub saved: bool,
    pub platform: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct PlanWindows {
    pub(super) five_hour: Option<UsageWindow>,
    pub(super) seven_day: Option<UsageWindow>,
    pub(super) models: Vec<UsageWindow>,
    pub(super) plan: Option<String>,
}

fn error(kind: UsageErrorKind, message: impl Into<String>) -> UsageError {
    UsageError { kind, message: message.into() }
}

fn window(name: &str, used: f64, resets_at: Option<i64>) -> UsageWindow {
    UsageWindow { name: name.to_string(), used: used.clamp(0.0, 100.0), resets_at }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|number| number.is_finite())
}

fn integer(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.trim().parse().ok())
}

fn percent(value: &Value) -> Option<f64> {
    number(value).map(|used| if used > 0.0 && used < 1.0 { used * 100.0 } else { used })
}

fn keep_tightest(slot: &mut Option<UsageWindow>, candidate: UsageWindow) {
    if slot.as_ref().is_none_or(|known| candidate.used > known.used) {
        *slot = Some(candidate);
    }
}

pub(super) fn parse_glm(text: &str, now: i64) -> Result<PlanWindows, UsageError> {
    let invalid = || error(UsageErrorKind::InvalidResponse, "GLM answered with something other than its usage.");
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid())?;
    let code = integer(&answer["code"]);
    if answer["success"] == Value::Bool(false) || code.is_some_and(|code| code != 200 && code != 0) {
        let message = answer["msg"].as_str().unwrap_or("GLM refused the request.").to_string();
        return Err(error(UsageErrorKind::Forbidden, message));
    }
    let limits = answer["data"]["limits"].as_array().ok_or_else(invalid)?;
    let mut windows = PlanWindows {
        plan: answer["data"]["level"].as_str().filter(|level| !level.is_empty()).map(|level| format!("GLM Coding {}", capitalize(level))),
        ..PlanWindows::default()
    };
    for limit in limits {
        let Some(used) = percent(&limit["percentage"]) else { continue };
        let resets_at = integer(&limit["nextResetTime"]).filter(|at| *at > 0);
        let weekly_by_reset = resets_at.is_some_and(|at| at.saturating_sub(now) > WEEKLY_AFTER_MS);
        match (limit["type"].as_str(), integer(&limit["unit"])) {
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), Some(3)) => keep_tightest(&mut windows.five_hour, window("", used, resets_at)),
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), Some(6)) => keep_tightest(&mut windows.seven_day, window("", used, resets_at)),
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), None) if weekly_by_reset => keep_tightest(&mut windows.seven_day, window("", used, resets_at)),
            (Some("TOKENS_LIMIT" | "CREDIT_LIMIT"), None) => keep_tightest(&mut windows.five_hour, window("", used, resets_at)),
            (Some("TIME_LIMIT"), Some(5)) => windows.models.push(window(MCP_MONTH, used, resets_at)),
            _ => {}
        }
    }
    Ok(windows)
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn kimi_old_percent(detail: &Value) -> Option<f64> {
    let limit = number(&detail["limit"]).filter(|limit| *limit > 0.0)?;
    let used = number(&detail["used"]).or_else(|| Some(limit - number(&detail["remaining"])?))?;
    Some(used / limit * 100.0)
}

pub(super) fn parse_kimi(text: &str) -> Result<PlanWindows, UsageError> {
    let invalid = || error(UsageErrorKind::InvalidResponse, "Kimi answered with something other than its usage.");
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid())?;
    let mut windows = PlanWindows::default();
    let usages = &answer["usages"];
    if usages.is_object() {
        let quota = |key: &str, name: &str| {
            let ratio = number(&usages[key]["used_ratio"])?;
            let used = (ratio * 100.0).ceil();
            Some(window(name, used, usages[key]["reset_time"].as_str().and_then(parse_timestamp_ms)))
        };
        windows.five_hour = quota("limit_5h", "");
        windows.seven_day = quota("limit_7d", "");
        windows.models.extend(quota("limit_month_total", MONTH));
    } else {
        let reset = |detail: &Value| detail["resetTime"].as_str().and_then(parse_timestamp_ms);
        if let Some(used) = kimi_old_percent(&answer["usage"]) {
            windows.seven_day = Some(window("", used, reset(&answer["usage"])));
        }
        for limit in answer["limits"].as_array().into_iter().flatten() {
            let minutes = number(&limit["window"]["duration"]).filter(|_| limit["window"]["timeUnit"] == "TIME_UNIT_MINUTE");
            if minutes == Some(300.0) {
                if let Some(used) = kimi_old_percent(&limit["detail"]) {
                    windows.five_hour = Some(window("", used, reset(&limit["detail"])));
                }
            }
        }
    }
    if windows.five_hour.is_none() && windows.seven_day.is_none() && windows.models.is_empty() {
        return Err(invalid());
    }
    Ok(windows)
}

pub(super) fn status_error(provider: PlanProvider, status: u16) -> Option<UsageError> {
    let name = if provider == PlanProvider::Glm { "GLM" } else { "Kimi" };
    match status {
        200..=299 => None,
        401 => Some(error(UsageErrorKind::LoginRequired, format!("{name} did not accept the API key."))),
        403 | 404 => Some(error(UsageErrorKind::Forbidden, format!("{name} found no coding plan for this API key (HTTP {status})."))),
        429 => Some(error(UsageErrorKind::RateLimited, format!("{name} asked to slow down."))),
        _ => Some(error(UsageErrorKind::Http, format!("{name} answered HTTP {status}."))),
    }
}

async fn fetch(provider: PlanProvider, url: &str, key: &str, now: i64) -> Result<PlanWindows, UsageError> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|failure| error(UsageErrorKind::Network, format!("Could not set up the request: {failure}")))?;
    let response = client
        .get(url)
        .header(reqwest::header::AUTHORIZATION, provider.authorization(key))
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|failure| error(UsageErrorKind::Network, format!("The request to {url} failed: {}", failure.without_url())))?;
    if let Some(failure) = status_error(provider, response.status().as_u16()) {
        return Err(failure);
    }
    let text = response.text().await.map_err(|failure| error(UsageErrorKind::Network, format!("Reading the answer failed: {failure}")))?;
    match provider {
        PlanProvider::Glm => parse_glm(&text, now),
        PlanProvider::Kimi => parse_kimi(&text),
    }
}

pub(super) fn decode_saved(provider: PlanProvider, text: &str) -> Option<SavedKey> {
    let saved = match serde_json::from_str::<Stored>(text) {
        Ok(stored) => SavedKey { key: stored.key, platform: stored.platform.and_then(|name| GlmPlatform::parse(&name).ok()) },
        Err(_) if !text.trim_start().starts_with('{') => SavedKey { key: text.to_string(), platform: None },
        Err(_) => return None,
    };
    let platform = (provider == PlanProvider::Glm).then(|| saved.platform.unwrap_or(GlmPlatform::Bigmodel));
    (!saved.key.trim().is_empty()).then_some(SavedKey { platform, ..saved })
}

fn encode_saved(provider: PlanProvider, key: &str, platform: Option<GlmPlatform>) -> String {
    match provider {
        PlanProvider::Glm => json!({ "key": key, "platform": platform.unwrap_or(GlmPlatform::Bigmodel).id() }).to_string(),
        PlanProvider::Kimi => key.to_string(),
    }
}

pub(crate) fn read_key_with(
    provider: PlanProvider,
    now: i64,
    read_secret: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<Option<SavedKey>, UserError> {
    super::read_cached_secret(
        cache(),
        provider,
        now,
        |slot| (slot.generation, slot.missing_key_at),
        |slot, missing| slot.missing_key_at = missing,
        || Ok(read_secret()?.and_then(|text| decode_saved(provider, &text))),
    )
}

fn read_key(provider: PlanProvider) -> Result<Option<SavedKey>, UserError> {
    read_key_with(provider, now_ms(), || {
        crate::shell_hooks::current().read_usage_secret(UsageSecret::Plan, provider.id())
    })
}

pub(crate) fn save_key_with(
    provider: PlanProvider,
    key: &str,
    platform: Option<&str>,
    read_secret: impl FnOnce() -> Result<Option<String>, UserError>,
    save_secret: impl FnOnce(&str) -> Result<(), UserError>,
    delete_secret: impl FnOnce() -> Result<(), UserError>,
) -> Result<bool, UserError> {
    let platform = platform.map(GlmPlatform::parse).transpose()?;
    let key = key.trim();
    invalidate_cache(provider);
    if key.is_empty() {
        if let (PlanProvider::Glm, Some(platform)) = (provider, platform) {
            let Some(saved) = read_secret()?.and_then(|text| decode_saved(provider, &text)) else {
                invalidate_cache(provider);
                return Ok(false);
            };
            save_secret(&encode_saved(provider, &saved.key, Some(platform)))?;
            invalidate_cache(provider);
            return Ok(true);
        }
        delete_secret()?;
        invalidate_cache(provider);
        return Ok(false);
    }
    if key.chars().any(char::is_whitespace) || key.len() > 512 {
        return Err(UserError::new("planUsage.key", "That does not look like an API key."));
    }
    save_secret(&encode_saved(provider, key, platform))?;
    invalidate_cache(provider);
    Ok(true)
}

pub fn save_key(provider: PlanProvider, key: &str, platform: Option<&str>) -> Result<bool, UserError> {
    let hooks = crate::shell_hooks::current();
    save_key_with(
        provider,
        key,
        platform,
        || hooks.read_usage_secret(UsageSecret::Plan, provider.id()),
        |secret| hooks.save_usage_secret(UsageSecret::Plan, provider.id(), secret),
        || hooks.delete_usage_secret(UsageSecret::Plan, provider.id()),
    )
}

pub(crate) fn has_key_with(
    provider: PlanProvider,
    now: i64,
    read_secret: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<bool, UserError> {
    read_key_with(provider, now, read_secret).map(|key| key.is_some())
}

pub fn has_key(provider: PlanProvider) -> Result<bool, UserError> {
    has_key_with(provider, now_ms(), || {
        crate::shell_hooks::current().read_usage_secret(UsageSecret::Plan, provider.id())
    })
}

pub fn key_state(provider: PlanProvider) -> Result<PlanKeyState, UserError> {
    let saved = read_key(provider)?;
    Ok(PlanKeyState { saved: saved.is_some(), platform: saved.and_then(|saved| saved.platform).map(|platform| platform.id().to_string()) })
}

pub fn has_config_key(provider: PlanProvider) -> bool {
    plan_config::find(provider).is_some()
}

fn choose(provider: PlanProvider, saved: Option<SavedKey>, found: impl FnOnce() -> Option<ConfigKey>) -> Option<(String, &'static str)> {
    saved
        .map(|saved| (saved.key, saved.platform.map_or_else(|| provider.url(), GlmPlatform::url)))
        .or_else(|| found().map(|found| (found.key, found.url.unwrap_or_else(|| provider.url()))))
}

pub(super) fn fingerprint(url: &str, key: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    hasher.update(b"\n");
    hasher.update(key.as_bytes());
    hasher.finalize().into()
}

#[derive(Clone)]
struct CachedEntry {
    asked_at: i64,
    print: Option<[u8; 32]>,
    usage: AgentUsage,
}

#[derive(Default)]
struct ProviderCache {
    generation: u64,
    entry: Option<CachedEntry>,
    missing_key_at: Option<i64>,
}

fn cache() -> &'static Mutex<HashMap<PlanProvider, ProviderCache>> {
    static CACHE: OnceLock<Mutex<HashMap<PlanProvider, ProviderCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn invalidate_cache(provider: PlanProvider) {
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(provider).or_default();
    slot.generation = slot.generation.wrapping_add(1);
    slot.entry = None;
    slot.missing_key_at = None;
}

fn current_fingerprint(provider: PlanProvider) -> Option<[u8; 32]> {
    let saved = read_key(provider).ok().flatten();
    choose(provider, saved, || plan_config::find(provider)).map(|(key, url)| fingerprint(url, &key))
}

pub(super) fn cached_with(
    provider: PlanProvider,
    now: i64,
    current_print: impl FnOnce() -> Option<[u8; 32]>,
) -> Option<AgentUsage> {
    let (generation, entry) = {
        let guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        let slot = guard.get(&provider)?;
        (slot.generation, slot.entry.clone()?)
    };
    let valid_age = super::is_cache_fresh(now, entry.asked_at, entry.usage.updated_at, true);
    let valid_error = !super::is_credential_error(entry.usage.error.as_ref());
    let valid_key = match entry.print {
        Some(expected) => current_print() == Some(expected),
        None => true,
    };
    if !valid_age || !valid_error || !valid_key {
        let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = guard.get_mut(&provider) {
            if slot.generation == generation {
                slot.entry = None;
            }
        }
        return None;
    }
    Some(entry.usage)
}

pub(super) fn cached(provider: PlanProvider) -> Option<AgentUsage> {
    cached_with(provider, now_ms(), || current_fingerprint(provider))
}

#[cfg(test)]
pub(crate) fn set_cache_for_test(provider: PlanProvider, usage: Option<AgentUsage>) {
    set_cache_entry_for_test(provider, now_ms(), None, usage);
}

#[cfg(test)]
pub(super) fn set_cache_entry_for_test(
    provider: PlanProvider,
    asked_at: i64,
    print: Option<[u8; 32]>,
    usage: Option<AgentUsage>,
) {
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(provider).or_default();
    slot.generation = slot.generation.wrapping_add(1);
    slot.entry = usage.map(|usage| CachedEntry { asked_at, print, usage });
    slot.missing_key_at = None;
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn empty(provider: PlanProvider) -> AgentUsage {
    AgentUsage { updated_at: None, five_hour: None, seven_day: None, models: Vec::new(), plan: None, source: provider.source(), error: None, reset_credits: Vec::new() }
}

pub(super) async fn read(provider: PlanProvider, refresh: bool) -> AgentUsage {
    let now = now_ms();
    let (generation, previous) = {
        let guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        guard.get(&provider).map_or((0, None), |slot| (slot.generation, slot.entry.clone()))
    };
    if let Some(entry) = &previous {
        if now - entry.asked_at < if refresh { REFRESH_GAP_MS } else { CACHE_MS } {
            return entry.usage.clone();
        }
    }
    let saved = match tokio::task::spawn_blocking(move || read_key(provider)).await {
        Ok(result) => result,
        Err(error) => Err(UserError::new("internal", "Something went wrong inside the island.").detail(error)),
    };
    let failed = saved.as_ref().err().map(ToString::to_string);
    let chosen = choose(provider, saved.ok().flatten(), || plan_config::find(provider));
    let print = chosen.as_ref().map(|(key, url)| fingerprint(url, key));
    let previous = previous.filter(|entry| entry.print == print);
    let usage = match chosen {
        None => {
            let message = failed.unwrap_or_else(|| "No API key saved or found in the Claude Code settings.".to_string());
            AgentUsage { error: Some(error(UsageErrorKind::NoCredentials, message)), ..empty(provider) }
        }
        Some((key, url)) => match fetch(provider, url, &key, now).await {
            Ok(windows) => AgentUsage {
                updated_at: Some(now),
                five_hour: windows.five_hour,
                seven_day: windows.seven_day,
                models: windows.models,
                plan: windows.plan,
                ..empty(provider)
            },
            Err(failure) => {
                let base = if super::is_credential_error(Some(&failure)) {
                    empty(provider)
                } else {
                    previous.map(|entry| entry.usage).unwrap_or_else(|| empty(provider))
                };
                AgentUsage { error: Some(failure), ..base }
            }
        },
    };
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(provider).or_default();
    if slot.generation == generation {
        slot.entry = Some(CachedEntry {
            asked_at: now,
            print,
            usage: usage.clone(),
        });
    }
    usage
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glm_windows_are_told_apart_by_type_unit_and_number() {
        let text = r#"{"code":200,"success":true,"data":{"level":"pro","limits":[
            {"type":"TIME_LIMIT","unit":5,"number":1,"usage":100,"currentValue":12,"percentage":12,"nextResetTime":1781345721976},
            {"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":41,"nextResetTime":1778753640304},
            {"type":"TOKENS_LIMIT","unit":6,"number":1,"percentage":7}]}}"#;
        let windows = parse_glm(text, 1_778_750_000_000).expect("usage");
        assert_eq!(windows.five_hour, Some(window("", 41.0, Some(1_778_753_640_304))));
        assert_eq!(windows.seven_day, Some(window("", 7.0, None)));
        assert_eq!(windows.models, vec![window(MCP_MONTH, 12.0, Some(1_781_345_721_976))]);
        assert_eq!(windows.plan.as_deref(), Some("GLM Coding Pro"));
    }

    #[test]
    fn glm_without_a_coding_plan_says_so() {
        let failure = parse_glm(r#"{"code":500,"msg":"当前用户不存在coding plan","success":false}"#, 0).expect_err("refused");
        assert_eq!(failure.kind, UsageErrorKind::Forbidden);
        assert_eq!(failure.message, "当前用户不存在coding plan");
        assert_eq!(parse_glm(r#"{"code":"1001","msg":"no plan"}"#, 0).expect_err("string code").kind, UsageErrorKind::Forbidden);
        assert_eq!(parse_glm("<html>", 0).expect_err("not json").kind, UsageErrorKind::InvalidResponse);
    }

    #[test]
    fn glm_accepts_string_numbers_fractions_credit_rows_and_missing_units() {
        let now = 1_800_000_000_000_i64;
        let text = format!(
            r#"{{"code":"200","data":{{"limits":[
            {{"type":"TOKENS_LIMIT","unit":"3","number":"5","percentage":"0.35","nextResetTime":"{five}"}},
            {{"type":"CREDIT_LIMIT","unit":6,"percentage":0.2,"nextResetTime":{week}}},
            {{"type":"TIME_LIMIT","unit":"5","percentage":"12"}}]}}}}"#,
            five = now + 3_600_000,
            week = now + 5 * 86_400_000
        );
        let windows = parse_glm(&text, now).expect("usage");
        assert_eq!(windows.five_hour.as_ref().map(|w| (w.used.round(), w.resets_at)), Some((35.0, Some(now + 3_600_000))));
        assert_eq!(windows.seven_day.as_ref().map(|w| w.used.round()), Some(20.0));
        assert_eq!(windows.models, vec![window(MCP_MONTH, 12.0, None)]);

        let no_unit = format!(
            r#"{{"code":200,"data":{{"limits":[
            {{"type":"TOKENS_LIMIT","percentage":40,"nextResetTime":{soon}}},
            {{"type":"TOKENS_LIMIT","percentage":"0.6","nextResetTime":{later}}},
            {{"type":"CREDIT_LIMIT","unit":3,"percentage":55}}]}}}}"#,
            soon = now + 2 * 3_600_000,
            later = now + 13 * 3_600_000
        );
        let windows = parse_glm(&no_unit, now).expect("usage");
        assert_eq!(windows.five_hour.as_ref().map(|w| w.used), Some(55.0));
        assert_eq!(windows.seven_day.as_ref().map(|w| w.used.round()), Some(60.0));
        assert_eq!(windows.seven_day.and_then(|w| w.resets_at), Some(now + 13 * 3_600_000));
    }

    #[test]
    fn saved_glm_keys_carry_their_platform_and_old_bare_keys_mean_bigmodel() {
        let legacy = decode_saved(PlanProvider::Glm, "id.secret").expect("legacy");
        assert_eq!(legacy, SavedKey { key: "id.secret".into(), platform: Some(GlmPlatform::Bigmodel) });
        let zai = decode_saved(PlanProvider::Glm, &encode_saved(PlanProvider::Glm, "zai-key", Some(GlmPlatform::Zai))).expect("zai");
        assert_eq!(zai, SavedKey { key: "zai-key".into(), platform: Some(GlmPlatform::Zai) });
        assert_eq!(choose(PlanProvider::Glm, Some(zai), || None), Some(("zai-key".into(), plan_config::ZAI_QUOTA_URL)));
        assert_eq!(choose(PlanProvider::Glm, Some(legacy), || None), Some(("id.secret".into(), GlmPlatform::Bigmodel.url())));
        assert_eq!(encode_saved(PlanProvider::Kimi, "sk-kimi", None), "sk-kimi");
        assert_eq!(decode_saved(PlanProvider::Kimi, "sk-kimi"), Some(SavedKey { key: "sk-kimi".into(), platform: None }));
        assert_eq!(decode_saved(PlanProvider::Glm, r#"{"broken""#), None);
        assert!(GlmPlatform::parse("openai").is_err());
        assert_ne!(fingerprint(GlmPlatform::Zai.url(), "k"), fingerprint(GlmPlatform::Bigmodel.url(), "k"));
    }

    #[test]
    fn kimi_quota_answers_round_up_and_read_string_ratios() {
        let text = r#"{"goods_version":2,"usages":{
            "limit_5h":{"used_ratio":0.301,"reset_time":"2026-09-11T18:00:00Z"},
            "limit_month_total":{"used_ratio":"0.4","reset_time":"2026-10-01T00:00:00Z"}}}"#;
        let windows = parse_kimi(text).expect("usage");
        assert_eq!(windows.five_hour.as_ref().map(|window| window.used), Some(31.0));
        assert!(windows.five_hour.as_ref().is_some_and(|window| window.resets_at.is_some()));
        assert_eq!(windows.seven_day, None);
        assert_eq!(windows.models.iter().map(|window| (window.name.as_str(), window.used)).collect::<Vec<_>>(), vec![(MONTH, 40.0)]);
    }

    #[test]
    fn kimi_older_answers_use_used_or_remaining_against_the_limit() {
        let text = r#"{"usage":{"used":"40","limit":"1000","resetTime":"2026-09-17T00:00:00Z"},
            "limits":[{"window":{"duration":300,"timeUnit":"TIME_UNIT_MINUTE"},"detail":{"remaining":"75","limit":"100"}}]}"#;
        let windows = parse_kimi(text).expect("usage");
        assert_eq!(windows.seven_day.as_ref().map(|window| window.used), Some(4.0));
        assert_eq!(windows.five_hour.as_ref().map(|window| window.used), Some(25.0));
        assert_eq!(parse_kimi(r#"{"usage":{"limit":"0"}}"#).expect_err("nothing").kind, UsageErrorKind::InvalidResponse);
    }

    #[test]
    fn statuses_name_what_is_wrong_with_the_key() {
        assert!(status_error(PlanProvider::Kimi, 200).is_none());
        assert_eq!(status_error(PlanProvider::Kimi, 401).map(|failure| failure.kind), Some(UsageErrorKind::LoginRequired));
        assert_eq!(status_error(PlanProvider::Kimi, 404).map(|failure| failure.kind), Some(UsageErrorKind::Forbidden));
        assert_eq!(status_error(PlanProvider::Glm, 429).map(|failure| failure.kind), Some(UsageErrorKind::RateLimited));
        assert_eq!(status_error(PlanProvider::Glm, 502).map(|failure| failure.kind), Some(UsageErrorKind::Http));
        assert_eq!(PlanProvider::Glm.authorization("id.secret"), "id.secret");
        assert_eq!(PlanProvider::Kimi.authorization("sk-kimi"), "Bearer sk-kimi");
        assert!(PlanProvider::parse("qwen").is_err());
    }

    #[test]
    fn a_saved_key_wins_over_the_claude_code_settings() {
        let found = || Some(ConfigKey { key: "from-settings".into(), url: Some("https://api.z.ai/quota") });
        let saved = SavedKey { key: "saved".into(), platform: Some(GlmPlatform::Bigmodel) };
        assert_eq!(choose(PlanProvider::Glm, Some(saved), found), Some(("saved".into(), PlanProvider::Glm.url())));
        assert_eq!(choose(PlanProvider::Glm, None, found), Some(("from-settings".into(), "https://api.z.ai/quota")));
        let kimi = || Some(ConfigKey { key: "sk".into(), url: None });
        assert_eq!(choose(PlanProvider::Kimi, None, kimi), Some(("sk".into(), PlanProvider::Kimi.url())));
        assert_eq!(choose(PlanProvider::Kimi, None, || None), None);
    }
}
