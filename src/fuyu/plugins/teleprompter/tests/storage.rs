mod world;

use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_system_base::timer::TimerV1;
use fuyu_system_legacy::FakeLegacy;
use serde_json::json;
use teleprompter::model::{MAX_BODY_CHARS, MAX_SCRIPTS};
use teleprompter::{BODY_INPUT, Notice, TITLE_INPUT};

use crate::world::{Builder, FIXED_NOW, FaultyFs, OWN_BAK, OWN_SCRIPTS, due, page, settings};

#[test]
fn unreadable_scripts_file_blocks_writes_and_retries_until_recovered() {
    let fs = Arc::new(FaultyFs::default());
    fs.inner.put(
        OWN_SCRIPTS,
        json!({
            "scripts": [{ "id": "real-1", "title": "Real Script", "body": "Keep this safe." }],
            "activeId": "real-1"
        })
        .to_string()
        .into_bytes(),
    );
    fs.set_fail_reads(Some(Failure::new("io", "locked by antivirus")));

    let mut w = Builder::new().locale("en").fs(fs.clone()).start();
    assert!(w.fake.plugin().file_locked);
    assert!(w.fake.plugin().scripts.is_empty());
    assert_eq!(w.fake.plugin().notice, Some(Notice::FileUnreadable));
    assert!(w.timer.set_ids().iter().any(|id| id == "retry-load"));

    w.fake.act(&page(), fuyu_plugin::api::UserAct {
        action: fuyu_plugin::view::Action::of(&teleprompter::Act::RestoreSample),
        ..Default::default()
    });
    assert!(w.fake.plugin().scripts.is_empty());

    fs.set_fail_reads(None);
    w.fake.pass(5_000);
    w.fake.emit(TimerV1::due(), &due("retry-load", w.fake.now()));
    assert!(!w.fake.plugin().file_locked);
    assert_eq!(w.fake.plugin().scripts.len(), 1);
    assert_eq!(w.fake.plugin().scripts[0].title, "Real Script");
}

#[test]
fn corrupt_scripts_file_is_set_aside_and_recovers_from_backup_or_starts_empty() {
    let fs = Arc::new(FaultyFs::default());
    fs.inner.put(OWN_SCRIPTS, b"{not valid json".to_vec());
    fs.inner.put(
        OWN_BAK,
        json!({
            "scripts": [{ "id": "bak-1", "title": "From Backup", "body": "Recovered text." }],
            "activeId": "bak-1"
        })
        .to_string()
        .into_bytes(),
    );
    let w = Builder::new().locale("en").fs(fs.clone()).start();
    assert_eq!(w.fake.plugin().scripts.len(), 1);
    assert_eq!(w.fake.plugin().scripts[0].title, "From Backup");
    assert_eq!(w.fake.plugin().notice, Some(Notice::RecoveredBackup));
    assert!(fs.inner.file(&format!("{OWN_SCRIPTS}.bad-{FIXED_NOW}")).is_some());

    let fs_no_bak = Arc::new(FaultyFs::default());
    fs_no_bak.inner.put(OWN_SCRIPTS, b"{corrupt".to_vec());
    let w2 = Builder::new().locale("en").fs(fs_no_bak.clone()).start();
    assert!(w2.fake.plugin().scripts.is_empty());
    assert!(!w2.fake.plugin().sample);
    assert_eq!(w2.fake.plugin().notice, Some(Notice::CorruptEmpty));
    assert!(fs_no_bak.inner.file(&format!("{OWN_SCRIPTS}.bad-{FIXED_NOW}")).is_some());
}

#[test]
fn write_failure_rolls_back_state_and_keeps_editor_form_open() {
    let fs = Arc::new(FaultyFs::default());
    let mut w = Builder::new().locale("en").fs(fs.clone()).start();
    let s = settings();

    w.fake.click(&s, "New script");
    w.fake.type_into(&s, TITLE_INPUT, "Important Draft");
    w.fake.type_into(&s, BODY_INPUT, "Do not lose my words.");

    fs.set_fail_writes(Some(Failure::new("io", "disk full")));
    w.fake.click(&s, "Save");

    assert_eq!(w.fake.plugin().scripts.len(), 2);
    assert!(w.fake.plugin().sample);
    let ed = w.fake.plugin().editor.as_ref().expect("form stays open on save failure");
    assert_eq!(ed.title, "Important Draft");
    assert_eq!(ed.body, "Do not lose my words.");
    assert_eq!(w.fake.plugin().notice, Some(Notice::SaveFailed("disk full".to_owned())));
    assert!(w.fake.texts(&s).iter().any(|t| t.contains("disk full")));

    fs.set_fail_writes(None);
    w.fake.click(&s, "Save");
    assert!(w.fake.plugin().editor.is_none());
    assert_eq!(w.fake.plugin().scripts.len(), 3);
    assert_eq!(w.fake.plugin().active_script().expect("active").title, "Important Draft");
}

