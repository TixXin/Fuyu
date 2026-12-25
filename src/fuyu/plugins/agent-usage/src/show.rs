use fuyu_contracts_ai::usage::{Usage, Window};
use fuyu_plugin::{
    Env,
    view::{Amount, Level, Tone, Trail},
};

use crate::{
    alerts::stale,
    relay::truncate_amount,
    reset_feed::{OfficialResetEvent, ResetConfidence, ResetEventKind},
};

pub fn name(id: &str) -> &'static str {
    match id {
        "claudeCode" => "Claude Code",
        "codex" => "Codex",
        "glm" => "GLM Coding",
        "kimi" => "Kimi",
        "cursor" => "Cursor",
        "dsh" => "DeepSeek Harness",
        "workbuddy" => "WorkBuddy",
        "openrouter" => "OpenRouter",
        "newapi" => "New API",
        "sub2api" => "Sub2API",
        _ => "Antigravity",
    }
}

pub fn short_name(id: &str) -> &'static str {
    match id {
        "claudeCode" => "Claude",
        "dsh" => "DSH",
        other => name(other),
    }
}

pub fn currency_amount(currency: &str, raw: &str) -> String {
    let cut = truncate_amount(raw);
    match currency {
        "USD" => format!("${cut}"),
        "CNY" => format!("¥{cut}"),
        other => format!("{other} {cut}"),
    }
}

pub fn remaining_span(env: &Env, ms: i64) -> String {
    let total_minutes = ((ms + 59_999) / 60_000).max(1);
    if total_minutes < 60 {
        return env.tf("reset.spanMinutes", &[("count", &total_minutes)]);
    }
    let hours = (total_minutes + 59) / 60;
    if hours < 48 {
        return env.tf("reset.spanHours", &[("count", &hours)]);
    }
    let days = (hours + 23) / 24;
    env.tf("reset.spanDays", &[("count", &days)])
}

pub fn official_reset_text(env: &Env, event: &OfficialResetEvent, now: i64) -> (String, String) {
    let agent = event.provider.label();
    let title = match event.kind {
        ResetEventKind::GlobalResetScheduled => {
            let span = event
                .lead_minutes
                .filter(|&m| m > 0)
                .map(|m| env.tf("reset.spanMinutes", &[("count", &m)]))
                .or_else(|| {
                    event
                        .effective_at
                        .filter(|&at| at > now)
                        .map(|at| remaining_span(env, at - now))
                });
            match span {
                Some(span) => env.tf("reset.scheduledIn", &[("agent", &agent), ("span", &span)]),
                None => env.tf("reset.scheduled", &[("agent", &agent)]),
            }
        }
        ResetEventKind::BankedResetExpiring => {
            let span = event
                .expires_at
                .filter(|&at| at > now)
                .map(|at| remaining_span(env, at - now))
                .or_else(|| {
                    event
                        .lead_minutes
                        .filter(|&m| m > 0)
                        .map(|m| remaining_span(env, i64::from(m) * 60_000))
                })
                .unwrap_or_else(|| env.t("reset.soon").to_owned());
            env.tf("reset.expiring", &[("agent", &agent), ("span", &span)])
        }
        ResetEventKind::BankedResetGranted => env.tf("reset.banked", &[("agent", &agent)]),
        ResetEventKind::GlobalResetCompleted => env.tf("reset.completed", &[("agent", &agent)]),
    };
    let title = if event.confidence == ResetConfidence::Provisional {
        env.tf("reset.provisional", &[("title", &title)])
    } else {
        title
    };
    let body = if !event.summary.is_empty() {
        event.summary.clone()
    } else if !event.title.is_empty() {
        event.title.clone()
    } else {
        String::new()
    };
    (title, body)
}

pub fn live(usage: &Usage, now: i64) -> Usage {
    let over = |window: &Window| {
        usage
            .updated_ms
            .zip(window.resets_at_ms)
            .is_some_and(|(updated, reset)| updated < reset && reset <= now)
    };
    Usage {
        five_hour: usage.five_hour.clone().filter(|window| !over(window)),
        seven_day: usage.seven_day.clone().filter(|window| !over(window)),
        models: usage
            .models
            .iter()
            .filter(|window| !over(window))
            .cloned()
            .collect(),
        ..usage.clone()
    }
}

