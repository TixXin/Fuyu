use std::{collections::BTreeMap, sync::Arc};

use agent_claude::{Claude, HOOKS};
use fuyu_plugin::{
    Surface, Texts,
    api::Point,
    fake::{Fake, assert_texts},
    view::Banner,
};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Reply, Told, code};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const SETTINGS: &str = "C:/home/.claude/settings.json";

struct World {
    fake: Fake<Claude>,
    relay: Arc<FakeRelay>,
    fs: Arc<FakeFs>,
}

impl World {
    fn new(settings: Option<&str>) -> Self {
        let relay = Arc::new(FakeRelay::default());
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs { home: Some("C:\\home".to_owned()), ..KnownDirs::default() });
        if let Some(settings) = settings {
            fs.put(SETTINGS, settings);
        }
        let fake = Fake::new()
            .manifest(CARGO)
            .serve::<RelayV1>(relay.clone())
            .serve::<FsV1>(fs.clone())
            .start();
        Self { fake, relay, fs }
    }

    fn page(&self) -> Surface {
        Surface::page("sessions")
    }

    fn click(&mut self, label: &str) {
        let page = self.page();
        self.fake.click(&page, label);
    }

    fn card(&self) -> Banner {
        self.fake.banner("approval").expect("banner")
    }

    fn keys(&self) -> Vec<(String, String)> {
        let buttons = self.card().buttons.into_iter();
        buttons.map(|button| (button.label, button.shortcut)).collect()
    }

    fn press(&mut self, label: &str) {
        self.fake.click(&Surface::new(Point::Banner, "approval"), label);
    }

    fn texts(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.texts(&page)
    }

    fn shows(&mut self, words: &str) -> bool {
        self.texts().iter().any(|text| text.contains(words))
    }

    fn told(&mut self, body: Value) {
        let told = Told {
            channel: "status".to_owned(),
            args: vec!["claudeCode".to_owned()],
            body: body.to_string(),
            arrived_ms: 1,
            ..Told::default()
        };
        assert_eq!(self.fake.emit(RelayV1::told(), &told), 1);
    }

    fn ask(&mut self, id: &str, channel: &str, body: Value) {
        let asked = Asked {
            id: id.to_owned(),
            channel: channel.to_owned(),
            args: vec!["claudeCode".to_owned()],
            body: body.to_string(),
            digest: format!("digest-{id}"),
            ..Asked::default()
        };
        assert_eq!(self.fake.emit(RelayV1::asked(), &asked), 1);
    }

    fn rows(&mut self) -> Vec<String> {
        let page = self.page();
        self.fake.row_texts(&page, "sessions", 0, 10)
    }

    fn says(&mut self, event: &str, extra: Value) {
        let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
        body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
        self.told(body);
    }

    fn file(&self) -> String {
        String::from_utf8(self.fs.file(SETTINGS).expect("settings")).expect("utf-8")
    }

    fn remove_hooks(&mut self) {
        self.click("移除钩子");
        self.click("移除钩子");
    }

    fn settings(&self) -> Value {
        serde_json::from_slice(&self.fs.file(SETTINGS).expect("settings")).expect("json")
    }

    fn answer(&self) -> Value {
        let answered = self.relay.answered();
        let Some(Reply::Answer(text)) = answered.last().map(|answer| &answer.reply) else { panic!("{answered:?}") };
        serde_json::from_str(text).expect("json")
    }
}

fn tool(session: &str, event: &str, name: &str, input: Value) -> Value {
    json!({ "session_id": session, "hook_event_name": event, "cwd": "C:/work/app", "tool_name": name, "tool_input": input })
}

