mod world;

use std::collections::BTreeMap;

use agent_history::LIST;
use fuyu_contracts_agents::agents::AgentsV1;
use fuyu_plugin::Failure;
use serde_json::json;
use world::{NOON, TODAY, World, page, retry_now, session, sync_now};

fn line(id: &str, title: &str, updated_at: u64) -> String {
    json!({
        "key": format!("claudeCode:{id}"),
        "provider": "claudeCode",
        "sessionId": id,
        "title": title,
        "cwd": "/work/app",
        "phase": "done",
        "model": null,
        "remoteHost": null,
        "firstSeen": 1,
        "updatedAt": updated_at
    })
    .to_string()
}

#[test]
fn initial_load_failure_shows_error_and_retry_recovers_and_clears_error() {
    let world = World::new();
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &format!("{}\n", line("a", "Recovered", NOON - 5_000)));
    world.fs.fail_list(Some(Failure::new("io", "disk busy")));

    let mut fake = world.fake().start();
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|t| t == "读不到会话历史。"));
    assert!(texts.iter().any(|t| t == "disk busy"));

    world.fs.fail_list(None);
    fake.click(&page(), "重试");
    assert!(!fake.texts(&page()).iter().any(|t| t == "读不到会话历史。"));
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);
    assert!(fake.row_texts(&page(), LIST, 0, 10).iter().any(|t| t == "Recovered"));
}

#[test]
fn unreadable_day_file_is_not_overwritten_and_merges_once_readable() {
    let world = World::new();
    let existing = format!("{}\n{}\n", line("a", "A", NOON - 60_000), line("b", "B", NOON - 50_000));
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &existing);
    world.fs.hold_read(&format!("{TODAY}.jsonl"));

    let mut fake = world.fake().start();
    fake.emit(AgentsV1::sessions(), &vec![session("c", NOON - 10_000)]);
    sync_now(&mut fake);

    assert_eq!(world.fs.own_text(&format!("history/{TODAY}.jsonl")).as_deref(), Some(existing.as_str()));
    assert!(world.timer.set_ids().contains(&"retry".to_owned()));

    world.fs.release_read(&format!("{TODAY}.jsonl"));
    retry_now(&mut fake);

    let merged = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("merged");
    assert!(merged.contains("\"sessionId\":\"a\""));
    assert!(merged.contains("\"sessionId\":\"b\""));
    assert!(merged.contains("\"sessionId\":\"c\""));
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 3);
}

#[test]
fn unwritable_day_retries_later_without_blocking_other_days_or_purge() {
    let world = World::new();
    world.fs.put_own("history/2026-10-20.jsonl", &format!("{}\n", line("old", "Old", NOON - 1_000_000)));
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &format!("{}\n", line("a", "Secret plan", NOON - 60_000)));
    world.fs.hold_rename(&format!("{TODAY}.jsonl"));

    let mut fake = world.fake().setting("retentionDays", 90).start();
    fake.emit(AgentsV1::sessions(), &vec![session("b", NOON - 10_000)]);
    sync_now(&mut fake);

    let on_disk = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("still old");
    assert!(!on_disk.contains("\"sessionId\":\"b\""));
    assert!(fake.texts(&page()).iter().any(|t| t.contains("暂时没存上")));
    assert_eq!(world.timer.set_for("retry"), Some(5_000));

    fake.change_settings(BTreeMap::from([
        ("recordTitle".to_owned(), json!(false)),
        ("retentionDays".to_owned(), json!(30)),
    ]));
    assert!(world.fs.own_text("history/2026-10-20.jsonl").is_none());

    world.fs.release_rename(&format!("{TODAY}.jsonl"));
    retry_now(&mut fake);

    let after = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("saved");
    assert!(after.contains("\"sessionId\":\"a\""));
    assert!(after.contains("\"sessionId\":\"b\""));
    assert!(!after.contains("Secret plan"));
    assert!(!fake.texts(&page()).iter().any(|t| t.contains("暂时没存上")));
}

#[test]
fn titles_in_unreadable_day_are_scrubbed_once_it_becomes_readable() {
    let world = World::new();
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &format!("{}\n", line("a", "Secret plan", NOON - 60_000)));
    world.fs.hold_read(&format!("{TODAY}.jsonl"));

    let mut fake = world.fake().start();
    fake.change_settings(BTreeMap::from([("recordTitle".to_owned(), json!(false))]));
    world.fs.release_read(&format!("{TODAY}.jsonl"));
    retry_now(&mut fake);

    let after = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("scrubbed");
    assert!(!after.contains("Secret plan"));
    assert!(after.contains("\"sessionId\":\"a\""));
}

#[test]
fn record_title_off_on_startup_scrubs_existing_titles() {
    let world = World::new();
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &format!("{}\n", line("a", "Leftover title", NOON - 60_000)));

    let _fake = world.fake().setting("recordTitle", false).start();
    let after = world.fs.own_text(&format!("history/{TODAY}.jsonl")).expect("scrubbed");
    assert!(!after.contains("Leftover title"));
}

#[test]
fn unrelated_files_and_corrupt_lines_are_handled_safely() {
    let world = World::new();
    world.fs.put_own("history/README.txt", "keep me");
    let mixed = format!(
        "corrupt line\n{{\"key\":\"only-key\"}}\n{}\n",
        r#"{"key":"codex:old","provider":"codex","sessionId":"old","title":"No model","cwd":null,"phase":"done","remoteHost":null,"firstSeen":1,"updatedAt":1797479999000}"#
    );
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &mixed);

    let mut fake = world.fake().start();
    assert_eq!(fake.rows(&page(), LIST, 0, 10).len(), 1);
    assert!(fake.row_texts(&page(), LIST, 0, 10).iter().any(|t| t == "No model"));

    fake.change_settings(BTreeMap::from([("retentionDays".to_owned(), json!(0))]));
    assert_eq!(world.fs.own_text("history/README.txt").as_deref(), Some("keep me"));
}

#[test]
fn large_history_caps_at_5000_and_paces_across_turns() {
    let world = World::new();
    let mut big = String::new();
    for i in 0..5_200_u64 {
        big.push_str(&line(&format!("s{i:04}"), &format!("Session title number {i:04} with extra padding text"), NOON - i));
        big.push('\n');
    }
    world.fs.put_own(&format!("history/{TODAY}.jsonl"), &big);

    let mut fake = world.fake().start();
    assert!(!world.timer.waits().is_empty());
    let tree = serde_json::to_string(&fake.render(&page())).expect("json");
    assert!(tree.contains("\"total\":5000"));
    assert_eq!(fake.rows(&page(), LIST, 0, 60).len(), 60);
}
