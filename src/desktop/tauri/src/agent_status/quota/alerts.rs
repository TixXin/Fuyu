use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::reset_feed::{
    types::{ResetConfidence, ResetEventKind},
    OfficialResetEvent, ResetProvider,
};

use super::super::{
    cost::AgentCost,
    usage::{AgentUsage, UsageWindow},
};
#[cfg(test)]
use super::format::{build_quota_reminder, format_official_reset, format_quota_alert};
use super::prefs::{OfficialResetSettings, QuotaSoundEvent};

pub(crate) const QUOTA_REMINDER_SOURCE: &str = "agent-quota";
pub(crate) const QUOTA_REMINDER_PREFIX: &str = "agent-quota:";
pub(crate) const OFFICIAL_RESET_REMINDER_PREFIX: &str = "agent-reset:";
pub(crate) const USAGE_STALE_MS: i64 = 15 * 60_000;
pub(crate) const DUE_GRACE_MS: i64 = 15_000;
pub(crate) const EARLY_RESET_CONFIRM_MS: i64 = 60_000;

const RESET_DROP: f64 = 30.0;
const MAX_OVERDUE_MS: i64 = 24 * 3_600_000;
const EARLY_RESET_MIN_PREV_USED: f64 = 20.0;
const EARLY_RESET_MAX_NEXT_USED: f64 = 5.0;
const EARLY_RESET_MIN_REMAINING_MS: i64 = 30 * 60_000;
const EARLY_RESET_ADVANCE_MS: i64 = 60_000;
const CREDIT_EXPIRY_BUCKETS_HOURS: [u32; 3] = [1, 24, 72];
const MAX_REMEMBERED_CREDIT_IDS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuotaAgent {
    Claude,
    Codex,
    Antigravity,
}