fn commands(entries: &Value) -> Vec<String> {
    entries
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|entry| entry["hooks"].as_array().into_iter().flatten())
        .filter_map(|hook| hook["command"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn starting_listens_and_touches_nothing() {
    let mut world = World::new(None);
    assert_eq!(world.relay.listens()[0].agent, "claudeCode");
    assert!(world.fs.file(SETTINGS).is_none());
    assert!(world.shows("还没接上"));
}

#[test]
fn installing_keeps_what_the_user_had_and_removing_takes_only_ours_away() {
    let mine = r#"{
  "model": "opus",
  "hooks": {
    "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }]
  },
  "env": { "A": "1" }
}
"#;
    let mut world = World::new(Some(mine));
    world.click("安装钩子");
    let settings = world.settings();
    assert_eq!(commands(&settings["hooks"]["Stop"]), ["say done", "'C:/fuyu-home/bin/fuyu.exe' relay status claudeCode"]);
    assert_eq!(commands(&settings["hooks"]["PermissionRequest"]), ["'C:/fuyu-home/bin/fuyu.exe' relay approval claudeCode"]);
    let written = String::from_utf8(world.fs.file(SETTINGS).expect("settings")).expect("utf-8");
    let at = |key: &str| written.find(key).expect("key");
    assert!(at("\"model\"") < at("\"hooks\"") && at("\"hooks\"") < at("\"env\""), "{written}");
    let count: usize = settings["hooks"].as_object().expect("hooks").values().map(|entries| commands(entries).len()).sum();
    assert_eq!(count, HOOKS + 1);
    let events = settings["hooks"].as_object().expect("hooks").values();
    let hooks = events.flat_map(|entries| entries.as_array().expect("entries")).flat_map(|entry| entry["hooks"].as_array().expect("hooks"));
    for hook in hooks.filter(|hook| hook["command"] != "say done") {
        assert!(hook.get("args").is_none() && hook["shell"] == "bash", "{hook}");
    }
    assert!(world.shows("已接上"));
    world.click("移除钩子");
    world.click("移除钩子");
    assert_eq!(world.settings(), serde_json::from_str::<Value>(mine).expect("json"));
}

#[test]
fn taking_over_the_old_fuyu_can_be_given_back() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"sh C:/x/fuyu-agent-status.sh claudeCode completed"}]}]}}"#;
    let mut world = World::new(Some(old));
    assert!(world.shows("旧版"));
    world.click("接管");
    world.click("接管");
    assert!(!world.fs.file(SETTINGS).is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains("fuyu-agent-")));
    world.click("移除钩子");
    world.click("移除钩子");
    assert_eq!(world.settings(), serde_json::from_str::<Value>(old).expect("json"));
}

#[test]
fn a_broken_settings_file_is_left_alone() {
    let mut world = World::new(Some("{ // mine\n}"));
    assert!(world.shows("读不懂"));
    assert_eq!(world.fs.file(SETTINGS).expect("settings"), b"{ // mine\n}");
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
    let notice = world.fake.banner("notice").expect("notice");
    assert_eq!((notice.title.as_str(), notice.body.as_str()), ("Claude Code 做完了", "修一下登录"));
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
    ];
    for (tool_name, input) in cut {
        let mut world = World::new(None);
        world.ask("1", "approval", tool("s", "PermissionRequest", tool_name, input));
        let labels: Vec<String> = world.keys().into_iter().map(|(label, _)| label).collect();
        assert!(labels.iter().all(|label| !label.contains("允许") && !label.contains("批准")), "{tool_name}: {labels:?}");
        assert!(world.shows("内容太长"), "{tool_name}");
        assert!(serde_json::to_string(&world.card().content).expect("json").contains("内容太长"));
        assert!(!world.shows("批准"));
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
    world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", json!({ "plan": "做事" })));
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
fn what_cannot_be_read_goes_back_to_the_terminal() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "AskUserQuestion", json!({})));
    world.ask("2", "approval", json!({ "nothing": true }));
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|answer| answer.reply).collect();
    assert_eq!(replies, [Reply::HandBack, Reply::HandBack]);
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn settings_can_point_at_another_folder() {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let mut fake: Fake<Claude> = Fake::new()
        .manifest(CARGO)
        .setting("configDir", "D:\\claude")
        .serve::<RelayV1>(relay)
        .serve::<FsV1>(fs.clone())
        .start();
    fake.change_settings(BTreeMap::new());
    fake.click(&Surface::page("sessions"), "安装钩子");
    assert!(fs.file("D:/claude/settings.json").is_some());
    assert!(fs.file(SETTINGS).is_none());
}

#[test]
fn a_turn_that_waits_for_its_own_background_task_is_not_done() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "跑一下测试" }));
    let running = json!([{ "id": "b1", "type": "shell", "status": "running" }]);
    world.says("Stop", json!({ "last_assistant_message": "在跑了", "background_tasks": running }));
    assert!(world.fake.banner("notice").is_none());
    assert_eq!(world.fake.trail("status").expect("trail").text, "Claude 工作中 1");
    world.says("UserPromptSubmit", json!({ "prompt": "<task-notification>\n<task-id>b1</task-id>\n</task-notification>" }));
    assert!(world.rows().contains(&"跑一下测试".to_owned()), "{:?}", world.rows());
    assert!(!world.rows().iter().any(|words| words.contains("task-")), "{:?}", world.rows());
    world.says("Stop", json!({ "last_assistant_message": "好了\n✓", "background_tasks": running }));
    assert_eq!(world.fake.banner("notice").expect("notice").title, "Claude Code 做完了");
}

