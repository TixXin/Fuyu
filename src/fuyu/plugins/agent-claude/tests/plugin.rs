use std::{collections::BTreeMap, sync::Arc};

use agent_claude::{Claude, HOOKS};
use fuyu_plugin::{
    Surface, Texts,
    fake::{Fake, assert_texts},
};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_relay::{Asked, FakeRelay, RelayV1, Reply, Told};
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
    assert!(banner.buttons.iter().all(|button| button.delay_ms == 500));
    assert!(world.shows("想运行 Bash"));
    world.click("允许");
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
    assert_eq!(world.relay.answered()[0].digest, "digest-1");
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn a_long_command_cannot_be_allowed_from_the_banner() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "a\nb\nc\nd" })));
    let banner = world.fake.banner("approval").expect("banner");
    assert!(banner.buttons.iter().all(|button| button.label != "允许"));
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
        "options": [{ "label": "serde", "description": "常用" }, { "label": "miniserde" }] }] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    assert!(world.shows("常用"));
    world.click("serde");
    let output = &world.answer()["hookSpecificOutput"];
    assert_eq!(output["permissionDecision"], "allow");
    assert_eq!(output["updatedInput"]["answers"], json!({ "用哪个库？ ": "serde" }));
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
