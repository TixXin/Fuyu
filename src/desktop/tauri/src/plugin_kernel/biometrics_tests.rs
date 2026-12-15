use std::sync::atomic::{AtomicU64, Ordering};

use super::{
    biometrics_available, biometry_info, check_gate, check_plugin, check_reason,
    finish_prompt, format_prompt_reason, map_la_error, BiometricsGate, PluginBiometricsResult, Waiting,
    COOLDOWN_MS, RATE_MAX_CALLS, RATE_WINDOW_MS, REJECTION_MAX_COUNT, REJECTION_WINDOW_MS,
};
use crate::plugin_kernel::system_control_grants::{
    GrantStore, SystemControlAuditOutcome, SystemControlScope,
};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_store() -> (std::path::PathBuf, GrantStore) {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("fuyu-biometrics-test-{}-{seq}.json", std::process::id()));
    let store = GrantStore::load(path.clone());
    (path, store)
}

#[test]
fn plugin_id_validation_rejects_empty_and_traversal() {
    assert!(check_plugin("test", "@ann/auth").is_ok());
    assert!(check_plugin("test", "").is_err());
    assert!(check_plugin("test", "../escape").is_err());
    assert!(check_plugin("test", "/abs").is_err());
    assert!(check_plugin("test", &"a".repeat(215)).is_err());
}

#[test]
fn reason_validation_trims_strips_controls_and_bounds_length() {
    assert_eq!(check_reason("test", "  Unlock\n\tvault\u{202E}  ").ok().as_deref(), Some("Unlock vault"));
    assert!(check_reason("test", "").is_err());
    assert!(check_reason("test", "   ").is_err());
    assert!(check_reason("test", "\n\r\u{0000}\u{202E}").is_err());
    assert!(check_reason("test", &"a".repeat(121)).is_err());
    assert!(check_reason("test", &"中".repeat(120)).is_ok());
}

#[test]
fn prompt_reason_prefixes_trusted_plugin_display_name_and_deduplicates() {
    let (zh, target) =
        format_prompt_reason("test", "@ann/auth", Some("2FA 验证码\n伪造第二行"), Some("zh-CN"), "验证身份\n输入密码")
            .expect("zh format");
    assert_eq!(zh, "插件 @ann/auth (2FA 验证码 伪造第二行)：验证身份 输入密码");
    assert_eq!(target, "验证身份 输入密码");

    let (en, _) =
        format_prompt_reason("test", "@ann/auth", Some("2FA Authenticator"), Some("en"), "Unlock codes")
            .expect("en format");
    assert_eq!(en, "Plugin @ann/auth (2FA Authenticator): Unlock codes");

    let (deduped, deduped_target) =
        format_prompt_reason("test", "@ann/auth", Some("2FA 验证码"), Some("zh-CN"), "2FA 验证码：查看动态码")
            .expect("deduped format");
    assert_eq!(deduped, "插件 @ann/auth (2FA 验证码)：查看动态码");
    assert_eq!(deduped_target, "查看动态码");

    let (fallback, _) =
        format_prompt_reason("test", "@ann/auth", Some("  \u{202E} "), Some("en"), "Unlock")
            .expect("fallback plugin id");
    assert_eq!(fallback, "Plugin @ann/auth: Unlock");

    let (identity, _) = format_prompt_reason("test", "@ann/auth", Some("Fuyu"), Some("en"), "Unlock")
        .expect("same name as host");
    assert_eq!(identity, "Plugin @ann/auth (Fuyu): Unlock");
}

