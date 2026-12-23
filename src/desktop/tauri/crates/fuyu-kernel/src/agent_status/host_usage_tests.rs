use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};

use fuyu_base::user_error::UserError;
use serde_json::json;

use crate::{
    agent_status::usage::{AgentUsage, UsageSource, UsageWindow},
    claude_usage::{
        self,
        plan::{self, PlanProvider},
        relay::{self, RelayProvider, SecretStore},
        DshWallet, HoverUsage, UsageError, UsageErrorKind, WorkbuddyCredits,
    },
};

use super::*;

#[derive(Default)]
struct CountingRelayStore {
    entries: Mutex<HashMap<String, String>>,
    reads: AtomicUsize,
}

impl SecretStore for CountingRelayStore {
    fn get(&self, account: &str) -> Result<Option<String>, UserError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(self.entries.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, value: &str) -> Result<(), UserError> {
        self.entries.lock().unwrap().insert(account.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), UserError> {
        self.entries.lock().unwrap().remove(account);
        Ok(())
    }
}

fn sample_window(name: &str, used: f64, resets_at: Option<i64>) -> UsageWindow {
    UsageWindow {
        name: name.to_string(),
        used,
        resets_at,
    }
}

fn sample_usage(source: UsageSource, five_hour: Option<UsageWindow>, models: Vec<UsageWindow>, plan: Option<&str>) -> AgentUsage<UsageError> {
    AgentUsage {
        updated_at: Some(chrono::Utc::now().timestamp_millis()),
        five_hour,
        seven_day: None,
        models,
        plan: plan.map(str::to_string),
        source,
        error: None,
        reset_credits: Vec::new(),
    }
}

fn sample_hover(provider: &str, source: &str, available: Option<bool>, wallets: Vec<DshWallet>, credits: Option<WorkbuddyCredits>) -> HoverUsage {
    HoverUsage {
        provider: provider.to_string(),
        updated_at: Some(chrono::Utc::now().timestamp_millis()),
        source: Some(source.to_string()),
        available,
        credits,
        wallets,
        plan: None,
        editions: Vec::new(),
        balance: None,
        error: None,
    }
}

#[test]
fn empty_shells_and_error_only_caches_are_omitted_from_extra_usages() {
    let _guard = claude_usage::cache_test_lock();
    let error_only = AgentUsage {
        updated_at: None,
        five_hour: None,
        seven_day: None,
        models: Vec::new(),
        plan: None,
        source: UsageSource::Cursor,
        error: Some(UsageError {
            kind: UsageErrorKind::NoCredentials,
            message: "missing".into(),
        }),
        reset_credits: Vec::new(),
    };
    let empty_hover = HoverUsage {
        provider: "dsh".into(),
        updated_at: None,
        source: Some("dshApi".into()),
        available: None,
        credits: None,
        wallets: Vec::new(),
        plan: None,
        editions: Vec::new(),
        balance: None,
        error: Some(UsageError {
            kind: UsageErrorKind::NoCredentials,
            message: "missing".into(),
        }),
    };
    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches {
        cursor: Some(error_only),
        dsh: Some(empty_hover),
        ..Default::default()
    });
    let extra = cached_extra_usages();
    assert!(extra.is_none());

    let usages = AgentUsages {
        claude: None,
        codex: None,
        extra,
        prefs: None,
    };
    assert_eq!(serde_json::to_value(usages).unwrap(), json!({ "claude": null, "codex": null }));
}

