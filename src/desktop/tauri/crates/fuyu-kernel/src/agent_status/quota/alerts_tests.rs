use crate::{
    agent_status::{
        cost::{AgentCost, CostBreakdown, CostTotals},
        quota::prefs::{
            cc_connect_notice_text, is_away, is_quiet_time_minutes, AgentPushSettings,
            AgentSoundSettings, OfficialResetSettings, QuotaSoundEvent,
        },
        merged_usage::AgentUsage,
        usage::{ResetCredit, UsageSource, UsageWindow},
    },
    locale::Locale,
    reset_feed::{
        types::{ResetConfidence, ResetEventKind},
        OfficialResetEvent, ResetProvider,
    },
};

use super::*;

const NOW: i64 = 1_796_828_400_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

fn make_usage(five_hour: Option<f64>, seven_day: Option<f64>) -> AgentUsage {
    AgentUsage {
        updated_at: Some(NOW),
        five_hour: five_hour.map(|used| UsageWindow { name: String::new(), used, resets_at: None }),
        seven_day: seven_day.map(|used| UsageWindow { name: String::new(), used, resets_at: None }),
        models: Vec::new(),
        plan: Some("Pro".to_owned()),
        source: UsageSource::Hud,
        error: None,
        reset_credits: Vec::new(),
    }
}

fn snap(claude: Option<AgentUsage>, codex: Option<AgentUsage>) -> UsageSnapshot {
    UsageSnapshot { claude, codex, antigravity: None, cost: None, read_at: NOW }
}

fn kinds(alerts: &[WindowAlert]) -> Vec<String> {
    alerts
        .iter()
        .map(|alert| format!("{}:{}:{}", alert.kind.as_str(), alert.agent.as_str(), alert.window))
        .collect()
}

fn totals(today: f64, week: f64) -> CostTotals {
    CostTotals { five_hour: 0.0, block_start: None, block_end: None, today, week, unpriced: Vec::new() }
}

fn cost(claude: CostTotals, codex: CostTotals, day_start: i64) -> AgentCost {
    AgentCost {
        claude,
        codex,
        breakdown: CostBreakdown::default(),
        day_start,
        week_start: 7 * DAY,
        read_at: day_start + 1000,
        prices_updated_at: None,
    }
}

fn make_event(provider: ResetProvider, kind: ResetEventKind) -> OfficialResetEvent {
    OfficialResetEvent {
        id: "antigravity:x:2129336314948681895".to_owned(),
        provider,
        kind,
        confidence: ResetConfidence::Confirmed,
        announced_at: NOW - 2 * 3_600_000,
        effective_at: None,
        expires_at: None,
        plans: vec!["all".to_owned()],
        models: vec!["gemini".to_owned()],
        title: "Resetting Gemini quota for everyone!".to_owned(),
        summary: "Antigravity reached 5M weekly users.".to_owned(),
        source_url: Some("https://x.com/_mohansolo/status/2129336314948681895".to_owned()),
        redeem_url: None,
        source_author: Some("_mohansolo".to_owned()),
        source_name: "allresets.com".to_owned(),
        lead_minutes: None,
    }
}

#[test]
fn usage_alerts_once_on_reaching_threshold_and_once_when_it_resets() {
    let mut state = QuotaState::default();
    assert!(take_quota_alerts(&mut state, &snap(Some(make_usage(Some(40.0), None)), None), 80, NOW).is_empty());
    assert_eq!(
        kinds(&take_quota_alerts(&mut state, &snap(Some(make_usage(Some(82.0), None)), None), 80, NOW)),
        ["low:claude:fiveHour"]
    );
    assert!(take_quota_alerts(&mut state, &snap(Some(make_usage(Some(90.0), None)), None), 80, NOW).is_empty());
    assert!(take_quota_alerts(&mut state, &snap(Some(make_usage(Some(70.0), None)), None), 80, NOW).is_empty());
    assert!(take_quota_alerts(&mut state, &snap(Some(make_usage(Some(85.0), None)), None), 80, NOW).is_empty());
    assert_eq!(
        kinds(&take_quota_alerts(&mut state, &snap(Some(make_usage(Some(3.0), None)), None), 80, NOW)),
        ["reset:claude:fiveHour"]
    );
    assert_eq!(
        kinds(&take_quota_alerts(&mut state, &snap(Some(make_usage(Some(81.0), None)), None), 80, NOW)),
        ["low:claude:fiveHour"]
    );
}

