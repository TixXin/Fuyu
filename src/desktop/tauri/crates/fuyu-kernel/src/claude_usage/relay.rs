use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{DshWallet, HoverUsage, UsageError, UsageErrorKind};
use fuyu_base::user_error::UserError;

const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_MS: i64 = 5 * 60_000;
const REFRESH_GAP_MS: i64 = 10_000;
const CENTS: f64 = 100.0;
pub(super) const MAX_CHUNK_UTF16_BYTES: usize = 2048;
const CHUNK_MANIFEST_VERSION: u32 = 1;
const MAX_CHUNKS: usize = 32;
const MAX_KEY_BYTES: usize = 512;
const MAX_SUB2API_SECRET_BYTES: usize = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelayProvider {
    OpenRouter,
    NewApi,
    Sub2Api,
}

impl RelayProvider {
    pub(super) fn parse(name: &str) -> Result<Self, UserError> {
        match name {
            "openrouter" => Ok(Self::OpenRouter),
            "newapi" => Ok(Self::NewApi),
            "sub2api" => Ok(Self::Sub2Api),
            _ => Err(UserError::new("relayBalance.provider", "Unknown relay provider.").detail(name)),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::NewApi => "newapi",
            Self::Sub2Api => "sub2api",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter",
            Self::NewApi => "New API",
            Self::Sub2Api => "Sub2API",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayKeyState {
    pub saved: bool,
    pub url: Option<String>,
    pub has_refresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Stored {
    pub(crate) key: String,
    pub(crate) url: Option<String>,
    #[serde(default)]
    pub(crate) refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct ChunkManifest {
    #[serde(rename = "__fuyu_chunked__")]
    version: u32,
    chunks: usize,
}

pub trait SecretStore {
    fn get(&self, account: &str) -> Result<Option<String>, UserError>;
    fn set(&self, account: &str, value: &str) -> Result<(), UserError>;
    fn delete(&self, account: &str) -> Result<(), UserError>;
}

struct HookStore;

impl HookStore {
    fn default_service() -> Self {
        Self
    }
}

impl SecretStore for HookStore {
    fn get(&self, account: &str) -> Result<Option<String>, UserError> {
        crate::shell_hooks::current().read_usage_secret(super::UsageSecret::Relay, account)
    }

    fn set(&self, account: &str, value: &str) -> Result<(), UserError> {
        crate::shell_hooks::current().save_usage_secret(super::UsageSecret::Relay, account, value)
    }

    fn delete(&self, account: &str) -> Result<(), UserError> {
        crate::shell_hooks::current().delete_usage_secret(super::UsageSecret::Relay, account)
    }
}

pub(super) fn chunk_account(account: &str, index: usize) -> String {
    format!("{account}:chunk-{index}")
}

pub(super) fn utf16_bytes(text: &str) -> usize {
    text.encode_utf16().count() * 2
}

pub(super) fn split_utf16_chunks(payload: &str, max_bytes: usize) -> Vec<&str> {
    if payload.is_empty() || max_bytes < 4 {
        return vec![payload];
    }
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (byte_index, ch) in payload.char_indices() {
        let char_bytes = ch.len_utf16() * 2;
        if used > 0 && used + char_bytes > max_bytes {
            chunks.push(&payload[start..byte_index]);
            start = byte_index;
            used = 0;
        }
        used += char_bytes;
    }
    if start < payload.len() {
        chunks.push(&payload[start..]);
    }
    chunks
}

fn manifest_chunks(raw: &str) -> Option<usize> {
    let parsed = serde_json::from_str::<ChunkManifest>(raw).ok()?;
    (parsed.version == CHUNK_MANIFEST_VERSION && parsed.chunks > 0 && parsed.chunks <= MAX_CHUNKS)
        .then_some(parsed.chunks)
}

fn existing_chunk_count(store: &impl SecretStore, account: &str) -> usize {
    store
        .get(account)
        .ok()
        .flatten()
        .as_deref()
        .and_then(manifest_chunks)
        .unwrap_or(0)
}

pub(super) fn write_chunked(
    store: &impl SecretStore,
    account: &str,
    payload: &str,
    max_bytes: usize,
) -> Result<(), UserError> {
    let previous = existing_chunk_count(store, account);
    if utf16_bytes(payload) <= max_bytes {
        store.set(account, payload)?;
        for index in 0..previous {
            store.delete(&chunk_account(account, index))?;
        }
        return Ok(());
    }
    let chunks = split_utf16_chunks(payload, max_bytes);
    if chunks.len() > MAX_CHUNKS {
        return Err(UserError::new("planUsage.key", "That does not look like an API key."));
    }
    for (index, chunk) in chunks.iter().enumerate() {
        store.set(&chunk_account(account, index), chunk)?;
    }
    let manifest = json!({ "__fuyu_chunked__": CHUNK_MANIFEST_VERSION, "chunks": chunks.len() }).to_string();
    store.set(account, &manifest)?;
    for index in chunks.len()..previous {
        store.delete(&chunk_account(account, index))?;
    }
    Ok(())
}

pub(super) fn read_chunked(store: &impl SecretStore, account: &str) -> Result<Option<String>, UserError> {
    let Some(raw) = store.get(account)? else {
        return Ok(None);
    };
    let Some(count) = manifest_chunks(&raw) else {
        return Ok(Some(raw));
    };
    let mut joined = String::new();
    for index in 0..count {
        let Some(part) = store.get(&chunk_account(account, index))? else {
            return Ok(None);
        };
        joined.push_str(&part);
    }
    Ok(Some(joined))
}

pub(super) fn delete_chunked(store: &impl SecretStore, account: &str) -> Result<(), UserError> {
    let previous = existing_chunk_count(store, account);
    for index in 0..previous {
        store.delete(&chunk_account(account, index))?;
    }
    store.delete(account)
}

fn error(kind: UsageErrorKind, message: impl Into<String>) -> UsageError {
    UsageError { kind, message: message.into() }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|number| number.is_finite())
}

fn non_empty_str(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty())
}

fn pick_currency(candidates: &[&Value]) -> String {
    candidates
        .iter()
        .find_map(|value| non_empty_str(value))
        .map(|unit| unit.to_ascii_uppercase())
        .unwrap_or_else(|| "USD".to_string())
}

pub(super) fn normalize_url(raw: &str) -> Result<String, UserError> {
    let invalid = || UserError::new("relayBalance.url", "Enter the relay address, for example https://api.example.com.");
    let parsed = reqwest::Url::parse(raw.trim()).map_err(|_| invalid())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() || parsed.query().is_some() {
        return Err(invalid());
    }
    let text = parsed.as_str().trim_end_matches('/');
    let trimmed = text
        .strip_suffix("/api/v1")
        .or_else(|| text.strip_suffix("/v1"))
        .unwrap_or(text)
        .trim_end_matches('/');
    Ok(trimmed.to_string())
}

fn invalid(provider: RelayProvider) -> UsageError {
    error(UsageErrorKind::InvalidResponse, format!("{} answered with something other than a balance.", provider.name()))
}

pub(super) fn openrouter_credits(text: &str) -> Result<f64, UsageError> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid(RelayProvider::OpenRouter))?;
    let total = number(&answer["data"]["total_credits"]).ok_or_else(|| invalid(RelayProvider::OpenRouter))?;
    Ok(total - number(&answer["data"]["total_usage"]).unwrap_or(0.0))
}

pub(super) fn openrouter_key_left(text: &str) -> Result<f64, UsageError> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid(RelayProvider::OpenRouter))?;
    number(&answer["data"]["limit_remaining"]).ok_or_else(|| {
        error(UsageErrorKind::Forbidden, "This OpenRouter key has no credit limit and cannot read the account balance.")
    })
}

