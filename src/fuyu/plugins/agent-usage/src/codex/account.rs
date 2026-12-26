use fuyu_contracts_ai::usage::{ResetCredit, Source, Usage};
use fuyu_plugin::api::Caller;
use serde_json::Value;

use super::local::place;
use crate::{
    claude::magpie::loopback,
    host::{Host, Secret, join},
    http, parse,
};

const DEFAULT_BASE: &str = "https://chatgpt.com/backend-api";
const REDEEM_URL: &str = "https://chatgpt.com/codex/settings/usage";
const AUTH_LIMIT: u64 = 64 * 1024;
const TIMEOUT_MS: u32 = 8_000;

struct Auth {
    token: Secret,
    account: Option<Secret>,
}

fn auth(text: &str) -> Option<Auth> {
    let saved: Value = serde_json::from_str(text).ok()?;
    let tokens = &saved["tokens"];
    let secret = |names: [&str; 2]| {
        names
            .iter()
            .find_map(|name| tokens[*name].as_str().and_then(Secret::new))
    };
    Some(Auth {
        token: secret(["access_token", "accessToken"])?,
        account: secret(["account_id", "accountId"]),
    })
}

fn secure(url: &str) -> bool {
    if url.contains(['?', '#', '\\']) || url.chars().any(char::is_whitespace) {
        return false;
    }
    let host = url
        .get(..8)
        .filter(|scheme| scheme.eq_ignore_ascii_case("https://"))
        .map(|_| url[8..].split('/').next().unwrap_or_default());
    match host {
        Some(host) => !host.is_empty() && !host.contains('@'),
        None => loopback(url),
    }
}

pub fn base_url(parsed: Option<&Value>) -> Option<String> {
    let Some(parsed) = parsed else {
        return Some(DEFAULT_BASE.to_owned());
    };
    let profiled = parsed
        .get("profile")
        .and_then(Value::as_str)
        .and_then(|name| parsed.get("profiles")?.get(name)?.get("chatgpt_base_url"));
    let Some(set) = profiled.or_else(|| parsed.get("chatgpt_base_url")) else {
        return Some(DEFAULT_BASE.to_owned());
    };
    let url = set.as_str()?.trim().trim_end_matches('/');
    if url.is_empty() {
        return Some(DEFAULT_BASE.to_owned());
    }
    secure(url).then(|| url.to_owned())
}

async fn get(host: &Host, url: String, auth: &Auth) -> Option<Value> {
    let mut headers = vec![
        ("Accept".to_owned(), "application/json".to_owned()),
        ("User-Agent".to_owned(), "Codex Desktop".to_owned()),
        ("originator".to_owned(), "Codex Desktop".to_owned()),
        auth.token.bearer(),
    ];
    headers.extend(
        auth.account
            .as_ref()
            .map(|account| account.header("ChatGPT-Account-ID", "")),
    );
    let answer = http::send(&*host.net, http::get(url, headers, TIMEOUT_MS)).await?;
    answer
        .ok()
        .then(|| serde_json::from_str(&answer.body).ok())
        .flatten()
}

pub struct Refused;

pub async fn address(host: &Host, dir: &str) -> (Option<String>, bool) {
    let config = host
        .text(&join(dir, "config.toml"), 1024 * 1024)
        .await
        .unwrap_or_default();
    if config.is_empty() {
        return (base_url(None), false);
    }
    match host.parser.toml(Caller::default(), config).await {
        Ok(parsed) => (base_url(parsed.as_ref()), parsed.is_none()),
        Err(_) => (None, false),
    }
}

pub fn path(dir: &str) -> String {
    join(dir, "auth.json")
}

