use std::{collections::HashMap, fs};

use crate::{
    agent_status::{
        cost::{AgentCost, CostBreakdown, CostTotals},
        quota::{
            alerts::{
                EarlyResetState, QuotaAgent, QuotaState, QuotaWindowSub, ReminderTarget,
                UsageSnapshot, OFFICIAL_RESET_REMINDER_PREFIX, QUOTA_REMINDER_PREFIX,
                QUOTA_REMINDER_SOURCE,
            },
            auto_hooks::AUTO_HOOK_REMINDER_PREFIX,
            prefs::{AgentPushSettings, OfficialResetSettings, QuotaSoundEvent},
            runner_eval::{
                evaluate_due_window_subs, evaluate_official_reset_events, evaluate_usage_alerts,
                load_quota_state, load_window_subs, resolve_reminder_action, save_quota_state,
                save_window_subs, PersistedQuotaState, UsageEvalContext,
            },
        },
        merged_usage::AgentUsage,
        usage::{ResetCredit, UsageSource, UsageWindow},
    },
    background::BackgroundSettings,
    locale::Locale,
    reminders::{Reminder, ReminderAction, ReminderQueue},
    reset_feed::{
        types::{ResetConfidence, ResetEventKind},
        OfficialResetEvent, ResetProvider,
    },
};

const NOW: i64 = 1_796_828_400_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

fn usage(five_hour: f64, credits: Vec<ResetCredit>) -> AgentUsage {
    AgentUsage {
        updated_at: Some(NOW),
        five_hour: Some(UsageWindow { name: String::new(), used: five_hour, resets_at: Some(NOW + 2 * 3_600_000) }),
        seven_day: None,
        models: Vec::new(),
        plan: Some("Pro".to_owned()),
        source: UsageSource::Hud,
        error: None,
        reset_credits: credits,
    }
}

fn cost(today: f64, week: f64) -> AgentCost {
    AgentCost {
        claude: CostTotals { five_hour: 0.0, block_start: None, block_end: None, today, week, unpriced: Vec::new() },
        codex: CostTotals { five_hour: 0.0, block_start: None, block_end: None, today: 0.0, week: 0.0, unpriced: Vec::new() },
        breakdown: CostBreakdown::default(),
        day_start: 10 * DAY,
        week_start: 7 * DAY,
        read_at: NOW,
        prices_updated_at: None,
    }
}

#[test]
fn quota_budget_and_credit_alerts_each_fire_once_without_duplicates() {
    let mut quota = QuotaState::default();
    let mut early = EarlyResetState::default();
    let mut persisted = PersistedQuotaState::default();
    let mut bg = BackgroundSettings::default();
    bg.agent_quota_alert_percent = 80;
    bg.agent_cost_budget_daily = 20.0;
    bg.agent_cost_budget_weekly = 0.0;
    let reset_settings = OfficialResetSettings::default();
    let mut push = AgentPushSettings { enabled: true, ..AgentPushSettings::default() };
    push.events.quota_low = true;
    push.events.quota_reset = true;

    let eval_ctx = UsageEvalContext { bg: &bg, reset_settings: &reset_settings, push_settings: &push, locale: Locale::Chinese };
    let baseline = UsageSnapshot { claude: Some(usage(30.0, Vec::new())), cost: Some(cost(10.0, 10.0)), read_at: NOW, ..UsageSnapshot::default() };
    let first = evaluate_usage_alerts(&mut quota, &mut early, &mut persisted, &baseline, &eval_ctx);
    assert!(first.reminders.is_empty());

    let credit = ResetCredit {
        id: "c1".to_owned(),
        remaining: 1,
        total: 1,
        expires_at: Some(NOW + 12 * 3_600_000),
        redeem_url: Some("https://clau.de/reset".to_owned()),
    };
    let spike = UsageSnapshot { claude: Some(usage(85.0, vec![credit.clone()])), cost: Some(cost(25.0, 25.0)), read_at: NOW + 30_000, ..UsageSnapshot::default() };
    let triggered = evaluate_usage_alerts(&mut quota, &mut early, &mut persisted, &spike, &eval_ctx);
    assert_eq!(triggered.reminders.len(), 3);
    assert_eq!(triggered.sound, Some(QuotaSoundEvent::QuotaLow));
    assert!(triggered.persisted_changed);
    assert_eq!(triggered.pushes.len(), 2);

    let repeat = evaluate_usage_alerts(&mut quota, &mut early, &mut persisted, &spike, &eval_ctx);
    assert!(repeat.reminders.is_empty());
    assert!(repeat.sound.is_none());
    assert!(repeat.pushes.is_empty());
    assert!(!repeat.persisted_changed);

    let reset_snap = UsageSnapshot { claude: Some(usage(2.0, vec![credit])), cost: Some(cost(25.0, 25.0)), read_at: NOW + 60_000, ..UsageSnapshot::default() };
    let reset_batch = evaluate_usage_alerts(&mut quota, &mut early, &mut persisted, &reset_snap, &eval_ctx);
    assert_eq!(reset_batch.reminders.len(), 1);
    assert_eq!(reset_batch.sound, Some(QuotaSoundEvent::QuotaReset));
    assert_eq!(reset_batch.pushes.len(), 1);
}

