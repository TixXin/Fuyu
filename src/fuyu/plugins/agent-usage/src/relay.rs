use crate::services::Secrets;
use std::sync::Arc;

use fuyu_contracts_ai::usage::Problem;
use fuyu_plugin::api::Caller;
use fuyu_system_machine::secrets::{Get, List, Set};
use fuyu_system_net::net::{ProxyChoice, Request, SecretHeader};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    claude::magpie::loopback,
    host::{Facts, Host, Secret},
    http,
    pace::{MINUTE, Pace},
};

const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1";
const TIMEOUT_MS: u32 = 15_000;
const CACHE_MS: i64 = 5 * MINUTE;
const REFRESH_GAP_MS: i64 = 10_000;
const NO_KEY_GAP_MS: i64 = 5 * MINUTE;
const CENTS: f64 = 100.0;
pub const MAX_KEY: usize = 512;
pub const MAX_SUB2API_SECRET: usize = 8192;
pub const SUB2API_REFRESH_SECRET: &str = "sub2api.refresh";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relay {
    OpenRouter,
    NewApi,
    Sub2Api,
}

impl Relay {
    pub fn id(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::NewApi => "newapi",
            Self::Sub2Api => "sub2api",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter",
            Self::NewApi => "New API",
            Self::Sub2Api => "Sub2API",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Wallet {
    pub currency: String,
    pub total: String,
    pub topped_up: String,
    pub granted: String,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub relay: Relay,
    pub proxy_setting: String,
    pub manual: bool,
    pub now: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub url: Option<String>,
    pub saved: bool,
    pub has_refresh: bool,
    pub updated_ms: Option<i64>,
    pub wallets: Vec<Wallet>,
    pub problem: Option<Problem>,
    pub pace: Pace,
}

pub fn truncate_amount(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((whole, frac)) = trimmed.split_once('.') else {
        return raw.to_owned();
    };
    let whole_digits = whole.strip_prefix('-').unwrap_or(whole);
    if whole_digits.is_empty()
        || !whole_digits.bytes().all(|b| b.is_ascii_digit())
        || frac.len() < 3
        || !frac.bytes().all(|b| b.is_ascii_digit())
    {
        return raw.to_owned();
    }
    format!("{whole}.{}", &frac[..2])
}

pub fn format_balance(balance: f64) -> String {
    if !balance.is_finite() {
        return "0.00".to_owned();
    }
    let text = crate::parse::fixed(balance, 9);
    let cut = truncate_amount(&text);
    if cut == "-0.00" {
        "0.00".to_owned()
    } else {
        cut
    }
}

pub fn wallet(balance: f64, currency: &str) -> Wallet {
    let total = format_balance(balance);
    Wallet {
        currency: currency.to_owned(),
        topped_up: total.clone(),
        total,
        granted: "0.00".to_owned(),
    }
}

pub fn normalize_url(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) || text.contains(['?', '#', '\\']) {
        return None;
    }
    let rest = if let Some(rest) = text.strip_prefix("https://") {
        rest
    } else {
        let rest = text.strip_prefix("http://")?;
        if !loopback(text) {
            return None;
        }
        rest
    };
    let authority = rest.split('/').next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let trimmed = text.trim_end_matches('/');
    let trimmed = trimmed
        .strip_suffix("/api/v1")
        .or_else(|| trimmed.strip_suffix("/v1"))
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    Some(trimmed.to_owned())
}

pub fn authority(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty() && !host.contains(['@', '\\'])).then(|| host.to_ascii_lowercase())
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|number| number.is_finite())
}

fn non_empty(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn pick_currency(candidates: &[&Value]) -> String {
    candidates
        .iter()
        .find_map(|value| non_empty(value))
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| "USD".to_owned())
}

pub fn openrouter_credits(text: &str) -> Result<f64, Problem> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| Problem::InvalidResponse)?;
    let total = number(&answer["data"]["total_credits"]).ok_or(Problem::InvalidResponse)?;
    Ok(total - number(&answer["data"]["total_usage"]).unwrap_or(0.0))
}

pub fn openrouter_key_left(text: &str) -> Result<f64, Problem> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| Problem::InvalidResponse)?;
    number(&answer["data"]["limit_remaining"]).ok_or(Problem::Forbidden)
}

