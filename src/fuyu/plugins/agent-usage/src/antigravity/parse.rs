use fuyu_contracts_ai::usage::{Usage, Window};
use serde_json::{Value, json};

use crate::parse;

const GEMINI_5H: &str = "gemini5h";
const GEMINI_7D: &str = "gemini7d";
const OTHER_5H: &str = "3p5h";
const OTHER_7D: &str = "3p7d";

fn window(name: &str, remaining: f64, reset: Option<i64>) -> Window {
    parse::window(
        name,
        ((1.0 - remaining.clamp(0.0, 1.0)) * 100.0).clamp(0.0, 100.0),
        reset,
    )
}

fn live(quota: &Value, now: i64) -> Option<(f64, Option<i64>)> {
    if quota["disabled"].as_bool() == Some(true) {
        return None;
    }
    let reset = quota["resetTime"]
        .as_str()
        .and_then(parse::iso_ms)
        .filter(|at| *at > 0);
    if reset.is_some_and(|at| at <= now) {
        return None;
    }
    let raw = &quota["remainingFraction"];
    let remaining = match raw.as_f64().or_else(|| raw.as_str()?.trim().parse().ok()) {
        Some(value) => value,
        None if raw.is_null() && reset.is_some() => 0.0,
        None => return None,
    };
    remaining.is_finite().then_some((remaining, reset))
}

fn tightest(slot: &mut Option<Window>, candidate: Window) {
    if slot
        .as_ref()
        .is_none_or(|known| candidate.used > known.used)
    {
        *slot = Some(candidate);
    }
}

pub fn summary(body: &Value, now: i64) -> Option<Usage> {
    let groups = body["response"]["groups"]
        .as_array()
        .or_else(|| body["groups"].as_array())?;
    let mut usage = Usage::default();
    let (mut other_5h, mut other_7d, mut spare_5h, mut spare_7d) = (None, None, None, None);
    for group in groups {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            let Some((remaining, reset)) = live(bucket, now) else {
                continue;
            };
            let (slot, name) = match bucket["bucketId"].as_str() {
                Some("gemini-5h") => (&mut usage.five_hour, GEMINI_5H),
                Some("gemini-weekly") => (&mut usage.seven_day, GEMINI_7D),
                Some("3p-5h") => (&mut other_5h, OTHER_5H),
                Some("3p-weekly") => (&mut other_7d, OTHER_7D),
                _ => match bucket["window"].as_str() {
                    Some("5h") => (&mut spare_5h, ""),
                    Some("weekly") => (&mut spare_7d, ""),
                    _ => continue,
                },
            };
            tightest(slot, window(name, remaining, reset));
        }
    }
    usage.models.extend(other_5h);
    usage.models.extend(other_7d);
    usage.five_hour = usage.five_hour.or(spare_5h);
    usage.seven_day = usage.seven_day.or(spare_7d);
    parse::has_windows(&usage).then_some(usage)
}

fn pooled<'a>(configs: impl Iterator<Item = (&'a str, &'a Value)>, now: i64) -> Option<Usage> {
    let mut gemini: Option<(f64, Option<i64>)> = None;
    let mut other: Option<(f64, Option<i64>)> = None;
    for (label, quota) in configs {
        let Some((remaining, reset)) = live(quota, now) else {
            continue;
        };
        let slot = if label.to_ascii_lowercase().contains("gemini") {
            &mut gemini
        } else {
            &mut other
        };
        if slot.is_none_or(|(best, _)| remaining < best) {
            *slot = Some((remaining, reset));
        }
    }
    let mut usage = Usage {
        five_hour: gemini.map(|(remaining, reset)| window(GEMINI_5H, remaining, reset)),
        ..Usage::default()
    };
    if let Some((remaining, reset)) = other {
        if usage.five_hour.is_none() {
            usage.five_hour = Some(window("", remaining, reset));
        } else {
            usage.models.push(window(OTHER_5H, remaining, reset));
        }
    }
    parse::has_windows(&usage).then_some(usage)
}

fn labelled(items: &Value, now: i64) -> Option<Usage> {
    let items = items.as_array()?.iter().filter_map(|item| {
        let label = item["label"].as_str()?.trim();
        (!label.is_empty()).then_some((label, &item["quotaInfo"]))
    });
    pooled(items, now)
}

pub fn user_status(body: &Value, now: i64) -> Option<Usage> {
    labelled(
        &body["userStatus"]["cascadeModelConfigData"]["clientModelConfigs"],
        now,
    )
}

pub fn model_configs(body: &Value, now: i64) -> Option<Usage> {
    labelled(&body["clientModelConfigs"], now)
}

pub fn plan(body: &Value) -> Option<String> {
    let status = &body["userStatus"];
    parse::text(&status["userTier"]["name"])
        .or_else(|| parse::text(&status["planStatus"]["planInfo"]["planName"]))
}

pub fn cloud_models(body: &Value, now: i64) -> Option<Usage> {
    let items = body["models"].as_object()?.values().filter_map(|model| {
        if model["isInternal"].as_bool() == Some(true) {
            return None;
        }
        let label = model["displayName"]
            .as_str()
            .or_else(|| model["label"].as_str())?
            .trim();
        (!label.is_empty()).then_some((label, &model["quotaInfo"]))
    });
    pooled(items, now)
}

pub fn agy(text: &str, now: i64) -> Option<Usage> {
    let printed: Value = serde_json::from_str(text.trim()).ok()?;
    let groups: Vec<Value> = printed["command"]["data"]["groups"]
        .as_array()?
        .iter()
        .map(|group| {
            let buckets: Vec<Value> = group["buckets"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|bucket| {
                    json!({
                        "bucketId": bucket["id"],
                        "window": bucket["window"],
                        "remainingFraction": bucket["remaining_fraction"],
                        "resetTime": bucket["reset_time"],
                        "disabled": bucket["disabled"],
                    })
                })
                .collect();
            json!({ "buckets": buckets })
        })
        .collect();
    summary(&json!({ "groups": groups }), now)
}