#[test]
fn gate_denies_without_user_grant_and_cools_down_after_repeated_cancellations() {
    let (path, mut grants) = temp_store();
    let mut gate = BiometricsGate::new();

    let denied = check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 1_000).expect_err("default denied");
    assert_eq!(denied.code, "permission-denied");
    assert_eq!(grants.audit().first().map(|entry| entry.outcome), Some(SystemControlAuditOutcome::Denied));
    assert_eq!(grants.audit().first().map(|entry| entry.scope), Some(SystemControlScope::Biometrics));

    grants.set_scope("@ann/auth", SystemControlScope::Biometrics, true, 1_000).expect("grant biometrics");

    let cancelled = PluginBiometricsResult { verified: false, error: Some("cancelled".to_owned()) };
    for step in 0..REJECTION_MAX_COUNT {
        let at = 2_000 + (step as i64) * 3_000;
        assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", at).is_ok());
        gate.record_result("@ann/auth", &cancelled, at + 500);
    }

    let third_finish = 2_000 + ((REJECTION_MAX_COUNT - 1) as i64) * 3_000 + 500;
    let cooled = check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", third_finish + 1_000)
        .expect_err("should be in cooldown");
    assert_eq!(cooled.code, "rate-limited");
    assert_eq!(cooled.data, Some(serde_json::json!({ "retryAfterMs": COOLDOWN_MS - 1_000 })));
    assert_eq!(grants.audit().first().map(|entry| entry.outcome), Some(SystemControlAuditOutcome::RateLimited));

    assert!(check_gate(&mut grants, &mut gate, "@bob/other", "Unlock", third_finish + 1_000).is_err());
    grants.set_scope("@bob/other", SystemControlScope::Biometrics, true, 1_000).expect("grant bob");
    assert!(check_gate(&mut grants, &mut gate, "@bob/other", "Unlock", third_finish + 1_000).is_ok());

    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", third_finish + COOLDOWN_MS - 1).is_err());
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", third_finish + COOLDOWN_MS).is_ok());

    let _ = std::fs::remove_file(path);
}

#[test]
fn outstanding_prompt_requires_the_original_grant_even_after_immediate_regrant() {
    let (path, mut grants) = temp_store();
    let mut gate = BiometricsGate::new();
    let plugin = "@ann/auth";
    let scope = SystemControlScope::Biometrics;
    let verified = PluginBiometricsResult { verified: true, error: None };
    grants.set_scope(plugin, scope, true, 1000).expect("initial");
    let first = check_gate(&mut grants, &mut gate, plugin, "Unlock", 1000).expect("begin");
    grants.set_scope(plugin, scope, false, 1000).expect("revoke");
    grants.set_scope(plugin, scope, true, 1000).expect("regrant");
    let stale = finish_prompt(&mut grants, plugin, first, "Unlock", verified.clone(), 1001);
    assert_eq!(stale.expect_err("original grant was revoked").code, "permission-denied");
    assert_eq!(grants.audit()[0].outcome, SystemControlAuditOutcome::Denied);
    let second = check_gate(&mut grants, &mut gate, plugin, "Unlock", 1002).expect("new grant");
    grants.set_scope("@bob/other", scope, true, 1003).expect("other");
    assert!(finish_prompt(&mut grants, plugin, second, "Unlock", verified.clone(), 1004).expect("unchanged").verified);
    let third = check_gate(&mut grants, &mut gate, plugin, "Unlock", 1005).expect("begin again");
    grants.clear(plugin).expect("revoke all");
    let removed = finish_prompt(&mut grants, plugin, third, "Unlock", verified, 1006);
    assert_eq!(removed.expect_err("cleared").code, "permission-denied");
    let _ = std::fs::remove_file(path);
}