#[test]
fn usage_already_high_at_start_is_noted_silently_and_reset_still_alerts() {
    let mut state = QuotaState::default();
    assert!(take_quota_alerts(&mut state, &snap(Some(make_usage(Some(95.0), None)), Some(make_usage(None, Some(88.0)))), 80, NOW).is_empty());
    assert_eq!(
        kinds(&take_quota_alerts(&mut state, &snap(Some(make_usage(Some(2.0), None)), Some(make_usage(None, Some(88.0)))), 80, NOW)),
        ["reset:claude:fiveHour"]
    );
}

#[test]
fn off_stale_missing_and_antigravity_models_behave_like_ts() {
    let mut state = QuotaState::default();
    take_quota_alerts(&mut state, &snap(Some(make_usage(Some(10.0), None)), Some(make_usage(Some(10.0), Some(10.0)))), 80, NOW);
    assert!(take_quota_alerts(&mut state, &snap(Some(make_usage(Some(99.0), None)), None), 0, NOW).is_empty());

    let mut stale = make_usage(Some(99.0), None);
    stale.updated_at = Some(NOW - 60 * 60_000);
    assert!(take_quota_alerts(&mut state, &snap(Some(stale), None), 80, NOW).is_empty());
    assert!(take_quota_alerts(&mut state, &snap(None, None), 80, NOW).is_empty());
    assert_eq!(
        kinds(&take_quota_alerts(&mut state, &snap(None, Some(make_usage(Some(10.0), Some(91.0)))), 80, NOW)),
        ["low:codex:sevenDay"]
    );

    let mut agy_state = QuotaState::default();
    let agy = |five: f64, third_party: f64| UsageSnapshot {
        antigravity: Some(AgentUsage {
            updated_at: Some(NOW),
            five_hour: Some(UsageWindow { name: String::new(), used: five, resets_at: None }),
            seven_day: None,
            models: vec![UsageWindow { name: "3p5h".to_owned(), used: third_party, resets_at: None }],
            plan: None,
            source: UsageSource::Antigravity,
            error: None,
            reset_credits: Vec::new(),
        }),
        read_at: NOW,
        ..UsageSnapshot::default()
    };
    assert!(take_quota_alerts(&mut agy_state, &agy(20.0, 30.0), 80, NOW).is_empty());
    assert_eq!(kinds(&take_quota_alerts(&mut agy_state, &agy(85.0, 92.0), 80, NOW)), ["low:antigravity:fiveHour", "low:antigravity:3p5h"]);
    assert_eq!(kinds(&take_quota_alerts(&mut agy_state, &agy(5.0, 92.0), 80, NOW)), ["reset:antigravity:fiveHour"]);
    assert_eq!(kinds(&take_quota_alerts(&mut agy_state, &agy(5.0, 0.0), 80, NOW)), ["reset:antigravity:3p5h"]);
}

#[test]
fn budget_alerts_once_per_period_and_budget_change() {
    let mut state = QuotaState::default();
    let budgets = Budgets { day: 20.0, week: 100.0 };
    assert!(take_budget_alerts(&mut state, Some(&cost(totals(12.0, 60.0), totals(0.0, 0.0), 10 * DAY)), budgets, true).is_empty());

    let day_alerts = take_budget_alerts(&mut state, Some(&cost(totals(12.0, 60.0), totals(9.0, 9.0), 10 * DAY)), budgets, true);
    assert_eq!(day_alerts.len(), 1);
    assert_eq!(day_alerts[0].period, BudgetPeriod::Day);
    assert_eq!(day_alerts[0].spent, 21.0);

    assert!(take_budget_alerts(&mut state, Some(&cost(totals(30.0, 70.0), totals(0.0, 0.0), 10 * DAY)), budgets, true).is_empty());

    let week_alerts = take_budget_alerts(&mut state, Some(&cost(totals(30.0, 101.0), totals(0.0, 0.0), 10 * DAY)), budgets, true);
    assert_eq!(week_alerts.len(), 1);
    assert_eq!(week_alerts[0].period, BudgetPeriod::Week);

    let next_day = take_budget_alerts(&mut state, Some(&cost(totals(25.0, 101.0), totals(0.0, 0.0), 11 * DAY)), budgets, true);
    assert_eq!(next_day.len(), 1);
    assert_eq!(next_day[0].period, BudgetPeriod::Day);

    let raised = take_budget_alerts(&mut state, Some(&cost(totals(41.0, 101.0), totals(0.0, 0.0), 11 * DAY)), Budgets { day: 40.0, week: 100.0 }, true);
    assert_eq!(raised.len(), 1);
    assert_eq!(raised[0].budget, 40.0);

    assert!(take_budget_alerts(&mut state, Some(&cost(totals(500.0, 900.0), totals(0.0, 0.0), 12 * DAY)), Budgets::default(), true).is_empty());
    assert!(take_budget_alerts(&mut state, None, budgets, true).is_empty());
}

