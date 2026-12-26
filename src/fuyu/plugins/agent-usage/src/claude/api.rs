use fuyu_contracts_ai::usage::{Problem, ResetCredit, Window};
use serde_json::Value;

use crate::{
    host::{Host, Secret, join},
    http, parse,
};

const URL: &str = "https://api.anthropic.com/api/oauth/usage?cedar_ember=1";
const REDEEM_URL: &str = "https://clau.de/reset";
const CREDENTIALS: &str = ".credentials.json";
const CREDENTIALS_LIMIT: u64 = 256 * 1024;
const MAX_RESETS: u64 = 100;
pub const AGENT: &str = concat!("Fuyu/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Default)]
pub struct Limits {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub reset_credits: Vec<ResetCredit>,
}

#[derive(Debug, Clone, Copy)]
pub struct Failed {
    pub problem: Problem,
    pub retry_after_ms: Option<i64>,
}

impl From<Problem> for Failed {
    fn from(problem: Problem) -> Self {
        Self {
            problem,
            retry_after_ms: None,
        }
    }
}

pub fn credentials_path(dir: &str) -> String {
    join(dir, CREDENTIALS)
}

async fn token(host: &Host, dir: &str, now: i64) -> Result<Secret, Problem> {
    let text = host
        .text(&credentials_path(dir), CREDENTIALS_LIMIT)
        .await
        .ok_or(Problem::NoCredentials)?;
    let saved: Value = serde_json::from_str(&text).map_err(|_| Problem::NoCredentials)?;
    let login = &saved["claudeAiOauth"];
    let secret = login["accessToken"]
        .as_str()
        .and_then(Secret::new)
        .ok_or(Problem::NoCredentials)?;
    if login["expiresAt"].as_i64().is_some_and(|at| at < now) {
        return Err(Problem::TokenExpired);
    }
    Ok(secret)
}

pub async fn fetch(
    host: &Host,
    dir: &str,
    proxy: Option<&str>,
    now: i64,
) -> Result<Limits, Failed> {
    let proxy = proxy.ok_or(Problem::NoProxy)?.to_owned();
    let secret = token(host, dir, now).await?;
    let headers = vec![
        secret.bearer(),
        ("anthropic-beta".to_owned(), "oauth-2025-04-20".to_owned()),
        ("User-Agent".to_owned(), AGENT.to_owned()),
    ];
    let request = http::through(http::get(URL.to_owned(), headers, 20_000), Some(proxy));
    let answer = http::send(&*host.net, request)
        .await
        .ok_or(Problem::Network)?;
    let problem = match answer.status {
        401 => Problem::LoginRequired,
        403 => Problem::Forbidden,
        429 => Problem::RateLimited,
        _ if answer.ok() => {
            return serde_json::from_str(&answer.body)
                .ok()
                .and_then(|value| limits(&value))
                .ok_or(Problem::InvalidResponse.into());
        }
        _ => Problem::Http,
    };
    Err(Failed {
        problem,
        retry_after_ms: answer.retry_after_ms,
    })
}

fn window(value: &Value, keys: &[&str]) -> Option<Window> {
    let used = keys.iter().find_map(|key| parse::percent(&value[*key]))?;
    Some(parse::window("", used, parse::moment(&value["resets_at"])))
}

pub fn limits(value: &Value) -> Option<Limits> {
    let mut found = Limits::default();
    for entry in value["limits"].as_array().into_iter().flatten() {
        let slot = match entry["kind"].as_str() {
            Some("session") => &mut found.five_hour,
            Some("weekly_all") => &mut found.seven_day,
            _ => continue,
        };
        if slot.is_none() {
            *slot = window(entry, &["percent", "utilization"]);
        }
    }
    found.five_hour = found
        .five_hour
        .or_else(|| window(&value["five_hour"], &["utilization"]));
    found.seven_day = found
        .seven_day
        .or_else(|| window(&value["seven_day"], &["utilization"]));
    found.reset_credits = credits(&value["cedar_ember"]).unwrap_or_default();
    (found.five_hour.is_some() || found.seven_day.is_some()).then_some(found)
}

fn grant_time(value: &Value) -> Option<Option<i64>> {
    match value {
        Value::Null => Some(None),
        Value::String(text) if text.trim().is_empty() => Some(None),
        _ => parse::moment(value).map(Some),
    }
}

fn credits(block: &Value) -> Option<Vec<ResetCredit>> {
    block["eligible"].as_bool()?;
    let mut parsed: Vec<ResetCredit> = Vec::new();
    let mut seen = Vec::new();
    for grant in block["grants"].as_array()? {
        let id = grant["id"].as_str().filter(|id| {
            let allowed = |byte: u8| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
            };
            !id.is_empty() && id.len() <= 40 && id.bytes().all(allowed)
        })?;
        if seen.contains(&id) {
            return None;
        }
        seen.push(id);
        let count = |key: &str| {
            grant[key]
                .as_u64()
                .filter(|count| *count <= MAX_RESETS)
                .and_then(|count| u32::try_from(count).ok())
        };
        let (total, remaining) = (count("resets_total")?, count("resets_left")?);
        if remaining > total {
            return None;
        }
        let expires_at_ms = grant_time(&grant["ends_at"])?;
        grant_time(&grant["starts_at"])?;
        if grant["paused"].as_bool().unwrap_or(false) || remaining == 0 {
            continue;
        }
        parsed.push(ResetCredit::new()
            .with_id(id.to_owned())
            .with_remaining(remaining)
            .with_total(total)
            .with_expires_at_ms(expires_at_ms)
            .with_redeem_url(Some(REDEEM_URL.to_owned())));
    }
    fuyu_plugin::sort_few(&mut parsed, |a, b| {
        a.expires_at_ms
            .cmp(&b.expires_at_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    Some(parsed)
}