#[test]
fn the_mark_at_the_end_of_the_reply_says_whether_the_turn_is_over() {
    let over = |extra: Value| {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        world.says("Stop", extra);
        world.fake.banner("notice").is_some()
    };
    assert!(!over(json!({ "last_assistant_message": "等着\n⋯" })));
    assert!(!over(json!({ "last_assistant_message": "⋯", "background_tasks": [], "session_crons": [{ "id": "c" }] })));
    assert!(over(json!({ "last_assistant_message": "⋯", "background_tasks": [], "session_crons": [] })));
    assert!(over(json!({ "last_assistant_message": "你看看\n↩", "background_tasks": [{ "status": "running" }] })));
    assert!(over(json!({ "background_tasks": [{ "status": "completed" }] })));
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
fn what_came_while_fuyu_was_closed_rings_nothing() {
    let mut world = World::new(None);
    let body = json!({ "session_id": "s", "hook_event_name": "Stop" }).to_string();
    let told = Told { channel: "status".to_owned(), args: vec!["claudeCode".to_owned()], body, ..Told::default() };
    world.fake.emit(RelayV1::told(), &told);
    assert!(world.rows().contains(&"做完了".to_owned()));
    assert!(world.fake.banner("notice").is_none());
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
fn hooks_another_plugin_holds_are_said_out_loud() {
    let relay = Arc::new(FakeRelay::default());
    relay.hold_elsewhere();
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let mut fake: Fake<Claude> = Fake::new().manifest(CARGO).serve::<RelayV1>(relay).serve::<FsV1>(fs).start();
    let texts = fake.texts(&Surface::page("sessions"));
    assert!(texts.iter().any(|words| words.contains("另一个插件")), "{texts:?}");
}

#[test]
fn hooks_left_at_an_old_place_are_replaced_not_doubled() {
    let old = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"'D:/was/bin/fuyu.exe' relay status claudeCode"}]}]}}"#;
    let mut world = World::new(Some(old));
    assert!(world.shows("钩子不全"));
    world.click("修复钩子");
    assert!(!world.file().contains("D:/was"));
    assert_eq!(commands(&world.settings()["hooks"]["Stop"]).len(), 1);
    assert!(world.shows("已接上"));
}

#[test]
fn removing_gives_the_file_back_byte_for_byte() {
    let mine = "\u{feff}{\r\n    \"model\": \"opus\"\r\n}\r\n";
    let mut world = World::new(Some(mine));
    world.click("安装钩子");
    let installed = world.file();
    assert_eq!(installed.matches('\n').count(), installed.matches("\r\n").count(), "{installed:?}");
    world.remove_hooks();
    assert_eq!(world.file(), mine);
}

#[test]
fn a_change_made_after_installing_stays() {
    let mut world = World::new(Some("{\r\n  \"model\": \"opus\"\r\n}\r\n"));
    world.click("安装钩子");
    world.fs.put(SETTINGS, world.file().replace("opus", "sonnet"));
    world.remove_hooks();
    assert_eq!(world.file(), "{\r\n  \"model\": \"sonnet\"\r\n}\r\n");
}

#[test]
fn a_file_the_install_made_is_gone_after_removing() {
    let mut world = World::new(None);
    world.click("安装钩子");
    world.remove_hooks();
    assert!(world.fs.file(SETTINGS).is_none());
}

#[test]
fn removing_leaves_a_file_without_our_hooks_as_it_is() {
    let mut world = World::new(None);
    world.click("安装钩子");
    world.fs.put(SETTINGS, "{\"model\":\"opus\"}");
    world.remove_hooks();
    assert_eq!(world.file(), "{\"model\":\"opus\"}");
}

#[test]
fn a_settings_file_in_another_encoding_is_left_alone() {
    let relay = Arc::new(FakeRelay::default());
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs { home: Some("C:/home".to_owned()), ..KnownDirs::default() });
    let utf16: Vec<u8> = "\u{feff}{}".encode_utf16().flat_map(u16::to_le_bytes).collect();
    fs.put(SETTINGS, utf16.clone());
    let mut fake: Fake<Claude> = Fake::new().manifest(CARGO).serve::<RelayV1>(relay).serve::<FsV1>(fs.clone()).start();
    let texts = fake.texts(&Surface::page("sessions"));
    assert!(texts.iter().any(|words| words.contains("读不懂")), "{texts:?}");
    assert_eq!(fs.file(SETTINGS).expect("settings"), utf16);
}
