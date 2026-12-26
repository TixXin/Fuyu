use fuyu_contracts_ai::usage::{Source, Usage};
use serde_json::Value;

use crate::{
    host::{Facts, Host, Secret, join},
    http, parse,
};

const SETTINGS_LIMIT: u64 = 1024 * 1024;

pub struct Gateway {
    base: String,
    token: Secret,
}

pub fn loopback(url: &str) -> bool {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"));
    let Some(authority) = rest.and_then(|rest| rest.split(['/', '?', '#']).next()) else {
        return false;
    };
    if authority.contains(['@', '\\']) {
        return false;
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(bracketed) => match bracketed.split_once(']') {
            Some((host, after)) => (host, after.strip_prefix(':').unwrap_or(after)),
            None => return false,
        },
        None => authority.split_once(':').unwrap_or((authority, "")),
    };
    port.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(host, "127.0.0.1" | "localhost" | "::1")
}

pub async fn gateway(host: &Host, facts: &Facts, dir: &str) -> Option<Gateway> {
    let settings = match host.text(&join(dir, "settings.json"), SETTINGS_LIMIT).await {
        Some(text) => serde_json::from_str::<Value>(&text).ok(),
        None => None,
    };
    let env = settings.as_ref().map(|settings| &settings["env"]);
    let base = env
        .and_then(|env| env["ANTHROPIC_BASE_URL"].as_str())
        .or_else(|| facts.var("ANTHROPIC_BASE_URL"))?
        .trim()
        .trim_end_matches('/')
        .to_owned();
    if !loopback(&base) {
        return None;
    }
    let token = env
        .and_then(|env| {
            ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"]
                .iter()
                .find_map(|key| env[*key].as_str().and_then(Secret::new))
        })
        .or_else(|| facts.anthropic_token().cloned())?;
    Some(Gateway { base, token })
}

pub enum Quotas {
    Found(Box<Usage>),
    None,
    Unsupported,
}

pub async fn quotas(host: &Host, gateway: &Gateway, now: i64) -> Quotas {
    let request = http::get(
        format!("{}/v1/magpie/quotas", gateway.base),
        vec![gateway.token.bearer()],
        15_000,
    );
    let Some(answer) = http::send(&*host.net, request).await else {
        return Quotas::None;
    };
    if answer.status == 404 {
        return Quotas::Unsupported;
    }
    let body = answer
        .ok()
        .then(|| serde_json::from_str::<Value>(&answer.body).ok())
        .flatten();
    match body.and_then(|body| usage(&body, now)) {
        Some(usage) => Quotas::Found(Box::new(usage)),
        None => Quotas::None,
    }
}

pub fn usage(body: &Value, now: i64) -> Option<Usage> {
    let accounts = body["data"].as_array()?;
    let windows = |account: &Value| account["windows"].as_array().cloned().unwrap_or_default();
    let five_hours = |account: &Value| {
        windows(account)
            .iter()
            .any(|window| window["name"] == "5 hours")
    };
    let account = accounts
        .iter()
        .find(|account| account["last"] == true && !windows(account).is_empty())
        .or_else(|| {
            accounts.iter().find(|account| {
                account["provider"]
                    .as_str()
                    .is_some_and(|name| name.ends_with("/claude"))
                    && !windows(account).is_empty()
            })
        })
        .or_else(|| accounts.iter().find(|account| five_hours(account)))?;
    let mut usage = Usage {
        updated_ms: Some(now),
        plan: parse::capitalized(&account["plan"]),
        source: Source::Magpie,
        ..Usage::default()
    };
    for window in windows(account) {
        let (Some(name), Some(used)) = (
            window["name"].as_str(),
            window["used"].as_f64().filter(|used| used.is_finite()),
        ) else {
            continue;
        };
        let found = parse::window(
            "",
            used.clamp(0.0, 100.0),
            parse::moment(&window["resetsAt"]),
        );
        match name {
            "5 hours" => usage.five_hour = Some(found),
            "7 days" => usage.seven_day = Some(found),
            _ => {
                if let Some(model) = name
                    .strip_prefix("7 days · ")
                    .map(str::trim)
                    .filter(|model| !model.is_empty())
                {
                    usage
                        .models
                        .push(parse::window(model, found.used, found.resets_at_ms));
                }
            }
        }
    }
    parse::has_windows(&usage).then_some(usage)
}
