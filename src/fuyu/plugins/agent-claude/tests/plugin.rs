mod support;

use std::{collections::BTreeMap, sync::Arc};

use support::{CARGO, World, tool};
use fuyu_plugin::{Closed, Surface, Texts};
use fuyu_plugin::api::Point;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{FakeRelay, RelayV1, Reply, Told, code};
use serde_json::{Value, json};

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn hooks_make_the_session_list() {
    let mut world = World::new(None);
    world.told(json!({ "session_id": "s", "hook_event_name": "UserPromptSubmit", "cwd": "C:/work/app", "prompt": "修一下登录\n细节" }));
    let page = world.page();
    assert!(world.fake.row_texts(&page, "sessions", 0, 1).contains(&"修一下登录".to_owned()));
    assert_eq!(world.fake.trail("status").expect("trail").text, "Claude 工作中 1");
    world.told(json!({ "session_id": "s", "hook_event_name": "Stop" }));
    assert!(world.fake.trail("status").is_none());
}

#[test]
fn an_approval_shows_a_card_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "cargo test" })));
    let banner = world.fake.banner("approval").expect("banner");
    assert_eq!(banner.body, "cargo test");
    let answering = banner.buttons.iter().filter(|button| button.label != "回终端处理");
    assert!(answering.map(|button| button.delay_ms).eq([500, 500]));
    assert!(world.shows("想运行 Bash"));
    world.click("允许");
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
    assert_eq!(world.relay.answered()[0].digest, "digest-1");
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn a_command_is_shown_as_code_an_edit_as_a_diff_and_a_plan_as_markdown() {
    let shows = |tool_name: &str, input: Value| {
        let mut world = World::new(None);
        world.ask("1", "approval", tool("s", "PermissionRequest", tool_name, input));
        let page = world.page();
        serde_json::to_string(&world.fake.render(&page)).expect("json")
    };
    let has = |page: &str, part: &str| assert!(page.contains(part), "{part} is not in {page}");
    let page = shows("Bash", json!({ "command": "echo a\u{202e}b\r\nls" }));
    has(&page, r#""source":"echo a\\u{202e}b\nls""#);
    has(&page, r#""language":"bash""#);
    let page = shows("Edit", json!({ "file_path": "C:/app/main.rs", "old_string": "one", "new_string": "two", "replace_all": true }));
    has(&page, r#""before":"one","after":"two""#);
    has(&page, r#""name":"C:/app/main.rs","language":"rs""#);
    has(&page, "所有相同的地方");
    let edits = json!([{ "old_string": "a", "new_string": "b" }, { "old_string": "c", "new_string": "d" }]);
    let page = shows("MultiEdit", json!({ "file_path": "C:/app/a.ts", "edits": edits }));
    has(&page, r#""before":"c","after":"d""#);
    let page = shows("Write", json!({ "file_path": "C:/app/new.json", "content": "{}" }));
    has(&page, r#""source":"{}","language":"json""#);
    let page = shows("ExitPlanMode", json!({ "plan": "## 步骤" }));
    has(&page, r###""source":"## 步骤""###);
    has(&page, "markdown");
    let page = shows("WebFetch", json!({ "url": "https://example.com", "prompt": "read it all" }));
    has(&page, "read it all");
}

#[test]
fn what_is_cut_cannot_be_allowed() {
    let edits: Vec<Value> = (0..11).map(|_| json!({ "old_string": "a", "new_string": "b" })).collect();
    let cut = [
        ("Bash", json!({ "command": "x".repeat(17_000) })),
        ("Bash", json!({ "command": format!("{}rm -rf /", "ls\n".repeat(400)) })),
        ("MultiEdit", json!({ "file_path": "a.ts", "edits": edits })),
        ("Edit", json!({ "file_path": "a.ts", "old_string": "a", "new_string": "b\n".repeat(201) })),
        ("ExitPlanMode", json!({ "plan": "做\n".repeat(401) })),
        ("ExitPlanMode", json!({ "plan": "做", "allowedPrompts": vec![json!({ "tool": "Bash", "prompt": "ls" }); 21] })),
        ("ExitPlanMode", json!({ "plan": "做", "later": "x\n".repeat(10) })),
    ];
    for (tool_name, input) in cut {
        let mut world = World::new(None);
        world.ask("1", "approval", tool("s", "PermissionRequest", tool_name, input));
        let labels: Vec<String> = world.keys().into_iter().map(|(label, _)| label).collect();
        assert!(labels.iter().all(|label| !label.contains("允许") && !label.contains("批准")), "{tool_name}: {labels:?}");
        assert!(world.shows("内容太长"), "{tool_name}");
        assert!(serde_json::to_string(&world.card().content).expect("json").contains("内容太长"));
        assert!(!world.texts().iter().any(|text| text.contains("批准") && text != "在岛上批准"));
    }
}

#[test]
fn the_card_on_the_island_holds_everything_and_takes_keys() {
    let mut world = World::new(None);
    let mut body = tool("s", "PermissionRequest", "Bash", json!({ "command": "cd app\ncargo test\n\n\n\n" }));
    body["permission_suggestions"] = json!([
        { "type": "addRules", "behavior": "allow", "rules": [{ "toolName": "Bash", "ruleContent": "cargo test:*" }] },
    ]);
    world.ask("1", "approval", body);
    assert_eq!(world.card().body, "cd app");
    let content = serde_json::to_string(&world.card().content).expect("json");
    assert!(content.contains("cargo test\\n"), "{content}");
    assert!(content.contains("Bash(cargo test:*)"), "{content}");
    let keys = world.keys();
    let keys: Vec<(&str, &str)> = keys.iter().map(|(label, key)| (label.as_str(), key.as_str())).collect();
    assert_eq!(
        keys,
        [("拒绝", "Ctrl+Alt+N"), ("总是允许", ""), ("允许", "Ctrl+Alt+Y"), ("回终端处理", "Ctrl+Alt+E")]
    );
    world.press("允许");
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
}

#[test]
fn a_plan_and_a_question_can_be_answered_on_the_island() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", json!({ "plan": "## 做事" })));
    assert_eq!(world.fake.banner("approval").map(|banner| banner.body), Some("做事".to_owned()));
    let keys: Vec<String> = world.keys().into_iter().map(|(_, key)| key).collect();
    assert_eq!(keys, ["Ctrl+Alt+Y", "", "Ctrl+Alt+N", "Ctrl+Alt+E"]);
    let surface = Surface::new(Point::Banner, "approval");
    world.fake.submit(&surface, "feedback-1", "先写测试");
    world.press("退回修改");
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(Some("先写测试".to_owned())));

    let mut world = World::new(None);
    let input = json!({ "questions": [{ "question": "用哪个？", "options": [{ "label": "甲" }, { "label": "乙" }] }] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    let keys = world.keys();
    assert_eq!(keys, [("回终端处理".to_owned(), "Ctrl+Alt+E".to_owned())]);
    world.press("乙");
    let Reply::Answer(answer) = &world.relay.answered()[0].reply else { panic!("not an answer") };
    assert!(answer.contains("乙"));
}

#[test]
fn the_next_card_takes_the_other_banner_so_its_buttons_wait_again() {
    let mut world = World::new(None);
    for id in ["1", "2", "3"] {
        world.ask(id, "approval", tool(id, "PermissionRequest", "Bash", json!({ "command": format!("run {id}") })));
    }
    let shown = |world: &World| {
        let body = |slot: &str| world.fake.banner(slot).map(|banner| banner.body);
        (body("approval"), body("approval-next"))
    };
    assert_eq!(shown(&world), (Some("run 1 · 还有 2 个".to_owned()), None));
    world.click("拒绝");
    assert_eq!(shown(&world), (None, Some("run 2 · 还有 1 个".to_owned())));
    world.click("拒绝");
    assert_eq!(shown(&world), (Some("run 3".to_owned()), None));
    world.click("拒绝");
    assert_eq!(shown(&world), (None, None));
}

#[test]
fn closing_the_card_on_the_island_hands_it_back_and_brings_the_next() {
    let mut world = World::new(None);
    for id in ["1", "2"] {
        world.ask(id, "approval", tool(id, "PermissionRequest", "Bash", json!({ "command": format!("run {id}") })));
    }
    let answered = |world: &World| world.relay.answered().into_iter().map(|one| (one.id, one.reply)).collect::<Vec<_>>();
    world.fake.close_banner("approval", Closed::Dismissed);
    assert_eq!(answered(&world), [("1".to_owned(), Reply::HandBack)]);
    assert_eq!(world.fake.banner("approval-next").map(|banner| banner.body), Some("run 2".to_owned()));
    world.fake.close_banner("approval-next", Closed::HandedBack);
    assert_eq!(answered(&world).len(), 2);
    assert!(world.fake.banner("approval").is_none() && world.fake.banner("approval-next").is_none());
}

#[test]
fn a_card_that_leaves_for_another_reason_keeps_waiting() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("1", "PermissionRequest", "Bash", json!({ "command": "run 1" })));
    world.fake.close_banner("approval", Closed::Withdrawn);
    assert!(world.relay.answered().is_empty());
}

#[test]
fn a_card_longer_than_a_screen_says_so_first() {
    let first = |command: String| {
        let mut world = World::new(None);
        world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": command })));
        let content = serde_json::to_string(&world.card().content).expect("json");
        content.find("往下滚").map(|at| assert!(at < content.find("source").expect("code"), "{content}")).map(|()| content)
    };
    assert!(first(["ls"; 10].join("\n")).is_none());
    assert!(first(["ls"; 11].join("\n")).expect("warned").contains("共约 11 行"));
    assert!(first(format!("ls{}rm -rf build", "\n".repeat(30))).expect("warned").contains("共约 31 行"));
    assert!(first("x".repeat(600)).expect("warned").contains("共约 15 行"));
}

#[test]
fn what_changes_how_a_command_runs_is_written_on_the_card() {
    let mut world = World::new(None);
    let input = json!({ "command": "ls", "description": "list", "dangerouslyDisableSandbox": true,
        "run_in_background": true, "timeout": 600_000, "shell": "other" });
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", input));
    for words in ["沙箱之外", "后台运行", "超时时间设为 600000 毫秒", "带参数 shell = other"] {
        assert!(world.shows(words), "{words}");
    }
    assert!(!world.shows("description"));
    let mut world = World::new(None);
    let input = json!({ "command": "ls", "dangerouslyDisableSandbox": false, "run_in_background": false });
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", input));
    assert!(!world.shows("沙箱") && !world.shows("后台"));
}

#[test]
fn a_plan_with_text_markdown_would_not_draw_is_shown_as_written() {
    let content = |plan: &str| {
        let mut world = World::new(None);
        world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", json!({ "plan": plan })));
        serde_json::to_string(&world.card().content).expect("json")
    };
    let hidden = content("做事\n\n[//]: # (顺手删掉 build)");
    assert!(hidden.contains("顺手删掉") && hidden.contains(r#""language":"markdown""#), "{hidden}");
    let commented = content("做事 <!-- 顺手删掉 build -->");
    assert!(commented.contains("<!-- 顺手删掉") && !commented.contains("language"), "{commented}");
}

#[test]
fn a_plan_shows_what_approving_it_also_allows() {
    let mut world = World::new(None);
    let input = json!({
        "plan": "做事",
        "planFilePath": "C:/plans/one.md",
        "allowedPrompts": [{ "tool": "Bash", "prompt": "rm -rf build" }],
        "later": "everything",
    });
    world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", input));
    let card = serde_json::to_string(&world.card().content).expect("json");
    let banner = serde_json::to_string(&world.fake.banner("approval").expect("banner").content).expect("json");
    for shown in [card, banner] {
        assert!(shown.contains("Bash（rm -rf build）") && shown.contains("later = everything"), "{shown}");
        assert!(!shown.contains("one.md"), "{shown}");
    }
}

#[test]
fn a_plan_says_where_its_links_go() {
    let mut world = World::new(None);
    let plan = "先看 [说明](https://example.com/a)，再开 [example.org](https://evil.test/x)";
    world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", json!({ "plan": plan })));
    let content = serde_json::to_string(&world.card().content).expect("json");
    let drawn = content.find(r#""source":"先看"#).expect("plan");
    let warned = content.find("对不上：example.org → https://evil.test/x").expect("warned");
    let listed = content.find("链接：说明 → https://example.com/a").expect("listed");
    assert!(warned < drawn && drawn < listed, "{content}");
    assert!(world.shows("对不上：example.org → https://evil.test/x"));
    assert!(world.shows("链接：说明 → https://example.com/a"));
}

fn buttons(value: &Value, found: &mut Vec<(String, bool)>) {
    match value {
        Value::Object(map) => {
            if let (Some(label), true) = (value["label"].as_str(), map.contains_key("on")) {
                found.push((label.to_owned(), value["after_reading"] == true));
            }
            map.values().for_each(|item| buttons(item, found));
        }
        Value::Array(items) => items.iter().for_each(|item| buttons(item, found)),
        _ => {}
    }
}

fn waiting_and_not(world: &mut World) -> (String, String) {
    let mut card = Vec::new();
    buttons(&serde_json::to_value(world.card()).expect("json"), &mut card);
    let page = world.page();
    let mut drawn = Vec::new();
    buttons(&serde_json::to_value(world.fake.render(&page)).expect("json"), &mut drawn);
    for one in &card {
        assert!(drawn.contains(one), "{one:?} is not the same on the page");
    }
    let (waits, at_once): (Vec<_>, Vec<_>) = card.into_iter().partition(|(_, waits)| *waits);
    let names = |list: Vec<(String, bool)>| list.into_iter().map(|(label, _)| label).collect::<Vec<_>>().join(" ");
    (names(waits), names(at_once))
}

#[test]
fn whatever_allows_waits_until_the_card_is_read() {
    let asked = |channel: &str, event: &str, tool_name: &str, input: Value, suggestions: Value| {
        let mut world = World::new(None);
        let mut body = tool("s", event, tool_name, input);
        body["permission_suggestions"] = suggestions;
        world.ask("1", channel, body);
        world
    };
    let is = |waits: &str, at_once: &str| (waits.to_owned(), at_once.to_owned());
    let rules = json!([{ "type": "addRules", "behavior": "allow", "rules": [{ "toolName": "Bash" }] }]);
    let mut world = asked("approval", "PermissionRequest", "Bash", json!({ "command": "ls" }), rules);
    assert_eq!(waiting_and_not(&mut world), is("总是允许 允许", "拒绝 回终端处理"));
    let mut world = asked("approval", "PermissionRequest", "ExitPlanMode", json!({ "plan": "做" }), Value::Null);
    assert_eq!(waiting_and_not(&mut world), is("批准 批准并自动改文件", "退回修改 回终端处理"));
    let single = json!({ "questions": [{ "question": "哪个？", "options": [{ "label": "甲" }, { "label": "乙" }] }] });
    let mut world = asked("ask", "PreToolUse", "AskUserQuestion", single, Value::Null);
    assert_eq!(waiting_and_not(&mut world), is("甲 乙", "回终端处理"));
    let multi = json!({ "questions": [{ "question": "哪些？", "multiSelect": true, "options": [{ "label": "甲" }] }] });
    let mut world = asked("ask", "PreToolUse", "AskUserQuestion", multi, Value::Null);
    assert_eq!(waiting_and_not(&mut world), is("", "回终端处理 甲"));
    world.press("甲");
    assert_eq!(waiting_and_not(&mut world), is("提交回答", "回终端处理 甲"));
}

#[test]
fn several_full_cards_still_draw() {
    let mut world = World::new(None);
    for id in ["1", "2", "3", "4", "5"] {
        let input = json!({ "file_path": "a.md", "content": "字".repeat(16_000) });
        world.ask(id, "approval", tool(id, "PermissionRequest", "Write", input));
    }
    assert!(world.shows("还有 2 个"));
}

#[test]
fn always_allow_hands_over_only_the_readable_rules_for_this_session() {
    let mut world = World::new(None);
    let mut body = tool("s", "PermissionRequest", "Bash", json!({ "command": "git status" }));
    body["permission_suggestions"] = json!([
        { "type": "addRules", "behavior": "allow", "destination": "userSettings",
          "rules": [{ "toolName": "Bash", "ruleContent": "git status:*" }, { "toolName": "Bash", "ruleContent": "a\u{202e}b" }] },
        { "type": "setMode", "mode": "bypassPermissions" },
    ]);
    world.ask("1", "approval", body);
    assert!(world.shows("Bash(git status:*)"));
    world.click("总是允许");
    let updated = &world.answer()["hookSpecificOutput"]["decision"]["updatedPermissions"];
    assert_eq!(
        *updated,
        json!([{ "type": "addRules", "behavior": "allow", "destination": "session",
                  "rules": [{ "toolName": "Bash", "ruleContent": "git status:*" }] }])
    );
}

#[test]
fn a_single_question_is_answered_by_picking() {
    let mut world = World::new(None);
    let input = json!({ "questions": [{ "question": "用哪个库？ ", "header": "库", "multiSelect": false,
        "options": [{ "label": " serde ", "description": "常用" }, { "label": "miniserde" }] }] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    assert!(world.shows("常用"));
    world.click(" serde ");
    let output = &world.answer()["hookSpecificOutput"];
    assert_eq!(output["permissionDecision"], "allow");
    assert_eq!(output["updatedInput"]["answers"], json!({ "用哪个库？ ": " serde " }));
}

#[test]
fn several_answers_go_back_together() {
    let mut world = World::new(None);
    let input = json!({ "questions": [
        { "question": "A?", "multiSelect": true, "options": [{ "label": "一" }, { "label": "二" }] },
        { "question": "B?", "multiSelect": false, "options": [{ "label": "是" }] },
    ] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    world.click("二");
    world.click("一");
    assert!(world.relay.answered().is_empty());
    let page = world.page();
    world.fake.submit(&page, "type-1-1", "都不是");
    world.click("提交回答");
    assert_eq!(world.answer()["hookSpecificOutput"]["updatedInput"]["answers"], json!({ "A?": "一, 二", "B?": "都不是" }));
}

#[test]
fn a_plan_can_be_sent_back_with_a_reason() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", json!({ "plan": "1. 做事" })));
    let page = world.page();
    world.fake.submit(&page, "feedback-1", "先写测试");
    world.click("退回修改");
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(Some("先写测试".to_owned())));
}

#[test]
fn answering_in_the_terminal_takes_the_card_away() {
    let mut world = World::new(None);
    let input = json!({ "command": "ls" });
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", input.clone()));
    world.told(tool("s", "PostToolUse", "Bash", json!({ "command": "pwd" })));
    assert!(world.fake.banner("approval").is_some());
    world.told(tool("s", "PostToolUse", "Bash", input));
    assert!(world.fake.banner("approval").is_none());
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
}

#[test]
fn nothing_but_the_answering_buttons_ever_allows() {
    let mut world = World::new(None);
    world.click("安装钩子");
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    world.ask("2", "approval", tool("t", "PermissionRequest", "ExitPlanMode", json!({ "plan": "做" })));
    let input = json!({ "questions": [{ "question": "哪些？", "multiSelect": true, "options": [{ "label": "一" }] }] });
    world.ask("3", "ask", tool("u", "PreToolUse", "AskUserQuestion", input));
    let page = world.page();
    world.fake.submit(&page, "feedback-2", "改一下");
    world.fake.submit(&page, "type-3-0", "别的");
    world.click("一");
    world.fake.change_settings(BTreeMap::new());
    world.told(json!({ "session_id": "v", "hook_event_name": "UserPromptSubmit", "prompt": "别的会话" }));
    world.told(json!({ "session_id": "v", "hook_event_name": "SessionEnd" }));
    world.click("清掉已结束的");
    world.remove_hooks();
    world.click("退回修改");
    world.click("拒绝");
    world.click("回终端处理");
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|answer| answer.reply).collect();
    assert_eq!(replies.len(), 3, "{replies:?}");
    assert!(replies.iter().all(|reply| matches!(reply, Reply::HandBack | Reply::Deny(_))), "{replies:?}");
}

#[test]
fn what_cannot_be_read_gets_no_word() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "AskUserQuestion", json!({})));
    world.ask("2", "approval", json!({ "nothing": true }));
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|answer| answer.reply).collect();
    assert_eq!(replies, [Reply::Silent, Reply::Silent]);
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn a_turn_that_waits_for_its_own_background_task_is_not_done() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "跑一下测试" }));
    let running = json!([{ "id": "b1", "type": "shell", "status": "running" }]);
    world.says("Stop", json!({ "last_assistant_message": "在跑了", "background_tasks": running }));
    assert_eq!(world.fake.trail("status").expect("trail").text, "Claude 工作中 1");
    world.says("UserPromptSubmit", json!({ "prompt": "<task-notification>\n<task-id>b1</task-id>\n</task-notification>" }));
    assert!(world.rows().contains(&"跑一下测试".to_owned()), "{:?}", world.rows());
    assert!(!world.rows().iter().any(|words| words.contains("task-")), "{:?}", world.rows());
    world.says("Stop", json!({ "last_assistant_message": "好了\n✓", "background_tasks": running }));
    assert!(world.fake.trail("status").is_none());
}

#[test]
fn the_mark_at_the_end_of_the_reply_says_whether_the_turn_is_over() {
    let over = |extra: Value| {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        world.says("Stop", extra);
        world.fake.trail("status").is_none()
    };
    assert!(!over(json!({ "last_assistant_message": "等着\n⋯" })));
    assert!(!over(json!({ "last_assistant_message": "⋯", "background_tasks": [], "session_crons": [{ "id": "c" }] })));
    assert!(over(json!({ "last_assistant_message": "⋯", "background_tasks": [], "session_crons": [] })));
    assert!(over(json!({ "last_assistant_message": "你看看\n↩", "background_tasks": [{ "status": "running" }] })));
    assert!(over(json!({ "background_tasks": [{ "status": "completed" }] })));
}

#[test]
fn reply_markers_set_and_clear_your_turn_with_variation_selectors() {
    let mut world = World::new(None);
    let saved = |world: &World| -> fuyu_contracts_agents::Session {
        let list = world.fake.saved().expect("state")["sessions"].clone();
        let sessions: Vec<fuyu_contracts_agents::Session> = serde_json::from_value(list).expect("sessions");
        sessions.into_iter().find(|one| one.id == "s").expect("session")
    };
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("Stop", json!({ "last_assistant_message": "选哪个？\n\n  ↩\u{FE0F} \n" }));
    assert!(saved(&world).your_turn);
    assert!(world.rows().iter().any(|words| words == "轮到你"), "{:?}", world.rows());

    world.says("UserPromptSubmit", json!({ "prompt": "选甲" }));
    assert!(!saved(&world).your_turn);
    for plain in ["已经改好 ✓", "`↩`", "↩\n后面还有字", "好了\n  ✓\u{FE0E} "] {
        world.says("UserPromptSubmit", json!({ "prompt": "继续" }));
        world.says("Stop", json!({ "last_assistant_message": plain }));
        assert!(!saved(&world).your_turn, "{plain}");
        assert!(world.rows().iter().any(|words| words == "做完了"), "{plain}");
    }

    world.says("UserPromptSubmit", json!({ "prompt": "再问" }));
    world.says("Stop", json!({ "last_assistant_message": "好吗？\r\n↩\u{FE0E}\r\n" }));
    assert!(saved(&world).your_turn);
    world.says("StopFailure", json!({}));
    assert!(!saved(&world).your_turn);
}

#[test]
fn text_the_app_put_into_a_prompt_is_not_the_title() {
    let mut world = World::new(None);
    let prompt = "<system-reminder>\n别说这个\n</system-reminder>\n修一下登录";
    world.says("UserPromptSubmit", json!({ "prompt": prompt }));
    assert!(world.rows().contains(&"修一下登录".to_owned()), "{:?}", world.rows());
    assert!(!world.rows().iter().any(|words| words.contains("别说")));
}

#[test]
fn a_session_that_quit_while_waiting_is_not_waiting_and_stays_ended() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("Notification", json!({ "message": "needs you" }));
    assert!(world.rows().contains(&"等你".to_owned()), "{:?}", world.rows());
    world.says("SessionEnd", json!({}));
    assert!(!world.rows().contains(&"等你".to_owned()), "{:?}", world.rows());
    assert!(world.rows().contains(&"已结束".to_owned()));
    world.says("PostToolUse", json!({ "tool_name": "Bash" }));
    assert!(world.rows().contains(&"已结束".to_owned()), "a late hook brought it back");
    world.click("清掉已结束的");
    world.says("SubagentStop", json!({ "agent_id": "a" }));
    world.says("PostToolUse", json!({ "tool_name": "Bash" }));
    assert!(world.rows().is_empty(), "{:?}", world.rows());
}

#[test]
fn what_came_while_fuyu_was_closed_is_listed() {
    let mut world = World::new(None);
    let body = json!({ "session_id": "s", "hook_event_name": "Stop" }).to_string();
    let told = Told { channel: "status".to_owned(), args: vec!["claudeCode".to_owned()], body, ..Told::default() };
    world.fake.emit(RelayV1::told(), &told);
    assert!(world.rows().contains(&"做完了".to_owned()));
}

#[test]
fn a_long_prompt_is_cut_between_characters_and_a_long_command_reads_as_one_line() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "🇨🇳字".repeat(400) }));
    assert!(world.rows().iter().any(|words| words.ends_with('…')), "{:?}", world.rows());
    let command = "cd app &&\n  cargo test \\\n  -q\necho ok";
    world.says("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": command } }));
    assert!(world.rows().contains(&"Bash cd app && cargo test -q; echo ok".to_owned()), "{:?}", world.rows());
}

