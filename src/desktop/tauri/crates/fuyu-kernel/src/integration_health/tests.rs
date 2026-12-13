use super::*;
use fuyu_base::user_error::UserError;

#[test]
fn tracker_tracks_failures_preserves_last_success_and_resets_on_recovery() {
    let mut tracker = HealthTracker::new();
    assert_eq!(tracker.snapshot().status, IntegrationHealthStatus::Ok);
    assert_eq!(tracker.snapshot().consecutive_failures, 0);

    tracker.record_success(1_000);
    assert_eq!(tracker.snapshot().last_success_at, Some(1_000));
    assert_eq!(tracker.snapshot().consecutive_failures, 0);

    tracker.record_failure(2_000, IntegrationHealthStatus::NetworkFailed, "calendar.unreachable");
    let first = tracker.snapshot();
    assert_eq!(first.status, IntegrationHealthStatus::NetworkFailed);
    assert_eq!(first.last_success_at, Some(1_000));
    assert_eq!(first.first_failure_at, Some(2_000));
    assert_eq!(first.consecutive_failures, 1);
    assert_eq!(first.error_code.as_deref(), Some("calendar.unreachable"));

    tracker.record_failure(3_500, IntegrationHealthStatus::RateLimited, "calendar.rateLimited");
    let second = tracker.snapshot();
    assert_eq!(second.status, IntegrationHealthStatus::RateLimited);
    assert_eq!(second.last_success_at, Some(1_000));
    assert_eq!(second.first_failure_at, Some(2_000));
    assert_eq!(second.consecutive_failures, 2);
    assert_eq!(second.error_code.as_deref(), Some("calendar.rateLimited"));

    tracker.record_success(5_000);
    let recovered = tracker.snapshot();
    assert_eq!(recovered.status, IntegrationHealthStatus::Ok);
    assert_eq!(recovered.last_success_at, Some(5_000));
    assert_eq!(recovered.first_failure_at, None);
    assert_eq!(recovered.consecutive_failures, 0);
    assert_eq!(recovered.error_code, None);
}

#[test]
fn error_codes_classify_into_unified_health_statuses() {
    assert_eq!(classify_error_code("calendar.login"), IntegrationHealthStatus::AuthFailed);
    assert_eq!(classify_error_code("mail.imapRefused"), IntegrationHealthStatus::AuthFailed);
    assert_eq!(classify_error_code("im.permissionDenied"), IntegrationHealthStatus::AuthFailed);
    assert_eq!(classify_error_code("calendar.rateLimited"), IntegrationHealthStatus::RateLimited);
    assert_eq!(classify_error_code("mail.rateLimited"), IntegrationHealthStatus::RateLimited);
    assert_eq!(classify_error_code("calendar.address"), IntegrationHealthStatus::ConfigError);
    assert_eq!(classify_error_code("mail.imapServer"), IntegrationHealthStatus::ConfigError);
    assert_eq!(classify_error_code("qq.notInstalled"), IntegrationHealthStatus::ConfigError);
    assert_eq!(classify_error_code("calendar.unreachable"), IntegrationHealthStatus::NetworkFailed);
    assert_eq!(classify_error_code("mail.timeout"), IntegrationHealthStatus::NetworkFailed);
    assert_eq!(classify_error_code("im.pollFailed"), IntegrationHealthStatus::NetworkFailed);
}

#[test]
fn redacts_url_credentials_query_tokens_auth_headers_emails_and_explicit_secrets() {
    let raw = "GET https://alice:s3cr3tPass@cal.example.com/dav?token=abc123&view=month&api_key=k999 Authorization: Bearer eyJhbGciOiJIUzI1NiJ9 Basic dXNlcjpwYXNz for user.name@company.example";
    let clean = redact_sensitive_text(raw, &["s3cr3tPass", "my-custom-code"]);
    assert!(!clean.contains("alice"), "{clean}");
    assert!(!clean.contains("s3cr3tPass"), "{clean}");
    assert!(!clean.contains("abc123"), "{clean}");
    assert!(!clean.contains("k999"), "{clean}");
    assert!(!clean.contains("eyJhbGciOiJIUzI1NiJ9"), "{clean}");
    assert!(!clean.contains("dXNlcjpwYXNz"), "{clean}");
    assert!(!clean.contains("user.name@company.example"), "{clean}");
    assert!(clean.contains("https://[redacted]@cal.example.com/dav"), "{clean}");
    assert!(clean.contains("view=month"), "{clean}");
    assert!(clean.contains("token=[redacted]"), "{clean}");
    assert!(clean.contains("api_key=[redacted]"), "{clean}");
    assert!(clean.contains("Bearer [redacted]"), "{clean}");
    assert!(clean.contains("Basic [redacted]"), "{clean}");
    assert_eq!(redact_sensitive_text(&clean, &["s3cr3tPass"]), clean);
}

#[test]
fn sanitize_user_error_redacts_detail_and_args() {
    let error = UserError::new("mail.sync", "Sync failed")
        .arg("hint", "https://bob:pw123@imap.example.com/?access_token=tok99")
        .detail("LOGIN failed for bob@example.com with pass=super-secret-code");
    let clean = sanitize_user_error(error, &["super-secret-code", "bob@example.com"]);
    let json = serde_json::to_string(&clean).unwrap();
    assert!(!json.contains("super-secret-code"), "{json}");
    assert!(!json.contains("bob@example.com"), "{json}");
    assert!(!json.contains("pw123"), "{json}");
    assert!(!json.contains("tok99"), "{json}");
}