#[test]
fn window_subs_normalize_grace_confirm_and_early_reset_match_ts() {
    let subs = normalize_window_subs(vec![
        QuotaWindowSub { agent: QuotaAgent::Claude, window: "fiveHour".to_owned(), resets_at: NOW + 60_000, created_at: NOW },
        QuotaWindowSub { agent: QuotaAgent::Claude, window: "fiveHour".to_owned(), resets_at: NOW + 120_000, created_at: NOW },
        QuotaWindowSub { agent: QuotaAgent::Codex, window: "sevenDay".to_owned(), resets_at: NOW + 30_000, created_at: NOW },
    ]);
    assert_eq!(subs.len(), 2);
    assert_eq!(subs[0].agent, QuotaAgent::Codex);

    let (due_before, rem_before) = take_due_window_subs(&subs, NOW + 40_000, DUE_GRACE_MS);
    assert!(due_before.is_empty());
    assert_eq!(rem_before.len(), 2);

    let (due_after, rem_after) = take_due_window_subs(&subs, NOW + 46_000, DUE_GRACE_MS);
    assert_eq!(due_after.len(), 1);
    assert_eq!(due_after[0].agent, QuotaAgent::Codex);
    assert_eq!(rem_after.len(), 1);
    assert_eq!(rem_after[0].agent, QuotaAgent::Claude);

    let (due_pruned, rem_pruned) = take_due_window_subs(&subs, NOW + 26 * 3_600_000, DUE_GRACE_MS);
    assert!(due_pruned.is_empty());
    assert!(rem_pruned.is_empty());

    let sub = QuotaWindowSub { agent: QuotaAgent::Claude, window: "fiveHour".to_owned(), resets_at: NOW, created_at: NOW - 3_600_000 };
    assert_eq!(confirm_window_reset(&sub, None, NOW + 20_000), ResetConfirmStatus::Estimated);
    let mut old = make_usage(Some(0.0), None);
    old.updated_at = Some(NOW - 5_000);
    assert_eq!(confirm_window_reset(&sub, Some(&old), NOW + 20_000), ResetConfirmStatus::Estimated);
    let still_used = AgentUsage {
        updated_at: Some(NOW + 18_000),
        five_hour: Some(UsageWindow { name: String::new(), used: 42.0, resets_at: Some(NOW) }),
        ..make_usage(None, None)
    };
    assert_eq!(confirm_window_reset(&sub, Some(&still_used), NOW + 20_000), ResetConfirmStatus::Estimated);
    let confirmed = AgentUsage {
        updated_at: Some(NOW + 18_000),
        five_hour: Some(UsageWindow { name: String::new(), used: 0.0, resets_at: Some(NOW + 5 * 3_600_000) }),
        ..make_usage(None, None)
    };
    assert_eq!(confirm_window_reset(&sub, Some(&confirmed), NOW + 20_000), ResetConfirmStatus::Confirmed);

    let mut early = EarlyResetState::default();
    let initial_reset = NOW + 3 * 3_600_000;
    let wrap = |used: f64, resets_at: i64, at: i64| UsageSnapshot {
        claude: Some(AgentUsage {
            updated_at: Some(at),
            five_hour: Some(UsageWindow { name: String::new(), used, resets_at: Some(resets_at) }),
            ..make_usage(None, None)
        }),
        read_at: at,
        ..UsageSnapshot::default()
    };
    assert!(detect_early_resets(&mut early, &wrap(48.0, initial_reset, NOW), NOW, EARLY_RESET_CONFIRM_MS).is_empty());
    assert!(detect_early_resets(&mut early, &wrap(2.0, NOW + 5 * 3_600_000, NOW + 30_000), NOW + 30_000, EARLY_RESET_CONFIRM_MS).is_empty());
    assert!(detect_early_resets(&mut early, &wrap(48.0, initial_reset, NOW + 60_000), NOW + 60_000, EARLY_RESET_CONFIRM_MS).is_empty());
    assert!(detect_early_resets(&mut early, &wrap(1.0, NOW + 5 * 3_600_000, NOW + 90_000), NOW + 90_000, EARLY_RESET_CONFIRM_MS).is_empty());
    assert!(detect_early_resets(&mut early, &wrap(1.0, NOW + 5 * 3_600_000, NOW + 120_000), NOW + 120_000, EARLY_RESET_CONFIRM_MS).is_empty());
    assert_eq!(
        kinds(&detect_early_resets(&mut early, &wrap(2.0, NOW + 5 * 3_600_000, NOW + 150_000), NOW + 150_000, EARLY_RESET_CONFIRM_MS)),
        ["reset:claude:fiveHour"]
    );
}

