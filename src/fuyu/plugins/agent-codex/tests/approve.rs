mod support;

use support::{APPROVAL, CONFIG, STATUS, World};

const WANTED: [(&str, bool, i64, bool); 7] = [
    ("SessionStart", false, 15, true),
    ("UserPromptSubmit", false, 10, false),
    ("PermissionRequest", true, 150, false),
    ("PostToolUse", false, 10, true),
    ("Stop", false, 10, false),
    ("Interrupt", false, 3, false),
    ("SessionEnd", false, 3, false),
];

#[test]
fn the_hooks_are_exactly_these_and_the_switch_does_not_touch_them() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let installed = world.fs.file(CONFIG).expect("config");
    let config = world.config();
    assert_eq!(config["hooks"].as_table().expect("hooks").len(), WANTED.len());
    for (event, approval, timeout, background) in WANTED {
        let groups = config["hooks"][event].as_array().expect("groups");
        assert_eq!((groups.len(), groups[0].as_table().expect("group").len()), (1, 1), "{event}");
        let hook = &groups[0]["hooks"][0];
        let command = if approval { APPROVAL } else { STATUS };
        assert_eq!(hook["type"].as_str(), Some("command"), "{event}");
        assert_eq!((hook["command"].as_str(), hook["command_windows"].as_str()), (Some(command), Some(command)), "{event}");
        assert_eq!(hook["timeout"].as_integer(), Some(timeout), "{event}");
        assert_eq!(hook.get("async").and_then(toml::Value::as_bool), background.then_some(true), "{event}");
        assert_eq!(hook.as_table().expect("hook").len(), if background { 5 } else { 4 }, "{event}");
    }
    let page = world.page();
    world.fake.toggle(&page, "在岛上批准", false);
    world.fake.toggle(&page, "在岛上批准", true);
    assert_eq!(world.fs.file(CONFIG).expect("config"), installed);
}