pub(super) fn newapi_balance(subscription: &str, usage: &str) -> Result<f64, UsageError> {
    let limit = serde_json::from_str::<Value>(subscription)
        .ok()
        .and_then(|answer| number(&answer["hard_limit_usd"]))
        .ok_or_else(|| invalid(RelayProvider::NewApi))?;
    let used = serde_json::from_str::<Value>(usage)
        .ok()
        .and_then(|answer| number(&answer["total_usage"]))
        .ok_or_else(|| invalid(RelayProvider::NewApi))?;
    Ok(limit - used / CENTS)
}

pub(super) fn sub2api_me_balance(text: &str) -> Result<(f64, String), UsageError> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid(RelayProvider::Sub2Api))?;
    let balance = [
        &answer["data"]["balance"],
        &answer["data"]["user"]["balance"],
        &answer["balance"],
        &answer["data"]["quota"]["remaining"],
        &answer["data"]["remaining"],
        &answer["remaining"],
    ]
    .into_iter()
    .find_map(number)
    .ok_or_else(|| invalid(RelayProvider::Sub2Api))?;
    let currency = pick_currency(&[
        &answer["data"]["currency"],
        &answer["data"]["user"]["currency"],
        &answer["data"]["unit"],
        &answer["data"]["quota"]["unit"],
        &answer["currency"],
        &answer["unit"],
    ]);
    Ok((balance, currency))
}

