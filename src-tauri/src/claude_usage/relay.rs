use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
    time::Duration,
};

use keyring::{Entry, Error as KeyringError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{DshWallet, HoverUsage, UsageError, UsageErrorKind};
use crate::user_error::{credential, UserError};

const CREDENTIAL_SERVICE: &str = "com.tixxin.fuyu.relay-balance";
const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_MS: i64 = 5 * 60_000;
const REFRESH_GAP_MS: i64 = 10_000;
const CENTS: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum RelayProvider {
    OpenRouter,
    NewApi,
}

impl RelayProvider {
    pub(super) fn parse(name: &str) -> Result<Self, UserError> {
        match name {
            "openrouter" => Ok(Self::OpenRouter),
            "newapi" => Ok(Self::NewApi),
            _ => Err(UserError::new("relayBalance.provider", "Unknown relay provider.").detail(name)),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::NewApi => "newapi",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter",
            Self::NewApi => "New API",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayKeyState {
    pub saved: bool,
    pub url: Option<String>,
}

#[derive(Deserialize)]
struct Stored {
    key: String,
    url: Option<String>,
}

fn error(kind: UsageErrorKind, message: impl Into<String>) -> UsageError {
    UsageError { kind, message: message.into() }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|number| number.is_finite())
}

pub(super) fn normalize_url(raw: &str) -> Result<String, UserError> {
    let invalid = || UserError::new("relayBalance.url", "Enter the relay address, for example https://api.example.com.");
    let parsed = reqwest::Url::parse(raw.trim()).map_err(|_| invalid())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() || parsed.query().is_some() {
        return Err(invalid());
    }
    let text = parsed.as_str().trim_end_matches('/');
    Ok(text.strip_suffix("/v1").unwrap_or(text).trim_end_matches('/').to_string())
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
    let limit = serde_json::from_str::<Value>(subscription).ok().and_then(|answer| number(&answer["hard_limit_usd"])).ok_or_else(|| invalid(RelayProvider::NewApi))?;
    let used = serde_json::from_str::<Value>(usage).ok().and_then(|answer| number(&answer["total_usage"])).ok_or_else(|| invalid(RelayProvider::NewApi))?;
    Ok(limit - used / CENTS)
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

fn entry(provider: RelayProvider) -> Result<Entry, UserError> {
    Entry::new(&crate::dev_lane::service(CREDENTIAL_SERVICE), provider.id()).map_err(credential::open)
}

fn read_stored(provider: RelayProvider) -> Result<Option<Stored>, UserError> {
    match entry(provider)?.get_password() {
        Ok(text) => Ok(serde_json::from_str::<Stored>(&text).ok().filter(|stored| !stored.key.is_empty())),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(failure) => Err(credential::read(failure)),
    }
}

pub(super) fn key_state(provider: RelayProvider) -> Result<RelayKeyState, UserError> {
    let stored = read_stored(provider)?;
    Ok(RelayKeyState { saved: stored.is_some(), url: stored.and_then(|stored| stored.url) })
}

pub(super) fn save_key(provider: RelayProvider, key: &str, url: Option<&str>) -> Result<bool, UserError> {
    let key = key.trim();
    let entry = entry(provider)?;
    cache().lock().unwrap_or_else(PoisonError::into_inner).remove(&provider);
    if key.is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(false),
            Err(failure) => Err(credential::delete(failure)),
        };
    }
    if key.chars().any(char::is_whitespace) || key.len() > 512 {
        return Err(UserError::new("planUsage.key", "That does not look like an API key."));
    }
    let url = match provider {
        RelayProvider::OpenRouter => None,
        RelayProvider::NewApi => Some(normalize_url(url.unwrap_or_default())?),
    };
    entry.set_password(&json!({ "key": key, "url": url }).to_string()).map_err(credential::save)?;
    Ok(true)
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

async fn ask(client: &reqwest::Client, provider: RelayProvider, stored: &Stored) -> Result<f64, UsageError> {
    let ok = |provider, (status, text): (u16, String)| status_error(provider, status).map_or(Ok(text), Err);
    match provider {
        RelayProvider::OpenRouter => {
            let credits = get(client, provider, &format!("{OPENROUTER_URL}/credits"), &stored.key).await?;
            match ok(provider, credits) {
                Ok(text) => openrouter_credits(&text),
                Err(failure) if failure.kind == UsageErrorKind::Forbidden => {
                    let key = get(client, provider, &format!("{OPENROUTER_URL}/key"), &stored.key).await?;
                    openrouter_key_left(&ok(provider, key)?)
                }
                Err(failure) => Err(failure),
            }
        }
        RelayProvider::NewApi => {
            let base = stored.url.as_deref().ok_or_else(|| error(UsageErrorKind::NoCredentials, "No New API address saved."))?;
            let subscription = ok(provider, get(client, provider, &format!("{base}/v1/dashboard/billing/subscription"), &stored.key).await?)?;
            let usage = ok(provider, get(client, provider, &format!("{base}/v1/dashboard/billing/usage"), &stored.key).await?)?;
            newapi_balance(&subscription, &usage)
        }
    }
}

async fn fetch(provider: RelayProvider, stored: &Stored) -> Result<f64, UsageError> {
    let first = ask(&client(None)?, provider, stored).await;
    match first {
        Err(failure) if failure.kind == UsageErrorKind::Network => match crate::system::updater::reqwest_proxy() {
            Ok(Some(proxy)) => ask(&client(Some(proxy))?, provider, stored).await,
            _ => Err(failure),
        },
        other => other,
    }
}

fn cache() -> &'static Mutex<HashMap<RelayProvider, (i64, HoverUsage)>> {
    static CACHE: OnceLock<Mutex<HashMap<RelayProvider, (i64, HoverUsage)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn empty(provider: RelayProvider, failure: Option<UsageError>) -> HoverUsage {
    HoverUsage { provider: provider.id().to_string(), updated_at: None, source: Some("api".to_string()), available: None, credits: None, wallets: Vec::new(), plan: None, error: failure }
}

pub(super) fn wallet(balance: f64) -> DshWallet {
    let total = format!("{balance:.2}");
    DshWallet { currency: "USD".to_string(), total: total.clone(), topped_up: total, granted: "0.00".to_string() }
}

pub(super) async fn read(provider: RelayProvider, refresh: bool) -> HoverUsage {
    let now = chrono::Utc::now().timestamp_millis();
    let previous = cache().lock().unwrap_or_else(PoisonError::into_inner).get(&provider).cloned();
    if let Some((asked_at, usage)) = &previous {
        if now - asked_at < if refresh { REFRESH_GAP_MS } else { CACHE_MS } {
            return usage.clone();
        }
    }
    let stored = tauri::async_runtime::spawn_blocking(move || read_stored(provider)).await;
    let usage = match stored {
        Ok(Ok(Some(stored))) => match fetch(provider, &stored).await {
            Ok(balance) => HoverUsage { updated_at: Some(now), available: Some(balance > 0.0), wallets: vec![wallet(balance)], ..empty(provider, None) },
            Err(failure) => HoverUsage { error: Some(failure), ..previous.map(|(_, usage)| usage).unwrap_or_else(|| empty(provider, None)) },
        },
        Ok(Ok(None)) => empty(provider, Some(error(UsageErrorKind::NoCredentials, format!("No {} key saved.", provider.name())))),
        Ok(Err(failure)) => empty(provider, Some(error(UsageErrorKind::NoCredentials, failure.to_string()))),
        Err(_) => empty(provider, Some(error(UsageErrorKind::Network, "Could not read the saved key."))),
    };
    cache().lock().unwrap_or_else(PoisonError::into_inner).insert(provider, (now, usage.clone()));
    usage
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_addresses_drop_trailing_slashes_and_the_v1_path() {
        assert_eq!(normalize_url(" https://api.example.com/ ").ok().as_deref(), Some("https://api.example.com"));
        assert_eq!(normalize_url("https://relay.example.com/v1/").ok().as_deref(), Some("https://relay.example.com"));
        assert_eq!(normalize_url("http://127.0.0.1:3000").ok().as_deref(), Some("http://127.0.0.1:3000"));
        for bad in ["", "api.example.com", "ftp://example.com", "https://example.com/?key=1"] {
            assert_eq!(normalize_url(bad).map_err(|failure| failure.code().to_string()), Err("relayBalance.url".to_string()), "{bad}");
        }
    }

    #[test]
    fn openrouter_balance_is_credits_minus_usage_or_the_key_limit() {
        let credits = r#"{"data":{"total_credits":25,"total_usage":7.125}}"#;
        assert_eq!(openrouter_credits(credits).ok(), Some(17.875));
        assert_eq!(openrouter_credits("<html>").map_err(|failure| failure.kind), Err(UsageErrorKind::InvalidResponse));
        assert_eq!(openrouter_key_left(r#"{"data":{"limit":10,"limit_remaining":"4.5"}}"#).ok(), Some(4.5));
        assert_eq!(openrouter_key_left(r#"{"data":{"limit":null,"limit_remaining":null}}"#).map_err(|failure| failure.kind), Err(UsageErrorKind::Forbidden));
    }

    #[test]
    fn newapi_balance_subtracts_usage_given_in_cents() {
        let subscription = r#"{"object":"billing_subscription","hard_limit_usd":50,"system_hard_limit_usd":50}"#;
        assert_eq!(newapi_balance(subscription, r#"{"object":"list","total_usage":1234.5}"#).ok(), Some(37.655));
        assert_eq!(newapi_balance("{}", r#"{"total_usage":0}"#).map_err(|failure| failure.kind), Err(UsageErrorKind::InvalidResponse));
        assert_eq!(wallet(37.655).total, "37.66");
    }

    #[test]
    fn statuses_and_provider_names_are_read_strictly() {
        assert!(status_error(RelayProvider::NewApi, 200).is_none());
        assert_eq!(status_error(RelayProvider::NewApi, 401).map(|failure| failure.kind), Some(UsageErrorKind::LoginRequired));
        assert_eq!(status_error(RelayProvider::OpenRouter, 403).map(|failure| failure.kind), Some(UsageErrorKind::Forbidden));
        assert_eq!(status_error(RelayProvider::OpenRouter, 500).map(|failure| failure.kind), Some(UsageErrorKind::Http));
        assert_eq!(RelayProvider::parse("newapi").ok(), Some(RelayProvider::NewApi));
        assert!(RelayProvider::parse("glm").is_err());
    }
}
