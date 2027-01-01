use agent_history::agents::provider_label;
use agent_history::day;
use agent_history::model::{
    DEFAULT_RETENTION, Record, RetentionCheck, Settings, folder_name, group_by_day, matches_query, merge_record, normalize_settings,
    parse_line, strict_retention,
};
use agent_history::AgentHistory;
use fuyu_plugin::Plugin;
use fuyu_plugin::fake::assert_texts;
use serde_json::json;

fn rec(day: &str, key: &str, provider: &str, session_id: &str, title: Option<&str>, updated_at: u64) -> Record {
    Record {
        day: day.to_owned(),
        key: key.to_owned(),
        provider: provider.to_owned(),
        provider_name: String::new(),
        session_id: session_id.to_owned(),
        title: title.map(str::to_owned),
        cwd: Some("/work/Alpha".to_owned()),
        phase: "done".to_owned(),
        model: Some("GPT-6".to_owned()),
        remote_host: Some("build-box".to_owned()),
        remote: true,
        link: String::new(),
        first_seen: 100,
        updated_at,
    }
}

#[test]
fn texts_match_in_both_languages() {
    assert_texts(AgentHistory::TEXT);
}

#[test]
fn settings_normalize_retention_and_deduplicates_excluded() {
    let base = Settings::default();
    assert_eq!(base.retention_days, DEFAULT_RETENTION);
    assert_eq!(normalize_settings(&json!({ "retentionDays": 30 }), &base).retention_days, 30);
    assert_eq!(normalize_settings(&json!({ "retentionDays": 5 }), &base).retention_days, 7);
    assert_eq!(normalize_settings(&json!({ "retentionDays": 0 }), &base).retention_days, 0);
    assert_eq!(
        normalize_settings(&json!({ "excludedProviders": ["codex", "codex", 3] }), &base).excluded_providers,
        vec!["codex"]
    );
    assert!(normalize_settings(&json!({ "recordTitle": "no" }), &base).record_title);
    assert_eq!(strict_retention(&json!({ "retentionDays": 365 })), RetentionCheck::Invalid);
    assert_eq!(strict_retention(&json!({ "retentionDays": 90 })), RetentionCheck::Valid(90));
    assert_eq!(strict_retention(&json!({})), RetentionCheck::Missing);
}

#[test]
fn day_helpers_handle_calendar_days_leap_years_clock_and_filenames() {
    let noon_utc = 1_797_480_000_000_u64;
    assert_eq!(day::day_key(noon_utc, 480), "2026-12-17");
    assert_eq!(day::clock_hm(noon_utc, 480), "12:00");
    assert_eq!(day::cutoff_day(noon_utc, 480, 3), "2026-12-15");
    assert_eq!(day::cutoff_day(noon_utc, 480, 7), "2026-12-11");
    assert_eq!(day::days_before(noon_utc, 480, 1), "2026-12-16");
    assert_eq!(day::add_days("2024-03-01", -1), "2024-02-29");
    assert_eq!(day::add_days("2026-01-01", -1), "2025-12-31");
    assert_eq!(day::add_days("2026-03-09", -1), "2026-03-08");
    assert_eq!(day::add_days("2026-11-01", -1), "2026-10-31");
    assert_eq!(day::parse_day_file("2026-12-17.jsonl"), Some("2026-12-17"));
    assert_eq!(day::parse_day_file("2026-02-29.jsonl"), None);
    assert_eq!(day::parse_day_file("notes.txt"), None);
    assert_eq!(day::parse_day_file("2026-12-17.jsonl.tmp"), None);
    let next_mid = day::next_midnight_utc_ms(noon_utc, 480);
    assert_eq!(day::day_key(next_mid as u64, 480), "2026-12-18");
    assert_eq!(day::clock_hm(next_mid as u64, 480), "00:00");
}