#[test]
fn personal_reset_credits_fire_tightest_expiry_bucket_once() {
    let mut claude = make_usage(Some(45.0), None);
    claude.reset_credits = vec![
        ResetCredit { id: "grant-1".to_owned(), remaining: 1, total: 1, expires_at: Some(NOW + 20 * 3_600_000), redeem_url: Some("https://clau.de/reset".to_owned()) },
        ResetCredit { id: "spent".to_owned(), remaining: 0, total: 1, expires_at: Some(NOW + 10 * 3_600_000), redeem_url: Some("https://clau.de/reset".to_owned()) },
    ];
    let usages = snap(Some(claude), None);

    let (first_events, first_fired) = take_expiring_credit_alerts(&usages, &[], &[], NOW);
    assert_eq!(first_events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["credit-expiring:claude:grant-1:24h"]);
    assert!(first_fired.contains(&"credit-expiring:claude:grant-1:72h".to_owned()));
    assert!(first_fired.contains(&"credit-expiring:claude:grant-1:24h".to_owned()));

    let (repeat_events, _) = take_expiring_credit_alerts(&usages, &first_fired, &[], NOW + 60_000);
    assert!(repeat_events.is_empty());

    let (one_hour_events, _) = take_expiring_credit_alerts(&usages, &first_fired, &[], NOW + 19 * 3_600_000 + 30 * 60_000);
    assert_eq!(one_hour_events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["credit-expiring:claude:grant-1:1h"]);
}

