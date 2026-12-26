use std::collections::{BTreeMap, BTreeSet};

use backup::model::{
    BackupKind, BackupRecord, Period, archive_file_name, civil_from_ms, display_time, file_stamp,
    format_bytes, iso_utc, next_run_utc_ms, parse_hhmm, profile_file_name, prune_scheduled,
    settings_file_name, unique_name,
};
use backup::profile::{
    LocalBuiltinState, LocalEnv, LocalPluginState, MAX_BYTES as PROFILE_MAX_BYTES, ProfileProblem,
    build_profile_from_sources, caret, is_builtin_id, is_plugin_id, is_version_range, parse_profile,
    plan_profile, render_profile,
};
use backup::scrub::{
    SECRET_WORDS, has_percent_encoding, is_local_only_builtin_key, key_words, listed_keys,
    plan_plugin_config, reads_like_host, scrub_secrets, take_local, weakened_in,
};
use backup::settings_backup::{
    BACKUP_KEYS, BackupProblem, BuiltinSwitchSnapshot, MAX_EXPORT_BYTES, build_backup, parse_backup,
    renamed_key, render_backup, switches_from_backup,
};
use backup::snapshots::{
    is_backup_id, is_broken_plugins_file, parse_manifest, parse_pending_restore, safe_relative,
    sha256_hex,
};
use serde_json::{Map, Value, json};

const LEGACY_BACKUP_SAMPLE: &str = include_str!("samples/legacy-settings-backup.json");
const PROFILE_SAMPLE: &str = include_str!("samples/sample-profile.fuyu-profile");
const MANIFEST_SAMPLE: &str = include_str!("samples/pre-update-manifest.json");

#[test]
fn date_time_and_file_names_are_accurate() {
    let utc_ms = 1_800_000_000_000u64;
    let parts = civil_from_ms(utc_ms);
    assert_eq!((parts.year, parts.month, parts.day, parts.hour, parts.minute), (2027, 1, 15, 8, 0));
    assert_eq!(iso_utc(utc_ms), "2027-01-15T08:00:00.000Z");
    assert_eq!(file_stamp(utc_ms), "2027-01-15-0800");
    assert_eq!(display_time(utc_ms), "2027-01-15 08:00");
    assert_eq!(settings_file_name(utc_ms), "fuyu-settings-2027-01-15-0800.json");
    assert_eq!(profile_file_name(utc_ms), "fuyu-profile-2027-01-15-0800.fuyu-profile");
    assert_eq!(archive_file_name(utc_ms), "fuyu-backup-2027-01-15-0800.zip");
    assert_eq!(parse_hhmm("09:45"), (9, 45));
    assert_eq!(parse_hhmm("bad"), (3, 0));
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(2 * 1024 * 1024), "2.0 MB");
}

#[test]
fn unique_names_and_schedule_pruning_respect_pinned_backups() {
    let mut existing = BTreeSet::new();
    assert_eq!(unique_name("fuyu-settings.json", &existing), "fuyu-settings.json");
    existing.insert("fuyu-settings.json".into());
    assert_eq!(unique_name("fuyu-settings.json", &existing), "fuyu-settings (2).json");
    existing.insert("fuyu-settings (2).json".into());
    assert_eq!(unique_name("fuyu-settings.json", &existing), "fuyu-settings (3).json");

    let mk = |id: &str, kind: BackupKind, pinned: bool| BackupRecord {
        id: id.into(),
        kind,
        name: format!("{id}.json"),
        path: format!("/backups/{id}.json"),
        pinned,
        ..BackupRecord::default()
    };
    let mut records = vec![
        mk("s1", BackupKind::Scheduled, false),
        mk("s2", BackupKind::Scheduled, true),
        mk("s3", BackupKind::Scheduled, false),
        mk("m1", BackupKind::Settings, false),
        mk("s4", BackupKind::Scheduled, false),
        mk("s5", BackupKind::Scheduled, true),
    ];
    let removed = prune_scheduled(&mut records, 2);
    let removed_ids: Vec<&str> = removed.iter().map(|r| r.id.as_str()).collect();
    let kept_ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(removed_ids, ["s4"]);
    assert_eq!(kept_ids, ["s1", "s2", "s3", "m1", "s5"]);
}

