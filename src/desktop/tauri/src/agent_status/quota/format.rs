use crate::{
    kernel::{
        reminders::{Reminder, ReminderIcon},
        Locale,
    },
    reset_feed::{
        types::{ResetConfidence, ResetEventKind},
        OfficialResetEvent, ResetProvider,
    },
};

use super::alerts::{
    official_reset_action_url, BudgetPeriod, FormattedAlert, QuotaAlert, ReminderTarget,
    WindowAlertKind, OFFICIAL_RESET_REMINDER_PREFIX, QUOTA_REMINDER_PREFIX, QUOTA_REMINDER_SOURCE,
};

fn reset_provider_label(provider: ResetProvider) -> &'static str {
    match provider {
        ResetProvider::Codex => "Codex",
        ResetProvider::Antigravity => "Antigravity",
        ResetProvider::Claude => "Claude",
    }
}

pub(crate) fn format_usd(value: f64) -> String {
    if value >= 100.0 {
        format!("${value:.0}")
    } else {
        format!("${value:.2}")
    }
}

fn format_remaining_span(ms: i64, locale: Locale) -> String {
    let total_minutes = ((ms + 59_999) / 60_000).max(1);
    if total_minutes < 60 {
        return match locale {
            Locale::Chinese => format!("{total_minutes} 分钟后"),
            Locale::English => format!("{total_minutes}m"),
        };
    }
    let hours = (total_minutes + 59) / 60;
    if hours < 48 {
        return match locale {
            Locale::Chinese => format!("{hours} 小时后"),
            Locale::English => format!("{hours}h"),
        };
    }
    let days = (hours + 23) / 24;
    match locale {
        Locale::Chinese => format!("{days} 天后"),
        Locale::English => format!("{days}d"),
    }
}

fn window_label<'a>(window: &'a str, locale: Locale) -> &'a str {
    match (window, locale) {
        ("fiveHour", Locale::Chinese) => "5 小时",
        ("fiveHour", Locale::English) => "5-hour",
        ("sevenDay", Locale::Chinese) => "7 天",
        ("sevenDay", Locale::English) => "7-day",
        ("3p5h", Locale::Chinese) => "第三方 5 小时",
        ("3p5h", Locale::English) => "3P 5-hour",
        ("3p7d", Locale::Chinese) => "第三方 7 天",
        ("3p7d", Locale::English) => "3P 7-day",
        _ => window,
    }
}

pub(crate) fn format_official_reset(event: &OfficialResetEvent, locale: Locale, now: i64) -> FormattedAlert {
    let name = reset_provider_label(event.provider);
    let prefix = |value: String| match (event.confidence, locale) {
        (ResetConfidence::Provisional, Locale::Chinese) => format!("疑似：{value}"),
        (ResetConfidence::Provisional, Locale::English) => format!("Unconfirmed: {value}"),
        (ResetConfidence::Confirmed, _) => value,
    };
    let action_url = official_reset_action_url(event).map(str::to_owned);
    match event.kind {
        ResetEventKind::GlobalResetScheduled => {
            let span = event
                .lead_minutes
                .filter(|&m| m > 0)
                .map(|m| match locale {
                    Locale::Chinese => format!("{m} 分钟后"),
                    Locale::English => format!("{m}m"),
                })
                .or_else(|| event.effective_at.filter(|&at| at > now).map(|at| format_remaining_span(at - now, locale)));
            let title = prefix(match (span, locale) {
                (Some(span), Locale::Chinese) => format!("{name} 官网预计 {span}重置额度"),
                (Some(span), Locale::English) => format!("{name} global reset in {span}"),
                (None, Locale::Chinese) => format!("{name} 官网预告即将重置额度"),
                (None, Locale::English) => format!("{name} scheduled a global quota reset"),
            });
            let body = if !event.summary.is_empty() {
                event.summary.clone()
            } else if !event.title.is_empty() {
                event.title.clone()
            } else {
                title.clone()
            };
            FormattedAlert { title, body, action_url }
        }
        ResetEventKind::BankedResetExpiring => {
            let span = event
                .expires_at
                .filter(|&at| at > now)
                .map(|at| format_remaining_span(at - now, locale))
                .or_else(|| event.lead_minutes.filter(|&m| m > 0).map(|m| format_remaining_span(i64::from(m) * 60_000, locale)))
                .unwrap_or_else(|| match locale {
                    Locale::Chinese => "很快".to_owned(),
                    Locale::English => "soon".to_owned(),
                });
            let title = match locale {
                Locale::Chinese => format!("{name} 免费重置卡 {span}到期"),
                Locale::English => format!("{name} free reset expires in {span}"),
            };
            let base = if !event.summary.is_empty() {
                event.summary.as_str()
            } else if !event.title.is_empty() {
                event.title.as_str()
            } else {
                title.as_str()
            };
            let body = match event.redeem_url.as_deref() {
                Some(url) if !url.is_empty() => format!("{base} ({url})"),
                _ => base.to_owned(),
            };
            FormattedAlert { title, body, action_url }
        }
        ResetEventKind::BankedResetGranted => {
            let title = prefix(match locale {
                Locale::Chinese => format!("{name} 官网发放免费重置卡"),
                Locale::English => format!("{name} granted a free banked reset"),
            });
            let suffix = event
                .expires_at
                .filter(|&at| at > now)
                .map(|at| {
                    let span = format_remaining_span(at - now, locale);
                    match locale {
                        Locale::Chinese => format!(" · {span}后到期"),
                        Locale::English => format!(" · expires in {span}"),
                    }
                })
                .unwrap_or_default();
            let base = if !event.summary.is_empty() { event.summary.as_str() } else { event.title.as_str() };
            let body = match event.redeem_url.as_deref() {
                Some(url) if !url.is_empty() => format!("{base}{suffix} ({url})"),
                _ => format!("{base}{suffix}"),
            };
            FormattedAlert { title, body, action_url }
        }
        ResetEventKind::GlobalResetCompleted => {
            let title = prefix(match locale {
                Locale::Chinese => format!("{name} 官网已全员重置额度"),
                Locale::English => format!("{name} official global quota reset"),
            });
            let body = if !event.summary.is_empty() {
                event.summary.clone()
            } else if !event.title.is_empty() {
                event.title.clone()
            } else {
                title.clone()
            };
            FormattedAlert { title, body, action_url }
        }
    }
}

