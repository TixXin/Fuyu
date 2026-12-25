mod world;

use std::collections::BTreeMap;

use agent_history::LIST;
use serde_json::json;
use world::{NOON, TODAY, World, page, session, sync_now};

const SAMPLE: &str = include_str!("samples/old-history.jsonl");
const OLD_BASE: &str = "C:/Users/demo/.fuyu/plugins-v3/data/@fuyu/agent-history";

#[test]
fn imports_old_config_and_history_read_only_and_requests_afresh() {
    let world = World::new();
    world.legacy.set_home("C:/Users/demo/.fuyu");
    world.fs.put_abs(
        &format!("{OLD_BASE}/config.json"),
        r#"{"retentionDays":30,"excludedProviders":["doubao"],"includeRemote":false,"recordTitle":true,"followHidden":true}"#,
    );
    world.fs.put_abs(&format!("{OLD_BASE}/history/{TODAY}.jsonl"), SAMPLE);

    let mut fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert!(fake.wants_afresh());
    assert_eq!(world.legacy.carried().get("retentionDays"), Some(&json!(30)));
    assert_eq!(world.legacy.carried().get("includeRemote"), Some(&json!(false)));

    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows.len(), 3);
    let texts = fake.row_texts(&page(), LIST, 0, 10);
    assert!(texts.iter().any(|t| t == "Opus 5"));
    assert!(texts.iter().any(|t| t == "远程 · build-box"));
    assert!(texts.iter().any(|t| t == "Legacy entry without model"));

    let saved = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("migrated");
    assert!(saved.contains("demo-1") && saved.contains("demo-2") && saved.contains("old-no-model"));
}

#[test]
fn recovers_damaged_old_config_from_backup() {
    let world = World::new();
    world.legacy.set_home("C:/Users/demo/.fuyu");
    world.fs.put_abs(&format!("{OLD_BASE}/config.json"), "{ broken");
    world.fs.put_abs(
        &format!("{OLD_BASE}/config.json.bak"),
        r#"{"retentionDays":90,"recordTitle":false}"#,
    );
    world.fs.put_abs(&format!("{OLD_BASE}/history/{TODAY}.jsonl"), SAMPLE);

    let fake = world.fake().start();
    assert!(!fake.plugin().settings_lost);
    assert_eq!(world.legacy.carried().get("retentionDays"), Some(&json!(90)));
    assert_eq!(world.legacy.carried().get("recordTitle"), Some(&json!(false)));
    let saved = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("scrubbed");
    assert!(!saved.contains("Refactor the export pipeline"));
}

#[test]
fn damaged_old_config_without_backup_pauses_until_retention_is_chosen() {
    let world = World::new();
    world.legacy.set_home("C:/Users/demo/.fuyu");
    world.fs.put_abs(&format!("{OLD_BASE}/config.json"), r#"{"retentionDays":365}"#);
    world.fs.put_abs(&format!("{OLD_BASE}/history/2026-11-27.jsonl"), SAMPLE);
    world.fs.put_abs(&format!("{OLD_BASE}/history/2026-10-01.jsonl"), SAMPLE);
    world.agents.set_sessions(vec![session("new", NOON)]);

    let mut fake = world.fake().start();
    assert!(fake.plugin().settings_lost);
    sync_now(&mut fake);
    assert!(world.fs.own_text("history/2026-11-27.jsonl").is_some());
    assert!(world.fs.own_text("history/2026-10-01.jsonl").is_some());
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).is_none());
    assert!(fake.texts(&page()).iter().any(|t| t.contains("设置读不出来")));

    fake.change_settings(BTreeMap::from([("includeRemote".to_owned(), json!(false))]));
    assert!(fake.plugin().settings_lost);
    assert!(world.fs.own_text("history/2026-10-01.jsonl").is_some());

    fake.change_settings(BTreeMap::from([("retentionDays".to_owned(), json!(30))]));
    assert!(!fake.plugin().settings_lost);
    assert!(world.fs.own_text("history/2026-11-27.jsonl").is_some());
    assert!(world.fs.own_text("history/2026-10-01.jsonl").is_none());
    sync_now(&mut fake);
    assert!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).is_some());
}

#[test]
fn temporarily_unreadable_old_config_retries_next_start() {
    let world = World::new();
    world.legacy.set_home("C:/Users/demo/.fuyu");
    world.fs.put_abs(&format!("{OLD_BASE}/config.json"), r#"{"retentionDays":30}"#);
    world.fs.put_abs(&format!("{OLD_BASE}/history/{TODAY}.jsonl"), SAMPLE);
    world.fs.hold_read("config.json");

    let mut fake = world.fake().start();
    assert!(!fake.plugin().imported);
    let saved_state = fake.stop();
    drop(fake);

    world.fs.release_read("config.json");
    let fake = world.fake().state(saved_state).start();
    assert!(fake.plugin().imported);
    assert_eq!(world.legacy.carried().get("retentionDays"), Some(&json!(30)));
}

#[test]
fn existing_v4_records_are_not_overwritten_by_old_import() {
    let world = World::new();
    world.legacy.set_home("C:/Users/demo/.fuyu");
    world.fs.put_abs(&format!("{OLD_BASE}/history/{TODAY}.jsonl"), SAMPLE);
    world.fs.put_own(
        &format!("history/{TODAY}.jsonl"),
        &format!(
            "{}\n",
            json!({
                "key": "claudeCode:demo-1",
                "provider": "claudeCode",
                "sessionId": "demo-1",
                "title": "Newer v4 title",
                "cwd": "/work/v4",
                "phase": "working",
                "model": "Opus 6",
                "remoteHost": null,
                "firstSeen": 1797480000000_u64,
                "updatedAt": 1797485000000_u64
            })
        ),
    );

    let mut fake = world.fake().start();
    let texts = fake.row_texts(&page(), LIST, 0, 10);
    assert!(texts.iter().any(|t| t == "Newer v4 title"));
    assert!(!texts.iter().any(|t| t == "修复登录页验证码输入框"));
    assert!(texts.iter().any(|t| t == "Refactor the export pipeline"));
}
