use fuyu_contracts_ai::usage::{Source, Usage, Window};
use fuyu_system_data::fs::{Entry, Kind};
use serde_json::Value;

use crate::{
    host::{Host, join},
    parse,
};

const DAY_FOLDERS: usize = 7;
const FILES: usize = 20;
const TAIL: u64 = 256 * 1024;
const DAY_MINUTES: i64 = 24 * 60;

async fn folders(host: &Host, path: &str) -> Vec<String> {
    let mut names: Vec<String> = host
        .list(path)
        .await
        .into_iter()
        .filter(|entry| entry.kind == Kind::Dir)
        .map(|entry| entry.name)
        .collect();
    fuyu_plugin::sort_few(&mut names, |a, b| b.cmp(a));
    names.into_iter().map(|name| join(path, &name)).collect()
}

async fn recent_days(host: &Host, sessions: &str) -> Vec<String> {
    let mut days = Vec::new();
    for year in folders(host, sessions).await {
        for month in folders(host, &year).await {
            days.extend(folders(host, &month).await);
            if days.len() >= DAY_FOLDERS {
                days.truncate(DAY_FOLDERS);
                return days;
            }
        }
    }
    days
}

pub async fn read(host: &Host, dir: &str) -> Option<Usage> {
    let mut files: Vec<(String, Entry)> = Vec::new();
    for day in recent_days(host, &join(dir, "sessions")).await {
        let listed = host.list(&day).await.into_iter();
        files.extend(
            listed
                .filter(|entry| entry.kind == Kind::File && entry.name.ends_with(".jsonl"))
                .map(|entry| (join(&day, &entry.name), entry)),
        );
    }
    fuyu_plugin::sort_few(&mut files, |a, b| (b.1.modified_ms, &b.1.name).cmp(&(a.1.modified_ms, &a.1.name)));
    for (path, entry) in files.into_iter().take(FILES) {
        let start = entry.size.saturating_sub(TAIL);
        let Some(bytes) = host.bytes(&path, start, Some(TAIL)).await else {
            continue;
        };
        if let Some(usage) = tail(&String::from_utf8_lossy(&bytes), start > 0) {
            return Some(usage);
        }
    }
    None
}

pub fn tail(text: &str, cut: bool) -> Option<Usage> {
    let text = if cut { text.split_once('\n')?.1 } else { text };
    text.lines()
        .rev()
        .filter(|line| line.contains("token_count"))
        .find_map(record)
}

fn record(line: &str) -> Option<Usage> {
    let record: Value = serde_json::from_str(line).ok()?;
    let payload = &record["payload"];
    if payload["type"] != "token_count" {
        return None;
    }
    let limits = &payload["rate_limits"];
    let written = record["timestamp"].as_str().and_then(parse::iso_ms);
    let mut usage = Usage {
        updated_ms: written,
        plan: parse::capitalized(&limits["plan_type"]),
        source: Source::Codex,
        ..Usage::default()
    };
    for (key, short) in [("primary", true), ("secondary", false)] {
        let window = &limits[key];
        let Some(used) = window["used_percent"]
            .as_f64()
            .filter(|used| used.is_finite())
        else {
            continue;
        };
        let resets = parse::moment(&window["resets_at"]).or_else(|| {
            let seconds = window["resets_in_seconds"]
                .as_i64()
                .filter(|seconds| *seconds >= 0)?;
            Some(written? + seconds.saturating_mul(1000))
        });
        let found = parse::window("", used.clamp(0.0, 100.0), resets);
        place(&mut usage, found, window["window_minutes"].as_i64(), short);
    }
    parse::has_windows(&usage).then_some(usage)
}

pub fn place(usage: &mut Usage, mut window: Window, minutes: Option<i64>, short: bool) {
    let named = |window: &mut Window, name: &str| name.clone_into(&mut window.name);
    match minutes {
        Some(minutes) if minutes > 10 * DAY_MINUTES => {
            named(&mut window, "month");
            usage.models.push(window);
        }
        Some(minutes) if minutes > DAY_MINUTES => {
            usage.seven_day.get_or_insert(window);
        }
        Some(minutes) if minutes > 6 * 60 => {
            named(&mut window, "day");
            if usage.five_hour.is_none() {
                usage.five_hour = Some(window);
            } else {
                usage.models.push(window);
            }
        }
        Some(_) => {
            usage.five_hour.get_or_insert(window);
        }
        None => {
            let slot = if short {
                &mut usage.five_hour
            } else {
                &mut usage.seven_day
            };
            slot.get_or_insert(window);
        }
    }
}
