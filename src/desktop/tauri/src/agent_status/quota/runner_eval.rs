use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::{
    kernel::{
        background::BackgroundSettings,
        reminders::{Reminder, ReminderAction},
        Locale,
    },
    reset_feed::OfficialResetEvent,
};

use super::super::usage::AgentUsage;
use super::{
    alerts::{
        confirm_window_reset, detect_early_resets, matches_reset_subscription,
        normalize_window_subs, sound_for_alert, take_budget_alerts, take_expiring_credit_alerts,
        take_quota_alerts, window_sub_key, Budgets, EarlyResetState, QuotaAgent, QuotaAlert,
        QuotaState, QuotaWindowSub, ReminderTarget, ResetConfirmStatus, UsageSnapshot, WindowAlert,
        WindowAlertKind, EARLY_RESET_CONFIRM_MS, OFFICIAL_RESET_REMINDER_PREFIX,
        QUOTA_REMINDER_PREFIX,
    },
    auto_hooks::AUTO_HOOK_REMINDER_PREFIX,
    format::{build_quota_reminder, format_official_reset, format_quota_alert},
    prefs::{AgentPushSettings, OfficialResetSettings, QuotaSoundEvent},
};

pub(crate) const QUOTA_STATE_FILE: &str = "agent-quota-state.json";
pub(crate) const QUOTA_SUBS_FILE: &str = "quota-reset-subs.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedQuotaState {
    #[serde(default)]
    pub(crate) fired_credit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PushDispatch {
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) immediate: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AlertBatch {
    pub(crate) reminders: Vec<(Reminder, ReminderTarget)>,
    pub(crate) sound: Option<QuotaSoundEvent>,
    pub(crate) pushes: Vec<PushDispatch>,
    pub(crate) persisted_changed: bool,
}

