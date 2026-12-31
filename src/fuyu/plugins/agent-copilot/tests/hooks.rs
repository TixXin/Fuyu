mod support;

use fuyu_contracts_agents::harness::Hooks;
use agent_copilot::HOOKS;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{APPROVAL, COMMAND, CONFIG, OLD_CONFIG, World, fakes};
use fuyu_plugin::Texts;
use fuyu_plugin::fake::assert_texts;

const MINE: &str = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"Stop\": [\n      { \"type\": \"command\", \"powershell\": \"say done\" }\n    ]\n  }\n}\n";
const OLD: &str = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"bash\": \"/bin/sh '/x/fuyu-agent-status.sh' copilot completed\",\n        \"powershell\": \"powershell.exe -File fuyu-agent-status.ps1 copilot completed\",\n        \"timeoutSec\": 10,\n        \"type\": \"command\"\n      }\n    ]\n  },\n  \"version\": 1\n}\n";
const EVENTS: [&str; 7] =
    ["SessionStart", "SessionEnd", "UserPromptSubmit", "PostToolUse", "PostToolUseFailure", "PreCompact", "Stop"];

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn installing_adds_every_hook_and_removing_gives_the_file_back_byte_for_byte() {
    let mut world = World::new(Some(MINE));
    assert!(world.hooks() == Hooks::Missing);
    assert_eq!(world.file(), MINE);
    world.install();
    assert!(world.hooks() == Hooks::Ours, "{}", world.file());
    assert_eq!(HOOKS, EVENTS.len() + 1);
    for event in EVENTS {
        assert_eq!(world.commands(event).last().map(String::as_str), Some(COMMAND), "{event}");
    }
    assert_eq!(world.commands("PermissionRequest"), [APPROVAL]);
    assert!(world.file().contains("\"timeoutSec\": 150") && !world.file().contains("PreToolUse"), "{}", world.file());
    world.uninstall();
    assert_eq!(world.file(), MINE);
}

#[test]
fn a_file_made_for_the_hooks_says_its_version_and_goes_with_them() {
    let mut world = World::new(None);
    world.install();
    assert!(world.file().contains("\"version\": 1"), "{}", world.file());
    world.uninstall();
    assert!(world.fs.file(CONFIG).is_none());
}

#[test]
fn switching_the_plugin_off_takes_the_hooks_out() {
    let mut world = World::new(Some(MINE));
    world.install();
    world.fs.turned_off("test-plugin").expect("undone");
    assert_eq!(world.file(), MINE);
}

#[test]
fn a_file_that_cannot_be_read_as_json_is_left_alone() {
    let world = World::new(Some("{ \"hooks\": "));
    assert!(world.hooks() == Hooks::Broken, "{:?}", world.about());
    assert_eq!(world.file(), "{ \"hooks\": ");
}

#[test]
fn taking_over_the_old_fuyu_empties_its_file_and_removing_gives_it_back() {
    let (relay, fs) = fakes(None);
    fs.put(OLD_CONFIG, OLD);
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.hooks() == Hooks::Old);
    world.install();
    assert!(world.hooks() == Hooks::Ours, "{:?}", world.about());
    let left = String::from_utf8(world.fs.file(OLD_CONFIG).expect("old file")).expect("utf-8");
    assert!(!left.contains("fuyu-agent-") && world.file().contains("relay status"), "{left}");
    let aside = format!("{OLD_CONFIG}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), OLD.as_bytes());
    world.uninstall();
    assert_eq!(world.fs.file(OLD_CONFIG).expect("old file"), OLD.as_bytes());
    assert!(world.fs.file(CONFIG).is_none());
}

#[test]
fn the_chosen_folder_is_the_one_written() {
    let (relay, fs) = fakes(None);
    let mut world = World::on(relay, fs, Fake::new().setting("configDir", "D:\\copilot"));
    world.install();
    assert!(world.fs.file("D:/copilot/hooks/fuyu-relay.json").is_some() && world.fs.file(CONFIG).is_none());
}

#[test]
fn the_folder_a_hook_reports_is_the_one_written() {
    let mut world = World::new(None);
    let told = Told::new()
        .with_channel("status".to_owned())
        .with_args(vec!["copilot".to_owned()])
        .with_body(r#"{"session_id":"s","hook_event_name":"SessionStart"}"#.to_owned())
        .with_env([("COPILOT_HOME".to_owned(), "D:\\moved".to_owned())].into())
        .with_arrived_ms(1);
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.install();
    assert!(world.fs.file("D:/moved/hooks/fuyu-relay.json").is_some() && world.fs.file(CONFIG).is_none());
}