pub(super) fn sub2api_usage_balance(text: &str) -> Result<(f64, String), UsageError> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid(RelayProvider::Sub2Api))?;
    let balance = [
        &answer["remaining"],
        &answer["quota"]["remaining"],
        &answer["data"]["remaining"],
        &answer["data"]["quota"]["remaining"],
        &answer["balance"],
        &answer["data"]["balance"],
    ]
    .into_iter()
    .find_map(number)
    .ok_or_else(|| invalid(RelayProvider::Sub2Api))?;
    let currency = pick_currency(&[
        &answer["unit"],
        &answer["quota"]["unit"],
        &answer["data"]["unit"],
        &answer["data"]["quota"]["unit"],
        &answer["currency"],
        &answer["data"]["currency"],
    ]);
    Ok((balance, currency))
}

pub(super) fn sub2api_refresh_tokens(text: &str) -> Result<(String, Option<String>), UsageError> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| invalid(RelayProvider::Sub2Api))?;
    let access = [
        &answer["data"]["access_token"],
        &answer["data"]["accessToken"],
        &answer["data"]["token"],
        &answer["access_token"],
        &answer["accessToken"],
        &answer["token"],
    ]
    .into_iter()
    .find_map(non_empty_str)
    .map(str::to_string)
    .ok_or_else(|| invalid(RelayProvider::Sub2Api))?;
    let refresh = [
        &answer["data"]["refresh_token"],
        &answer["data"]["refreshToken"],
        &answer["refresh_token"],
        &answer["refreshToken"],
    ]
    .into_iter()
    .find_map(non_empty_str)
    .map(str::to_string);
    Ok((access, refresh))
}

pub(super) fn parse_sub2api_input(raw_key: &str, raw_refresh: Option<&str>) -> Result<(String, Option<String>), UserError> {
    let trimmed_key = raw_key.trim();
    let explicit_refresh = raw_refresh.map(str::trim).filter(|text| !text.is_empty()).map(str::to_string);
    let (key, refresh) = if trimmed_key.starts_with('{') {
        let parsed = serde_json::from_str::<Value>(trimmed_key)
            .map_err(|_| UserError::new("planUsage.key", "That does not look like an API key."))?;
        let key = [
            &parsed["access_token"],
            &parsed["accessToken"],
            &parsed["token"],
            &parsed["api_key"],
            &parsed["apiKey"],
            &parsed["key"],
        ]
        .into_iter()
        .find_map(non_empty_str)
        .map(str::to_string)
        .ok_or_else(|| UserError::new("planUsage.key", "That does not look like an API key."))?;
        let parsed_refresh = [&parsed["refresh_token"], &parsed["refreshToken"]]
            .into_iter()
            .find_map(non_empty_str)
            .map(str::to_string);
        (key, explicit_refresh.or(parsed_refresh))
    } else {
        (trimmed_key.to_string(), explicit_refresh)
    };
    if key.is_empty() || key.chars().any(char::is_whitespace) || key.len() > MAX_SUB2API_SECRET_BYTES {
        return Err(UserError::new("planUsage.key", "That does not look like an API key."));
    }
    if refresh.as_deref().is_some_and(|token| token.chars().any(char::is_whitespace) || token.len() > MAX_SUB2API_SECRET_BYTES) {
        return Err(UserError::new("planUsage.key", "That does not look like an API key."));
    }
    Ok((key, refresh))
}

