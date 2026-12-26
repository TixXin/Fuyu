mod support;

use agent_grok::HOOKS;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{COMMAND, CONFIG, OLD_CONFIG, World, fakes};

const MINE: &str = "{\n  \"hooks\": {\n    \"Stop\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"say done\", \"note\": \"not fuyu-agent-status\" }] }\n    ]\n  },\n  \"note\": \"mine\"\n}\n";
const OLD: &str = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"powershell.exe -File fuyu-agent-status.ps1 grok completed\",\n            \"timeout\": 10\n          }\n        ]\n      }\n    ]\n  }\n}\n";
const EVENTS: [&str; 13] = [
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Notification",
    "PreCompact",
    "PostCompact",
    "Stop",
    "StopFailure",
    "StopCancelled",
];

#[test]
fn installing_adds_every_hook_and_removing_gives_the_file_back_byte_for_byte() {
    let mut world = World::new(Some(MINE));
    assert!(world.shows("还没接上"));
    assert_eq!(world.file(), MINE);
    world.click("安装钩子");
    assert!(world.shows("已接上"), "{}", world.file());
    assert_eq!(HOOKS, EVENTS.len());
    for event in EVENTS {
        assert_eq!(world.commands(event).last().map(String::as_str), Some(COMMAND), "{event}");
    }
    assert_eq!(world.commands("Stop"), ["say done", COMMAND]);
    assert!(world.file().contains("permission_prompt"));
    world.twice("移除钩子");
    assert_eq!(world.file(), MINE);
}

#[test]
fn a_file_made_for_the_hooks_goes_with_them() {
    let mut world = World::new(None);
    world.click("安装钩子");
    assert_eq!(world.commands("Stop"), [COMMAND]);
    world.twice("移除钩子");
    assert!(world.fs.file(CONFIG).is_none());
}

#[test]
fn switching_the_plugin_off_takes_the_hooks_out() {
    let mut world = World::new(Some(MINE));
    world.click("安装钩子");
    world.fs.turned_off("test-plugin").expect("undone");
    assert_eq!(world.file(), MINE);
}

#[test]
fn a_file_that_cannot_be_read_as_json_is_left_alone() {
    let mut world = World::new(Some("{ \"hooks\": "));
    assert!(world.shows("读不懂") && !world.shows("安装钩子"), "{:?}", world.texts());
    assert_eq!(world.file(), "{ \"hooks\": ");
}

#[test]
fn taking_over_the_old_fuyu_empties_its_file_and_removing_gives_it_back() {
    let (relay, fs) = fakes(None);
    fs.put(OLD_CONFIG, OLD);
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.shows("旧版"));
    world.twice("接管");
    assert!(world.shows("已接上"), "{:?}", world.texts());
    let left = String::from_utf8(world.fs.file(OLD_CONFIG).expect("old file")).expect("utf-8");
    assert!(!left.contains("fuyu-agent-") && world.file().contains("relay status"), "{left}");
    let aside = format!("{OLD_CONFIG}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), OLD.as_bytes());
    world.twice("移除钩子");
    assert_eq!(world.fs.file(OLD_CONFIG).expect("old file"), OLD.as_bytes());
    assert!(world.fs.file(CONFIG).is_none());
}

#[test]
fn the_chosen_folder_is_the_one_written() {
    let (relay, fs) = fakes(None);
    let mut world = World::on(relay, fs, Fake::new().setting("configDir", "D:\\grok"));
    world.click("安装钩子");
    assert!(world.fs.file("D:/grok/hooks/fuyu-relay.json").is_some() && world.fs.file(CONFIG).is_none());
}

#[test]
fn the_folder_a_hook_reports_is_the_one_written() {
    let mut world = World::new(None);
    let told = Told {
        channel: "status".to_owned(),
        args: vec!["grok".to_owned()],
        body: r#"{"sessionId":"s","hook_event_name":"SessionStart"}"#.to_owned(),
        env: [("GROK_HOME".to_owned(), "D:\\moved".to_owned())].into(),
        arrived_ms: 1,
        ..Told::default()
    };
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.click("安装钩子");
    assert!(world.fs.file("D:/moved/hooks/fuyu-relay.json").is_some() && world.fs.file(CONFIG).is_none());
}