pub fn newapi_balance(subscription: &str, usage: &str) -> Result<f64, Problem> {
    let limit = serde_json::from_str::<Value>(subscription)
        .ok()
        .and_then(|answer| number(&answer["hard_limit_usd"]))
        .ok_or(Problem::InvalidResponse)?;
    let used = serde_json::from_str::<Value>(usage)
        .ok()
        .and_then(|answer| number(&answer["total_usage"]))
        .ok_or(Problem::InvalidResponse)?;
    Ok(limit - used / CENTS)
}

pub fn sub2api_me_balance(text: &str) -> Result<(f64, String), Problem> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| Problem::InvalidResponse)?;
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
    .ok_or(Problem::InvalidResponse)?;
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

pub fn sub2api_usage_balance(text: &str) -> Result<(f64, String), Problem> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| Problem::InvalidResponse)?;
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
    .ok_or(Problem::InvalidResponse)?;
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

pub fn sub2api_refresh_tokens(text: &str) -> Result<(Secret, Option<Secret>), Problem> {
    let answer = serde_json::from_str::<Value>(text).map_err(|_| Problem::InvalidResponse)?;
    let access = [
        &answer["data"]["access_token"],
        &answer["data"]["accessToken"],
        &answer["data"]["token"],
        &answer["access_token"],
        &answer["accessToken"],
        &answer["token"],
    ]
    .into_iter()
    .find_map(non_empty)
    .and_then(Secret::new)
    .filter(|secret| secret.len() <= MAX_SUB2API_SECRET)
    .ok_or(Problem::InvalidResponse)?;
    let refresh = [
        &answer["data"]["refresh_token"],
        &answer["data"]["refreshToken"],
        &answer["refresh_token"],
        &answer["refreshToken"],
    ]
    .into_iter()
    .find_map(non_empty)
    .and_then(Secret::new)
    .filter(|secret| secret.len() <= MAX_SUB2API_SECRET);
    Ok((access, refresh))
}

pub fn parse_sub2api_input(raw_key: &str, raw_refresh: Option<&str>) -> Option<(String, Option<String>)> {
    let trimmed_key = raw_key.trim();
    let explicit_refresh = raw_refresh
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let (key, refresh) = if trimmed_key.starts_with('{') {
        let parsed = serde_json::from_str::<Value>(trimmed_key).ok()?;
        let key = [
            &parsed["access_token"],
            &parsed["accessToken"],
            &parsed["token"],
            &parsed["api_key"],
            &parsed["apiKey"],
            &parsed["key"],
        ]
        .into_iter()
        .find_map(non_empty)?
        .to_owned();
        let parsed_refresh = [&parsed["refresh_token"], &parsed["refreshToken"]]
            .into_iter()
            .find_map(non_empty)
            .map(str::to_owned);
        (key, explicit_refresh.or(parsed_refresh))
    } else {
        (trimmed_key.to_owned(), explicit_refresh)
    };
    let valid = |text: &str| {
        !text.is_empty()
            && text.len() <= MAX_SUB2API_SECRET
            && text.bytes().all(|byte| byte.is_ascii_graphic())
    };
    if !valid(&key) {
        return None;
    }
    if refresh.as_deref().is_some_and(|token| !valid(token)) {
        return None;
    }
    Some((key, refresh))
}

fn status_problem(status: u16) -> Option<Problem> {
    match status {
        200..=299 => None,
        401 => Some(Problem::LoginRequired),
        403 | 404 => Some(Problem::Forbidden),
        429 => Some(Problem::RateLimited),
        _ => Some(Problem::Http),
    }
}

async fn send_direct_or_proxy(
    host: &Host,
    request: Request,
    proxy: Option<&str>,
) -> Option<http::Answer> {
    let direct = Request {
        proxy: ProxyChoice::Direct,
        ..request.clone()
    };
    if let Some(answer) = http::send(&*host.net, direct).await {
        return Some(answer);
    }
    let proxy = proxy?;
    http::send(&*host.net, http::through(request, Some(proxy.to_owned()))).await
}