#[test]
fn group_by_day_and_matches_query_follow_rules() {
    let a = rec("2026-12-15", "codex:a", "codex", "a", Some("Alpha task"), 10);
    let b = rec("2026-12-17", "codex:b", "codex", "b", Some("Beta task"), 20);
    let c = rec("2026-12-17", "codex:c", "codex", "c", Some("Gamma task"), 30);
    let groups = group_by_day([&a, &b, &c]);
    let days: Vec<&str> = groups.iter().map(|group| group.day.as_str()).collect();
    assert_eq!(days, ["2026-12-17", "2026-12-15"]);
    let titles: Vec<Option<&str>> = groups[0].records.iter().map(|r| r.title.as_deref()).collect();
    assert_eq!(titles, [Some("Gamma task"), Some("Beta task")]);

    assert!(matches_query(&a, "alpha"));
    assert!(matches_query(&a, "gpt-6"));
    assert!(matches_query(&a, "build-box"));
    assert!(matches_query(&a, "a"));
    assert!(!matches_query(&a, "codex"));
    assert!(!matches_query(&a, "zzz"));
}

#[test]
fn parse_line_skips_bad_lines_and_handles_missing_model_and_wrong_types() {
    assert!(parse_line("", "2026-12-17").is_none());
    assert!(parse_line("not json", "2026-12-17").is_none());
    assert!(parse_line(r#"{"key":"a","provider":"codex"}"#, "2026-12-17").is_none());

    let old_line = r#"{"key":"codex:1","provider":"codex","sessionId":"1","title":"Old","cwd":null,"phase":"done","remoteHost":null,"firstSeen":1,"updatedAt":2}"#;
    let parsed = parse_line(old_line, "2026-12-17").expect("valid");
    assert_eq!(parsed.model, None);
    assert_eq!(parsed.title.as_deref(), Some("Old"));
    assert!(!parsed.remote);

    let weird = r#"{"key":"codex:2","provider":"codex","sessionId":"2","title":123,"cwd":false,"phase":9,"model":"","remoteHost":42,"firstSeen":"bad","updatedAt":"bad"}"#;
    let parsed = parse_line(weird, "2026-12-17").expect("valid");
    assert_eq!(parsed.title, None);
    assert_eq!(parsed.cwd, None);
    assert_eq!(parsed.phase, "");
    assert_eq!(parsed.model, None);
    assert_eq!(parsed.remote_host, None);
    assert_eq!(parsed.first_seen, 0);
    assert_eq!(parsed.updated_at, 0);
}

#[test]
fn merge_record_keeps_first_seen_and_non_empty_metadata() {
    let old = rec("2026-12-17", "codex:1", "codex", "1", Some("Original"), 1000);
    let update = Record {
        day: "2026-12-17".to_owned(),
        key: "codex:1".to_owned(),
        provider: "codex".to_owned(),
        provider_name: String::new(),
        session_id: "1".to_owned(),
        title: None,
        cwd: None,
        phase: "working".to_owned(),
        model: None,
        remote_host: None,
        remote: false,
        link: String::new(),
        first_seen: 9999,
        updated_at: 2000,
    };
    let merged = merge_record(Some(&old), update);
    assert_eq!(merged.title.as_deref(), Some("Original"));
    assert_eq!(merged.cwd.as_deref(), Some("/work/Alpha"));
    assert_eq!(merged.model.as_deref(), Some("GPT-6"));
    assert_eq!(merged.remote_host.as_deref(), Some("build-box"));
    assert!(merged.remote);
    assert_eq!(merged.first_seen, 100);
    assert_eq!(merged.updated_at, 2000);
    assert_eq!(merged.phase, "working");
}

#[test]
fn folder_name_and_provider_label_handle_edge_cases() {
    assert_eq!(folder_name("/work/web-app/"), "web-app");
    assert_eq!(folder_name(r"C:\Users\dev\my-repo\"), "my-repo");
    assert_eq!(folder_name("solo"), "solo");
    assert_eq!(provider_label("claudeCode"), "Claude Code");
    assert_eq!(provider_label("codex"), "Codex");
    assert_eq!(provider_label("custom-agent"), "custom-agent");
}