pub(super) fn status_error(provider: RelayProvider, status: u16) -> Option<UsageError> {
    let name = provider.name();
    match status {
        200..=299 => None,
        401 => Some(error(UsageErrorKind::LoginRequired, format!("{name} did not accept the API key."))),
        403 | 404 => Some(error(UsageErrorKind::Forbidden, format!("{name} does not share the balance with this key (HTTP {status})."))),
        429 => Some(error(UsageErrorKind::RateLimited, format!("{name} asked to slow down."))),
        _ => Some(error(UsageErrorKind::Http, format!("{name} answered HTTP {status}."))),
    }
}

fn serialize_stored(stored: &Stored) -> String {
    if let Some(refresh_token) = &stored.refresh_token {
        json!({ "key": stored.key, "url": stored.url, "refresh_token": refresh_token }).to_string()
    } else {
        json!({ "key": stored.key, "url": stored.url }).to_string()
    }
}

pub(crate) fn read_stored_from(store: &impl SecretStore, provider: RelayProvider) -> Result<Option<Stored>, UserError> {
    let Some(text) = read_chunked(store, provider.id())? else {
        return Ok(None);
    };
    Ok(serde_json::from_str::<Stored>(&text).ok().filter(|stored| !stored.key.is_empty()))
}

pub(super) fn write_stored_to(store: &impl SecretStore, provider: RelayProvider, stored: &Stored) -> Result<(), UserError> {
    write_chunked(store, provider.id(), &serialize_stored(stored), MAX_CHUNK_UTF16_BYTES)
}

pub(crate) fn read_stored_with(provider: RelayProvider, now: i64, read_secret: impl FnOnce() -> Result<Option<Stored>, UserError>) -> Result<Option<Stored>, UserError> {
    super::read_cached_secret(cache(), provider, now, |slot| (slot.generation, slot.missing_key_at), |slot, missing| slot.missing_key_at = missing, read_secret)
}

fn read_stored(provider: RelayProvider) -> Result<Option<Stored>, UserError> {
    read_stored_with(provider, chrono::Utc::now().timestamp_millis(), || read_stored_from(&HookStore::default_service(), provider))
}

pub(crate) fn key_state_with(provider: RelayProvider, now: i64, read_secret: impl FnOnce() -> Result<Option<Stored>, UserError>) -> Result<RelayKeyState, UserError> {
    let stored = read_stored_with(provider, now, read_secret)?;
    let has_refresh = stored.as_ref().and_then(|item| item.refresh_token.as_deref()).is_some_and(|token| !token.is_empty());
    Ok(RelayKeyState { saved: stored.is_some(), url: stored.and_then(|stored| stored.url), has_refresh })
}

pub fn key_state(provider: RelayProvider) -> Result<RelayKeyState, UserError> {
    key_state_with(provider, chrono::Utc::now().timestamp_millis(), || read_stored_from(&HookStore::default_service(), provider))
}

pub fn save_key_in(
    store: &impl SecretStore,
    provider: RelayProvider,
    key: &str,
    url: Option<&str>,
    refresh_token: Option<&str>,
) -> Result<bool, UserError> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        delete_chunked(store, provider.id())?;
        return Ok(false);
    }
    let stored = match provider {
        RelayProvider::OpenRouter => {
            if trimmed.chars().any(char::is_whitespace) || trimmed.len() > MAX_KEY_BYTES {
                return Err(UserError::new("planUsage.key", "That does not look like an API key."));
            }
            Stored { key: trimmed.to_string(), url: None, refresh_token: None }
        }
        RelayProvider::NewApi => {
            if trimmed.chars().any(char::is_whitespace) || trimmed.len() > MAX_KEY_BYTES {
                return Err(UserError::new("planUsage.key", "That does not look like an API key."));
            }
            Stored { key: trimmed.to_string(), url: Some(normalize_url(url.unwrap_or_default())?), refresh_token: None }
        }
        RelayProvider::Sub2Api => {
            let (parsed_key, parsed_refresh) = parse_sub2api_input(trimmed, refresh_token)?;
            let normalized_url = normalize_url(url.unwrap_or_default())?;
            Stored { key: parsed_key, url: Some(normalized_url), refresh_token: parsed_refresh }
        }
    };
    write_stored_to(store, provider, &stored)?;
    Ok(true)
}