fn secret_get(url: String, secret_name: &str, host_pin: &str) -> Request {
    let headers = vec![("Accept".to_owned(), "application/json".to_owned())];
    let mut request = http::get(url, headers, TIMEOUT_MS);
    request.secret_headers = vec![SecretHeader {
        name: "Authorization".to_owned(),
        secret: secret_name.to_owned(),
        host: host_pin.to_owned(),
        prefix: "Bearer ".to_owned(),
    }];
    request
}

async fn ask_openrouter(host: &Host, proxy: Option<&str>) -> Result<(f64, String), Problem> {
    let credits_req = secret_get(
        format!("{OPENROUTER_URL}/credits"),
        "openrouter",
        "openrouter.ai",
    );
    let credits = send_direct_or_proxy(host, credits_req, proxy)
        .await
        .ok_or(Problem::Network)?;
    match status_problem(credits.status) {
        None => Ok((openrouter_credits(&credits.body)?, "USD".to_owned())),
        Some(Problem::Forbidden) => {
            let key_req = secret_get(
                format!("{OPENROUTER_URL}/key"),
                "openrouter",
                "openrouter.ai",
            );
            let key = send_direct_or_proxy(host, key_req, proxy)
                .await
                .ok_or(Problem::Network)?;
            if let Some(problem) = status_problem(key.status) {
                return Err(problem);
            }
            Ok((openrouter_key_left(&key.body)?, "USD".to_owned()))
        }
        Some(problem) => Err(problem),
    }
}

async fn ask_newapi(host: &Host, base: &str, proxy: Option<&str>) -> Result<(f64, String), Problem> {
    let pin = authority(base).ok_or(Problem::NoCredentials)?;
    let sub_req = secret_get(
        format!("{base}/v1/dashboard/billing/subscription"),
        "newapi",
        &pin,
    );
    let sub = send_direct_or_proxy(host, sub_req, proxy)
        .await
        .ok_or(Problem::Network)?;
    if let Some(problem) = status_problem(sub.status) {
        return Err(problem);
    }
    let use_req = secret_get(format!("{base}/v1/dashboard/billing/usage"), "newapi", &pin);
    let used = send_direct_or_proxy(host, use_req, proxy)
        .await
        .ok_or(Problem::Network)?;
    if let Some(problem) = status_problem(used.status) {
        return Err(problem);
    }
    Ok((newapi_balance(&sub.body, &used.body)?, "USD".to_owned()))
}

async fn ask_sub2api(
    host: &Host,
    secrets: &Arc<dyn Secrets>,
    base: &str,
    has_refresh: bool,
    proxy: Option<&str>,
) -> Result<(f64, String), Problem> {
    let pin = authority(base).ok_or(Problem::NoCredentials)?;
    let me_url = format!("{base}/api/v1/auth/me");
    let me = send_direct_or_proxy(host, secret_get(me_url.clone(), "sub2api", &pin), proxy)
        .await
        .ok_or(Problem::Network)?;
    if status_problem(me.status).is_none() {
        return sub2api_me_balance(&me.body);
    }
    if me.status == 401 && has_refresh {
        let got = secrets
            .get(
                Caller::default(),
                Get {
                    name: SUB2API_REFRESH_SECRET.to_owned(),
                    plugin: None,
                },
            )
            .await
            .ok();
        if let Some(refresh_token) = got.filter(|item| !item.value.is_empty()) {
            let refresh_req = http::post(
                format!("{base}/api/v1/auth/refresh"),
                vec![("Accept".to_owned(), "application/json".to_owned())],
                json!({ "refresh_token": refresh_token.value }).to_string(),
                TIMEOUT_MS,
            );
            let refreshed = send_direct_or_proxy(host, refresh_req, proxy)
                .await
                .ok_or(Problem::Network)?;
            if let Some(problem) = status_problem(refreshed.status) {
                return Err(problem);
            }
            let (new_key, new_refresh) = sub2api_refresh_tokens(&refreshed.body)?;
            let kept = Get {
                name: SUB2API_REFRESH_SECRET.to_owned(),
                plugin: None,
            };
            let still = secrets.get(Caller::default(), kept).await.ok();
            let bound = origin(secrets.as_ref(), Relay::Sub2Api).await;
            if bound.as_deref() != Some(pin.as_str())
                || still.is_none_or(|item| item.value != refresh_token.value)
            {
                return Err(Problem::NoCredentials);
            }
            let new_key_value = String::from_utf8_lossy(new_key.as_bytes()).into_owned();
            let _ = secrets
                .set(
                    Caller::default(),
                    Set {
                        name: "sub2api".to_owned(),
                        value: new_key_value,
                    },
                )
                .await;
            if let Some(next_refresh) = new_refresh {
                let value = String::from_utf8_lossy(next_refresh.as_bytes()).into_owned();
                let _ = secrets
                    .set(
                        Caller::default(),
                        Set {
                            name: SUB2API_REFRESH_SECRET.to_owned(),
                            value,
                        },
                    )
                    .await;
            }
            let retry = send_direct_or_proxy(host, secret_get(me_url, "sub2api", &pin), proxy)
                .await
                .ok_or(Problem::Network)?;
            if let Some(problem) = status_problem(retry.status) {
                return Err(problem);
            }
            return sub2api_me_balance(&retry.body);
        }
    }
    if matches!(me.status, 401 | 403 | 404) && !has_refresh {
        let usage = send_direct_or_proxy(
            host,
            secret_get(format!("{base}/v1/usage"), "sub2api", &pin),
            proxy,
        )
        .await
        .ok_or(Problem::Network)?;
        if status_problem(usage.status).is_none()
            && let Ok(found) = sub2api_usage_balance(&usage.body)
        {
            return Ok(found);
        }
    }
    Err(status_problem(me.status).unwrap_or(Problem::InvalidResponse))
}