impl QuotaAgent {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BudgetPeriod {
    Day,
    Week,
}

impl BudgetPeriod {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Budgets {
    pub(crate) day: f64,
    pub(crate) week: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowAlertKind {
    Low,
    Reset,
}

impl WindowAlertKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Reset => "reset",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WindowAlert {
    pub(crate) kind: WindowAlertKind,
    pub(crate) agent: QuotaAgent,
    pub(crate) window: String,
    pub(crate) used: f64,
    pub(crate) resets_at: Option<i64>,
    pub(crate) estimated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BudgetAlert {
    pub(crate) period: BudgetPeriod,
    pub(crate) period_start: i64,
    pub(crate) spent: f64,
    pub(crate) budget: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum QuotaAlert {
    Window(WindowAlert),
    Budget(BudgetAlert),
    OfficialReset(Box<OfficialResetEvent>),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct UsageSnapshot {
    pub(crate) claude: Option<AgentUsage>,
    pub(crate) codex: Option<AgentUsage>,
    pub(crate) antigravity: Option<AgentUsage>,
    pub(crate) cost: Option<AgentCost>,
    pub(crate) read_at: i64,
}

impl UsageSnapshot {
    fn usage_for(&self, agent: QuotaAgent) -> Option<&AgentUsage> {
        match agent {
            QuotaAgent::Claude => self.claude.as_ref(),
            QuotaAgent::Codex => self.codex.as_ref(),
            QuotaAgent::Antigravity => self.antigravity.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct QuotaState {
    pub(crate) seen: HashSet<String>,
    pub(crate) reached: HashSet<String>,
    pub(crate) budgeted: HashSet<String>,
}

#[derive(Debug, Clone, Copy)]
struct EarlyReading {
    used: f64,
    resets_at: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
struct PendingEarlyReset {
    detected_at: i64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct EarlyResetState {
    prev: HashMap<String, EarlyReading>,
    pending: HashMap<String, PendingEarlyReset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindowSub {
    pub agent: QuotaAgent,
    pub window: String,
    pub resets_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResetConfirmStatus {
    Confirmed,
    Estimated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReminderTarget {
    Url(String),
    AgentsPage,
    AgentConnectSettings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FormattedAlert {
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) action_url: Option<String>,
}

pub(crate) fn is_stale(usage: &AgentUsage, now: i64) -> bool {
    usage.updated_at.is_some_and(|at| now - at > USAGE_STALE_MS)
}

fn usage_entries(usage: &AgentUsage) -> Vec<(&str, &UsageWindow)> {
    let mut entries = Vec::new();
    if let Some(five) = usage.five_hour.as_ref() {
        entries.push(("fiveHour", five));
    }
    if let Some(seven) = usage.seven_day.as_ref() {
        entries.push(("sevenDay", seven));
    }
    for model in &usage.models {
        if !model.name.is_empty() {
            entries.push((model.name.as_str(), model));
        }
    }
    entries
}

pub(crate) fn window_sub_key(agent: QuotaAgent, window: &str) -> String {
    format!("{}:{window}", agent.as_str())
}

pub(crate) fn take_quota_alerts(
    state: &mut QuotaState,
    usages: &UsageSnapshot,
    percent: u32,
    now: i64,
) -> Vec<WindowAlert> {
    if percent == 0 {
        return Vec::new();
    }
    let threshold = f64::from(percent);
    let reset_floor = (threshold - RESET_DROP).max(0.0);
    let mut alerts = Vec::new();
    for agent in [QuotaAgent::Claude, QuotaAgent::Codex, QuotaAgent::Antigravity] {
        let Some(usage) = usages.usage_for(agent) else { continue };
        if is_stale(usage, now) {
            continue;
        }
        for (window, limit) in usage_entries(usage) {
            let key = window_sub_key(agent, window);
            let first_look = state.seen.insert(key.clone());
            if !state.reached.contains(&key) && limit.used >= threshold {
                state.reached.insert(key);
                if !first_look {
                    alerts.push(WindowAlert {
                        kind: WindowAlertKind::Low,
                        agent,
                        window: window.to_owned(),
                        used: limit.used,
                        resets_at: limit.resets_at,
                        estimated: false,
                    });
                }
            } else if state.reached.contains(&key) && limit.used <= reset_floor {
                state.reached.remove(&key);
                alerts.push(WindowAlert {
                    kind: WindowAlertKind::Reset,
                    agent,
                    window: window.to_owned(),
                    used: limit.used,
                    resets_at: limit.resets_at,
                    estimated: false,
                });
            }
        }
    }
    alerts
}

pub(crate) fn spent_in(cost: &AgentCost, period: BudgetPeriod) -> f64 {
    match period {
        BudgetPeriod::Day => cost.claude.today + cost.codex.today,
        BudgetPeriod::Week => cost.claude.week + cost.codex.week,
    }
}

pub(crate) fn take_budget_alerts(
    state: &mut QuotaState,
    cost: Option<&AgentCost>,
    budgets: Budgets,
    can_show: bool,
) -> Vec<BudgetAlert> {
    if !can_show {
        return Vec::new();
    }
    let Some(cost) = cost else { return Vec::new() };
    let mut alerts = Vec::new();
    for (period, budget, start) in [
        (BudgetPeriod::Day, budgets.day, cost.day_start),
        (BudgetPeriod::Week, budgets.week, cost.week_start),
    ] {
        let spent = spent_in(cost, period);
        if budget <= 0.0 || !budget.is_finite() || spent < budget {
            continue;
        }
        let key = format!("{}:{start}:{budget}", period.as_str());
        if !state.budgeted.insert(key) {
            continue;
        }
        alerts.push(BudgetAlert { period, period_start: start, spent, budget });
    }
    alerts
}

pub(crate) fn normalize_window_subs(subs: Vec<QuotaWindowSub>) -> Vec<QuotaWindowSub> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in subs {
        let window = item.window.trim().to_owned();
        if window.is_empty() || item.resets_at <= 0 {
            continue;
        }
        let key = window_sub_key(item.agent, &window);
        if !seen.insert(key) {
            continue;
        }
        let created_at = if item.created_at > 0 { item.created_at } else { item.resets_at };
        out.push(QuotaWindowSub {
            agent: item.agent,
            window,
            resets_at: item.resets_at,
            created_at,
        });
    }
    out.sort_by_key(|item| item.resets_at);
    out
}

pub(crate) fn take_due_window_subs(
    subs: &[QuotaWindowSub],
    now: i64,
    grace_ms: i64,
) -> (Vec<QuotaWindowSub>, Vec<QuotaWindowSub>) {
    let mut due = Vec::new();
    let mut remaining = Vec::new();
    for sub in subs {
        if now - sub.resets_at > MAX_OVERDUE_MS {
            continue;
        }
        if now >= sub.resets_at + grace_ms {
            due.push(sub.clone());
        } else {
            remaining.push(sub.clone());
        }
    }
    (due, remaining)
}

pub(crate) fn confirm_window_reset(
    sub: &QuotaWindowSub,
    usage: Option<&AgentUsage>,
    now: i64,
) -> ResetConfirmStatus {
    let Some(usage) = usage else { return ResetConfirmStatus::Estimated };
    if usage.updated_at.is_none_or(|at| at < sub.resets_at) || is_stale(usage, now) {
        return ResetConfirmStatus::Estimated;
    }
    let matched = usage_entries(usage)
        .into_iter()
        .find(|(window, _)| *window == sub.window)
        .map(|(_, limit)| limit);
    let Some(limit) = matched else {
        return ResetConfirmStatus::Confirmed;
    };
    if limit.used <= EARLY_RESET_MAX_NEXT_USED {
        return ResetConfirmStatus::Confirmed;
    }
    if limit.resets_at.is_some_and(|at| at > sub.resets_at + EARLY_RESET_ADVANCE_MS) {
        return ResetConfirmStatus::Confirmed;
    }
    ResetConfirmStatus::Estimated
}

pub(crate) fn detect_early_resets(
    state: &mut EarlyResetState,
    usages: &UsageSnapshot,
    now: i64,
    confirm_delay_ms: i64,
) -> Vec<WindowAlert> {
    let mut alerts = Vec::new();
    for agent in [QuotaAgent::Claude, QuotaAgent::Codex, QuotaAgent::Antigravity] {
        let Some(usage) = usages.usage_for(agent) else { continue };
        if is_stale(usage, now) {
            continue;
        }
        for (window, limit) in usage_entries(usage) {
            let key = window_sub_key(agent, window);
            if let Some(pending) = state.pending.get(&key).copied() {
                if limit.used > EARLY_RESET_MAX_NEXT_USED {
                    state.pending.remove(&key);
                } else if now - pending.detected_at >= confirm_delay_ms {
                    state.pending.remove(&key);
                    alerts.push(WindowAlert {
                        kind: WindowAlertKind::Reset,
                        agent,
                        window: window.to_owned(),
                        used: limit.used,
                        resets_at: limit.resets_at,
                        estimated: false,
                    });
                }
                state.prev.insert(key, EarlyReading { used: limit.used, resets_at: limit.resets_at });
                continue;
            }
            if let Some(prev) = state.prev.get(&key).copied() {
                if prev.used >= EARLY_RESET_MIN_PREV_USED
                    && prev.resets_at.is_some_and(|prev_at| prev_at - now > EARLY_RESET_MIN_REMAINING_MS)
                    && limit.used <= EARLY_RESET_MAX_NEXT_USED
                    && limit.resets_at.is_none_or(|next_at| prev.resets_at.is_some_and(|prev_at| next_at > prev_at + EARLY_RESET_ADVANCE_MS))
                {
                    state.pending.insert(key.clone(), PendingEarlyReset { detected_at: now });
                }
            }
            state.prev.insert(key, EarlyReading { used: limit.used, resets_at: limit.resets_at });
        }
    }
    alerts
}

fn hidden_provider_id(provider: ResetProvider) -> &'static str {
    match provider {
        ResetProvider::Codex => "codex",
        ResetProvider::Antigravity => "antigravity",
        ResetProvider::Claude => "claudeCode",
    }
}

pub(crate) fn matches_reset_subscription(
    event: &OfficialResetEvent,
    settings: &OfficialResetSettings,
    hidden_providers: &[String],
) -> bool {
    if !settings.enabled || !settings.providers.enabled(event.provider) {
        return false;
    }
    if hidden_providers.iter().any(|hidden| hidden == hidden_provider_id(event.provider)) {
        return false;
    }
    match event.kind {
        ResetEventKind::GlobalResetCompleted => settings.events.completed,
        ResetEventKind::GlobalResetScheduled => settings.events.scheduled,
        ResetEventKind::BankedResetGranted | ResetEventKind::BankedResetExpiring => settings.events.banked,
    }
}

pub(crate) fn official_reset_action_url(event: &OfficialResetEvent) -> Option<&str> {
    if matches!(event.kind, ResetEventKind::BankedResetGranted | ResetEventKind::BankedResetExpiring) {
        if let Some(url) = event.redeem_url.as_deref().filter(|url| is_safe_url(url)) {
            return Some(url);
        }
    }
    event
        .source_url
        .as_deref()
        .filter(|url| is_safe_url(url))
        .or_else(|| event.redeem_url.as_deref().filter(|url| is_safe_url(url)))
}

fn is_safe_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn credit_reminder_key(provider: ResetProvider, credit_id: &str, hours: u32) -> String {
    format!("credit-expiring:{}:{credit_id}:{hours}h", provider.as_str())
}

pub(crate) fn take_expiring_credit_alerts(
    usages: &UsageSnapshot,
    fired_ids: &[String],
    hidden_providers: &[String],
    now: i64,
) -> (Vec<OfficialResetEvent>, Vec<String>) {
    let mut remembered: Vec<String> = fired_ids.to_vec();
    let mut seen: HashSet<String> = fired_ids.iter().cloned().collect();
    let mut events = Vec::new();
    let providers = [
        (ResetProvider::Claude, "claudeCode", usages.claude.as_ref()),
        (ResetProvider::Codex, "codex", usages.codex.as_ref()),
    ];
    for (provider, hidden_id, usage) in providers {
        if hidden_providers.iter().any(|hidden| hidden == hidden_id) {
            continue;
        }
        let Some(usage) = usage else { continue };
        for credit in &usage.reset_credits {
            if credit.remaining == 0 {
                continue;
            }
            let Some(expires_at) = credit.expires_at else { continue };
            let left_ms = expires_at - now;
            if left_ms <= 0 {
                continue;
            }
            let Some(&bucket) = CREDIT_EXPIRY_BUCKETS_HOURS
                .iter()
                .find(|&&hours| left_ms <= i64::from(hours) * 3_600_000)
            else {
                continue;
            };
            let key = credit_reminder_key(provider, &credit.id, bucket);
            if seen.contains(&key) {
                continue;
            }
            for &hours in &CREDIT_EXPIRY_BUCKETS_HOURS {
                if hours >= bucket {
                    let mark = credit_reminder_key(provider, &credit.id, hours);
                    if seen.insert(mark.clone()) {
                        remembered.push(mark);
                    }
                }
            }
            events.push(OfficialResetEvent {
                id: key,
                provider,
                kind: ResetEventKind::BankedResetExpiring,
                confidence: ResetConfidence::Confirmed,
                announced_at: now,
                effective_at: None,
                expires_at: Some(expires_at),
                plans: vec!["personal".to_owned()],
                models: vec!["all".to_owned()],
                title: format!("{} reset credit expiring", provider.as_str()),
                summary: String::new(),
                source_url: credit.redeem_url.clone(),
                redeem_url: credit.redeem_url.clone(),
                source_author: None,
                source_name: "personal-usage".to_owned(),
                lead_minutes: Some(bucket * 60),
            });
        }
    }
    if remembered.len() > MAX_REMEMBERED_CREDIT_IDS {
        let excess = remembered.len() - MAX_REMEMBERED_CREDIT_IDS;
        remembered.drain(..excess);
    }
    (events, remembered)
}

pub(crate) fn sound_for_alert(alert: &QuotaAlert) -> QuotaSoundEvent {
    match alert {
        QuotaAlert::Window(WindowAlert { kind: WindowAlertKind::Reset, .. }) | QuotaAlert::OfficialReset(_) => {
            QuotaSoundEvent::QuotaReset
        }
        QuotaAlert::Window(WindowAlert { kind: WindowAlertKind::Low, .. }) | QuotaAlert::Budget(_) => {
            QuotaSoundEvent::QuotaLow
        }
    }
}

#[cfg(test)]
#[path = "alerts_tests.rs"]
mod tests;
