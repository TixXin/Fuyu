mod support;

use agent_droid::HOOKS;
use fuyu_plugin::fake::Fake;
use fuyu_system_relay::{RelayV1, Told};
use support::{APPROVAL, COMMAND, CONFIG, FOLDER, World, fakes};

const MINE: &str = "{\n  \"model\": \"x\",\n  \"hooks\": {\n    \"Stop\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"say done\" }] }\n    ]\n  }\n}\n";
const TOP: &str = "{\n  \"Stop\": [\n    { \"hooks\": [{ \"type\": \"command\", \"command\": \"say done\" }] }\n  ]\n}\n";
const OLD: &str = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"powershell.exe -File fuyu-agent-status.ps1 droid completed\",\n            \"timeout\": 10\n          }\n        ]\n      }\n    ]\n  }\n}\n";
const EVENTS: [&str; 7] = ["SessionStart", "SessionEnd", "UserPromptSubmit", "PostToolUse", "Notification", "PreCompact", "Stop"];

#[test]
fn installing_adds_every_hook_and_removing_gives_the_file_back_byte_for_byte() {
    let mut world = World::new(Some(MINE));
    assert!(world.shows("还没接上"));
    assert_eq!(world.file(), MINE);
    world.click("安装钩子");
    assert!(world.shows("已接上"), "{}", world.file());
    assert_eq!(HOOKS, EVENTS.len() + 2);
    for event in EVENTS {
        assert_eq!(world.commands(CONFIG, event).last().map(String::as_str), Some(COMMAND), "{event}");
    }
    assert_eq!(world.commands(CONFIG, "PreToolUse"), [COMMAND, APPROVAL]);
    assert!(world.file().contains("^(Bash|Execute|RunCommand|Edit|Write|MultiEdit)$"), "{}", world.file());
    assert!(world.file().contains("idle_prompt"), "{}", world.file());
    world.twice("移除钩子");
    assert_eq!(world.file(), MINE);
}

#[test]
fn a_hooks_file_that_is_there_is_the_one_written() {
    for name in ["hooks.json", "hooks/hooks.json"] {
        let path = format!("{FOLDER}/{name}");
        let (relay, fs) = fakes(Some(MINE));
        fs.put(&path, TOP);
        let mut world = World::on(relay, fs, Fake::new());
        world.click("安装钩子");
        assert_eq!(world.commands(&path, "Stop"), ["say done", COMMAND], "{name}");
        assert_eq!(world.commands(&path, "PreToolUse"), [COMMAND, APPROVAL], "{name}");
        assert_eq!(world.file(), MINE, "{name}");
        world.twice("移除钩子");
        assert_eq!(world.fs.file(&path).expect("hooks"), TOP.as_bytes(), "{name}");
    }
}

#[test]
fn removing_reaches_the_file_that_was_written_before_a_hooks_file_appeared() {
    let mut world = World::new(Some(MINE));
    world.click("安装钩子");
    let top = format!("{FOLDER}/hooks.json");
    world.fs.put(&top, TOP);
    world.twice("移除钩子");
    assert_eq!(world.file(), MINE);
    assert_eq!(world.fs.file(&top).expect("hooks"), TOP.as_bytes());
}

#[test]
fn a_file_made_for_the_hooks_goes_with_them() {
    let mut world = World::new(None);
    world.click("安装钩子");
    assert_eq!(world.commands(CONFIG, "Stop"), [COMMAND]);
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
fn taking_over_the_old_fuyu_keeps_a_copy_and_removing_gives_it_back() {
    let mut world = World::new(Some(OLD));
    assert!(world.shows("旧版"));
    world.twice("接管");
    assert!(world.shows("已接上") && !world.file().contains("fuyu-agent-"), "{}", world.file());
    let aside = format!("{CONFIG}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), OLD.as_bytes());
    world.twice("移除钩子");
    assert_eq!(world.file(), OLD);
}

#[test]
fn the_chosen_folder_is_the_one_written() {
    let (relay, fs) = fakes(None);
    let mut world = World::on(relay, fs, Fake::new().setting("configDir", "D:\\droid"));
    world.click("安装钩子");
    assert!(world.fs.file("D:/droid/settings.json").is_some() && world.fs.file(CONFIG).is_none());
}

#[test]
fn the_folder_a_hook_reports_is_the_one_written() {
    let mut world = World::new(None);
    let told = Told {
        channel: "status".to_owned(),
        args: vec!["droid".to_owned()],
        body: r#"{"session_id":"s","hook_event_name":"SessionStart"}"#.to_owned(),
        env: [("FACTORY_HOME".to_owned(), "D:\\moved".to_owned())].into(),
        arrived_ms: 1,
        ..Told::default()
    };
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
    world.click("安装钩子");
    assert!(world.fs.file("D:/moved/settings.json").is_some() && world.fs.file(CONFIG).is_none());
}

#[test]
fn a_file_that_is_not_utf8_is_neither_read_nor_written() {
    let bytes = b"{\n  \"model\": \"k\xff\"\n}\n";
    let (relay, fs) = fakes(None);
    fs.put(CONFIG, bytes.to_vec());
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.shows("读不懂") && !world.shows("安装钩子"), "{:?}", world.texts());
    assert_eq!(world.fs.file(CONFIG).expect("config"), bytes);
}
