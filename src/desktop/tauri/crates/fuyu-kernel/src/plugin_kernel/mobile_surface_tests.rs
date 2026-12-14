use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use super::{
    authorize_grant_window, authorize_read_window, valid_surface_owner, CallSite, CheckError, MobileGrantStore,
    MobileSurfaceAuditOutcome, MobileSurfaceLevel, MobileSurfaceRateBucket, AUDIT_LIMIT, CONTINUOUS_RATE_LIMIT_MAX,
    DISCRETE_RATE_LIMIT_MAX, RATE_LIMIT_WINDOW_MS,
};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_grants_path() -> PathBuf {
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fuyu-mobile-grants-{}-{seq}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir.join("grants.json")
}

fn call<'a>(plugin_id: &'a str, device: &'a str, level: MobileSurfaceLevel, method: &'a str) -> CallSite<'a> {
    CallSite { plugin_id, device, device_id: None, level, method }
}

fn call_with_id<'a>(
    plugin_id: &'a str,
    device: &'a str,
    device_id: Option<&'a str>,
    level: MobileSurfaceLevel,
    method: &'a str,
) -> CallSite<'a> {
    CallSite { plugin_id, device, device_id, level, method }
}

#[test]
fn builtin_read_defaults_on_clipboard_also_writes_and_third_party_starts_off() {
    let store = MobileGrantStore::load(temp_grants_path());
    assert!(store.allows("builtin:media", MobileSurfaceLevel::Read));
    assert!(!store.allows("builtin:media", MobileSurfaceLevel::Write));
    assert!(store.allows("builtin:clipboard", MobileSurfaceLevel::Read));
    assert!(store.allows("builtin:clipboard", MobileSurfaceLevel::Write));
    assert!(!store.allows("builtin:clipboard", MobileSurfaceLevel::Control), "paste at the cursor stays off until turned on");
    assert!(!store.allows("@alice/quotes", MobileSurfaceLevel::Read));
    let listed = store.list();
    assert!(listed.iter().all(|grant| grant.builtin && grant.read && !grant.control));
    assert_eq!(listed.iter().filter(|grant| grant.write).map(|grant| grant.plugin_id.as_str()).collect::<Vec<_>>(), ["builtin:clipboard"]);
}

#[test]
fn a_clipboard_turned_off_stays_off_and_turning_it_back_on_returns_to_the_default() {
    let path = temp_grants_path();
    let mut store = MobileGrantStore::load(path.clone());
    let off = store.set_level("builtin:clipboard", MobileSurfaceLevel::Read, false, 1000).expect("turn off");
    assert!(!off.read && !off.write && !off.control);
    let reloaded = MobileGrantStore::load(path.clone());
    assert!(!reloaded.allows("builtin:clipboard", MobileSurfaceLevel::Read), "an explicit off survives a restart");

    let mut store = MobileGrantStore::load(path.clone());
    store.set_level("builtin:clipboard", MobileSurfaceLevel::Write, false, 2000).expect("write off");
    store.set_level("builtin:clipboard", MobileSurfaceLevel::Read, true, 3000).expect("read on");
    let status = MobileGrantStore::load(path.clone()).status("builtin:clipboard");
    assert!(status.read && !status.write, "sending to the computer can be turned off on its own");

    store.set_level("builtin:clipboard", MobileSurfaceLevel::Write, true, 4000).expect("write on");
    let text = fs::read_to_string(&path).expect("grants file");
    assert!(!text.contains("builtin:clipboard"), "a grant back at the defaults is not stored");
    let _ = fs::remove_file(path);
}