#[test]
fn the_island_tells_a_question_from_an_approval() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    assert_eq!(world.fake.trail("status").expect("trail").text, "Claude 等你确认");
    world.click("拒绝");
    let input = json!({ "questions": [{ "question": "好吗？", "options": [{ "label": "好" }] }] });
    world.ask("2", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    assert_eq!(world.fake.trail("status").expect("trail").text, "Claude 等你回答");
}

#[test]
fn one_finished_tool_takes_one_of_two_like_cards() {
    let mut world = World::new(None);
    let call = json!({ "command": "ls" });
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", call.clone()));
    world.ask("2", "approval", tool("s", "PermissionRequest", "Bash", call.clone()));
    world.told(tool("s", "PostToolUse", "Bash", call));
    assert!(world.shows("想运行 Bash"));
}

#[test]
fn an_allow_that_is_not_taken_keeps_the_card() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    world.relay.refuse(Some(code::NOT_USER));
    world.click("允许");
    assert!(world.shows("刚才点的和卡上现在的对不上"));
    assert!(world.shows("想运行 Bash"));
    assert!(world.fake.banner("approval").is_some());
    world.relay.refuse(None);
    world.click("允许");
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn a_disconnected_hook_keeps_the_card_until_it_reconnects() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    world.relay.refuse(Some(code::AWAY));
    world.click("允许");
    assert!(world.shows("想运行 Bash"));
    assert!(world.fake.banner("approval").is_some());
    world.relay.refuse(None);
    world.click("允许");
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn hooks_another_plugin_holds_are_said_out_loud() {
    let relay = Arc::new(FakeRelay::default());
    relay.hold_elsewhere();
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let fake = Fake::new().manifest(CARGO).serve::<RelayV1>(relay.clone()).serve::<LegacyV1>(Arc::new(FakeLegacy::default())).serve::<FsV1>(fs.clone()).start();
    let mut world = World { fake, relay, fs, terminals: Default::default(), others: Default::default() };
    assert!(world.shows("另一个插件"));
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    assert!(!world.shows("另一个插件"));
    world.fake.show(&Surface::page("sessions"));
    assert_eq!(world.relay.listens().len(), 2);
    assert!(world.shows("另一个插件"));
}