#[test]
fn cached_extra_usages_collects_all_window_and_balance_providers_without_network() {
    let _guard = claude_usage::cache_test_lock();
    let wallet = |currency: &str, total: &str| DshWallet {
        currency: currency.into(),
        total: total.into(),
        topped_up: total.into(),
        granted: "0.00".into(),
    };
    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches {
        antigravity: Some(sample_usage(
            UsageSource::Antigravity,
            Some(sample_window("", 42.0, Some(1_800_005_000_000))),
            vec![sample_window("3p5h", 81.0, Some(1_800_006_000_000))],
            Some("AI Pro"),
        )),
        cursor: Some(sample_usage(
            UsageSource::Cursor,
            None,
            vec![sample_window("month", 65.0, Some(1_801_000_000_000)), sample_window("cursorAuto", 30.0, None)],
            Some("Pro"),
        )),
        glm: Some(sample_usage(
            UsageSource::Glm,
            Some(sample_window("", 55.0, Some(1_800_004_000_000))),
            vec![sample_window("mcpMonth", 12.0, None)],
            Some("GLM Coding Pro"),
        )),
        kimi: Some(sample_usage(
            UsageSource::Kimi,
            Some(sample_window("", 31.0, Some(1_800_003_000_000))),
            vec![sample_window("month", 40.0, None)],
            None,
        )),
        workbuddy: Some(HoverUsage {
            plan: Some("pro".into()),
            ..sample_hover(
                "workbuddy",
                "workbuddy",
                None,
                Vec::new(),
                Some(WorkbuddyCredits {
                    today: 12.5,
                    seven_day: 42.75,
                    total: 50.0,
                    total_tokens: 14_000,
                    sessions: 2,
                }),
            )
        }),
        dsh: Some(sample_hover("dsh", "dshApi", Some(true), vec![wallet("CNY", "18.50")], None)),
        openrouter: Some(sample_hover("openrouter", "api", Some(true), vec![wallet("USD", "12.34")], None)),
        newapi: Some(sample_hover("newapi", "api", Some(false), vec![wallet("USD", "0.00")], None)),
        sub2api: Some(sample_hover("sub2api", "api", Some(true), vec![wallet("CNY", "99.00")], None)),
    });

    let extra = cached_extra_usages().expect("cached extra usages");
    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches::default());

    let keys: Vec<&str> = extra.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec!["antigravity", "cursor", "dsh", "glm", "kimi", "newapi", "openrouter", "sub2api", "workbuddy"]
    );

    assert_eq!(extra["antigravity"].five_hour.as_ref().map(|w| w.used), Some(42.0));
    assert_eq!(extra["antigravity"].models.len(), 1);
    assert_eq!(extra["antigravity"].balance, None);
    assert!(serde_json::to_value(&extra["antigravity"]).unwrap().get("balance").is_none());

    assert_eq!(extra["cursor"].models[0].name, "month");
    assert_eq!(extra["cursor"].plan.as_deref(), Some("Pro"));
    assert_eq!(extra["glm"].source, "glm");
    assert_eq!(extra["kimi"].five_hour.as_ref().map(|w| w.used), Some(31.0));

    let wb = extra["workbuddy"].balance.as_ref().expect("workbuddy balance");
    assert!(wb.wallets.is_none());
    assert_eq!(wb.credits.as_ref().map(|c| c.today), Some(12.5));
    assert_eq!(extra["workbuddy"].plan.as_deref(), Some("pro"));
    assert!(serde_json::to_value(wb).unwrap().get("wallets").is_none());

    let dsh = extra["dsh"].balance.as_ref().expect("dsh balance");
    assert_eq!(dsh.available, Some(true));
    let dsh_wallets = dsh.wallets.as_ref().expect("dsh wallets");
    assert_eq!(dsh_wallets[0].currency, "CNY");
    assert_eq!(dsh_wallets[0].total, "18.50");

    assert_eq!(extra["openrouter"].balance.as_ref().unwrap().wallets.as_ref().unwrap()[0].total, "12.34");
    assert_eq!(extra["newapi"].balance.as_ref().unwrap().available, Some(false));
    assert_eq!(extra["sub2api"].balance.as_ref().unwrap().wallets.as_ref().unwrap()[0].currency, "CNY");
}

#[test]
fn stale_and_credential_errored_caches_are_omitted_from_extra_usages() {
    let _guard = claude_usage::cache_test_lock();
    let now_ms = chrono::Utc::now().timestamp_millis();
    let stale_at = now_ms - 30 * 60_000;
    let wallet = |currency: &str, total: &str| DshWallet {
        currency: currency.into(),
        total: total.into(),
        topped_up: total.into(),
        granted: "0.00".into(),
    };
    let mut stale_glm = sample_usage(UsageSource::Glm, Some(sample_window("", 40.0, None)), Vec::new(), None);
    stale_glm.updated_at = Some(stale_at);

    let mut revoked_cursor = sample_usage(
        UsageSource::Cursor,
        None,
        vec![sample_window("month", 55.0, None)],
        Some("Pro"),
    );
    revoked_cursor.updated_at = Some(now_ms);
    revoked_cursor.error = Some(UsageError {
        kind: UsageErrorKind::LoginRequired,
        message: "revoked".into(),
    });

    let mut stale_openrouter = sample_hover("openrouter", "api", Some(true), vec![wallet("USD", "9.00")], None);
    stale_openrouter.updated_at = Some(stale_at);

    let mut revoked_dsh = sample_hover("dsh", "dshApi", Some(true), vec![wallet("CNY", "50.00")], None);
    revoked_dsh.updated_at = Some(now_ms);
    revoked_dsh.error = Some(UsageError {
        kind: UsageErrorKind::NoCredentials,
        message: "deleted".into(),
    });

    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches {
        glm: Some(stale_glm),
        cursor: Some(revoked_cursor),
        openrouter: Some(stale_openrouter),
        dsh: Some(revoked_dsh),
        ..Default::default()
    });
    let extra = cached_extra_usages();
    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches::default());
    assert!(
        extra.is_none(),
        "stale or credential-errored caches must not be returned by agents/v1.usage(), got {extra:?}"
    );
}

