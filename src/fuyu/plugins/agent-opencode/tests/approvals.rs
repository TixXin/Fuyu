mod support;

use fuyu_system_relay::Reply;
use serde_json::{Value, json};
use support::World;

fn request(extra: Value) -> Value {
    let mut body = json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "cwd": "C:/work/app",
        "tool_name": "Bash", "tool_input": { "command": "cargo publish" } });
    body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
    body
}

#[test]
fn allow_goes_back_in_the_words_the_plugin_reads() {
    let mut world = World::new();
    world.ask("approval", "1", request(json!({})));
    assert_eq!(world.strip(), "opencode 等你确认");
    assert!(world.shows("opencode 想运行 Bash") && world.shows("cargo publish") && !world.shows("总是允许"));
    assert!(world.relay.answered().is_empty());
    world.click("允许");
    assert_eq!(world.sent(), json!({ "reply": "once" }));
    assert!(world.fake.banner("approval").is_none());
}

#[test]
fn deny_and_always_go_back_and_the_terminal_gets_no_answer() {
    let mut world = World::new();
    world.ask("approval", "1", request(json!({})));
    world.click("拒绝");
    assert_eq!(world.sent(), json!({ "reply": "reject", "message": "" }));
    let rules = json!([{ "type": "addRules", "behavior": "allow", "rules": [{ "toolName": "Bash", "ruleContent": "cargo *" }] }]);
    world.ask("approval", "2", request(json!({ "permission_suggestions": rules })));
    assert!(world.shows("cargo *"), "{:?}", world.texts());
    world.click("总是允许");
    assert_eq!(world.sent(), json!({ "reply": "always" }));
    world.ask("approval", "3", request(json!({})));
    world.click("回终端处理");
    assert_eq!(world.relay.answered().last().expect("answer").reply, Reply::HandBack);
}

#[test]
fn a_question_is_answered_with_the_picked_labels() {
    let mut world = World::new();
    let options = json!([{ "label": "A", "description": "" }, { "label": "B", "description": "" }]);
    let questions = json!([{ "question": "哪个", "header": "选", "multiSelect": false, "options": options }]);
    let asked = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": questions } });
    world.ask("ask", "1", request(asked));
    assert!(world.shows("opencode 在提问") && world.shows("哪个"), "{:?}", world.texts());
    world.click("B");
    assert_eq!(world.sent(), json!({ "answers": [["B"]] }));
}

#[test]
fn always_is_offered_only_when_the_card_lists_every_rule() {
    let mut world = World::new();
    let rules = json!([{ "toolName": "Bash", "ruleContent": "ls *" }, { "toolName": "Bash", "ruleContent": "a\nb" }]);
    let suggested = json!([{ "type": "addRules", "behavior": "allow", "rules": rules }]);
    world.ask("approval", "1", request(json!({ "permission_suggestions": suggested })));
    assert!(world.shows("允许") && !world.shows("总是允许"), "{:?}", world.texts());
}

#[test]
fn with_the_switch_off_approvals_and_questions_go_straight_back() {
    let mut world = World::new();
    let page = world.page();
    world.fake.toggle(&page, "在岛上批准", false);
    world.ask("approval", "1", request(json!({})));
    world.ask("ask", "2", request(json!({ "tool_name": "AskUserQuestion" })));
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|answer| answer.reply).collect();
    assert_eq!(replies, [Reply::HandBack, Reply::HandBack]);
    assert!(world.fake.banner("approval").is_none());
}