#[test]
fn migrates_legacy_scripts_and_settings_and_retries_if_legacy_damaged() {
    let legacy_home = "/old/.fuyu";
    let fs = Arc::new(FaultyFs::default());
    fs.inner.put(
        &format!("{legacy_home}/plugins-v3/data/@fuyu/teleprompter/config.json"),
        json!({
            "speed": 64,
            "fontSize": 20,
            "lineHeight": "relaxed",
            "visibleLines": 5,
            "align": "left",
            "countdownSec": 5,
            "loop": true,
            "showInBar": true,
            "barStyle": "title",
            "mirror": true
        })
        .to_string()
        .into_bytes(),
    );
    fs.inner.put(
        &format!("{legacy_home}/plugins-v3/data/@fuyu/teleprompter/scripts.json"),
        json!({
            "scripts": [
                { "id": "old-1", "title": "Legacy Keynote", "body": "Line A\nLine B", "updatedAt": 1700000000000u64 }
            ],
            "activeId": "old-1"
        })
        .to_string()
        .into_bytes(),
    );
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(legacy_home);

    let w = Builder::new().locale("en").fs(fs.clone()).legacy(legacy.clone()).start();
    assert!(w.fake.plugin().imported);
    assert!(!w.fake.plugin().sample);
    assert_eq!(w.fake.plugin().scripts.len(), 1);
    assert_eq!(w.fake.plugin().scripts[0].title, "Legacy Keynote");
    assert!(fs.inner.file(OWN_SCRIPTS).is_some());

    let carried = legacy.carried();
    assert_eq!(carried.get("speed"), Some(&json!(64)));
    assert_eq!(carried.get("fontSize"), Some(&json!(20)));
    assert_eq!(carried.get("lineHeight"), Some(&json!("relaxed")));
    assert_eq!(carried.get("visibleLines"), Some(&json!(5)));
    assert_eq!(carried.get("align"), Some(&json!("left")));
    assert_eq!(carried.get("countdownSec"), Some(&json!(5)));
    assert_eq!(carried.get("loop"), Some(&json!(true)));
    assert_eq!(carried.get("showInBar"), Some(&json!(true)));
    assert_eq!(carried.get("barStyle"), Some(&json!("title")));
    assert!(!carried.contains_key("mirror"));

    let fs_bad = Arc::new(FaultyFs::default());
    fs_bad.inner.put(
        &format!("{legacy_home}/plugins-v3/data/@fuyu/teleprompter/scripts.json"),
        b"{broken legacy".to_vec(),
    );
    let legacy2 = Arc::new(FakeLegacy::default());
    legacy2.set_home(legacy_home);
    let w2 = Builder::new().locale("en").fs(fs_bad).legacy(legacy2).start();
    assert!(!w2.fake.plugin().imported);
    assert!(w2.fake.plugin().scripts.is_empty());
    assert_eq!(w2.fake.plugin().notice, Some(Notice::LegacyUnreadable));
}

#[test]
fn handles_max_capacity_50_large_scripts_across_chunked_io_and_paces_turns() {
    let long_body = "Speech line for large teleprompter test.\n".repeat(480);
    assert!(long_body.len() <= MAX_BODY_CHARS);
    let entries: Vec<_> = (0..MAX_SCRIPTS)
        .map(|i| {
            json!({
                "id": format!("big-{i}"),
                "title": format!("Large Script {i}"),
                "body": long_body,
                "updatedAt": FIXED_NOW
            })
        })
        .collect();
    let payload = json!({ "scripts": entries, "activeId": "big-0" }).to_string();
    assert!(payload.len() > 900_000, "payload len {}", payload.len());

    let fs = Arc::new(FaultyFs::default());
    fs.inner.put(OWN_SCRIPTS, payload.into_bytes());
    let mut w = Builder::new().locale("en").fs(fs.clone()).start();
    assert_eq!(w.fake.plugin().scripts.len(), MAX_SCRIPTS);
    assert!(!w.timer.waits().is_empty(), "chunked load should yield turns");

    w.fake.audit(&page());
    w.fake.audit(&settings());

    w.fake.pick_row(&settings(), "scripts", &["big-49"], "Delete");
    assert_eq!(w.fake.plugin().scripts.len(), MAX_SCRIPTS - 1);
    assert!(fs.inner.file(OWN_BAK).is_some());
    assert!(fs.inner.file(OWN_SCRIPTS).is_some());
}

#[test]
fn oversized_scripts_file_fails_gracefully_without_crashing() {
    let fs = Arc::new(FaultyFs::default());
    fs.inner.put(OWN_SCRIPTS, vec![b'x'; 5 * 1024 * 1024]);
    let mut w = Builder::new().locale("en").fs(fs).start();
    assert!(w.fake.plugin().file_locked);
    assert_eq!(w.fake.plugin().notice, Some(Notice::TooLarge));
    w.fake.audit(&page());
}