#[test]
fn usage_prefs_serializes_codex_official_usage_flag() {
    let prefs = AgentUsagePrefs {
        warn_percent: 85,
        show: "remaining".into(),
        hidden: vec!["workbuddy".into()],
        codex_official_usage: Some(false),
    };
    assert_eq!(
        serde_json::to_value(prefs).unwrap(),
        json!({
            "warnPercent": 85,
            "show": "remaining",
            "hidden": ["workbuddy"],
            "codexOfficialUsage": false
        })
    );
}

#[test]
fn read_extra_usages_caches_missing_plan_and_relay_keys_and_recovers_after_save() {
    let _guard = claude_usage::cache_test_lock();
    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches::default());
    let now = chrono::Utc::now().timestamp_millis();

    for (provider, source) in [(PlanProvider::Glm, UsageSource::Glm), (PlanProvider::Kimi, UsageSource::Kimi)] {
        let stored: Mutex<Option<String>> = Mutex::new(None);
        let secret_reads = AtomicUsize::new(0);
        let fetches = AtomicUsize::new(0);
        let read_secret = || {
            secret_reads.fetch_add(1, Ordering::SeqCst);
            Ok(stored.lock().unwrap().clone())
        };

        let first = claude_usage::block_on(read_plan_extra_with(
            provider,
            false,
            false,
            || async { false },
            || async { plan::has_key_with(provider, now, read_secret).unwrap_or(false) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_usage(source, Some(sample_window("", 25.0, None)), Vec::new(), None))
            },
        ));
        assert!(first.is_none());
        assert_eq!(secret_reads.load(Ordering::SeqCst), 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 0);

        let second = claude_usage::block_on(read_plan_extra_with(
            provider,
            false,
            false,
            || async { false },
            || async { plan::has_key_with(provider, now + 5_000, read_secret).unwrap_or(false) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_usage(source, Some(sample_window("", 25.0, None)), Vec::new(), None))
            },
        ));
        assert!(second.is_none());
        assert_eq!(secret_reads.load(Ordering::SeqCst), 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 0);

        assert!(plan::save_key_with(
            provider,
            "sk-fresh-plan",
            (provider == PlanProvider::Glm).then_some("bigmodel"),
            read_secret,
            |secret| {
                *stored.lock().unwrap() = Some(secret.to_string());
                Ok(())
            },
            || {
                *stored.lock().unwrap() = None;
                Ok(())
            },
        )
        .unwrap());

        let after_save = claude_usage::block_on(read_plan_extra_with(
            provider,
            false,
            false,
            || async { false },
            || async { plan::has_key_with(provider, now + 6_000, read_secret).unwrap_or(false) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_usage(source, Some(sample_window("", 25.0, None)), Vec::new(), None))
            },
        ));
        assert_eq!(after_save.and_then(|report| report.five_hour).map(|w| w.used), Some(25.0));
        assert_eq!(secret_reads.load(Ordering::SeqCst), 2);
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        assert!(!plan::save_key_with(
            provider,
            "",
            None,
            read_secret,
            |secret| {
                *stored.lock().unwrap() = Some(secret.to_string());
                Ok(())
            },
            || {
                *stored.lock().unwrap() = None;
                Ok(())
            },
        )
        .unwrap());

        let after_delete = claude_usage::block_on(read_plan_extra_with(
            provider,
            false,
            false,
            || async { false },
            || async { plan::has_key_with(provider, now + 7_000, read_secret).unwrap_or(false) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_usage(source, Some(sample_window("", 25.0, None)), Vec::new(), None))
            },
        ));
        assert!(after_delete.is_none());
        assert_eq!(secret_reads.load(Ordering::SeqCst), 3);
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        let cached_missing_again = claude_usage::block_on(read_plan_extra_with(
            provider,
            false,
            false,
            || async { false },
            || async { plan::has_key_with(provider, now + 8_000, read_secret).unwrap_or(false) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_usage(source, Some(sample_window("", 25.0, None)), Vec::new(), None))
            },
        ));
        assert!(cached_missing_again.is_none());
        assert_eq!(secret_reads.load(Ordering::SeqCst), 3);
    }

    let relay_cases = [
        ("openrouter", RelayProvider::OpenRouter, "sk-or-fresh", None),
        ("newapi", RelayProvider::NewApi, "sk-newapi-fresh", Some("https://relay.example.com")),
        ("sub2api", RelayProvider::Sub2Api, "sk-sub2api-fresh", Some("https://sub.example.com")),
    ];
    let wallet = || DshWallet {
        currency: "USD".into(),
        total: "12.00".into(),
        topped_up: "12.00".into(),
        granted: "0.00".into(),
    };
    for (key, provider, secret, url) in relay_cases {
        let store = CountingRelayStore::default();
        let fetches = AtomicUsize::new(0);
        let read_secret = || relay::read_stored_from(&store, provider);

        let first = claude_usage::block_on(read_relay_extra_with(
            key,
            false,
            || async { relay::key_state_with(provider, now, read_secret).ok().is_some_and(|state| state.saved) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_hover(key, "api", Some(true), vec![wallet()], None))
            },
        ));
        assert!(first.is_none());
        assert_eq!(store.reads.load(Ordering::SeqCst), 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 0);

        let second = claude_usage::block_on(read_relay_extra_with(
            key,
            false,
            || async { relay::key_state_with(provider, now + 5_000, read_secret).ok().is_some_and(|state| state.saved) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_hover(key, "api", Some(true), vec![wallet()], None))
            },
        ));
        assert!(second.is_none());
        assert_eq!(store.reads.load(Ordering::SeqCst), 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 0);

        assert!(relay::save_key_with(&store, provider, secret, url, None).unwrap());
        let reads_after_save = store.reads.load(Ordering::SeqCst);

        let after_save = claude_usage::block_on(read_relay_extra_with(
            key,
            false,
            || async { relay::key_state_with(provider, now + 6_000, read_secret).ok().is_some_and(|state| state.saved) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_hover(key, "api", Some(true), vec![wallet()], None))
            },
        ));
        assert_eq!(
            after_save
                .and_then(|report| report.balance)
                .and_then(|balance| balance.wallets)
                .map(|wallets| wallets[0].total.clone()),
            Some("12.00".to_string())
        );
        assert_eq!(store.reads.load(Ordering::SeqCst), reads_after_save + 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        assert!(!relay::save_key_with(&store, provider, "", None, None).unwrap());
        let reads_after_delete = store.reads.load(Ordering::SeqCst);

        let after_delete = claude_usage::block_on(read_relay_extra_with(
            key,
            false,
            || async { relay::key_state_with(provider, now + 7_000, read_secret).ok().is_some_and(|state| state.saved) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_hover(key, "api", Some(true), vec![wallet()], None))
            },
        ));
        assert!(after_delete.is_none());
        assert_eq!(store.reads.load(Ordering::SeqCst), reads_after_delete + 1);
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        let cached_missing_again = claude_usage::block_on(read_relay_extra_with(
            key,
            false,
            || async { relay::key_state_with(provider, now + 8_000, read_secret).ok().is_some_and(|state| state.saved) },
            || async {
                fetches.fetch_add(1, Ordering::SeqCst);
                Some(sample_hover(key, "api", Some(true), vec![wallet()], None))
            },
        ));
        assert!(cached_missing_again.is_none());
        assert_eq!(store.reads.load(Ordering::SeqCst), reads_after_delete + 1);
    }

    claude_usage::set_extra_caches_for_test(claude_usage::ExtraUsageCaches::default());
}

#[test]
fn a_phone_gets_the_credits_left_only_when_they_are_known() {
    use claude_usage::{BalanceState, WorkbuddyBalance};
    let balance = |remaining, unlimited, updated_at| WorkbuddyBalance { state: BalanceState::NotRunning, remaining, total: None, used: None, unlimited, parts: None, plan: None, updated_at };
    let left = |balance| {
        let credits = WorkbuddyCredits { today: 1.0, seven_day: 2.0, total: 3.0, total_tokens: 4, sessions: 1 };
        let hover = HoverUsage { balance, ..sample_hover("workbuddy", "workbuddy", None, Vec::new(), Some(credits)) };
        serde_json::to_value(report_hover_usage(hover).unwrap()).unwrap()["balance"].get("creditsLeft").cloned()
    };
    assert_eq!(left(Some(balance(Some(12.5), false, Some(9)))), Some(json!({ "remaining": 12.5, "unlimited": false, "updatedAt": 9 })));
    assert_eq!(left(Some(balance(None, true, Some(9)))), Some(json!({ "unlimited": true, "updatedAt": 9 })));
    assert_eq!(left(Some(balance(None, false, None))), None);
    assert_eq!(left(None), None);
}