#[test]
fn official_reset_and_due_window_subs_produce_reminders_and_pushes() {
    let reset_settings = OfficialResetSettings { enabled: true, push_immediately: true, ..OfficialResetSettings::default() };
    let mut push = AgentPushSettings { enabled: true, ..AgentPushSettings::default() };
    push.events.official_reset = true;
    push.events.quota_reset = true;

    let event = OfficialResetEvent {
        id: "codex:1".to_owned(),
        provider: ResetProvider::Codex,
        kind: ResetEventKind::GlobalResetCompleted,
        confidence: ResetConfidence::Confirmed,
        announced_at: NOW,
        effective_at: None,
        expires_at: None,
        plans: vec!["all".to_owned()],
        models: vec!["all".to_owned()],
        title: "Codex reset".to_owned(),
        summary: "All users reset".to_owned(),
        source_url: Some("https://didcodexreset.com".to_owned()),
        redeem_url: None,
        source_author: None,
        source_name: "allresets.com".to_owned(),
        lead_minutes: None,
    };
    let batch = evaluate_official_reset_events(&[event], &reset_settings, &[], &push, Locale::English, NOW);
    assert_eq!(batch.reminders.len(), 1);
    assert_eq!(batch.reminders[0].1, ReminderTarget::Url("https://didcodexreset.com".to_owned()));
    assert_eq!(batch.sound, Some(QuotaSoundEvent::QuotaReset));
    assert_eq!(batch.pushes.len(), 1);
    assert!(batch.pushes[0].immediate);

    let due = vec![QuotaWindowSub { agent: QuotaAgent::Claude, window: "fiveHour".to_owned(), resets_at: NOW - 20_000, created_at: NOW - 3_600_000 }];
    let mut fetched = HashMap::new();
    fetched.insert(QuotaAgent::Claude, None);
    let sub_batch = evaluate_due_window_subs(&due, &fetched, &reset_settings, &push, Locale::Chinese, NOW);
    assert_eq!(sub_batch.reminders.len(), 1);
    assert!(sub_batch.reminders[0].0.title.contains("已到预计重置时间"));
    assert_eq!(sub_batch.pushes.len(), 1);
    assert!(sub_batch.pushes[0].immediate);
}

#[test]
fn reminder_actions_handle_complete_snooze_and_dismiss_with_queue_semantics() {
    let mut targets = HashMap::new();
    let mut queue = ReminderQueue::new();

    let reset_id = format!("{OFFICIAL_RESET_REMINDER_PREFIX}claude:offer");
    targets.insert(reset_id.clone(), ReminderTarget::Url("https://clau.de/reset".to_owned()));
    queue.push(Reminder {
        id: reset_id.clone(),
        source: QUOTA_REMINDER_SOURCE.to_owned(),
        icon: crate::reminders::ReminderIcon::Bell,
        title: "Reset".to_owned(),
        detail: None,
        snoozable: true,
        completable: true,
        owner_snoozes: false,
    });

    assert!(queue.act(&reset_id, ReminderAction::Snooze, NOW));
    assert_eq!(resolve_reminder_action(&mut targets, &reset_id, ReminderAction::Snooze), None);
    assert!(targets.contains_key(&reset_id));

    queue.bring_back(NOW + crate::reminders::SNOOZE_MS);
    assert!(queue.act(&reset_id, ReminderAction::Complete, NOW + crate::reminders::SNOOZE_MS));
    assert_eq!(
        resolve_reminder_action(&mut targets, &reset_id, ReminderAction::Complete),
        Some(ReminderTarget::Url("https://clau.de/reset".to_owned()))
    );
    assert!(!targets.contains_key(&reset_id));

    let quota_id = format!("{QUOTA_REMINDER_PREFIX}low:claude:fiveHour");
    targets.insert(quota_id.clone(), ReminderTarget::AgentsPage);
    assert_eq!(resolve_reminder_action(&mut targets, &quota_id, ReminderAction::Dismiss), None);
    assert!(!targets.contains_key(&quota_id));

    let hook_id = format!("{AUTO_HOOK_REMINDER_PREFIX}codex");
    assert_eq!(
        resolve_reminder_action(&mut targets, &hook_id, ReminderAction::Complete),
        Some(ReminderTarget::AgentConnectSettings)
    );
    assert_eq!(resolve_reminder_action(&mut targets, "todo:123", ReminderAction::Complete), None);
}