pub async fn read(
    host: &Host,
    dir: &str,
    base: &str,
    now: i64,
) -> Option<Result<Usage, Refused>> {
    let text = host.text(&path(dir), AUTH_LIMIT).await?;
    let auth = auth(&text)?;
    let body = get(host, format!("{base}/wham/usage"), &auth).await;
    let Some(mut found) = body.and_then(|body| usage(&body, now)) else {
        return Some(Err(Refused));
    };
    if let Some(body) = get(host, format!("{base}/wham/rate-limit-reset-credits"), &auth).await {
        found.reset_credits = credits(&body, now);
    }
    Some(Ok(found))
}

fn window(
    value: &Value,
    name: &str,
    now: i64,
) -> Option<(Option<i64>, fuyu_contracts_ai::usage::Window)> {
    let used = value["used_percent"]
        .as_f64()
        .filter(|used| used.is_finite())?;
    let resets = parse::moment(&value["reset_at"])
        .or_else(|| parse::moment(&value["resets_at"]))
        .or_else(|| {
            let after = value["reset_after_seconds"]
                .as_i64()
                .or_else(|| value["resets_in_seconds"].as_i64())?;
            (after >= 0).then(|| now + after.saturating_mul(1000))
        });
    let minutes = value["limit_window_seconds"]
        .as_i64()
        .map(|seconds| seconds / 60)
        .or_else(|| value["window_minutes"].as_i64());
    Some((minutes, parse::window(name, used.clamp(0.0, 100.0), resets)))
}

pub fn usage(body: &Value, now: i64) -> Option<Usage> {
    let mut usage = Usage {
        updated_ms: Some(now),
        plan: parse::capitalized(&body["plan_type"]),
        source: Source::Codex,
        ..Usage::default()
    };
    for (key, short) in [("primary_window", true), ("secondary_window", false)] {
        if let Some((minutes, found)) = window(&body["rate_limit"][key], "", now) {
            place(&mut usage, found, minutes, short);
        }
    }
    for extra in body["additional_rate_limits"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(label) =
            parse::text(&extra["limit_name"]).or_else(|| parse::text(&extra["metered_feature"]))
        else {
            continue;
        };
        usage.models.extend(
            window(&extra["rate_limit"]["primary_window"], &label, now).map(|(_, found)| found),
        );
    }
    parse::has_windows(&usage).then_some(usage)
}

pub fn credits(body: &Value, now: i64) -> Vec<ResetCredit> {
    let credit = |id: String, count: u32, expires_at_ms: Option<i64>| ResetCredit {
        id,
        remaining: count,
        total: count,
        expires_at_ms,
        redeem_url: Some(REDEEM_URL.to_owned()),
    };
    if let Some(listed) = body["credits"].as_array() {
        let mut found: Vec<ResetCredit> = listed
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item["status"]
                    .as_str()
                    .is_some_and(|status| status.eq_ignore_ascii_case("available"))
            })
            .filter_map(|(index, item)| {
                let expires = parse::moment(&item["expires_at"]);
                if expires.is_some_and(|expires| expires <= now) {
                    return None;
                }
                let id = parse::text(&item["id"])
                    .unwrap_or_else(|| format!("codex-credit-{}", index + 1));
                Some(credit(id, 1, expires))
            })
            .collect();
        fuyu_plugin::sort_few(&mut found, |a, b| {
            a.expires_at_ms
                .cmp(&b.expires_at_ms)
                .then_with(|| a.id.cmp(&b.id))
        });
        return found;
    }
    let count = body["available_count"]
        .as_u64()
        .and_then(|count| u32::try_from(count).ok())
        .filter(|count| *count > 0);
    count
        .map(|count| credit("codex-banked".to_owned(), count, None))
        .into_iter()
        .collect()
}

pub fn merge(local: Option<Usage>, account: Option<Usage>) -> Option<Usage> {
    match (local, account) {
        (Some(local), Some(account)) => Some(if account.updated_ms >= local.updated_ms {
            Usage {
                plan: account.plan.clone().or(local.plan),
                ..account
            }
        } else if account.reset_credits.is_empty() {
            local
        } else {
            Usage {
                reset_credits: account.reset_credits,
                ..local
            }
        }),
        (local, account) => local.or(account),
    }
}
