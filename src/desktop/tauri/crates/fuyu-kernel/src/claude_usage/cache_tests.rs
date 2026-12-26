use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
};

use fuyu_base::user_error::UserError;

use crate::agent_status::usage::{UsageSource, UsageWindow};

use super::{
    antigravity, cache_test_lock, cursor, dsh,
    plan::{self, PlanProvider},
    relay::{self, RelayProvider, SecretStore, Stored},
    sha256_parts, workbuddy, AgentUsage, DshWallet, HoverUsage, WorkbuddyCredits, MAX_CACHED_AGE_MS, MISSING_KEY_CACHE_MS,
};

#[derive(Default)]
struct CountingRelayStore {
    entries: Mutex<HashMap<String, String>>,
    reads: AtomicUsize,
    fail_next_read: AtomicBool,
}

impl SecretStore for CountingRelayStore {
    fn get(&self, account: &str) -> Result<Option<String>, UserError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.fail_next_read.swap(false, Ordering::SeqCst) {
            return Err(UserError::new("credential.read", "keychain locked"));
        }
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

fn sample_agent_usage(source: UsageSource, updated_at: i64) -> AgentUsage {
    AgentUsage {
        updated_at: Some(updated_at),
        five_hour: Some(UsageWindow {
            name: String::new(),
            used: 35.0,
            resets_at: None,
        }),
        seven_day: None,
        models: Vec::new(),
        plan: Some("Pro".to_string()),
        source,
        error: None,
        reset_credits: Vec::new(),
    }
}

fn sample_wallet(currency: &str, total: &str) -> DshWallet {
    DshWallet {
        currency: currency.to_string(),
        total: total.to_string(),
        topped_up: total.to_string(),
        granted: "0.00".to_string(),
    }
}

fn sample_hover_usage(provider: &str, updated_at: i64) -> HoverUsage {
    HoverUsage {
        provider: provider.to_string(),
        updated_at: Some(updated_at),
        source: Some("api".to_string()),
        available: Some(true),
        credits: None,
        wallets: vec![sample_wallet("USD", "12.50")],
        plan: None,
        editions: Vec::new(),
        balance: None,
        error: None,
    }
}

#[test]
fn plan_cached_invalidates_on_key_change_deletion_and_ttl_expiry() {
    let _guard = cache_test_lock();
    let now = 1_800_000_000_000_i64;
    let url = "https://open.bigmodel.cn/api/monitor/usage/quota/limit";
    let key_a = plan::fingerprint(url, "key-a");
    let key_b = plan::fingerprint(url, "key-b");
    let usage = sample_agent_usage(UsageSource::Glm, now);

    plan::set_cache_entry_for_test(PlanProvider::Glm, now, Some(key_a), Some(usage.clone()));
    assert_eq!(plan::cached_with(PlanProvider::Glm, now + 60_000, || Some(key_a)), Some(usage.clone()));

    assert_eq!(plan::cached_with(PlanProvider::Glm, now + 60_000, || Some(key_b)), None);
    assert_eq!(plan::cached_with(PlanProvider::Glm, now + 60_000, || Some(key_a)), None);

    plan::set_cache_entry_for_test(PlanProvider::Glm, now, Some(key_a), Some(usage.clone()));
    assert_eq!(plan::cached_with(PlanProvider::Glm, now + 60_000, || None), None);

    plan::set_cache_entry_for_test(PlanProvider::Glm, now, Some(key_a), Some(usage.clone()));
    assert_eq!(
        plan::cached_with(PlanProvider::Glm, now + MAX_CACHED_AGE_MS + 1, || Some(key_a)),
        None
    );

    let stale_data = sample_agent_usage(UsageSource::Glm, now - MAX_CACHED_AGE_MS - 1);
    plan::set_cache_entry_for_test(PlanProvider::Glm, now, Some(key_a), Some(stale_data));
    assert_eq!(plan::cached_with(PlanProvider::Glm, now, || Some(key_a)), None);

    plan::set_cache_entry_for_test(PlanProvider::Glm, now, Some(key_a), Some(usage));
    let _ = plan::save_key(PlanProvider::Glm, "", None);
    assert_eq!(plan::cached_with(PlanProvider::Glm, now, || Some(key_a)), None);
}

#[test]
fn relay_cached_invalidates_on_key_change_deletion_and_ttl_expiry() {
    let _guard = cache_test_lock();
    let now = 1_800_000_000_000_i64;
    let stored_a = Stored {
        key: "sk-or-a".to_string(),
        url: None,
        refresh_token: None,
    };
    let stored_b = Stored {
        key: "sk-or-b".to_string(),
        url: None,
        refresh_token: None,
    };
    let hash_a = relay::fingerprint(&stored_a);
    let usage = sample_hover_usage("openrouter", now);

    relay::set_cache_entry_for_test(RelayProvider::OpenRouter, now, Some(hash_a), Some(usage.clone()));
    assert_eq!(
        relay::cached_with(RelayProvider::OpenRouter, now + 60_000, || Some(stored_a.clone())),
        Some(usage.clone())
    );

    assert_eq!(
        relay::cached_with(RelayProvider::OpenRouter, now + 60_000, || Some(stored_b)),
        None
    );
    assert_eq!(
        relay::cached_with(RelayProvider::OpenRouter, now + 60_000, || Some(stored_a.clone())),
        None
    );

    relay::set_cache_entry_for_test(RelayProvider::OpenRouter, now, Some(hash_a), Some(usage.clone()));
    assert_eq!(relay::cached_with(RelayProvider::OpenRouter, now + 60_000, || None), None);

    relay::set_cache_entry_for_test(RelayProvider::OpenRouter, now, Some(hash_a), Some(usage.clone()));
    assert_eq!(
        relay::cached_with(RelayProvider::OpenRouter, now + MAX_CACHED_AGE_MS + 1, || Some(stored_a.clone())),
        None
    );

    relay::set_cache_entry_for_test(RelayProvider::OpenRouter, now, Some(hash_a), Some(usage));
    let _ = relay::save_key(RelayProvider::OpenRouter, "", None, None);
    assert_eq!(
        relay::cached_with(RelayProvider::OpenRouter, now, || Some(stored_a)),
        None
    );
}

#[test]
fn a_background_read_of_hidden_antigravity_usage_stays_out_of_what_is_shown() {
    let _guard = cache_test_lock();
    let now = 1_800_000_000_000_i64;
    let incomplete = AgentUsage { seven_day: None, ..sample_agent_usage(UsageSource::AntigravityCloud, now) };
    let shown = AgentUsage { plan: Some("shown".into()), ..incomplete.clone() };

    antigravity::set_cache_entry_for_test(now, None, None);
    antigravity::store(true, now, None, incomplete.clone());
    assert_eq!(antigravity::recent(now + 30_000, false, false), None);
    assert_eq!(antigravity::cached_with(now + 30_000, || None), None);
    assert_eq!(antigravity::recent(now + 30_000, false, true), Some(incomplete.clone()));
    assert_eq!(antigravity::recent(now + 60_000, false, true), None);

    antigravity::store(false, now, None, shown.clone());
    antigravity::store(true, now, None, incomplete);
    assert_eq!(antigravity::recent(now + 30_000, false, false), Some(shown.clone()));
    assert_eq!(antigravity::recent(now + 30_000, false, true), Some(shown));
    antigravity::set_cache_entry_for_test(now, None, None);
}

#[test]
fn dsh_antigravity_cursor_and_workbuddy_caches_respect_credentials_and_ttl() {
    let _guard = cache_test_lock();
    let now = 1_800_000_000_000_i64;
    let hash_a = sha256_parts(&[b"secret-a"]);
    let hash_b = sha256_parts(&[b"secret-b"]);

    let dsh_usage = sample_hover_usage("dsh", now);
    dsh::set_cache_entry_for_test(now, Some(hash_a), Some(dsh_usage.clone()));
    assert_eq!(dsh::cached_with(now + 10_000, || Some(hash_a)), Some(dsh_usage.clone()));
    assert_eq!(dsh::cached_with(now + 10_000, || Some(hash_b)), None);
    dsh::set_cache_entry_for_test(now, Some(hash_a), Some(dsh_usage.clone()));
    assert_eq!(dsh::cached_with(now + 10_000, || None), None);
    dsh::set_cache_entry_for_test(now, Some(hash_a), Some(dsh_usage));
    assert_eq!(dsh::cached_with(now + MAX_CACHED_AGE_MS + 1, || Some(hash_a)), None);

    let ag_usage = sample_agent_usage(UsageSource::AntigravityCloud, now);
    antigravity::set_cache_entry_for_test(now, Some(hash_a), Some(ag_usage.clone()));
    assert_eq!(antigravity::cached_with(now + 10_000, || Some(hash_a)), Some(ag_usage.clone()));
    assert_eq!(antigravity::cached_with(now + 10_000, || Some(hash_b)), None);
    antigravity::set_cache_entry_for_test(now, Some(hash_a), Some(ag_usage));
    assert_eq!(antigravity::cached_with(now + MAX_CACHED_AGE_MS + 1, || Some(hash_a)), None);

    let cursor_usage = sample_agent_usage(UsageSource::Cursor, now);
    cursor::set_cache_entry_for_test(now, Some(hash_a), Some(cursor_usage.clone()));
    assert_eq!(cursor::cached_with(now + 10_000, || Some(hash_a)), Some(cursor_usage.clone()));
    assert_eq!(cursor::cached_with(now + 10_000, || None), None);
    cursor::set_cache_entry_for_test(now, Some(hash_a), Some(cursor_usage));
    assert_eq!(cursor::cached_with(now + MAX_CACHED_AGE_MS + 1, || Some(hash_a)), None);

    let wb_usage = HoverUsage {
        provider: "workbuddy".to_string(),
        updated_at: Some(now - 2 * 86_400_000),
        source: Some("workbuddy".to_string()),
        available: None,
        credits: Some(WorkbuddyCredits {
            today: 0.0,
            seven_day: 12.0,
            total: 24.0,
            total_tokens: 1000,
            sessions: 1,
        }),
        wallets: Vec::new(),
        plan: None,
        editions: Vec::new(),
        balance: None,
        error: None,
    };
    workbuddy::set_cache_entry_for_test(now, Some(wb_usage.clone()));
    assert_eq!(workbuddy::cached_at(now + 60_000), Some(wb_usage));
    assert_eq!(workbuddy::cached_at(now + MAX_CACHED_AGE_MS + 1), None);
}

#[test]
fn plan_missing_key_is_cached_and_cleared_on_save_and_delete() {
    let _guard = cache_test_lock();
    let now = 1_800_000_000_000_i64;
    for provider in [PlanProvider::Glm, PlanProvider::Kimi] {
        plan::set_cache_entry_for_test(provider, now, None, None);
        let stored: Mutex<Option<String>> = Mutex::new(None);
        let reads = AtomicUsize::new(0);
        let read_secret = || {
            reads.fetch_add(1, Ordering::SeqCst);
            Ok(stored.lock().unwrap().clone())
        };

        assert_eq!(plan::read_key_with(provider, now, read_secret).unwrap(), None);
        assert_eq!(reads.load(Ordering::SeqCst), 1);

        assert_eq!(plan::read_key_with(provider, now + 10_000, read_secret).unwrap(), None);
        assert_eq!(
            plan::read_key_with(provider, now + MISSING_KEY_CACHE_MS - 1, read_secret).unwrap(),
            None
        );
        assert_eq!(reads.load(Ordering::SeqCst), 1);

        let after_ttl = now + MISSING_KEY_CACHE_MS;
        assert!(plan::read_key_with(provider, after_ttl, || {
            reads.fetch_add(1, Ordering::SeqCst);
            Err(UserError::new("credential.read", "locked"))
        })
        .is_err());
        assert_eq!(reads.load(Ordering::SeqCst), 2);

        assert_eq!(plan::read_key_with(provider, after_ttl + 1_000, read_secret).unwrap(), None);
        assert_eq!(reads.load(Ordering::SeqCst), 3);

        let platform = (provider == PlanProvider::Glm).then_some("bigmodel");
        assert!(plan::save_key_with(
            provider,
            "sk-plan-new",
            platform,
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

        let loaded = plan::read_key_with(provider, after_ttl + 2_000, read_secret)
            .unwrap()
            .expect("newly saved plan key must bypass negative cache immediately");
        assert_eq!(loaded.key(), "sk-plan-new");
        assert_eq!(reads.load(Ordering::SeqCst), 4);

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

        assert_eq!(plan::read_key_with(provider, after_ttl + 3_000, read_secret).unwrap(), None);
        assert_eq!(reads.load(Ordering::SeqCst), 5);
        assert_eq!(plan::read_key_with(provider, after_ttl + 4_000, read_secret).unwrap(), None);
        assert_eq!(reads.load(Ordering::SeqCst), 5);

        plan::set_cache_entry_for_test(provider, now, None, None);
    }
}

#[test]
fn relay_missing_key_is_cached_and_cleared_on_save_and_delete() {
    let _guard = cache_test_lock();
    let now = 1_800_000_000_000_i64;
    let cases = [
        (RelayProvider::OpenRouter, "sk-or-new", None),
        (RelayProvider::NewApi, "sk-newapi-new", Some("https://relay.example.com")),
        (RelayProvider::Sub2Api, "sk-sub2api-new", Some("https://sub.example.com")),
    ];
    for (provider, key, url) in cases {
        relay::set_cache_entry_for_test(provider, now, None, None);
        let store = CountingRelayStore::default();
        let read_secret = || relay::read_stored_from(&store, provider);

        assert_eq!(relay::read_stored_with(provider, now, read_secret).unwrap(), None);
        assert_eq!(store.reads.load(Ordering::SeqCst), 1);

        assert_eq!(relay::read_stored_with(provider, now + 10_000, read_secret).unwrap(), None);
        assert_eq!(
            relay::read_stored_with(provider, now + MISSING_KEY_CACHE_MS - 1, read_secret).unwrap(),
            None
        );
        assert_eq!(store.reads.load(Ordering::SeqCst), 1);

        let after_ttl = now + MISSING_KEY_CACHE_MS;
        store.fail_next_read.store(true, Ordering::SeqCst);
        assert!(relay::read_stored_with(provider, after_ttl, read_secret).is_err());
        assert_eq!(store.reads.load(Ordering::SeqCst), 2);

        assert_eq!(relay::read_stored_with(provider, after_ttl + 1_000, read_secret).unwrap(), None);
        assert_eq!(store.reads.load(Ordering::SeqCst), 3);

        assert!(relay::save_key_with(&store, provider, key, url, None).unwrap());
        let reads_after_save = store.reads.load(Ordering::SeqCst);

        let loaded = relay::read_stored_with(provider, after_ttl + 2_000, read_secret)
            .unwrap()
            .expect("newly saved relay key must bypass negative cache immediately");
        assert_eq!(loaded.key, key);
        assert_eq!(store.reads.load(Ordering::SeqCst), reads_after_save + 1);

        assert!(!relay::save_key_with(&store, provider, "", None, None).unwrap());
        let reads_after_delete = store.reads.load(Ordering::SeqCst);

        assert_eq!(relay::read_stored_with(provider, after_ttl + 3_000, read_secret).unwrap(), None);
        assert_eq!(store.reads.load(Ordering::SeqCst), reads_after_delete + 1);
        assert_eq!(relay::read_stored_with(provider, after_ttl + 4_000, read_secret).unwrap(), None);
        assert_eq!(store.reads.load(Ordering::SeqCst), reads_after_delete + 1);

        relay::set_cache_entry_for_test(provider, now, None, None);
    }
}