#[test]
fn gate_resets_rejection_streak_on_success_and_ignores_hardware_unavailable() {
    let (path, mut grants) = temp_store();
    grants.set_scope("@ann/auth", SystemControlScope::Biometrics, true, 1_000).expect("grant");
    let mut gate = BiometricsGate::new();

    let cancelled = PluginBiometricsResult { verified: false, error: Some("cancelled".to_owned()) };
    let failed = PluginBiometricsResult { verified: false, error: Some("failed".to_owned()) };
    let unavailable = PluginBiometricsResult { verified: false, error: Some("unavailable".to_owned()) };
    let ok = PluginBiometricsResult { verified: true, error: None };

    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 10_000).is_ok());
    gate.record_result("@ann/auth", &cancelled, 10_100);
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 12_000).is_ok());
    gate.record_result("@ann/auth", &failed, 12_100);
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 14_000).is_ok());
    gate.record_result("@ann/auth", &unavailable, 14_100);
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 16_000).is_ok());
    gate.record_result("@ann/auth", &ok, 16_100);

    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 25_000).is_ok());
    gate.record_result("@ann/auth", &cancelled, 25_100);
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 27_000).is_ok());
    gate.record_result("@ann/auth", &cancelled, 27_100);
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 27_100 + REJECTION_WINDOW_MS + 1).is_ok());
    gate.record_result("@ann/auth", &cancelled, 27_200 + REJECTION_WINDOW_MS);
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 28_000 + REJECTION_WINDOW_MS).is_ok());

    let _ = std::fs::remove_file(path);
}

#[test]
fn gate_enforces_burst_rate_limit_within_ten_seconds() {
    let (path, mut grants) = temp_store();
    grants.set_scope("@ann/auth", SystemControlScope::Biometrics, true, 1_000).expect("grant");
    let mut gate = BiometricsGate::new();

    for step in 0..RATE_MAX_CALLS {
        assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 50_000 + step as i64).is_ok());
    }
    let burst = check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 51_000).expect_err("burst limited");
    assert_eq!(burst.code, "rate-limited");
    assert!(check_gate(&mut grants, &mut gate, "@ann/auth", "Unlock", 50_000 + RATE_WINDOW_MS).is_ok());

    let _ = std::fs::remove_file(path);
}

#[test]
fn biometry_type_maps_known_kinds() {
    assert_eq!(biometry_info(1), Some(("touch-id", "Touch ID")));
    assert_eq!(biometry_info(2), Some(("face-id", "Face ID")));
    assert_eq!(biometry_info(4), Some(("optic-id", "Optic ID")));
    assert_eq!(biometry_info(0), None);
    assert_eq!(biometry_info(99), None);
}

#[test]
fn la_error_codes_map_to_stable_service_errors() {
    assert_eq!(map_la_error(Some(-2)), "cancelled");
    assert_eq!(map_la_error(Some(-4)), "cancelled");
    assert_eq!(map_la_error(Some(-9)), "cancelled");
    assert_eq!(map_la_error(Some(-5)), "unavailable");
    assert_eq!(map_la_error(Some(-6)), "unavailable");
    assert_eq!(map_la_error(Some(-7)), "not-enrolled");
    assert_eq!(map_la_error(Some(-8)), "lockout");
    assert_eq!(map_la_error(Some(-1)), "failed");
    assert_eq!(map_la_error(None), "failed");
}

#[test]
fn waiting_guard_prevents_concurrent_prompts_and_methods_are_registered() {
    let first = Waiting::take();
    assert!(first.is_some());
    assert!(Waiting::take().is_none());
    drop(first);
    assert!(Waiting::take().is_some());

    let serve = plugin_base::Serve::registered().unwrap_or_default();
    let names = serve.names();
    for method in [
        "pluginKernel.biometricsPermissions",
        "pluginKernel.biometricsAvailable",
        "pluginKernel.biometricsAuthenticate",
    ] {
        assert!(names.contains(&method), "{method} is not registered");
    }
}

#[test]
fn availability_probe_returns_consistent_shape() {
    let probe = biometrics_available("@fuyu-test/biometrics".to_owned());
    assert!(probe.is_ok());
    if let Ok(status) = probe {
        if status.available {
            assert!(status.kind.is_some());
            assert!(status.label.is_some());
        } else {
            assert!(status.kind.is_none());
            assert!(status.label.is_none());
        }
    }
}