#[test]
fn reminder_labels_and_body_click_match_agent_reminders_only() {
    let quota_id = format!("{QUOTA_REMINDER_PREFIX}low:claude:fiveHour");
    assert_eq!(super::reminder_action_label(&quota_id, Locale::Chinese), Some("查看用量"));
    assert_eq!(super::reminder_action_label(&quota_id, Locale::English), Some("View usage"));
    assert!(super::opens_on_body_click(&quota_id));

    let hook_id = format!("{AUTO_HOOK_REMINDER_PREFIX}codex");
    assert_eq!(super::reminder_action_label(&hook_id, Locale::Chinese), Some("查看接入"));
    assert_eq!(super::reminder_action_label(&hook_id, Locale::English), Some("View setup"));
    assert!(super::opens_on_body_click(&hook_id));

    let reset_id = format!("{OFFICIAL_RESET_REMINDER_PREFIX}claude:offer");
    {
        let mut state = super::lock();
        state.targets.insert(reset_id.clone(), ReminderTarget::Url("https://clau.de/reset".to_owned()));
    }
    assert_eq!(super::reminder_action_label(&reset_id, Locale::Chinese), Some("打开详情"));
    assert_eq!(super::reminder_action_label(&reset_id, Locale::English), Some("Open link"));
    assert!(super::opens_on_body_click(&reset_id));
    {
        let mut state = super::lock();
        state.targets.remove(&reset_id);
    }

    assert_eq!(super::reminder_action_label("todo:123", Locale::Chinese), None);
    assert!(!super::opens_on_body_click("todo:123"));
}

#[test]
fn persisted_quota_state_and_window_subs_roundtrip_on_disk() {
    let dir = std::env::temp_dir().join(format!("fuyu-quota-runner-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let state = PersistedQuotaState { fired_credit_ids: vec!["credit-expiring:claude:g1:24h".to_owned()] };
    save_quota_state(&dir, &state).unwrap();
    assert_eq!(load_quota_state(&dir), state);

    let subs = vec![
        QuotaWindowSub { agent: QuotaAgent::Codex, window: "sevenDay".to_owned(), resets_at: NOW + 60_000, created_at: NOW },
        QuotaWindowSub { agent: QuotaAgent::Claude, window: "fiveHour".to_owned(), resets_at: NOW + 30_000, created_at: NOW },
    ];
    save_window_subs(&dir, &subs).unwrap();
    let loaded = load_window_subs(&dir);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].agent, QuotaAgent::Claude);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn agent_background_runner_starts_on_enable_exits_on_disable_and_restarts() {
    let wait_until = |predicate: &dyn Fn() -> bool| -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if predicate() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        predicate()
    };

    let dir = std::env::temp_dir().join(format!("fuyu-agent-runner-life-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    super::stop();
    assert!(wait_until(&|| !super::is_running()));

    super::init(dir.clone(), dir.clone());
    assert!(!super::is_running());

    super::start();
    assert!(wait_until(&|| super::is_running()));

    super::stop();
    assert!(wait_until(&|| !super::is_running()));

    super::start();
    assert!(wait_until(&|| super::is_running()));

    super::stop();
    assert!(wait_until(&|| !super::is_running()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn switching_the_agents_off_lets_the_computer_sleep_before_this_loop_saw_them_busy() {
    use crate::system::{
        keep_awake::{AwakeBackend, KeepAwakeLevel},
        keep_awake_service::KeepAwakeService,
    };

    struct Quiet;
    impl AwakeBackend for Quiet {
        fn apply(&self, _level: KeepAwakeLevel) -> Result<(), String> {
            Ok(())
        }
    }

    let service = KeepAwakeService::new(Box::new(Quiet), Box::new(|_| {}));
    service.set_phone_connected(true).unwrap();
    super::lock().last_keep_awake = None;
    assert!(service.set_agent_busy(true).unwrap().agent_active);
    super::release_keep_awake(&service);
    assert!(!service.state().agent_active);
    assert!(!service.set_phone_connected(true).unwrap().agent_active);
    service.set_manual(true, None).unwrap();
    super::release_keep_awake(&service);
    assert!(service.state().manual_active);
}