#[test]
fn official_reset_subscription_filtering_and_bilingual_formatting_match_ts() {
    let off = OfficialResetSettings::default();
    let on = OfficialResetSettings { enabled: true, ..off.clone() };
    let ev = make_event(ResetProvider::Antigravity, ResetEventKind::GlobalResetCompleted);
    assert!(!matches_reset_subscription(&ev, &off, &[]));
    assert!(matches_reset_subscription(&ev, &on, &[]));
    assert!(!matches_reset_subscription(&ev, &on, &["antigravity".to_owned()]));
    assert!(!matches_reset_subscription(&make_event(ResetProvider::Claude, ResetEventKind::GlobalResetCompleted), &on, &["claudeCode".to_owned()]));

    let budget = QuotaAlert::Budget(BudgetAlert { period: BudgetPeriod::Week, period_start: 0, spent: 123.456, budget: 100.0 });
    assert_eq!(format_quota_alert(&budget, Locale::Chinese, NOW).title, "本周的 AI 花费约 $123，超过预算 $100");
    let day_budget = QuotaAlert::Budget(BudgetAlert { period: BudgetPeriod::Day, period_start: 0, spent: 21.5, budget: 20.0 });
    assert_eq!(format_quota_alert(&day_budget, Locale::English, NOW).title, "Today's AI spend is about $21.50, over the $20.00 budget");

    let agy_3p = QuotaAlert::Window(WindowAlert { kind: WindowAlertKind::Low, agent: QuotaAgent::Antigravity, window: "3p5h".to_owned(), used: 88.0, resets_at: None, estimated: false });
    assert_eq!(format_quota_alert(&agy_3p, Locale::Chinese, NOW).title, "Antigravity 第三方 5 小时额度已用 88%");

    let est = QuotaAlert::Window(WindowAlert { kind: WindowAlertKind::Reset, agent: QuotaAgent::Claude, window: "fiveHour".to_owned(), used: 0.0, resets_at: Some(NOW), estimated: true });
    assert_eq!(format_quota_alert(&est, Locale::Chinese, NOW).title, "Claude 5 小时已到预计重置时间");
    assert_eq!(format_quota_alert(&est, Locale::English, NOW).title, "Claude 5-hour scheduled reset reached");

    let mut prov = make_event(ResetProvider::Codex, ResetEventKind::GlobalResetCompleted);
    prov.confidence = ResetConfidence::Provisional;
    assert!(format_official_reset(&prov, Locale::Chinese, NOW).title.starts_with("疑似："));
    assert!(format_official_reset(&prov, Locale::English, NOW).title.starts_with("Unconfirmed:"));

    let (reminder, target) = build_quota_reminder(&QuotaAlert::OfficialReset(Box::new(ev)), Locale::Chinese, NOW);
    assert_eq!(reminder.id, "agent-reset:antigravity:x:2129336314948681895");
    assert_eq!(target, ReminderTarget::Url("https://x.com/_mohansolo/status/2129336314948681895".to_owned()));
}

#[test]
fn prefs_normalization_quiet_hours_and_away_check_behave_like_ts() {
    let reset = OfficialResetSettings::from_raw(Some(r#"{"enabled":true,"providers":{"codex":false,"claude":"yes"},"events":{"scheduled":false},"intervalMinutes":99,"pushImmediately":false}"#));
    assert!(reset.enabled);
    assert!(!reset.providers.codex && reset.providers.antigravity && reset.providers.claude);
    assert!(reset.events.completed && !reset.events.scheduled && reset.events.banked);
    assert_eq!(reset.interval_minutes, 15);
    assert!(!reset.push_immediately);
    assert!(!reset.codex_official_usage);

    let sound = AgentSoundSettings::from_raw(Some(r#"{"enabled":true,"volume":50,"quietHours":{"enabled":true,"start":"22:00","end":"08:00"}}"#));
    assert!(!sound.allows(QuotaSoundEvent::QuotaLow, 23 * 60));
    assert!(sound.allows(QuotaSoundEvent::QuotaLow, 12 * 60));
    assert!(is_quiet_time_minutes(23 * 60 + 30, "22:00", "08:00"));
    assert!(!is_quiet_time_minutes(12 * 60, "22:00", "08:00"));

    assert!(is_away(0, false, Some(0)));
    assert!(is_away(5, true, Some(0)));
    assert!(is_away(5, false, None));
    assert!(!is_away(5, false, Some(299)));
    assert!(is_away(5, false, Some(300)));

    let push = AgentPushSettings::from_raw(Some(r#"{"enabled":true,"channel":"ccConnect","mutedHosts":["box"],"ccConnect":{"":{"chats":[{"project":"p","key":"feishu:1"}],"viaLocal":false},"box":{"chats":[{"project":"p","key":"feishu:2"}],"viaLocal":false}}}"#));
    assert_eq!(push.notice_cc_targets().len(), 1);
    assert_eq!(cc_connect_notice_text("Title", "Body", "feishu"), "🔔 Title\nBody");
}

#[test]
fn a_reset_reminder_only_opens_https_links() {
    let mut event = make_event(ResetProvider::Antigravity, ResetEventKind::GlobalResetCompleted);
    assert_eq!(official_reset_action_url(&event), Some("https://x.com/_mohansolo/status/2129336314948681895"));
    for unsafe_link in ["http://x.com/post", "https://user@evil.example/x", "javascript:alert(1)", "file:///etc/passwd", "https://", "https://a b"] {
        event.source_url = Some(unsafe_link.to_owned());
        assert_eq!(official_reset_action_url(&event), None, "{unsafe_link}");
    }
}