pub(crate) fn format_quota_alert(alert: &QuotaAlert, locale: Locale, now: i64) -> FormattedAlert {
    match alert {
        QuotaAlert::OfficialReset(event) => format_official_reset(event, locale, now),
        QuotaAlert::Budget(budget) => {
            let spent = format_usd(budget.spent);
            let limit = format_usd(budget.budget);
            let title = match (budget.period, locale) {
                (BudgetPeriod::Day, Locale::Chinese) => format!("今天的 AI 花费约 {spent}，超过预算 {limit}"),
                (BudgetPeriod::Week, Locale::Chinese) => format!("本周的 AI 花费约 {spent}，超过预算 {limit}"),
                (BudgetPeriod::Day, Locale::English) => format!("Today's AI spend is about {spent}, over the {limit} budget"),
                (BudgetPeriod::Week, Locale::English) => format!("This week's AI spend is about {spent}, over the {limit} budget"),
            };
            FormattedAlert { title: title.clone(), body: title, action_url: None }
        }
        QuotaAlert::Window(window) => {
            let agent = window.agent.label();
            let span = window_label(&window.window, locale);
            let title = match (window.kind, window.estimated, locale) {
                (WindowAlertKind::Low, _, Locale::Chinese) => format!("{agent} {span}额度已用 {}%", window.used.round() as i64),
                (WindowAlertKind::Low, _, Locale::English) => format!("{agent} {span} usage at {}%", window.used.round() as i64),
                (WindowAlertKind::Reset, true, Locale::Chinese) => format!("{agent} {span}已到预计重置时间"),
                (WindowAlertKind::Reset, true, Locale::English) => format!("{agent} {span} scheduled reset reached"),
                (WindowAlertKind::Reset, false, Locale::Chinese) => format!("{agent} {span}额度已刷新"),
                (WindowAlertKind::Reset, false, Locale::English) => format!("{agent} {span} usage reset"),
            };
            FormattedAlert { title: title.clone(), body: title, action_url: None }
        }
    }
}

pub(crate) fn build_quota_reminder(alert: &QuotaAlert, locale: Locale, now: i64) -> (Reminder, ReminderTarget) {
    let formatted = format_quota_alert(alert, locale, now);
    let (id, icon, detail, target) = match alert {
        QuotaAlert::Window(window) => (
            format!("{QUOTA_REMINDER_PREFIX}{}:{}:{}", window.kind.as_str(), window.agent.as_str(), window.window),
            if window.kind == WindowAlertKind::Reset { ReminderIcon::Bell } else { ReminderIcon::Flag },
            None,
            ReminderTarget::OpenAgentsPage,
        ),
        QuotaAlert::Budget(budget) => (
            format!("{QUOTA_REMINDER_PREFIX}budget:{}:{}:{}", budget.period.as_str(), budget.period_start, budget.budget),
            ReminderIcon::Flag,
            None,
            ReminderTarget::OpenAgentsPage,
        ),
        QuotaAlert::OfficialReset(event) => {
            let detail = (!formatted.body.is_empty() && formatted.body != formatted.title).then(|| formatted.body.clone());
            let target = formatted
                .action_url
                .clone()
                .map_or(ReminderTarget::OpenAgentsPage, ReminderTarget::OpenUrl);
            (format!("{OFFICIAL_RESET_REMINDER_PREFIX}{}", event.id), ReminderIcon::Bell, detail, target)
        }
    };
    let reminder = Reminder {
        id,
        source: QUOTA_REMINDER_SOURCE.to_owned(),
        icon,
        title: formatted.title,
        detail,
        snoozable: true,
        completable: true,
        owner_snoozes: false,
    };
    (reminder, target)
}