pub fn tone(used: f64, old: bool) -> Tone {
    if old {
        Tone::Dim
    } else if used >= 90.0 {
        Tone::Danger
    } else if used >= 70.0 {
        Tone::Warn
    } else {
        Tone::Accent
    }
}

pub fn remaining(env: &Env) -> bool {
    env.setting::<String>("show") == "remaining"
}

fn shown(env: &Env, used: f64) -> f64 {
    if remaining(env) {
        (100.0 - used).max(0.0)
    } else {
        used
    }
}

pub fn percent(env: &Env, used: f64) -> String {
    let key = if remaining(env) {
        "page.left"
    } else {
        "page.used"
    };
    env.tf(key, &[("percent", &(shown(env, used).round() as i64))])
}

pub fn amount(env: &Env, used: f64) -> Amount {
    Amount::Value((shown(env, used) / 100.0).clamp(0.0, 1.0))
}

pub fn ago(env: &Env, at: i64, now: i64) -> String {
    let minutes = (now - at).max(0) / 60_000;
    let (key, count) = match minutes {
        0 => ("ago.now", 0),
        1..60 => ("ago.minutes", minutes),
        60..1440 => ("ago.hours", minutes / 60),
        _ => ("ago.days", minutes / 1440),
    };
    env.tf(key, &[("count", &count)])
}

pub fn resets(env: &Env, at: i64, now: i64) -> String {
    let left = at - now;
    if left <= 0 {
        return env.t("page.resetsSoon").to_owned();
    }
    let minutes = (left + 59_999) / 60_000;
    let (days, hours) = (minutes / 1440, minutes / 60);
    if days > 0 {
        env.tf("page.resetsDays", &[("days", &days)])
    } else if hours > 0 {
        env.tf("page.resetsHours", &[("hours", &hours)])
    } else {
        env.tf("page.resetsMinutes", &[("minutes", &minutes)])
    }
}

pub fn span(env: &Env, window: &str) -> String {
    let key = format!("span.{window}");
    let found = env.t(&key);
    if found == key {
        window.to_owned()
    } else {
        found.to_owned()
    }
}

fn tightest(usage: &Usage) -> Option<(&str, &Window)> {
    let main = [
        ("fiveHour", &usage.five_hour),
        ("sevenDay", &usage.seven_day),
    ];
    let main: Vec<(&str, &Window)> = main
        .into_iter()
        .filter_map(|(key, window)| Some((key, window.as_ref()?)))
        .collect();
    let candidates = if main.is_empty() {
        usage
            .models
            .iter()
            .map(|window| (window.name.as_str(), window))
            .collect()
    } else {
        main
    };
    candidates.into_iter().reduce(|best, next| {
        if next.1.used > best.1.used {
            next
        } else {
            best
        }
    })
}

pub fn bar(env: &Env, accounts: &[(&str, &Usage)], now: i64) -> Option<Trail> {
    let mode: String = env.setting("bar");
    if mode != "high" && mode != "always" {
        return None;
    }
    let live: Vec<(&str, Usage)> = accounts
        .iter()
        .map(|(id, usage)| (*id, live(usage, now)))
        .collect();
    let mut best: Option<(&str, &str, f64, bool)> = None;
    for (id, usage) in &live {
        let Some((window, limit)) = tightest(usage) else {
            continue;
        };
        let old = stale(usage, now);
        let better = best.is_none_or(|(_, _, used, best_old)| {
            (best_old && !old) || (best_old == old && limit.used > used)
        });
        if better {
            best = Some((id, window, limit.used, old));
        }
    }
    let (id, window, used, old) = best?;
    let threshold: f64 = env.setting("barThreshold");
    let threshold = if threshold > 0.0 { threshold } else { 75.0 };
    if mode == "high" && (old || used < threshold) {
        return None;
    }
    let value = percent(env, used);
    let name = env.tf(
        "trail.name",
        &[
            ("agent", &short_name(id)),
            ("span", &span(env, window)),
            ("value", &value),
        ],
    );
    Some(Trail {
        text: value,
        progress: Some(amount(env, used)),
        tone: tone(used, old),
        level: Level::Ambient,
        name,
        ..Trail::default()
    })
}