#[test]
fn next_scheduled_run_handles_timezones_and_periods() {
    let now_utc = 1_800_000_000_000u64;
    let next_east = next_run_utc_ms(now_utc, 480, Period::Daily, "17:00", None);
    assert_eq!(next_east, now_utc + 3_600_000);
    let next_west = next_run_utc_ms(now_utc, -300, Period::Daily, "04:00", None);
    assert_eq!(next_west, now_utc + 3_600_000);
    let weekly = next_run_utc_ms(now_utc, 480, Period::Weekly, "16:00", Some(now_utc));
    assert_eq!(weekly, now_utc + 7 * 86_400_000);
}

#[test]
fn settings_backup_handles_43_keys_switches_legacy_names_and_errors() {
    assert_eq!(BACKUP_KEYS.len(), 43);
    assert_eq!(renamed_key("focusd-island-locale").as_deref(), Some("fuyu-locale"));
    assert_eq!(renamed_key("fuyu-locale"), None);

    let parsed = parse_backup(&format!("\u{feff}{LEGACY_BACKUP_SAMPLE}")).expect("legacy sample");
    assert!(parsed.legacy_format);
    assert_eq!(parsed.keys.get("fuyu-locale").map(String::as_str), Some("en"));
    assert!(parsed.keys.contains_key("fuyu-settings"));
    assert!(!parsed.keys.contains_key("fuyu-unknown-key"));
    assert!(parsed.switches.plugins.contains(&("todos".into(), true)));
    assert!(parsed.switches.plugins.contains(&("screenshot".into(), false)));
    assert!(parsed.switches.plugins.contains(&("voice-input".into(), true)));
    assert!(parsed.switches.configs.contains(&("messages".into(), "mail".into(), false)));
    assert!(parsed.switches.configs.contains(&("messages".into(), "qq".into(), false)));

    assert_eq!(parse_backup("not json"), Err(BackupProblem::NotJson));
    assert_eq!(parse_backup(r#"{"app":"other","version":1,"keys":{"fuyu-locale":"en"}}"#), Err(BackupProblem::NotBackup));
    assert_eq!(parse_backup(r#"{"app":"fuyu","version":2,"keys":{"fuyu-locale":"en"}}"#), Err(BackupProblem::NewerVersion));
    assert_eq!(parse_backup(r#"{"app":"fuyu","version":1,"keys":{"other":"x"}}"#), Err(BackupProblem::Empty));

    let mut source = BTreeMap::new();
    source.insert("fuyu-locale".into(), "zh-CN".into());
    source.insert("fuyu-not-backed-up".into(), "x".into());
    let mut snap = BuiltinSwitchSnapshot::default();
    snap.enabled.insert("todos".into(), false);
    snap.enabled.insert("voice-input".into(), true);
    let built = build_backup(&source, 1_800_000_000_000, Some(&snap));
    assert_eq!(built.app, "fuyu");
    assert_eq!(built.version, 1);
    assert!(!built.keys.contains_key("fuyu-not-backed-up"));
    let restored_switches = switches_from_backup(&built.keys);
    assert!(restored_switches.plugins.contains(&("todos".into(), false)));
    assert!(restored_switches.plugins.contains(&("voice-input".into(), true)));

    let mut huge = BTreeMap::new();
    huge.insert("fuyu-settings".into(), "x".repeat(MAX_EXPORT_BYTES + 100));
    let huge_backup = build_backup(&huge, 1_800_000_000_000, None);
    assert!(render_backup(&huge_backup).is_err());
}

#[test]
fn secrets_local_paths_hosts_and_security_downgrades_follow_all_rules() {
    assert_eq!(SECRET_WORDS.len(), 13);
    assert_eq!(key_words("apiURL"), ["api", "url"]);
    assert_eq!(key_words("CLIPath"), ["cli", "path"]);
    assert_eq!(key_words("log_file-name"), ["log", "file", "name"]);

    let mut obj = json!({
        "city": "Hangzhou",
        "apiKey": "k",
        "Cookie": "c",
        "authorization": "a",
        "bearerToken": "b",
        "webhook_url": "w",
        "privateKey": "p",
        "accessKeyId": "ak",
        "nested": { "passwd": "x", "units": "c" },
        "list": [{ "secret": "s", "name": "ok" }]
    });
    scrub_secrets(&mut obj);
    assert_eq!(obj, json!({ "city": "Hangzhou", "nested": { "units": "c" }, "list": [{ "name": "ok" }] }));

    let mut local_cfg = json!({
        "cliPath": "/opt/bin/cc",
        "workDir": "notes",
        "launchCommand": "open -a Notes",
        "vault": "~/Notes",
        "opens": "C:\\Tools\\cc.exe",
        "unc": "\\\\nas\\share\\a.txt",
        "showPath": true,
        "commandCount": 5,
        "city": "Paris",
        "editor": { "path": "/bin/vi", "theme": "dark" }
    });
    let taken = take_local(&mut local_cfg);
    assert_eq!(local_cfg, json!({ "showPath": true, "commandCount": 5, "city": "Paris", "editor": { "theme": "dark" } }));
    for k in ["cliPath", "workDir", "launchCommand", "vault", "opens", "unc", "editor.path"] {
        assert!(taken.contains(&k.to_owned()), "expected {k} in {taken:?}");
    }
    assert_eq!(listed_keys(Some(&json!(["b", "", "a"])), vec!["b".into(), "c".into()]), ["a", "b", "c"]);

    assert!(is_local_only_builtin_key("cc-connect", "path"));
    assert!(is_local_only_builtin_key("cc-connect", "run"));
    assert!(is_local_only_builtin_key("claude-usage", "proxy"));
    assert!(is_local_only_builtin_key("local-api", "allowWrite"));
    assert!(is_local_only_builtin_key("ssh-tunnel", "customPort"));
    assert!(is_local_only_builtin_key("agents", "hookCommand"));
    assert!(!is_local_only_builtin_key("agents", "density"));

    assert!(has_percent_encoding("a%2Fb"));
    assert!(!has_percent_encoding("100% done"));
    assert!(!has_percent_encoding("%ZZ"));
    assert!(reads_like_host("https://api.example.com/v1"));
    assert!(reads_like_host("nas.example.com:8080"));
    assert!(reads_like_host("192.168.1.10"));
    assert!(!reads_like_host("notes.txt"));
    assert!(!reads_like_host("Hangzhou"));

    let before: Map<String, Value> = serde_json::from_value(json!({
        "rejectUnauthorized": true,
        "verifySsl": true,
        "scheme": "https",
        "verifyEmail": true
    }))
    .unwrap();
    let after: Map<String, Value> = serde_json::from_value(json!({
        "rejectUnauthorized": false,
        "verifySsl": false,
        "scheme": "http",
        "verifyEmail": false
    }))
    .unwrap();
    let weak = weakened_in(&after, &before);
    let weak_keys: Vec<&str> = weak.iter().map(|(_, m)| m.key.as_str()).collect();
    assert!(weak_keys.contains(&"rejectUnauthorized"));
    assert!(weak_keys.contains(&"verifySsl"));
    assert!(weak_keys.contains(&"scheme"));
    assert!(!weak_keys.contains(&"verifyEmail"));

    let cur_cfg: Map<String, Value> = serde_json::from_value(json!({
        "server": "https://a.example.com",
        "tls": true,
        "city": "Hangzhou"
    }))
    .unwrap();
    let want_cfg: Map<String, Value> = serde_json::from_value(json!({
        "server": "https://b.example.com",
        "tls": false,
        "city": "Shanghai"
    }))
    .unwrap();
    let held_plan = plan_plugin_config(&want_cfg, &cur_cfg, true, false);
    assert!(held_plan.held.contains(&"server".to_owned()));
    assert!(held_plan.held.contains(&"tls".to_owned()));
    assert_eq!(held_plan.values.get("city"), Some(&json!("Shanghai")));
    assert!(!held_plan.values.contains_key("server"));
    assert!(!held_plan.values.contains_key("tls"));

    let moved_plan = plan_plugin_config(&want_cfg, &cur_cfg, true, true);
    assert!(moved_plan.held.is_empty());
    assert_eq!(moved_plan.values.get("server"), Some(&json!("https://b.example.com")));
    assert_eq!(moved_plan.values.get("tls"), Some(&json!(false)));

    let cur_list: Map<String, Value> = serde_json::from_value(json!({
        "accounts": [{ "id": "work", "url": "https://a.example", "token": "secret-tok" }]
    }))
    .unwrap();
    let unmatched_list: Map<String, Value> = serde_json::from_value(json!({
        "accounts": [{ "id": "other", "url": "https://z.example" }]
    }))
    .unwrap();
    let list_plan = plan_plugin_config(&unmatched_list, &cur_list, true, false);
    assert!(list_plan.kept.contains(&"accounts".to_owned()));
}

#[test]
fn profile_export_parse_and_cross_platform_planning() {
    assert!(is_plugin_id("@fuyu/weather"));
    assert!(!is_plugin_id("@Bad/Name"));
    assert!(!is_plugin_id("weather"));
    assert!(is_builtin_id("cc-connect"));
    assert!(!is_builtin_id("Bad Id"));
    assert!(is_version_range("^1.2.3"));
    assert!(is_version_range("~0.4.1-beta.1"));
    assert!(!is_version_range("latest"));
    assert_eq!(caret("1.4.2").as_deref(), Some("^1.4.2"));

    let parsed = parse_profile(&format!("\u{feff}{PROFILE_SAMPLE}")).expect("sample profile");
    let rendered = render_profile(&parsed).expect("render");
    assert!(rendered.ends_with("}\n"));
    assert_eq!(render_profile(&parse_profile(&rendered).expect("reparse")).expect("rerender"), rendered);
    assert_eq!(parsed["plugins"][0]["id"], "@alice/handcrafted");
    assert_eq!(parsed["plugins"][1]["id"], "@fuyu/weather");
    assert!(parsed["plugins"][1]["config"].get("apiKey").is_none());
    assert!(parsed["plugins"][1]["config"].get("cliPath").is_none());
    assert_eq!(parsed["builtins"]["cc-connect"]["config"], json!({ "theme": "compact" }));
    assert!(parsed["settings"].get("fuyu-save-directory").is_none());
    assert!(parsed["settings"]["fuyu-settings"].get("islandMonitor").is_none());
    let machine: Vec<&str> = parsed["machineSpecific"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(machine.contains(&"fuyu-save-directory"));
    assert!(machine.contains(&"fuyu-settings.islandMonitor"));
    assert!(machine.contains(&"builtins.cc-connect.path"));
    assert!(machine.contains(&"plugins.@fuyu/weather.cliPath"));

    assert_eq!(parse_profile("not json"), Err(ProfileProblem::NotJson));
    assert_eq!(parse_profile(r#"{"app":"fuyu"}"#), Err(ProfileProblem::NotProfile));
    assert_eq!(parse_profile(r#"{"format":"fuyu-profile","version":2}"#), Err(ProfileProblem::NewerVersion(2)));
    let huge = format!(r#"{{"format":"fuyu-profile","version":1,"pad":"{}"}}"#, "x".repeat(PROFILE_MAX_BYTES));
    assert_eq!(parse_profile(&huge), Err(ProfileProblem::TooLarge));

    let mut local_settings = BTreeMap::new();
    local_settings.insert("fuyu-locale".into(), "en".into());
    let local = LocalEnv {
        platform: "macos".into(),
        settings: local_settings,
        installed: vec![LocalPluginState {
            id: "@fuyu/weather".into(),
            title: "Weather".into(),
            enabled: false,
            latest_version: Some("2.0.0".into()),
            has_secrets: true,
            config: serde_json::from_value(json!({ "server": "https://old.example.com" })).unwrap(),
        }],
        builtins: vec![LocalBuiltinState {
            id: "calendar".into(),
            enabled: true,
            config: BTreeMap::new(),
        }],
        market_versions: Default::default(),
        plugin_secrets: Default::default(),
        plugin_configs: Default::default(),
    };
    let plan = plan_profile(&parsed, &local, &BTreeSet::new());
    assert!(!plan.is_empty());
    assert_eq!(plan.manual.len(), 1);
    assert_eq!(plan.manual[0].id, "@alice/handcrafted");
    assert_eq!(plan.newer_major, ["@fuyu/weather"]);
    assert_eq!(plan.switches.len(), 1);
    assert_eq!(plan.builtins.len(), 1);
    assert!(plan.skipped.shortcuts >= 2);
    assert!(plan.shortcuts.is_empty());
    assert!(plan.skipped.signature);
    assert!(plan.addresses.iter().any(|a| a.id == "@fuyu/weather" && a.held));
    assert!(plan.set_again.iter().any(|s| s.id == "@fuyu/weather" && s.keys.contains(&"cliPath".to_owned())));

    let mut raw_settings = BTreeMap::new();
    raw_settings.insert("fuyu-locale".into(), "zh-CN".into());
    raw_settings.insert("fuyu-save-directory".into(), "D:\\Local".into());
    let mut shortcuts = BTreeMap::new();
    let mut cmds = BTreeMap::new();
    cmds.insert("open".into(), Some("Ctrl+Alt+B".into()));
    shortcuts.insert("@fuyu/todos".into(), cmds);
    let built = build_profile_from_sources(
        &raw_settings,
        &[("@fuyu/todos".into(), true)],
        &shortcuts,
        "0.1.0",
        "windows",
        1_800_000_000_000,
    );
    assert_eq!(built["plugins"][0]["id"], "@fuyu/todos");
    assert_eq!(built["shortcuts"]["plugins"]["@fuyu/todos"]["open"], "Ctrl+Alt+B");
    assert!(built["settings"].get("fuyu-save-directory").is_none());
}

#[test]
fn snapshot_manifest_validation_rejects_bad_ids_and_paths() {
    assert!(is_backup_id("pre-update-0.4.1-20261224-1200"));
    assert!(!is_backup_id("../pre-update-1"));
    assert!(!is_backup_id("other-123"));
    assert!(safe_relative("todos.json"));
    assert!(safe_relative("plugins-v3/plugins.yml"));
    assert!(safe_relative("fonts/custom.ttf"));
    assert!(!safe_relative("../secret.txt"));
    assert!(!safe_relative("/etc/passwd"));
    assert!(!safe_relative("unknown.json"));
    assert!(is_broken_plugins_file("plugins.broken-1700000000.json"));
    assert!(!is_broken_plugins_file("plugins.json"));

    let manifest = parse_manifest(MANIFEST_SAMPLE).expect("manifest sample");
    assert_eq!(manifest.from_version, "0.4.1");
    assert_eq!(manifest.to_version, "0.4.2");
    assert_eq!(manifest.files.len(), 1);
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256_hex(b"{}"), manifest.local_storage.sha256);

    let pending = parse_pending_restore(r#"{"id":"pre-update-0.4.1-20261224","extra":1}"#).expect("pending");
    assert_eq!(pending.id, "pre-update-0.4.1-20261224");
    assert!(parse_pending_restore(r#"{"id":"../bad"}"#).is_none());
}