#[test]
fn grants_persist_imply_read_and_revoking_read_drops_the_rest() {
    let path = temp_grants_path();
    let mut store = MobileGrantStore::load(path.clone());
    let grant = store.set_level("builtin:clipboard", MobileSurfaceLevel::Write, true, 1000).expect("grant write");
    assert!(grant.read && grant.write && !grant.control);
    store.set_level("builtin:clipboard", MobileSurfaceLevel::Control, true, 2000).expect("grant control");

    let mut reloaded = MobileGrantStore::load(path.clone());
    let status = reloaded.status("builtin:clipboard");
    assert!(status.read && status.write && status.control);
    assert_eq!(status.updated_at, 2000);

    let status = reloaded.set_level("builtin:clipboard", MobileSurfaceLevel::Read, false, 3000).expect("revoke read");
    assert!(!status.read && !status.write && !status.control);
    assert!(!MobileGrantStore::load(path.clone()).allows("builtin:clipboard", MobileSurfaceLevel::Control));

    assert!(reloaded.revoke_all("builtin:media", 4000).expect("revoke default"));
    assert!(!MobileGrantStore::load(path.clone()).allows("builtin:media", MobileSurfaceLevel::Read));
    assert!(!reloaded.revoke_all("@alice/quotes", 5000).expect("nothing to revoke"));
    assert!(reloaded.set_level("../evil", MobileSurfaceLevel::Read, true, 6000).is_err());
    let _ = fs::remove_file(path);
}

#[test]
fn only_the_settings_window_grants_and_the_island_may_only_revoke() {
    assert!(authorize_grant_window("settings", true).is_ok());
    assert!(authorize_grant_window("settings", false).is_ok());
    assert!(authorize_grant_window("main", true).is_err());
    assert!(authorize_grant_window("main", false).is_ok());
    assert!(authorize_grant_window("plugin-window-1", false).is_err());
    assert!(authorize_grant_window("desktop-widgets", true).is_err());
    assert!(authorize_read_window("settings").is_ok());
    assert!(authorize_read_window("plugin-window-2").is_err());
}

#[test]
fn surface_owners_are_plugin_ids_or_builtin_names() {
    assert!(valid_surface_owner("builtin:clipboard"));
    assert!(valid_surface_owner("@fuyu/weather"));
    assert!(!valid_surface_owner("builtin:"));
    assert!(!valid_surface_owner("builtin:Clip Board"));
    assert!(!valid_surface_owner("a/b/c"));
}

#[test]
fn reads_pass_without_audit_while_writes_are_checked_rate_limited_and_audited() {
    let mut store = MobileGrantStore::load(temp_grants_path());
    let read = call("@alice/quotes", "Pixel", MobileSurfaceLevel::Read, "history");
    assert_eq!(store.check(&read, None, 0), Err(CheckError::PermissionDenied));
    assert!(store.audit().is_empty());

    let write = call("@alice/quotes", "Pixel", MobileSurfaceLevel::Write, "copyText");
    assert_eq!(store.check(&write, None, 0), Err(CheckError::PermissionDenied));
    assert_eq!(store.audit()[0].outcome, MobileSurfaceAuditOutcome::Denied);

    store.set_level("@alice/quotes", MobileSurfaceLevel::Write, true, 0).expect("grant");
    assert_eq!(store.check(&read, None, 1), Ok(()));
    for at in 0..DISCRETE_RATE_LIMIT_MAX {
        assert_eq!(store.check(&write, None, 10 + at as i64), Ok(()));
    }
    assert_eq!(store.check(&write, None, 100), Err(CheckError::RateLimited));
    let other_phone = call("@alice/quotes", "iPhone", MobileSurfaceLevel::Write, "copyText");
    assert_eq!(store.check(&other_phone, None, 100), Ok(()));
    assert_eq!(store.check(&write, None, 20 + RATE_LIMIT_WINDOW_MS), Ok(()));

    let slider = call("@alice/quotes", "Pixel", MobileSurfaceLevel::Write, "setVolume");
    for at in 0..CONTINUOUS_RATE_LIMIT_MAX {
        assert_eq!(store.check(&slider, Some(MobileSurfaceRateBucket::Continuous), 20_000 + at as i64), Ok(()));
    }
    assert_eq!(store.check(&slider, Some(MobileSurfaceRateBucket::Continuous), 20_100), Err(CheckError::RateLimited));
    let rate_limited = store.audit()[0].clone();
    assert_eq!(rate_limited.outcome, MobileSurfaceAuditOutcome::RateLimited);
    assert_eq!(rate_limited.device, "Pixel");
    assert_eq!(rate_limited.method, "setVolume");
}

