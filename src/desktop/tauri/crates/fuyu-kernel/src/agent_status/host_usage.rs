use std::collections::BTreeMap;

use serde::Serialize;

use crate::claude_usage::{self, plan::PlanProvider, DshWallet, HoverUsage, WorkbuddyCredits};

use super::{host::label, usage};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageWindow {
    pub name: String,
    pub used: f64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageWallet {
    pub currency: String,
    pub total: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub topped_up: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub granted: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageCredits {
    pub today: f64,
    pub seven_day: f64,
    pub total: f64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub total_tokens: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub sessions: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageBalance {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub available: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub wallets: Option<Vec<AgentUsageWallet>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub credits: Option<AgentUsageCredits>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageReport {
    #[cfg_attr(feature = "ts-rs", ts(type = "number | null"))]
    pub updated_at: Option<i64>,
    pub five_hour: Option<AgentUsageWindow>,
    pub seven_day: Option<AgentUsageWindow>,
    pub models: Vec<AgentUsageWindow>,
    pub plan: Option<String>,
    pub source: String,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub balance: Option<AgentUsageBalance>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsages {
    pub claude: Option<AgentUsageReport>,
    pub codex: Option<AgentUsageReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub extra: Option<BTreeMap<String, AgentUsageReport>>,
}

fn window(window: usage::UsageWindow) -> AgentUsageWindow {
    AgentUsageWindow {
        name: window.name,
        used: window.used,
        resets_at: window.resets_at,
    }
}

pub fn has_usage_windows<E>(usage: &usage::AgentUsage<E>) -> bool {
    usage.five_hour.is_some() || usage.seven_day.is_some() || !usage.models.is_empty()
}

pub fn report_usage<E>(usage: usage::AgentUsage<E>, error_label: impl FnOnce(E) -> String) -> AgentUsageReport {
    AgentUsageReport {
        updated_at: usage.updated_at,
        five_hour: usage.five_hour.map(window),
        seven_day: usage.seven_day.map(window),
        models: usage.models.into_iter().map(window).collect(),
        plan: usage.plan,
        source: label(&usage.source),
        error: usage.error.map(error_label),
        balance: None,
    }
}

pub fn report_cached_usage<E>(usage: usage::AgentUsage<E>, error_label: impl FnOnce(E) -> String) -> Option<AgentUsageReport> {
    has_usage_windows(&usage).then(|| report_usage(usage, error_label))
}

fn non_empty_amount(value: String) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn report_wallet(wallet: DshWallet) -> Option<AgentUsageWallet> {
    let currency = wallet.currency.trim().to_string();
    let total = wallet.total.trim().to_string();
    if currency.is_empty() || total.is_empty() {
        return None;
    }
    Some(AgentUsageWallet {
        currency,
        total,
        topped_up: non_empty_amount(wallet.topped_up),
        granted: non_empty_amount(wallet.granted),
    })
}

fn report_credits(credits: WorkbuddyCredits) -> AgentUsageCredits {
    AgentUsageCredits {
        today: credits.today,
        seven_day: credits.seven_day,
        total: credits.total,
        total_tokens: credits.total_tokens,
        sessions: u32::try_from(credits.sessions).unwrap_or(u32::MAX),
    }
}

pub fn report_hover_usage(hover: HoverUsage) -> Option<AgentUsageReport> {
    let wallets: Vec<AgentUsageWallet> = hover.wallets.into_iter().filter_map(report_wallet).collect();
    let wallets = (!wallets.is_empty()).then_some(wallets);
    let credits = hover.credits.map(report_credits);
    if wallets.is_none() && credits.is_none() {
        return None;
    }
    Some(AgentUsageReport {
        updated_at: hover.updated_at,
        five_hour: None,
        seven_day: None,
        models: Vec::new(),
        plan: hover.plan,
        source: hover.source.unwrap_or(hover.provider),
        error: hover.error.map(|error| label(&error.kind)),
        balance: Some(AgentUsageBalance {
            available: hover.available,
            wallets,
            credits,
        }),
    })
}

pub fn cached_extra_usages() -> Option<BTreeMap<String, AgentUsageReport>> {
    let mut extra = BTreeMap::new();
    let window_sources = [
        ("antigravity", claude_usage::cached_antigravity_usage()),
        ("cursor", claude_usage::cached_cursor_usage()),
        ("glm", claude_usage::cached_plan_usage(PlanProvider::Glm)),
        ("kimi", claude_usage::cached_plan_usage(PlanProvider::Kimi)),
    ];
    for (provider, cached) in window_sources {
        if let Some(report) = cached.and_then(|usage| report_cached_usage(usage, |error| label(&error.kind))) {
            extra.insert(provider.to_string(), report);
        }
    }
    for provider in ["workbuddy", "dsh", "openrouter", "newapi", "sub2api"] {
        if let Some(report) = claude_usage::cached_hover_usage(provider).and_then(report_hover_usage) {
            extra.insert(provider.to_string(), report);
        }
    }
    (!extra.is_empty()).then_some(extra)
}

#[cfg(test)]
#[path = "host_usage_tests.rs"]
mod tests;