pub(crate) fn save_key_with(store: &impl SecretStore, provider: RelayProvider, key: &str, url: Option<&str>, refresh_token: Option<&str>) -> Result<bool, UserError> {
    invalidate_cache(provider);
    let saved = save_key_in(store, provider, key, url, refresh_token)?;
    invalidate_cache(provider);
    Ok(saved)
}

pub fn save_key(provider: RelayProvider, key: &str, url: Option<&str>, refresh_token: Option<&str>) -> Result<bool, UserError> {
    save_key_with(&HookStore::default_service(), provider, key, url, refresh_token)
}

fn client(proxy: Option<reqwest::Proxy>) -> Result<reqwest::Client, UsageError> {
    let mut builder = reqwest::Client::builder().timeout(REQUEST_TIMEOUT).redirect(reqwest::redirect::Policy::none());
    builder = match proxy {
        Some(proxy) => builder.proxy(proxy),
        None => builder.no_proxy(),
    };
    builder.build().map_err(|failure| error(UsageErrorKind::Network, format!("Could not set up the request: {failure}")))
}

async fn get(client: &reqwest::Client, provider: RelayProvider, url: &str, key: &str) -> Result<(u16, String), UsageError> {
    let response = client
        .get(url)
        .bearer_auth(key)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|failure| error(UsageErrorKind::Network, format!("The request to {} failed: {}", provider.name(), failure.without_url())))?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|failure| error(UsageErrorKind::Network, format!("Reading the answer failed: {}", failure.without_url())))?;
    Ok((status, text))
}

async fn post_json(client: &reqwest::Client, provider: RelayProvider, url: &str, body: &Value) -> Result<(u16, String), UsageError> {
    let response = client
        .post(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .json(body)
        .send()
        .await
        .map_err(|failure| error(UsageErrorKind::Network, format!("The request to {} failed: {}", provider.name(), failure.without_url())))?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|failure| error(UsageErrorKind::Network, format!("Reading the answer failed: {}", failure.without_url())))?;
    Ok((status, text))
}

pub(super) struct BalanceResult {
    pub(super) balance: f64,
    pub(super) currency: String,
    pub(super) refreshed: Option<Stored>,
}

pub(super) async fn ask_sub2api(client: &reqwest::Client, stored: &Stored) -> Result<BalanceResult, UsageError> {
    let base = stored
        .url
        .as_deref()
        .ok_or_else(|| error(UsageErrorKind::NoCredentials, "No Sub2API address saved."))?;
    let me_url = format!("{base}/api/v1/auth/me");
    let (status, text) = get(client, RelayProvider::Sub2Api, &me_url, &stored.key).await?;
    if status_error(RelayProvider::Sub2Api, status).is_none() {
        let (balance, currency) = sub2api_me_balance(&text)?;
        return Ok(BalanceResult { balance, currency, refreshed: None });
    }
    if status == 401 {
        if let Some(refresh_token) = stored.refresh_token.as_deref().filter(|token| !token.is_empty()) {
            let refresh_url = format!("{base}/api/v1/auth/refresh");
            let (refresh_status, refresh_text) = post_json(
                client,
                RelayProvider::Sub2Api,
                &refresh_url,
                &json!({ "refresh_token": refresh_token }),
            )
            .await?;
            if let Some(failure) = status_error(RelayProvider::Sub2Api, refresh_status) {
                return Err(failure);
            }
            let (new_key, new_refresh) = sub2api_refresh_tokens(&refresh_text)?;
            let updated = Stored {
                key: new_key,
                url: stored.url.clone(),
                refresh_token: new_refresh.or_else(|| stored.refresh_token.clone()),
            };
            let (retry_status, retry_text) = get(client, RelayProvider::Sub2Api, &me_url, &updated.key).await?;
            if let Some(failure) = status_error(RelayProvider::Sub2Api, retry_status) {
                return Err(failure);
            }
            let (balance, currency) = sub2api_me_balance(&retry_text)?;
            return Ok(BalanceResult { balance, currency, refreshed: Some(updated) });
        }
    }
    if matches!(status, 401 | 403 | 404) && stored.refresh_token.as_deref().is_none_or(str::is_empty) {
        let (usage_status, usage_text) = get(client, RelayProvider::Sub2Api, &format!("{base}/v1/usage"), &stored.key).await?;
        if status_error(RelayProvider::Sub2Api, usage_status).is_none() {
            if let Ok((balance, currency)) = sub2api_usage_balance(&usage_text) {
                return Ok(BalanceResult { balance, currency, refreshed: None });
            }
        }
    }
    Err(status_error(RelayProvider::Sub2Api, status)
        .unwrap_or_else(|| invalid(RelayProvider::Sub2Api)))
}