#[test]
fn audit_keeps_the_latest_hundred_entries_newest_first() {
    let mut store = MobileGrantStore::load(temp_grants_path());
    for at in 0..(AUDIT_LIMIT as i64 + 20) {
        let entry = call("builtin:clipboard", "  ", MobileSurfaceLevel::Control, "pasteText");
        store.record(&entry, MobileSurfaceAuditOutcome::Succeeded, at);
    }
    let audit = store.audit();
    assert_eq!(audit.len(), AUDIT_LIMIT);
    assert_eq!(audit[0].at, AUDIT_LIMIT as i64 + 19);
    assert_eq!(audit[0].device, "unknown");
    assert_eq!(audit[0].device_id, None);
}

#[test]
fn rate_limit_and_audit_bind_to_device_id_when_present_and_prune_stale_buckets() {
    let mut store = MobileGrantStore::load(temp_grants_path());
    store.set_level("@alice/quotes", MobileSurfaceLevel::Write, true, 0).expect("grant");

    for step in 0..DISCRETE_RATE_LIMIT_MAX {
        let renamed = format!("Spoofed Phone #{step}");
        let site = call_with_id(
            "@alice/quotes",
            &renamed,
            Some("m-attacker-real-id-0001"),
            MobileSurfaceLevel::Write,
            "copyText",
        );
        assert_eq!(store.check(&site, None, 10 + step as i64), Ok(()));
    }

    let spoofed_as_alice = call_with_id(
        "@alice/quotes",
        "Alice's iPhone",
        Some("m-attacker-real-id-0001"),
        MobileSurfaceLevel::Write,
        "copyText",
    );
    assert_eq!(store.check(&spoofed_as_alice, None, 100), Err(CheckError::RateLimited));

    let limited_entry = store.audit()[0].clone();
    assert_eq!(limited_entry.outcome, MobileSurfaceAuditOutcome::RateLimited);
    assert_eq!(limited_entry.device_id.as_deref(), Some("-id-0001"));
    assert!(limited_entry.device.contains("Alice's iPhone"));
    assert!(limited_entry.device.contains("-id-0001"));

    let real_alice = call_with_id(
        "@alice/quotes",
        "Alice's iPhone",
        Some("m-alice-genuine-id-9999"),
        MobileSurfaceLevel::Write,
        "copyText",
    );
    assert_eq!(store.check(&real_alice, None, 100), Ok(()));
    store.record(&real_alice, MobileSurfaceAuditOutcome::Succeeded, 101);
    let alice_entry = store.audit()[0].clone();
    assert_eq!(alice_entry.device_id.as_deref(), Some("-id-9999"));
    assert_ne!(alice_entry.device, limited_entry.device);

    for idx in 0..16 {
        let stale_id = format!("m-old-device-{idx:04}");
        let site = call_with_id("@alice/quotes", "Old Phone", Some(&stale_id), MobileSurfaceLevel::Write, "copyText");
        assert_eq!(store.check(&site, None, 500), Ok(()));
    }
    assert!(store.rate_bucket_count() >= 16);

    let fresh = call_with_id("@alice/quotes", "Fresh Phone", Some("m-fresh-0001"), MobileSurfaceLevel::Write, "copyText");
    assert_eq!(store.check(&fresh, None, 500 + RATE_LIMIT_WINDOW_MS + 1), Ok(()));
    assert_eq!(store.rate_bucket_count(), 1);
}
