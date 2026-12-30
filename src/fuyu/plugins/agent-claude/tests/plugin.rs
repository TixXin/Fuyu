mod support;

use std::sync::Arc;

use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::approvals::{Kind, Verdict};
use fuyu_plugin::Texts;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_relay::{FakeRelay, RelayV1, Reply, Shown, Told, code};
use serde_json::{Value, json};
use support::{CARGO, World, tool};

fn status(world: &World) -> Status {
    world.session("s").status
}

fn answered(world: &mut World, id: &str, answers: &[(&str, &str)]) {
    let card = world.cards().into_iter().find(|card| card.id == id).expect("card");
    world.relay.press(Shown::new(card.id, card.digest));
    world.decide_with(id, Verdict::Answers, |said| {
        said.answers.extend(answers.iter().map(|(question, answer)| ((*question).to_owned(), (*answer).to_owned())));
    });
}

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn hooks_make_the_session_list() {
    let mut world = World::new(None);
    world.told(json!({ "session_id": "s", "hook_event_name": "UserPromptSubmit", "cwd": "C:/work/app", "prompt": "修一下登录\n细节" }));
    let session = world.session("s");
    assert_eq!((session.title.as_str(), session.status.clone()), ("修一下登录", Status::Working));
    world.told(json!({ "session_id": "s", "hook_event_name": "Stop" }));
    assert_eq!(status(&world), Status::Done);
}

#[test]
fn an_approval_is_handed_over_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "cargo test" })));
    let card = world.cards().remove(0);
    assert_eq!((card.kind, card.tool.as_str(), card.session.as_str()), (Kind::Tool, "Bash", "s"));
    assert_eq!(serde_json::from_str::<Value>(&card.input).expect("json"), json!({ "command": "cargo test" }));
    world.decide("1", Verdict::Allow);
    assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
    assert_eq!(world.relay.answered()[0].digest, "digest-1");
    assert!(world.cards().is_empty());
    assert_eq!(world.answers(), [("1".into(), None)]);
}

#[test]
fn a_plan_can_be_sent_back_with_a_reason_and_a_question_is_answered_by_picking() {
    let mut world = World::new(None);
    world.ask("1", "approval", tool("s", "PermissionRequest", "ExitPlanMode", json!({ "plan": "1. 做事" })));
    let card = world.cards().remove(0);
    assert_eq!((card.kind, card.accept_edits), (Kind::Plan, true));
    world.decide_with("1", Verdict::Deny, |said| said.message = "先写测试".into());
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(Some("先写测试".to_owned())));

    let mut world = World::new(None);
    let input = json!({ "questions": [{ "question": "用哪个库？ ", "header": "库", "multiSelect": false,
        "options": [{ "label": " serde ", "description": "常用" }, { "label": "miniserde" }] }] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    let card = world.cards().remove(0);
    assert_eq!((card.kind, card.questions[0].options[0].description.as_str()), (Kind::Question, "常用"));
    answered(&mut world, "1", &[("用哪个库？ ", " serde ")]);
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
    assert!(world.cards()[0].questions[0].multi);
    answered(&mut world, "1", &[("A?", "一, 二"), ("B?", "都不是")]);
    assert_eq!(world.answer()["hookSpecificOutput"]["updatedInput"]["answers"], json!({ "A?": "一, 二", "B?": "都不是" }));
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
    assert_eq!(world.cards()[0].always, ["Bash(git status:*)"]);
    world.decide("1", Verdict::Always);
    let updated = &world.answer()["hookSpecificOutput"]["decision"]["updatedPermissions"];
    assert_eq!(
        *updated,
        json!([{ "type": "addRules", "behavior": "allow", "destination": "session",
                  "rules": [{ "toolName": "Bash", "ruleContent": "git status:*" }] }])
    );
}

#[test]
fn answering_in_the_terminal_takes_the_card_away() {
    let mut world = World::new(None);
    let input = json!({ "command": "ls" });
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", input.clone()));
    world.told(tool("s", "PostToolUse", "Bash", json!({ "command": "pwd" })));
    assert_eq!(world.cards().len(), 1);
    world.told(tool("s", "PostToolUse", "Bash", input));
    assert!(world.cards().is_empty());
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
}

#[test]
fn nothing_but_a_pressed_decision_ever_allows() {
    let mut world = World::new(None);
    world.install();
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    world.ask("2", "approval", tool("t", "PermissionRequest", "ExitPlanMode", json!({ "plan": "做" })));
    let input = json!({ "questions": [{ "question": "哪些？", "multiSelect": true, "options": [{ "label": "一" }] }] });
    world.ask("3", "ask", tool("u", "PreToolUse", "AskUserQuestion", input));
    for verdict in [Verdict::Allow, Verdict::Always, Verdict::AcceptEdits] {
        for id in ["1", "2", "3"] {
            world.decide_with(id, verdict, |_| {});
        }
    }
    world.decide_with("3", Verdict::Answers, |said| {
        said.answers.insert("哪些？".into(), "一".into());
    });
    world.fake.change_settings(Default::default());
    world.told(json!({ "session_id": "v", "hook_event_name": "UserPromptSubmit", "prompt": "别的会话" }));
    world.told(json!({ "session_id": "v", "hook_event_name": "SessionEnd" }));
    world.uninstall();
    assert!(world.relay.answered().is_empty());
    world.decide("2", Verdict::Deny);
    world.decide("1", Verdict::Deny);
    world.decide("3", Verdict::HandBack);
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
    assert!(world.cards().is_empty());
}

#[test]
fn a_turn_that_waits_for_its_own_background_task_is_not_done() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "跑一下测试" }));
    let running = json!([{ "id": "b1", "type": "shell", "status": "running" }]);
    world.says("Stop", json!({ "last_assistant_message": "在跑了", "background_tasks": running }));
    assert_eq!(status(&world), Status::Working);
    world.says("UserPromptSubmit", json!({ "prompt": "<task-notification>\n<task-id>b1</task-id>\n</task-notification>" }));
    assert_eq!(world.session("s").title, "跑一下测试");
    assert!(!world.session("s").last_prompt.contains("task-"), "{:?}", world.session("s"));
    world.says("Stop", json!({ "last_assistant_message": "好了\n✓", "background_tasks": running }));
    assert_eq!(status(&world), Status::Done);
}

