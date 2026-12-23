use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use crate::{
    background::BackgroundSettings,
    builtins,
    claude_usage::{self, plan::PlanProvider, DshWallet, HoverUsage, UsageError, UsageErrorKind, WorkbuddyBalance, WorkbuddyCredits, PLUGIN_ID as CLAUDE_USAGE_PLUGIN},
    settings::{self, Stored},
};

use super::{host::label, quota::prefs::{OfficialResetSettings, OFFICIAL_RESET_STORAGE_KEY}, usage};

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
pub struct AgentUsageCreditsLeft {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub remaining: Option<f64>,
    pub unlimited: bool,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub updated_at: i64,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub credits_left: Option<AgentUsageCreditsLeft>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentUsagePrefs {
    pub warn_percent: u32,
    pub show: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub codex_official_usage: Option<bool>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub prefs: Option<AgentUsagePrefs>,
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

fn report_credits_left(balance: WorkbuddyBalance) -> Option<AgentUsageCreditsLeft> {
    let updated_at = balance.updated_at?;
    (balance.unlimited || balance.remaining.is_some()).then_some(AgentUsageCreditsLeft { remaining: balance.remaining, unlimited: balance.unlimited, updated_at })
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
            credits_left: hover.balance.and_then(report_credits_left),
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

fn is_surfaceable_error(error: Option<&UsageError>) -> bool {
    error.is_some_and(|err| {
        !matches!(
            err.kind,
            UsageErrorKind::NoCredentials | UsageErrorKind::NoSessions | UsageErrorKind::CustomEndpoint
        )
    })
}

fn report_fetched_usage(usage: usage::AgentUsage<UsageError>) -> Option<AgentUsageReport> {
    if has_usage_windows(&usage) || is_surfaceable_error(usage.error.as_ref()) {
        Some(report_usage(usage, |error| label(&error.kind)))
    } else {
        None
    }
}

fn report_fetched_hover(hover: HoverUsage) -> Option<AgentUsageReport> {
    if let Some(report) = report_hover_usage(hover.clone()) {
        return Some(report);
    }
    if is_surfaceable_error(hover.error.as_ref()) {
        return Some(AgentUsageReport {
            updated_at: hover.updated_at,
            five_hour: None,
            seven_day: None,
            models: Vec::new(),
            plan: hover.plan,
            source: hover.source.unwrap_or(hover.provider),
            error: hover.error.map(|error| label(&error.kind)),
            balance: None,
        });
    }
    None
}

fn canonical_provider_id(raw: &str) -> String {
    match raw.trim() {
        "claude" | "claude-code" => "claudeCode".to_string(),
        "kimi" | "kimi-code" => "kimiCode".to_string(),
        "agy" => "antigravity".to_string(),
        other => other.to_string(),
    }
}

pub fn read_usage_prefs() -> (AgentUsagePrefs, bool) {
    let saved = settings::try_global().map(|hub| hub.settings()).unwrap_or_default();
    let bg = saved.read::<BackgroundSettings>();
    let reset = OfficialResetSettings::from_raw(saved.text(OFFICIAL_RESET_STORAGE_KEY));
    let raw_settings = saved
        .text(BackgroundSettings::KEY)
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let show = raw_settings
        .as_ref()
        .and_then(|v| v.get("agentUsageShow"))
        .and_then(Value::as_str)
        .filter(|value| matches!(*value, "used" | "remaining"))
        .unwrap_or("used")
        .to_string();
    let mut hidden_set: HashSet<String> = HashSet::new();
    let mut hidden = Vec::new();
    let mut push_hidden = |raw: &str| {
        if matches!(raw, "fiveHour" | "sevenDay" | "models") {
            return;
        }
        let id = canonical_provider_id(raw);
        if !id.is_empty() && hidden_set.insert(id.clone()) {
            hidden.push(id);
        }
    };
    for provider in &bg.agent_hidden_providers {
        push_hidden(provider);
    }
    if let Some(items) = raw_settings
        .as_ref()
        .and_then(|v| v.get("agentUsageHidden"))
        .and_then(Value::as_array)
    {
        for item in items {
            if let Some(name) = item.as_str() {
                push_hidden(name);
            }
        }
    }
    let warn_percent = bg.agent_quota_alert_percent.clamp(50, 99);
    (
        AgentUsagePrefs {
            warn_percent,
            show,
            hidden,
            codex_official_usage: Some(reset.codex_official_usage),
        },
        reset.codex_official_usage,
    )
}

fn plugin_provider_enabled(config: &serde_json::Map<String, Value>, id: &str) -> bool {
    config.get(id).and_then(Value::as_bool) == Some(true)
}

pub async fn read_extra_usages(refresh: bool) -> Option<BTreeMap<String, AgentUsageReport>> {
    let config = builtins::config(CLAUDE_USAGE_PLUGIN);
    let cursor_enabled = plugin_provider_enabled(&config, "cursor");
    let glm_enabled = plugin_provider_enabled(&config, "glm");
    let kimi_enabled = plugin_provider_enabled(&config, "kimi");

    let ag_task = tokio::spawn(async move {
        let cached = claude_usage::cached_antigravity_usage();
        let usage = if refresh || cached.is_none() {
            Some(claude_usage::antigravity_usage(refresh).await)
        } else {
            cached
        };
        usage.and_then(report_fetched_usage)
    });
    let cursor_task = tokio::spawn(async move {
        let cached = claude_usage::cached_cursor_usage();
        let usage = if cached.is_some() && !refresh {
            cached
        } else if cached.is_some() || cursor_enabled {
            claude_usage::get_cursor_usage(refresh).await.ok()
        } else {
            None
        };
        usage.and_then(report_fetched_usage)
    });
    let glm_task = tokio::spawn(read_plan_extra("glm", PlanProvider::Glm, glm_enabled, refresh));
    let kimi_task = tokio::spawn(read_plan_extra("kimi", PlanProvider::Kimi, kimi_enabled, refresh));
    let wb_task = tokio::spawn(read_local_hover_extra("workbuddy", refresh));
    let dsh_task = tokio::spawn(read_local_hover_extra("dsh", refresh));
    let or_task = tokio::spawn(read_relay_extra("openrouter", refresh));
    let newapi_task = tokio::spawn(read_relay_extra("newapi", refresh));
    let sub2api_task = tokio::spawn(read_relay_extra("sub2api", refresh));

    let results = [
        ("antigravity", ag_task.await.ok().flatten()),
        ("cursor", cursor_task.await.ok().flatten()),
        ("glm", glm_task.await.ok().flatten()),
        ("kimi", kimi_task.await.ok().flatten()),
        ("workbuddy", wb_task.await.ok().flatten()),
        ("dsh", dsh_task.await.ok().flatten()),
        ("openrouter", or_task.await.ok().flatten()),
        ("newapi", newapi_task.await.ok().flatten()),
        ("sub2api", sub2api_task.await.ok().flatten()),
    ];

    let mut extra = BTreeMap::new();
    for (key, report) in results {
        if let Some(report) = report {
            extra.insert(key.to_string(), report);
        }
    }
    (!extra.is_empty()).then_some(extra)
}

async fn read_plan_extra_with<HC, HcFut, HK, HkFut, F, FFut>(
    provider: PlanProvider,
    enabled: bool,
    refresh: bool,
    has_config_key: HC,
    has_saved_key: HK,
    fetch_usage: F,
) -> Option<AgentUsageReport>
where
    HC: FnOnce() -> HcFut,
    HcFut: std::future::Future<Output = bool>,
    HK: FnOnce() -> HkFut,
    HkFut: std::future::Future<Output = bool>,
    F: FnOnce() -> FFut,
    FFut: std::future::Future<Output = Option<claude_usage::AgentUsage>>,
{
    let cached = claude_usage::cached_plan_usage(provider);
    let usage = if cached.is_some() && !refresh {
        cached
    } else {
        let should_check = cached.is_some() || enabled || has_config_key().await || has_saved_key().await;
        if should_check {
            fetch_usage().await
        } else {
            None
        }
    };
    usage.and_then(report_fetched_usage)
}

async fn read_plan_extra(key: &'static str, provider: PlanProvider, enabled: bool, refresh: bool) -> Option<AgentUsageReport> {
    read_plan_extra_with(
        provider,
        enabled,
        refresh,
        || async move { claude_usage::has_plan_config_key(key.to_string()).await.unwrap_or(false) },
        || async move { claude_usage::has_plan_key(key.to_string()).await.unwrap_or(false) },
        || async move { claude_usage::get_plan_usage(key.to_string(), refresh).await.ok() },
    )
    .await
}

async fn read_local_hover_extra(provider: &'static str, refresh: bool) -> Option<AgentUsageReport> {
    let cached = claude_usage::cached_hover_usage(provider);
    let hover = if cached.is_some() && !refresh {
        cached
    } else {
        claude_usage::get_hover_usage(provider.to_string(), refresh).await.ok()
    };
    hover.and_then(report_fetched_hover)
}

async fn read_relay_extra_with<HK, HkFut, F, FFut>(
    key: &'static str,
    refresh: bool,
    has_saved_key: HK,
    fetch_hover: F,
) -> Option<AgentUsageReport>
where
    HK: FnOnce() -> HkFut,
    HkFut: std::future::Future<Output = bool>,
    F: FnOnce() -> FFut,
    FFut: std::future::Future<Output = Option<HoverUsage>>,
{
    let cached = claude_usage::cached_hover_usage(key);
    let hover = if cached.is_some() && !refresh {
        cached
    } else {
        let has_saved = cached.is_some() || has_saved_key().await;
        if has_saved {
            fetch_hover().await
        } else {
            None
        }
    };
    hover.and_then(report_fetched_hover)
}

async fn read_relay_extra(key: &'static str, refresh: bool) -> Option<AgentUsageReport> {
    read_relay_extra_with(
        key,
        refresh,
        || async move {
            claude_usage::get_relay_key(key.to_string())
                .await
                .ok()
                .is_some_and(|state| state.saved)
        },
        || async move { claude_usage::get_hover_usage(key.to_string(), refresh).await.ok() },
    )
    .await
}

#[cfg(test)]
#[path = "host_usage_tests.rs"]
mod tests;