async fn ask(client: &reqwest::Client, provider: RelayProvider, stored: &Stored) -> Result<BalanceResult, UsageError> {
    let ok = |provider, (status, text): (u16, String)| status_error(provider, status).map_or(Ok(text), Err);
    match provider {
        RelayProvider::OpenRouter => {
            let credits = get(client, provider, &format!("{OPENROUTER_URL}/credits"), &stored.key).await?;
            let balance = match ok(provider, credits) {
                Ok(text) => openrouter_credits(&text)?,
                Err(failure) if failure.kind == UsageErrorKind::Forbidden => {
                    let key = get(client, provider, &format!("{OPENROUTER_URL}/key"), &stored.key).await?;
                    openrouter_key_left(&ok(provider, key)?)?
                }
                Err(failure) => return Err(failure),
            };
            Ok(BalanceResult { balance, currency: "USD".to_string(), refreshed: None })
        }
        RelayProvider::NewApi => {
            let base = stored.url.as_deref().ok_or_else(|| error(UsageErrorKind::NoCredentials, "No New API address saved."))?;
            let subscription = ok(provider, get(client, provider, &format!("{base}/v1/dashboard/billing/subscription"), &stored.key).await?)?;
            let usage = ok(provider, get(client, provider, &format!("{base}/v1/dashboard/billing/usage"), &stored.key).await?)?;
            Ok(BalanceResult { balance: newapi_balance(&subscription, &usage)?, currency: "USD".to_string(), refreshed: None })
        }
        RelayProvider::Sub2Api => ask_sub2api(client, stored).await,
    }
}

async fn fetch(provider: RelayProvider, stored: &Stored) -> Result<BalanceResult, UsageError> {
    let first = ask(&client(None)?, provider, stored).await;
    match first {
        Err(failure) if failure.kind == UsageErrorKind::Network => match crate::system::proxy::reqwest_proxy() {
            Ok(Some(proxy)) => ask(&client(Some(proxy))?, provider, stored).await,
            _ => Err(failure),
        },
        other => other,
    }
}

pub(super) fn fingerprint(stored: &Stored) -> [u8; 32] {
    super::sha256_parts(&[stored.url.as_deref().unwrap_or_default().as_bytes(), stored.key.as_bytes()])
}

#[derive(Clone)]
struct CachedEntry {
    asked_at: i64,
    key_hash: Option<[u8; 32]>,
    usage: HoverUsage,
}

#[derive(Default)]
struct ProviderCache {
    generation: u64,
    entry: Option<CachedEntry>,
    missing_key_at: Option<i64>,
}

fn cache() -> &'static Mutex<HashMap<RelayProvider, ProviderCache>> {
    static CACHE: OnceLock<Mutex<HashMap<RelayProvider, ProviderCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn invalidate_cache(provider: RelayProvider) {
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(provider).or_default();
    slot.generation = slot.generation.wrapping_add(1);
    slot.entry = None;
    slot.missing_key_at = None;
}