pub(crate) fn load_quota_state(home: &Path) -> PersistedQuotaState {
    fs::read_to_string(home.join(QUOTA_STATE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<PersistedQuotaState>(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub(crate) fn save_quota_state(home: &Path, state: &PersistedQuotaState) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(&home.join(QUOTA_STATE_FILE), &bytes).map_err(|error| error.to_string())
}

pub(crate) fn load_window_subs(home: &Path) -> Vec<QuotaWindowSub> {
    let parsed = fs::read_to_string(home.join(QUOTA_SUBS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<QuotaWindowSub>>(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    normalize_window_subs(parsed)
}

pub(crate) fn save_window_subs(home: &Path, subs: &[QuotaWindowSub]) -> Result<(), String> {
    fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let normalized = normalize_window_subs(subs.to_vec());
    let bytes = serde_json::to_vec_pretty(&normalized).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(&home.join(QUOTA_SUBS_FILE), &bytes).map_err(|error| error.to_string())
}

pub(crate) struct UsageEvalContext<'a> {
    pub(crate) bg: &'a BackgroundSettings,
    pub(crate) reset_settings: &'a OfficialResetSettings,
    pub(crate) push_settings: &'a AgentPushSettings,
    pub(crate) locale: Locale,
}

pub(crate) fn evaluate_usage_alerts(
    quota: &mut QuotaState,
    early: &mut EarlyResetState,
    persisted: &mut PersistedQuotaState,
    usages: &UsageSnapshot,
    ctx: &UsageEvalContext<'_>,
) -> AlertBatch {
    let UsageEvalContext { bg, reset_settings, push_settings, locale } = *ctx;
    let mut batch = AlertBatch::default();
    let budgets = Budgets {
        day: bg.agent_cost_budget_daily,
        week: bg.agent_cost_budget_weekly,
    };
    let quota_alerts = take_quota_alerts(quota, usages, bg.agent_quota_alert_percent, usages.read_at);
    let seen_reset: HashSet<String> = quota_alerts
        .iter()
        .filter(|item| item.kind == WindowAlertKind::Reset)
        .map(|item| window_sub_key(item.agent, &item.window))
        .collect();
    let early_alerts: Vec<WindowAlert> = if bg.agent_quota_alert_percent > 0 {
        detect_early_resets(early, usages, usages.read_at, EARLY_RESET_CONFIRM_MS)
            .into_iter()
            .filter(|item| !seen_reset.contains(&window_sub_key(item.agent, &item.window)))
            .collect()
    } else {
        Vec::new()
    };
    let budget_alerts = take_budget_alerts(quota, usages.cost.as_ref(), budgets, true);

    let mut all: Vec<QuotaAlert> = Vec::new();
    all.extend(budget_alerts.into_iter().map(QuotaAlert::Budget));
    all.extend(quota_alerts.into_iter().map(QuotaAlert::Window));
    all.extend(early_alerts.into_iter().map(QuotaAlert::Window));

    for alert in &all {
        batch.reminders.push(build_quota_reminder(alert, locale, usages.read_at));
        match alert {
            QuotaAlert::Window(window) if window.kind == WindowAlertKind::Low => {
                if push_settings.enabled && push_settings.events.quota_low {
                    let formatted = format_quota_alert(alert, locale, usages.read_at);
                    batch.pushes.push(PushDispatch {
                        title: formatted.title.clone(),
                        body: formatted.body,
                        immediate: false,
                    });
                }
            }
            QuotaAlert::Window(window) if window.kind == WindowAlertKind::Reset => {
                if push_settings.enabled && push_settings.events.quota_reset {
                    let formatted = format_quota_alert(alert, locale, usages.read_at);
                    batch.pushes.push(PushDispatch {
                        title: formatted.title.clone(),
                        body: formatted.body,
                        immediate: false,
                    });
                }
            }
            _ => {}
        }
    }
    if let Some(newest) = all
        .iter()
        .find(|item| !matches!(item, QuotaAlert::Window(WindowAlert { kind: WindowAlertKind::Reset, .. })))
        .or_else(|| all.first())
    {
        batch.sound = Some(sound_for_alert(newest));
    }

    let (credit_events, next_fired) = take_expiring_credit_alerts(
        usages,
        &persisted.fired_credit_ids,
        &bg.agent_hidden_providers,
        usages.read_at,
    );
    if !credit_events.is_empty() {
        persisted.fired_credit_ids = next_fired;
        batch.persisted_changed = true;
        if batch.sound.is_none() {
            batch.sound = Some(QuotaSoundEvent::QuotaReset);
        }
        for event in &credit_events {
            batch
                .reminders
                .push(build_quota_reminder(&QuotaAlert::OfficialReset(event.clone()), locale, usages.read_at));
        }
        if push_settings.enabled && (push_settings.events.official_reset || push_settings.events.quota_reset) {
            for event in credit_events.iter().take(3) {
                let formatted = format_official_reset(event, locale, usages.read_at);
                batch.pushes.push(PushDispatch {
                    title: formatted.title,
                    body: formatted.body,
                    immediate: reset_settings.push_immediately,
                });
            }
        }
    }

    batch
}

pub(crate) fn evaluate_official_reset_events(
    fresh_events: &[OfficialResetEvent],
    reset_settings: &OfficialResetSettings,
    hidden_providers: &[String],
    push_settings: &AgentPushSettings,
    locale: Locale,
    now: i64,
) -> AlertBatch {
    let mut batch = AlertBatch::default();
    let matched: Vec<&OfficialResetEvent> = fresh_events
        .iter()
        .filter(|event| matches_reset_subscription(event, reset_settings, hidden_providers))
        .collect();
    if matched.is_empty() {
        return batch;
    }
    batch.sound = Some(QuotaSoundEvent::QuotaReset);
    for event in &matched {
        batch
            .reminders
            .push(build_quota_reminder(&QuotaAlert::OfficialReset((*event).clone()), locale, now));
    }
    if push_settings.enabled && push_settings.events.official_reset {
        for event in matched.iter().take(3) {
            let formatted = format_official_reset(event, locale, now);
            batch.pushes.push(PushDispatch {
                title: formatted.title,
                body: formatted.body,
                immediate: reset_settings.push_immediately,
            });
        }
    }
    batch
}

pub(crate) fn evaluate_due_window_subs(
    due: &[QuotaWindowSub],
    fetched: &HashMap<QuotaAgent, Option<AgentUsage>>,
    reset_settings: &OfficialResetSettings,
    push_settings: &AgentPushSettings,
    locale: Locale,
    now: i64,
) -> AlertBatch {
    let mut batch = AlertBatch::default();
    if due.is_empty() {
        return batch;
    }
    batch.sound = Some(QuotaSoundEvent::QuotaReset);
    for sub in due {
        let usage = fetched.get(&sub.agent).and_then(Option::as_ref);
        let status = confirm_window_reset(sub, usage, now);
        let alert = QuotaAlert::Window(WindowAlert {
            kind: WindowAlertKind::Reset,
            agent: sub.agent,
            window: sub.window.clone(),
            used: 0.0,
            resets_at: Some(sub.resets_at),
            estimated: status == ResetConfirmStatus::Estimated,
        });
        batch.reminders.push(build_quota_reminder(&alert, locale, now));
        if push_settings.enabled && push_settings.events.quota_reset {
            let formatted = format_quota_alert(&alert, locale, now);
            batch.pushes.push(PushDispatch {
                title: formatted.title,
                body: formatted.body,
                immediate: reset_settings.push_immediately,
            });
        }
    }
    batch
}

pub(crate) fn is_agent_reminder_id(id: &str) -> bool {
    id.starts_with(QUOTA_REMINDER_PREFIX)
        || id.starts_with(OFFICIAL_RESET_REMINDER_PREFIX)
        || id.starts_with(AUTO_HOOK_REMINDER_PREFIX)
}

pub(crate) fn resolve_reminder_action(
    targets: &mut HashMap<String, ReminderTarget>,
    id: &str,
    action: ReminderAction,
) -> Option<ReminderTarget> {
    if !is_agent_reminder_id(id) {
        return None;
    }
    match action {
        ReminderAction::Complete => targets.remove(id).or_else(|| {
            if id.starts_with(AUTO_HOOK_REMINDER_PREFIX) {
                Some(ReminderTarget::OpenAgentConnectSettings)
            } else {
                Some(ReminderTarget::OpenAgentsPage)
            }
        }),
        ReminderAction::Dismiss => {
            targets.remove(id);
            None
        }
        ReminderAction::Snooze => None,
    }
}
