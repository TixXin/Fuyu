mod support;

use fuyu_contracts_agents::approvals::{Approval, Decide, Kind, Verdict};
use fuyu_contracts_agents::harness::{Answered, HarnessV1};
use fuyu_system_relay::Reply;
use serde_json::json;
use support::{World, tool};

fn told<T: serde::de::DeserializeOwned>(world: &World, method: &str) -> Vec<T> {
    let calls = world.fake.calls().iter().filter(|call| call.service == "agents.harness/v1" && call.method == method);
    calls.map(|call| serde_json::from_value(call.body.clone()).expect("body")).collect()
}

fn cards(world: &World) -> Vec<Approval> {
    told::<fuyu_contracts_agents::harness::Approvals>(world, "approvals").pop().map(|r| r.approvals).unwrap_or_default()
}

fn answers(world: &World) -> Vec<(String, Option<String>)> {
    told::<Answered>(world, "answered").into_iter().map(|one| (one.id, one.failure)).collect()
}

fn decide(world: &mut World, id: &str, verdict: Verdict, extra: impl FnOnce(&mut Decide)) {
    let mut decide = Decide::new(id.into(), format!("digest-{id}"), verdict);
    extra(&mut decide);
    assert_eq!(world.fake.emit(HarnessV1::decide(), &decide), 1);
}

fn asks_bash(world: &mut World, id: &str) {
    let body = tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" }));
    world.ask(id, "approval", body);
}

#[test]
fn a_waiting_card_is_handed_over_and_a_refusal_from_elsewhere_reaches_the_agent() {
    let mut world = World::new(None);
    asks_bash(&mut world, "1");
    let card = cards(&world).remove(0);
    assert_eq!((card.id.as_str(), card.digest.as_str(), card.session.as_str()), ("1", "digest-1", "s"));
    assert_eq!((card.kind, card.tool.as_str(), card.can_decide), (Kind::Tool, "Bash", true));
    assert_eq!(serde_json::from_str::<serde_json::Value>(&card.input).expect("json"), json!({ "command": "ls" }));
    decide(&mut world, "1", Verdict::Deny, |said| said.message = "别跑".into());
    let answered = world.relay.answered();
    assert_eq!(answered.iter().map(|one| one.reply.clone()).collect::<Vec<_>>(), [Reply::Deny(Some("别跑".into()))]);
    assert_eq!(answers(&world), [("1".into(), None)]);
    assert!(cards(&world).is_empty());
}

#[test]
fn an_allow_from_elsewhere_is_refused_and_the_card_stays() {
    let mut world = World::new(None);
    asks_bash(&mut world, "1");
    decide(&mut world, "1", Verdict::Allow, |_| {});
    decide(&mut world, "1", Verdict::Allow, |said| said.digest = "old".into());
    decide(&mut world, "2", Verdict::Deny, |_| {});
    assert!(world.relay.answered().is_empty());
    assert_eq!(answers(&world), [("1".into(), Some("not-user".into())), ("1".into(), Some("changed".into()))]);
    assert_eq!(cards(&world).len(), 1);
    assert!(!world.shows("没有送出去"));
}

#[test]
fn a_question_is_answered_with_words_and_not_allowed() {
    let mut world = World::new(None);
    world.relay.choose();
    let input = json!({ "questions": [{ "question": "好吗？", "header": "确认", "options": [{ "label": "好" }] }] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    let card = cards(&world).remove(0);
    assert_eq!((card.kind, card.questions[0].options[0].label.as_str()), (Kind::Question, "好"));
    decide(&mut world, "1", Verdict::Allow, |_| {});
    decide(&mut world, "1", Verdict::Answers, |said| {
        said.answers.insert("好吗？".into(), "好".into());
    });
    assert_eq!(answers(&world), [("1".into(), Some("unsupported".into())), ("1".into(), None)]);
    let Some(Reply::Answer(text)) = world.relay.answered().pop().map(|one| one.reply) else { panic!("no answer") };
    assert!(text.contains("\"好吗？\":\"好\""), "{text}");
}

#[test]
fn words_from_elsewhere_do_not_stay_on_the_card() {
    let mut world = World::new(None);
    let input = json!({ "questions": [{ "question": "好吗？", "options": [{ "label": "好" }] }] });
    world.ask("1", "ask", tool("s", "PreToolUse", "AskUserQuestion", input));
    let before = format!("{:?}", world.card());
    decide(&mut world, "1", Verdict::Answers, |said| {
        said.answers.insert("好吗？".into(), "远处填的字".into());
    });
    assert_eq!(answers(&world), [("1".into(), Some("not-user".into()))]);
    let after = format!("{:?}", world.card());
    assert!(before.contains("好吗？") && !after.contains("远处填的字"), "{after}");
}

#[test]
fn who_allowed_it_from_a_phone_is_said_on_the_computer() {
    let mut world = World::new(None);
    world.relay.choose();
    asks_bash(&mut world, "1");
    decide(&mut world, "1", Verdict::Allow, |_| {});
    assert!(world.fake.banner("jump").is_none());
    asks_bash(&mut world, "2");
    decide(&mut world, "2", Verdict::Allow, |said| said.phone = "One (AB-CD)".into());
    let replies: Vec<Reply> = world.relay.answered().into_iter().map(|one| one.reply).collect();
    assert_eq!(replies, [Reply::Allow, Reply::Allow]);
    assert_eq!(world.fake.banner("jump").expect("a banner").title, "「One (AB-CD)」允许了 Bash");
}