pub(super) fn cached_with(
    provider: RelayProvider,
    now: i64,
    read_current: impl FnOnce() -> Option<Stored>,
) -> Option<HoverUsage> {
    let (generation, entry) = {
        let guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        let slot = guard.get(&provider)?;
        (slot.generation, slot.entry.clone()?)
    };
    let valid_age = super::is_cache_fresh(now, entry.asked_at, entry.usage.updated_at, true);
    let valid_error = !super::is_credential_error(entry.usage.error.as_ref());
    let valid_key = match entry.key_hash {
        Some(expected) => read_current().map(|stored| fingerprint(&stored)) == Some(expected),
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

pub(super) fn cached(provider: RelayProvider) -> Option<HoverUsage> {
    cached_with(provider, chrono::Utc::now().timestamp_millis(), || read_stored(provider).ok().flatten())
}

#[cfg(test)]
pub(crate) fn set_cache_for_test(provider: RelayProvider, usage: Option<HoverUsage>) {
    set_cache_entry_for_test(provider, chrono::Utc::now().timestamp_millis(), None, usage);
}

#[cfg(test)]
pub(super) fn set_cache_entry_for_test(
    provider: RelayProvider,
    asked_at: i64,
    key_hash: Option<[u8; 32]>,
    usage: Option<HoverUsage>,
) {
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(provider).or_default();
    slot.generation = slot.generation.wrapping_add(1);
    slot.entry = usage.map(|usage| CachedEntry { asked_at, key_hash, usage });
    slot.missing_key_at = None;
}

fn empty(provider: RelayProvider, failure: Option<UsageError>) -> HoverUsage {
    HoverUsage { provider: provider.id().to_string(), updated_at: None, source: Some("api".to_string()), available: None, credits: None, wallets: Vec::new(), plan: None, editions: Vec::new(), balance: None, error: failure }
}

#[cfg(test)]
pub(super) fn wallet(balance: f64) -> DshWallet {
    wallet_with_currency(balance, "USD")
}

pub(super) fn wallet_with_currency(balance: f64, currency: &str) -> DshWallet {
    let total = format!("{balance:.2}");
    DshWallet { currency: currency.to_string(), total: total.clone(), topped_up: total, granted: "0.00".to_string() }
}

pub(super) async fn read(provider: RelayProvider, refresh: bool) -> HoverUsage {
    let now = chrono::Utc::now().timestamp_millis();
    let (generation, previous) = {
        let guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
        guard.get(&provider).map_or((0, None), |slot| (slot.generation, slot.entry.clone()))
    };
    if let Some(entry) = &previous {
        if now - entry.asked_at < if refresh { REFRESH_GAP_MS } else { CACHE_MS } {
            return entry.usage.clone();
        }
    }
    let stored = tokio::task::spawn_blocking(move || read_stored(provider)).await;
    let (key_hash, usage) = match stored {
        Ok(Ok(Some(stored))) => {
            let initial_hash = Some(fingerprint(&stored));
            let previous = previous.filter(|entry| entry.key_hash == initial_hash);
            match fetch(provider, &stored).await {
                Ok(result) => {
                    let mut final_hash = initial_hash;
                    if let Some(updated) = result.refreshed {
                        let next_hash = fingerprint(&updated);
                        if matches!(
                            tokio::task::spawn_blocking(move || {
                                write_stored_to(&HookStore::default_service(), provider, &updated)
                            })
                            .await,
                            Ok(Ok(()))
                        ) {
                            final_hash = Some(next_hash);
                        }
                    }
                    (
                        final_hash,
                        HoverUsage {
                            updated_at: Some(now),
                            available: Some(result.balance > 0.0),
                            wallets: vec![wallet_with_currency(result.balance, &result.currency)],
                            ..empty(provider, None)
                        },
                    )
                }
                Err(failure) => {
                    let base = if super::is_credential_error(Some(&failure)) {
                        empty(provider, None)
                    } else {
                        previous.map(|entry| entry.usage).unwrap_or_else(|| empty(provider, None))
                    };
                    (initial_hash, HoverUsage { error: Some(failure), ..base })
                }
            }
        }
        Ok(Ok(None)) => (None, empty(provider, Some(error(UsageErrorKind::NoCredentials, format!("No {} key saved.", provider.name()))))),
        Ok(Err(failure)) => (None, empty(provider, Some(error(UsageErrorKind::NoCredentials, failure.to_string())))),
        Err(_) => (None, empty(provider, Some(error(UsageErrorKind::Network, "Could not read the saved key.")))),
    };
    let mut guard = cache().lock().unwrap_or_else(PoisonError::into_inner);
    let slot = guard.entry(provider).or_default();
    if slot.generation == generation {
        slot.entry = Some(CachedEntry {
            asked_at: now,
            key_hash,
            usage: usage.clone(),
        });
    }
    usage
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