pub fn origin_name(relay: Relay) -> String {
    format!("{}.origin", relay.id())
}

pub async fn origin(secrets: &dyn Secrets, relay: Relay) -> Option<String> {
    let get = Get {
        name: origin_name(relay),
        plugin: None,
    };
    let found = secrets.get(Caller::default(), get).await.ok()?;
    Some(found.value).filter(|value| !value.is_empty())
}

pub async fn read(
    host: Host,
    secrets: Arc<dyn Secrets>,
    facts: Facts,
    options: Options,
    mut state: State,
) -> State {
    let relay = options.relay;
    if !state.saved && !options.manual && state.pace.tried_ms > 0 && options.now < state.pace.next_ms {
        return state;
    }
    let Ok(names) = secrets.list(Caller::default(), List::default()).await else {
        return state;
    };
    state.saved = names.names.iter().any(|name| name == relay.id());
    state.has_refresh = relay == Relay::Sub2Api
        && names
            .names
            .iter()
            .any(|name| name == SUB2API_REFRESH_SECRET);
    let unbound = relay != Relay::OpenRouter
        && (state.url.is_none()
            || origin(secrets.as_ref(), relay).await != state.url.as_deref().and_then(authority));
    if !state.saved || unbound {
        state.wallets.clear();
        state.updated_ms = None;
        state.problem = Some(Problem::NoCredentials);
        state.pace.worked(options.now, NO_KEY_GAP_MS);
        return state;
    }
    let had_none = state.problem == Some(Problem::NoCredentials);
    let due = if options.manual {
        options.now - state.pace.tried_ms >= REFRESH_GAP_MS
    } else {
        had_none || options.now >= state.pace.next_ms
    };
    if !due {
        return state;
    }
    let proxy = facts.proxy(&options.proxy_setting);
    let result = match relay {
        Relay::OpenRouter => ask_openrouter(&host, proxy.as_deref()).await,
        Relay::NewApi => {
            ask_newapi(&host, state.url.as_deref().unwrap_or_default(), proxy.as_deref()).await
        }
        Relay::Sub2Api => {
            ask_sub2api(
                &host,
                &secrets,
                state.url.as_deref().unwrap_or_default(),
                state.has_refresh,
                proxy.as_deref(),
            )
            .await
        }
    };
    match result {
        Ok((balance, currency)) => {
            state.updated_ms = Some(options.now);
            state.wallets = vec![wallet(balance, &currency)];
            state.problem = None;
        }
        Err(problem @ (Problem::LoginRequired | Problem::Forbidden | Problem::NoCredentials)) => {
            state.wallets.clear();
            state.updated_ms = None;
            state.problem = Some(problem);
        }
        Err(problem) => {
            state.problem = Some(problem);
        }
    }
    state.pace.worked(options.now, CACHE_MS);
    state
}
