mod support;

use agent_qoder::HOOKS;
use support::{APPROVAL, BUDDY_CONFIG, CN_CONFIG, COMMAND, CONFIG, QWEN_CONFIG, World};

const MINE: &str = "{\n  \"model\": \"auto\",\n  \"hooks\": {\n    \"Stop\": [\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"say done\" }] }\n    ]\n  }\n}\n";
const OLD: &str = "{\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"command\": \"powershell.exe -File fuyu-agent-status.ps1 qoder completed\",\n            \"timeout\": 10,\n            \"type\": \"command\"\n          }\n        ]\n      }\n    ]\n  }\n}\n";

#[test]
fn installing_writes_every_agent_that_is_here_and_removing_gives_the_files_back_byte_for_byte() {
    let mut world = World::new(&[(CONFIG, MINE), (QWEN_CONFIG, MINE)]);
    assert!(world.shows("还没接上"), "{:?}", world.texts());
    world.click("安装钩子");
    assert!(world.shows("已接上"), "{:?}", world.texts());
    assert_eq!(world.commands(CONFIG, "PermissionRequest"), [COMMAND, APPROVAL]);
    assert_eq!(world.commands(QWEN_CONFIG, "Stop"), ["say done", "'C:/fuyu-home/bin/fuyu.exe' relay status qwen"]);
    assert!(world.text(BUDDY_CONFIG).is_none() && world.text(CN_CONFIG).is_none());
    assert_eq!(HOOKS, 9);
    world.twice("移除钩子");
    assert_eq!(world.text(CONFIG).as_deref(), Some(MINE));
    assert_eq!(world.text(QWEN_CONFIG).as_deref(), Some(MINE));
}

#[test]
fn codebuddy_waits_on_its_notification_and_the_chinese_qoder_counts_too() {
    let mut world = World::new(&[(BUDDY_CONFIG, "{}"), (CN_CONFIG, "{}")]);
    world.click("安装钩子");
    assert_eq!(world.commands(BUDDY_CONFIG, "Notification"), ["'C:/fuyu-home/bin/fuyu.exe' relay status codebuddy"]);
    assert_eq!(world.commands(BUDDY_CONFIG, "PermissionRequest"), ["'C:/fuyu-home/bin/fuyu.exe' relay approval codebuddy"]);
    assert_eq!(world.commands(CN_CONFIG, "PermissionRequest"), [COMMAND, APPROVAL]);
}

#[test]
fn taking_over_the_old_fuyu_replaces_its_entries_and_removing_gives_them_back() {
    let mut world = World::new(&[(CONFIG, OLD)]);
    assert!(world.shows("旧版"), "{:?}", world.texts());
    world.twice("接管");
    let now = world.text(CONFIG).expect("config");
    assert!(world.shows("已接上") && !now.contains("fuyu-agent-"), "{now}");
    assert_eq!(world.text(&format!("{CONFIG}.before-fuyu-next")).as_deref(), Some(OLD));
    world.twice("移除钩子");
    assert_eq!(world.text(CONFIG).as_deref(), Some(OLD));
}

#[test]
fn a_file_that_cannot_be_read_is_left_alone() {
    let mut world = World::new(&[(CONFIG, "{ broken")]);
    assert!(world.shows("读不懂"), "{:?}", world.texts());
    assert_eq!(world.text(CONFIG).as_deref(), Some("{ broken"));
}
