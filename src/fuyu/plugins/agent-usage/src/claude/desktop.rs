use fuyu_contracts_ai::usage::{Source, Usage};
use fuyu_system_data::fs::Kind;
use serde_json::Value;

use crate::{
    host::{Facts, Host, join},
    parse,
};

const FILE: &str = "plan-usage-history.json";
const LIMIT: u64 = 4 * 1024 * 1024;
const FIVE_HOURS: i64 = 5 * 3_600_000;
const SEVEN_DAYS: i64 = 7 * 86_400_000;
pub const FRESH: i64 = 30 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub at: i64,
    pub five_hour: Option<f64>,
    pub seven_day: Option<f64>,
}

async fn claude_folders(host: &Host, root: &str, rest: &str, found: &mut Vec<String>) {
    let mut entries = host.list(root).await;
    fuyu_plugin::sort_few(&mut entries, |a, b| a.name.cmp(&b.name));
    for entry in entries {
        if entry.kind == Kind::Dir && entry.name.to_ascii_lowercase().starts_with("claude_") {
            found.push(
                join(&join(root, &entry.name), rest)
                    .trim_end_matches('/')
                    .to_owned(),
            );
        }
    }
}

pub async fn app_dirs(host: &Host, facts: &Facts) -> Vec<String> {
    if facts.mac {
        return vec![join(&facts.home, "Library/Application Support/Claude")];
    }
    let local = join(&facts.home, "AppData/Local");
    let mut found = vec![join(&facts.home, "AppData/Roaming/Claude")];
    claude_folders(
        host,
        &join(&local, "Packages"),
        "LocalCache/Roaming/Claude",
        &mut found,
    )
    .await;
    claude_folders(host, &join(&local, "Claude-Data"), "", &mut found).await;
    found
}

pub fn newest_sample(text: &str, organization: Option<&str>, now: i64) -> Option<Sample> {
    let history: Value = serde_json::from_str(text).ok()?;
    let samples = history["samples"].as_array()?.iter().filter_map(|sample| {
        let at = sample["t"].as_i64().filter(|at| *at > 0 && *at <= now)?;
        if organization
            .zip(sample["org"].as_str())
            .is_some_and(|(mine, theirs)| mine != theirs)
        {
            return None;
        }
        let used = |key: &str| parse::percent(&sample["u"][key]);
        let found = Sample {
            at,
            five_hour: used("fh"),
            seven_day: used("sd"),
        };
        (found.five_hour.is_some() || found.seven_day.is_some()).then_some(found)
    });
    samples.max_by_key(|sample| sample.at)
}

pub async fn read(
    host: &Host,
    facts: &Facts,
    organization: Option<&str>,
    now: i64,
) -> Option<Sample> {
    let mut newest: Option<Sample> = None;
    for dir in app_dirs(host, facts).await {
        let Some(text) = host.text(&join(&dir, FILE), LIMIT).await else {
            continue;
        };
        if let Some(sample) = newest_sample(&text, organization, now)
            && newest.is_none_or(|known| sample.at > known.at)
        {
            newest = Some(sample);
        }
    }
    newest
}

pub fn fill_in(usage: Option<Usage>, sample: Option<Sample>, now: i64) -> Option<Usage> {
    let Some(sample) = sample else { return usage };
    if usage
        .as_ref()
        .and_then(|usage| usage.updated_ms)
        .is_some_and(|at| at >= sample.at)
    {
        return usage;
    }
    let age = now - sample.at;
    let before = usage.clone().unwrap_or_default();
    let window = |used: Option<f64>, length: i64, earlier: Option<i64>| {
        let used = used.filter(|_| age < length)?;
        Some(parse::window(
            "",
            used,
            earlier.filter(|reset| *reset > sample.at),
        ))
    };
    let five_hour = window(
        sample.five_hour,
        FIVE_HOURS,
        before
            .five_hour
            .as_ref()
            .and_then(|window| window.resets_at_ms),
    );
    let seven_day = window(
        sample.seven_day,
        SEVEN_DAYS,
        before
            .seven_day
            .as_ref()
            .and_then(|window| window.resets_at_ms),
    );
    if five_hour.is_none() && seven_day.is_none() {
        return usage;
    }
    let problem = before.problem.filter(|_| age >= FRESH);
    Some(before.with_problem(problem)
        .with_updated_ms(Some(sample.at))
        .with_five_hour(five_hour)
        .with_seven_day(seven_day)
        .with_models(Vec::new())
        .with_source(Source::ClaudeDesktop))
}
