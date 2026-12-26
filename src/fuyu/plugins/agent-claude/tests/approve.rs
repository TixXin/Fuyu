mod support;

use serde_json::Value;
use support::{SETTINGS, World};

const WANTED: [(&str, &str, &str, u64, bool); 15] = [
    ("SessionStart", "", "status", 10, true),
    ("SessionEnd", "", "status", 10, false),
    ("UserPromptSubmit", "", "status", 10, false),
    ("PreToolUse", "*", "status", 10, false),
    ("PreToolUse", "AskUserQuestion", "ask", 150, false),
    ("PermissionRequest", "", "approval", 150, false),
    ("PostToolUse", "", "status", 10, true),
    ("PostToolUseFailure", "", "status", 10, true),
    ("PermissionDenied", "", "status", 10, true),
    ("Notification", "permission_prompt|elicitation_dialog|agent_needs_input", "status", 10, false),
    ("PreCompact", "", "status", 10, false),
    ("PostCompact", "", "status", 10, false),
    ("Stop", "", "status", 10, false),
    ("StopFailure", "", "status", 10, false),
    ("SubagentStop", "", "status", 10, true),
];

#[test]
fn the_hooks_are_exactly_these_and_the_switch_does_not_touch_them() {
    let mut world = World::new(None);
    world.click("安装钩子");
    let installed = world.fs.file(SETTINGS).expect("settings");
    let written: Value = serde_json::from_slice(&installed).expect("json");
    let mut found = Vec::new();
    for (event, entries) in written["hooks"].as_object().expect("hooks") {
        for entry in entries.as_array().expect("entries") {
            let matcher = entry["matcher"].as_str().unwrap_or_default();
            for hook in entry["hooks"].as_array().expect("list") {
                found.push((event.clone(), matcher.to_owned(), hook.clone()));
            }
        }
    }
    assert_eq!(found.len(), WANTED.len(), "{written}");
    for (event, matcher, channel, timeout, background) in WANTED {
        let mut wanted = serde_json::json!({
            "type": "command",
            "command": format!("'C:/fuyu-home/bin/fuyu.exe' relay {channel} claudeCode"),
            "timeout": timeout,
            "shell": "bash",
        });
        if background {
            wanted["async"] = Value::Bool(true);
        }
        let hit = found.iter().any(|(at, on, hook)| at == event && on == matcher && *hook == wanted);
        assert!(hit, "{event} {matcher}: {written}");
    }
    let page = world.page();
    world.fake.toggle(&page, "在岛上批准", false);
    world.fake.toggle(&page, "在岛上批准", true);
    assert_eq!(world.fs.file(SETTINGS).expect("settings"), installed);
}
