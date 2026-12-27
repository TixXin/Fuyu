use std::collections::BTreeMap;

use fuyu_contracts_ai::usage::{Problem, Usage};
use fuyu_system_machine::process::Run;
use serde_json::Value;

use super::parse;
use crate::{
    host::{Facts, Host, Secret, join},
    http,
    parse::iso_ms,
};

pub const CLI_TOKEN: &str = "antigravity-cli/antigravity-oauth-token";
pub const TOKEN_FILES: [&str; 3] = [
    "jetski-standalone-oauth-token",
    CLI_TOKEN,
    "oauth_creds.json",
];
const TOKEN_LIMIT: u64 = 64 * 1024;
const CLOUD_BASES: [&str; 2] = [
    "https://daily-cloudcode-pa.googleapis.com",
    "https://cloudcode-pa.googleapis.com",
];
const TIMEOUT_MS: u32 = 8_000;
const AGY_TIMEOUT_MS: u64 = 40_000;

pub fn token(text: &str, now: i64) -> Result<Option<Secret>, Problem> {
    let Ok(value) = serde_json::from_str::<Value>(text.trim()) else {
        return Ok(None);
    };
    let inner = value
        .get("token")
        .filter(|inner| inner.is_object())
        .unwrap_or(&value);
    let Some(secret) = inner["access_token"]
        .as_str()
        .or_else(|| inner["accessToken"].as_str())
        .and_then(Secret::new)
    else {
        return Ok(None);
    };
    let expires = ["expiry", "expires_at", "expiresAt"]
        .iter()
        .find_map(|key| inner[*key].as_str())
        .and_then(iso_ms)
        .or_else(|| inner["expiry_date"].as_i64());
    if expires.is_some_and(|expires| expires <= now) {
        return Err(Problem::TokenExpired);
    }
    Ok(Some(secret))
}

async fn saved(host: &Host, gemini: &str, now: i64) -> Result<Secret, Problem> {
    let mut expired = None;
    for name in TOKEN_FILES {
        let Some(text) = host.text(&join(gemini, name), TOKEN_LIMIT).await else {
            continue;
        };
        match token(&text, now) {
            Ok(Some(secret)) => return Ok(secret),
            Ok(None) => {}
            Err(problem) => expired = Some(problem),
        }
    }
    Err(expired.unwrap_or(Problem::NoCredentials))
}

async fn post(
    host: &Host,
    url: String,
    secret: &Secret,
    proxy: Option<&str>,
) -> Result<Value, Problem> {
    let headers = vec![
        ("Accept".to_owned(), "application/json".to_owned()),
        ("User-Agent".to_owned(), "antigravity".to_owned()),
        secret.bearer(),
    ];
    let request = http::through(
        http::post(url, headers, "{}".to_owned(), TIMEOUT_MS),
        proxy.map(str::to_owned),
    );
    let answer = http::send(&*host.net, request)
        .await
        .ok_or(Problem::Network)?;
    match answer.status {
        _ if answer.ok() => Ok(serde_json::from_str(&answer.body).unwrap_or(Value::Null)),
        401 | 403 => Err(Problem::LoginRequired),
        404 | 405 | 501 => Err(Problem::EndpointChanged),
        429 => Err(Problem::RateLimited),
        _ => Err(Problem::Http),
    }
}

fn combine(found: Option<Usage>, models: Usage) -> Usage {
    let Some(mut found) = found else {
        return models;
    };
    if found.five_hour.is_none() {
        found.five_hour = models.five_hour;
    }
    if found.models.is_empty() {
        found.models = models.models;
    }
    found
}

fn stops(problem: Problem) -> bool {
    matches!(problem, Problem::LoginRequired | Problem::RateLimited)
}

pub async fn cloud(
    host: &Host,
    gemini: &str,
    proxy: Option<&str>,
    now: i64,
) -> Result<Usage, Problem> {
    let secret = saved(host, gemini, now).await?;
    let mut last = None;
    for base in CLOUD_BASES {
        let mut found = None;
        match post(
            host,
            format!("{base}/v1internal:retrieveUserQuotaSummary"),
            &secret,
            proxy,
        )
        .await
        {
            Ok(body) => found = parse::summary(&body, now),
            Err(problem) if stops(problem) => return Err(problem),
            Err(problem) => last = Some(problem),
        }
        if found.as_ref().is_none_or(|found| found.five_hour.is_none()) {
            match post(
                host,
                format!("{base}/v1internal:fetchAvailableModels"),
                &secret,
                proxy,
            )
            .await
            {
                Ok(body) => {
                    if let Some(models) = parse::cloud_models(&body, now) {
                        found = Some(combine(found, models));
                    }
                }
                Err(problem) if stops(problem) => return Err(problem),
                Err(problem) => last = Some(problem),
            }
        }
        if let Some(found) = found {
            return Ok(found);
        }
        last.get_or_insert(Problem::EndpointChanged);
    }
    Err(last.unwrap_or(Problem::EndpointChanged))
}

pub async fn agy(host: &Host, facts: &Facts, proxy: Option<String>, now: i64) -> Option<Usage> {
    let mut env = BTreeMap::new();
    if let Some(proxy) = proxy {
        env.insert("HTTPS_PROXY".to_owned(), proxy);
    }
    if facts.data.is_empty() {
        return None;
    }
    let folder = host.scratch(facts).await;
    let run = Run::new("agy".to_owned())
        .with_args(["usage", "--output-format", "json"]
            .map(str::to_owned)
            .to_vec())
        .with_cwd(Some(folder))
        .with_env(env)
        .with_env_remove(Vec::new())
        .with_stdin(Some(String::new()))
        .with_timeout_ms(Some(AGY_TIMEOUT_MS))
        .with_max_output(Some(256 * 1024));
    let output = host.run(run).await?;
    parse::agy(&output.stdout, now)
}