#[test]
fn the_mark_at_the_end_of_the_reply_says_whether_the_turn_is_over() {
    let over = |extra: Value| {
        let mut world = World::new(None);
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        world.says("Stop", extra);
        status(&world) != Status::Working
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
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("Stop", json!({ "last_assistant_message": "选哪个？\n\n  ↩\u{FE0F} \n" }));
    assert!(world.session("s").your_turn);

    world.says("UserPromptSubmit", json!({ "prompt": "选甲" }));
    assert!(!world.session("s").your_turn);
    for plain in ["已经改好 ✓", "`↩`", "↩\n后面还有字", "好了\n  ✓\u{FE0E} "] {
        world.says("UserPromptSubmit", json!({ "prompt": "继续" }));
        world.says("Stop", json!({ "last_assistant_message": plain }));
        assert!(!world.session("s").your_turn, "{plain}");
        assert_eq!(status(&world), Status::Done, "{plain}");
    }

    world.says("UserPromptSubmit", json!({ "prompt": "再问" }));
    world.says("Stop", json!({ "last_assistant_message": "好吗？\r\n↩\u{FE0E}\r\n" }));
    assert!(world.session("s").your_turn);
    world.says("StopFailure", json!({}));
    assert!(!world.session("s").your_turn);
}

#[test]
fn text_the_app_put_into_a_prompt_is_not_the_title() {
    let mut world = World::new(None);
    let prompt = "<system-reminder>\n别说这个\n</system-reminder>\n修一下登录";
    world.says("UserPromptSubmit", json!({ "prompt": prompt }));
    assert_eq!(world.session("s").title, "修一下登录");
    assert!(!world.session("s").last_prompt.contains("别说"));
}

#[test]
fn a_session_that_quit_while_waiting_is_not_waiting_and_stays_ended() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    world.says("Notification", json!({ "message": "needs you" }));
    assert_eq!(status(&world), Status::Waiting);
    world.says("SessionEnd", json!({}));
    assert!(world.session("s").ended && status(&world) != Status::Waiting);
    world.says("PostToolUse", json!({ "tool_name": "Bash" }));
    assert!(world.session("s").ended, "a late hook brought it back");
}

#[test]
fn what_came_while_fuyu_was_closed_is_listed() {
    let mut world = World::new(None);
    let body = json!({ "session_id": "s", "hook_event_name": "Stop" }).to_string();
    let told = Told::new().with_channel("status".to_owned()).with_args(vec!["claudeCode".to_owned()]).with_body(body);
    world.fake.emit(RelayV1::told(), &told);
    assert_eq!(status(&world), Status::Done);
}

#[test]
fn a_long_prompt_is_cut_between_characters_and_a_long_command_reads_as_one_line() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "🇨🇳字".repeat(400) }));
    assert!(world.session("s").title.ends_with('…'), "{:?}", world.session("s"));
    let command = "cd app &&\n  cargo test \\\n  -q\necho ok";
    world.says("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": command } }));
    assert_eq!(world.session("s").detail, "Bash cd app && cargo test -q; echo ok");
}

#[test]
fn one_finished_tool_takes_one_of_two_like_cards() {
    let mut world = World::new(None);
    let call = json!({ "command": "ls" });
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", call.clone()));
    world.ask("2", "approval", tool("s", "PermissionRequest", "Bash", call.clone()));
    world.told(tool("s", "PostToolUse", "Bash", call));
    let left: Vec<String> = world.cards().into_iter().map(|card| card.id).collect();
    assert_eq!(left.len(), 1, "{left:?}");
}

#[test]
fn an_allow_that_is_not_taken_keeps_the_card() {
    for refused in [code::NOT_USER, code::AWAY] {
        let mut world = World::new(None);
        world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
        world.relay.refuse(Some(refused));
        world.decide("1", Verdict::Allow);
        assert_eq!(world.answers(), [("1".into(), Some(refused.to_owned()))]);
        assert_eq!(world.cards().len(), 1);
        world.relay.refuse(None);
        world.decide("1", Verdict::Allow);
        assert_eq!(world.relay.answered()[0].reply, Reply::Allow);
        assert!(world.cards().is_empty());
    }
}

#[test]
fn hooks_another_plugin_holds_are_said_out_loud() {
    let relay = Arc::new(FakeRelay::default());
    relay.hold_elsewhere();
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs::new().with_home(Some("C:/home".to_owned())));
    let fake = Fake::new().manifest(CARGO).serve::<RelayV1>(relay.clone()).serve::<LegacyV1>(Arc::new(FakeLegacy::default())).serve::<FsV1>(fs.clone()).start();
    let mut world = World { fake, relay, fs };
    world.rules(true);
    assert!(world.about().taken);
    world.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    assert!(!world.about().taken);
    world.check();
    assert_eq!(world.relay.listens().len(), 2);
    assert!(world.about().taken);
}
