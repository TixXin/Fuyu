mod support;

use fuyu_contracts_agents::harness::Hooks;
use agent_cursor::HOOKS;
use fuyu_plugin::fake::Fake;
use support::{COMMAND, CONFIG, World, fakes};
use fuyu_plugin::Texts;
use fuyu_plugin::fake::assert_texts;

const MINE: &str = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"stop\": [\n      { \"command\": \"say done\" }\n    ],\n    \"afterFileEdit\": [\n      { \"command\": \"format\" }\n    ]\n  },\n  \"mine\": true\n}\n";
const OLD: &str = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"beforeShellExecution\": [\n      {\n        \"command\": \"powershell.exe -File fuyu-agent-approval.ps1 cursor\",\n        \"timeout\": 130\n      },\n      {\n        \"command\": \"say mine\"\n      }\n    ],\n    \"stop\": [\n      {\n        \"command\": \"powershell.exe -File fuyu-agent-status.ps1 cursor completed\",\n        \"timeout\": 10\n      }\n    ]\n  }\n}\n";
const EVENTS: [&str; 4] = ["sessionStart", "beforeSubmitPrompt", "stop", "sessionEnd"];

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
    assert_eq!(HOOKS, EVENTS.len());
    for event in EVENTS {
        assert_eq!(world.commands(event).last().map(String::as_str), Some(COMMAND), "{event}");
    }
    assert_eq!(world.commands("stop"), ["say done", COMMAND]);
    assert_eq!(world.commands("afterFileEdit"), ["format"]);
    assert!(world.file().contains("\"timeout\": 10") && !world.file().contains("beforeShellExecution"), "{}", world.file());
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
fn taking_over_the_old_fuyu_clears_its_approval_hooks_too_and_removing_gives_them_back() {
    let mut world = World::new(Some(OLD));
    assert!(world.hooks() == Hooks::Old);
    world.install();
    assert!(world.hooks() == Hooks::Ours && !world.file().contains("fuyu-agent-"), "{}", world.file());
    assert_eq!(world.commands("beforeShellExecution"), ["say mine"]);
    let aside = format!("{CONFIG}.before-fuyu-next");
    assert_eq!(world.fs.file(&aside).expect("set aside"), OLD.as_bytes());
    world.uninstall();
    assert_eq!(world.file(), OLD);
}

#[test]
fn removing_is_refused_when_it_would_take_a_hook_of_the_user_along() {
    let noted = format!(
        "{{\n  \"version\": 1,\n  \"hooks\": {{\n    \"stop\": [\n      {{ \"command\": \"say done\", \"note\": \"{COMMAND}\" }}\n    ]\n  }}\n}}\n"
    );
    let mut world = World::new(Some(&noted));
    world.install();
    let installed = world.file();
    assert!(installed.contains("say done"));
    world.uninstall();
    assert_eq!(world.file(), installed);
    assert!(world.trouble().contains("你自己的钩子"), "{:?}", world.about());
}

#[test]
fn the_chosen_folder_is_the_one_written() {
    let (relay, fs) = fakes(None);
    let mut world = World::on(relay, fs, Fake::new().setting("configDir", "D:\\cursor"));
    world.install();
    assert!(world.fs.file("D:/cursor/hooks.json").is_some() && world.fs.file(CONFIG).is_none());
}
