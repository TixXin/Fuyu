mod support;

use fuyu_contracts_agents::harness::Hooks;
use agent_qoder::HOOKS;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{APPROVAL, BUDDY_CONFIG, CN_CONFIG, COMMAND, CONFIG, QWEN_CONFIG, World, fakes};
use fuyu_plugin::Texts;
use fuyu_plugin::fake::assert_texts;

const MINE: &str = "{\n  \"model\": \"auto\",\n  \"hooks\": {\n    \"Stop\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"say done\" }] }\n    ]\n  }\n}\n";
const OLD: &str = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"command\": \"powershell.exe -File fuyu-agent-status.ps1 qoder completed\",\n            \"timeout\": 10,\n            \"type\": \"command\"\n          }\n        ]\n      }\n    ]\n  }\n}\n";

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn installing_writes_every_agent_that_is_here_and_removing_gives_the_files_back_byte_for_byte() {
    let mut world = World::new(&[(CONFIG, MINE), (QWEN_CONFIG, MINE)]);
    assert!(world.hooks() == Hooks::Missing, "{:?}", world.about());
    world.install();
    assert!(world.hooks() == Hooks::Ours, "{:?}", world.about());
    assert_eq!(world.commands(CONFIG, "PermissionRequest"), [COMMAND, APPROVAL]);
    assert_eq!(world.commands(QWEN_CONFIG, "Stop"), ["say done", "'C:/fuyu-home/bin/fuyu.exe' relay status qwen"]);
    assert!(world.text(BUDDY_CONFIG).is_none() && world.text(CN_CONFIG).is_none());
    assert_eq!(HOOKS, 9);
    world.uninstall();
    assert_eq!(world.text(CONFIG).as_deref(), Some(MINE));
    assert_eq!(world.text(QWEN_CONFIG).as_deref(), Some(MINE));
}

#[test]
fn codebuddy_waits_on_its_notification_and_the_chinese_qoder_counts_too() {
    let mut world = World::new(&[(BUDDY_CONFIG, "{}"), (CN_CONFIG, "{}")]);
    world.install();
    assert_eq!(world.commands(BUDDY_CONFIG, "Notification"), ["'C:/fuyu-home/bin/fuyu.exe' relay status codebuddy"]);
    assert_eq!(world.commands(BUDDY_CONFIG, "PermissionRequest"), ["'C:/fuyu-home/bin/fuyu.exe' relay approval codebuddy"]);
    assert_eq!(world.commands(CN_CONFIG, "PermissionRequest"), [COMMAND, APPROVAL]);
}

#[test]
fn taking_over_the_old_fuyu_replaces_its_entries_and_removing_gives_them_back() {
    let mut world = World::new(&[(CONFIG, OLD)]);
    assert!(world.hooks() == Hooks::Old, "{:?}", world.about());
    world.install();
    let now = world.text(CONFIG).expect("config");
    assert!(world.hooks() == Hooks::Ours && !now.contains("fuyu-agent-"), "{now}");
    assert_eq!(world.text(&format!("{CONFIG}.before-fuyu-next")).as_deref(), Some(OLD));
    world.uninstall();
    assert_eq!(world.text(CONFIG).as_deref(), Some(OLD));
}

#[test]
fn a_file_that_cannot_be_read_is_left_alone() {
    let world = World::new(&[(CONFIG, "{ broken")]);
    assert!(world.hooks() == Hooks::Broken, "{:?}", world.about());
    assert_eq!(world.text(CONFIG).as_deref(), Some("{ broken"));
}

#[test]
fn the_folders_come_from_the_settings_and_from_what_a_hook_reports() {
    let (relay, fs) = fakes(&[("D:/buddy/x", ""), ("D:/qwen/x", "")]);
    let mut world = World::on(relay, fs, Fake::new().setting("codebuddyDir", "D:\\buddy"));
    let told = Told::new()
        .with_channel("status".to_owned())
        .with_args(vec!["qwen".to_owned()])
        .with_body(r#"{"session_id":"s","hook_event_name":"SessionStart"}"#.to_owned())
        .with_env([("QWEN_HOME".to_owned(), "D:\\qwen".to_owned())].into())
        .with_arrived_ms(1);
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.install();
    assert!(world.text("D:/buddy/settings.json").is_some(), "{:?}", world.about());
    assert!(world.text("D:/qwen/settings.json").is_some() && world.text(QWEN_CONFIG).is_none());
}
