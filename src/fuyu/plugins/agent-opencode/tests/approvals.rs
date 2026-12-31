mod support;

use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::approvals::{Kind, Verdict};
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
    assert_eq!(world.session("s").status, Status::Waiting);
    let card = world.cards().remove(0);
    assert_eq!((card.agent.as_str(), card.tool.as_str()), ("opencode", "Bash"));
    assert!(card.input.contains("cargo publish") && card.always.is_empty(), "{card:?}");
    assert!(world.relay.answered().is_empty());
    world.decide("1", Verdict::Allow);
    assert_eq!(world.relay.answered().last().expect("answer").reply, Reply::Allow);
    assert!(world.cards().is_empty());
}

#[test]
fn deny_and_always_go_back_and_the_terminal_gets_no_answer() {
    let mut world = World::new();
    world.ask("approval", "1", request(json!({})));
    world.decide("1", Verdict::Deny);
    assert_eq!(world.relay.answered().last().expect("answer").reply, Reply::Deny(None));
    let rules = json!([{ "type": "addRules", "behavior": "allow", "rules": [{ "toolName": "Bash", "ruleContent": "cargo *" }] }]);
    world.ask("approval", "2", request(json!({ "permission_suggestions": rules })));
    let card = world.cards().remove(0);
    assert!(card.always.iter().any(|rule| rule.contains("cargo *")), "{card:?}");
    world.decide("2", Verdict::Always);
    assert_eq!(world.sent(), json!({ "reply": "always" }));
    world.ask("approval", "3", request(json!({})));
    world.decide("3", Verdict::HandBack);
    assert_eq!(world.relay.answered().last().expect("answer").reply, Reply::HandBack);
}

#[test]
fn a_question_is_answered_with_the_picked_labels() {
    let mut world = World::new();
    let options = json!([{ "label": "A", "description": "" }, { "label": "B", "description": "" }]);
    let questions = json!([{ "question": "哪个", "header": "选", "multiSelect": false, "options": options }]);
    let asked = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": questions } });
    world.ask("ask", "1", request(asked));
    let card = world.cards().remove(0);
    assert_eq!((card.kind, card.questions[0].question.as_str()), (Kind::Question, "哪个"));
    world.relay.press(fuyu_system_relay::Shown::new(card.id.clone(), card.digest.clone()));
    world.decide_with("1", Verdict::Answers, |said| {
        said.answers.insert("哪个".into(), "B".into());
    });
    assert_eq!(world.sent(), json!({ "answers": [["B"]] }));
}

#[test]
fn always_is_offered_only_when_every_rule_can_be_listed() {
    let mut world = World::new();
    let rules = json!([{ "toolName": "Bash", "ruleContent": "ls *" }, { "toolName": "Bash", "ruleContent": "a\nb" }]);
    let suggested = json!([{ "type": "addRules", "behavior": "allow", "rules": rules }]);
    world.ask("approval", "1", request(json!({ "permission_suggestions": suggested })));
    let card = world.cards().remove(0);
    assert!(card.always.is_empty(), "{card:?}");
}

#[test]
fn with_the_switch_off_approvals_and_questions_get_no_word() {
    let mut world = World::new();
    world.rules(false);
    world.ask("approval", "1", request(json!({})));
    world.ask("ask", "2", request(json!({ "tool_name": "AskUserQuestion" })));
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|answer| answer.reply).collect();
    assert_eq!(replies, [Reply::Silent, Reply::Silent]);
    assert!(world.cards().is_empty());
}
