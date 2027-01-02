mod support;

use fuyu_contracts_agents::Status;
use fuyu_contracts_agents::approvals::Verdict;
use fuyu_plugin::Texts;
use fuyu_plugin::fake::assert_texts;
use fuyu_system_relay::{Reply, code};
use serde_json::json;
use support::{World, fakes, request};

#[test]
fn texts_match() {
    assert_texts(Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") });
}

#[test]
fn hooks_make_the_session_list_and_a_turn_ends() {
    let mut world = World::new(None);
    world.says("SessionStart", json!({ "source": "startup" }));
    world.says("UserPromptSubmit", json!({ "prompt": "修一下登录\n细节" }));
    let session = world.session("s");
    assert_eq!((session.agent.as_str(), session.title.as_str(), session.status.clone()), ("codex", "修一下登录", Status::Working));
    world.says("Stop", json!({ "last_assistant_message": "好了" }));
    assert_eq!(world.session("s").status, Status::Done);
}

#[test]
fn a_tool_result_that_arrives_late_does_not_reopen_a_finished_turn() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Stop", json!({}));
    world.says("PostToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }));
    assert_eq!(world.session("s").status, Status::Done);
}

#[test]
fn an_interrupted_turn_stops_working_and_hands_its_card_back() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.ask("1", request("Bash", json!({ "command": "rm x" })));
    world.says("Interrupt", json!({}));
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
    assert!(world.cards().is_empty());
    assert_eq!(world.session("s").status, Status::Idle);
}

#[test]
fn an_approval_says_the_command_and_why_and_allow_goes_back() {
    let mut world = World::new(None);
    world.ask("1", request("Bash", json!({ "command": "cargo publish", "description": "需要联网" })));
    assert_eq!(world.session("s").status, Status::Waiting);
    let card = world.cards().remove(0);
    assert_eq!((card.tool.as_str(), card.reason.as_str()), ("Bash", "需要联网"));
    assert!(card.input.contains("cargo publish") && card.always.is_empty(), "{card:?}");
    world.decide_with("1", Verdict::Allow, |_| {});
    assert!(world.relay.answered().is_empty(), "nobody pressed");
    world.decide("1", Verdict::Allow);
    let answered = world.relay.answered();
    assert_eq!((answered[0].reply.clone(), answered[0].digest.as_str()), (Reply::Allow, "digest-1"));
    assert!(world.cards().is_empty());
}

#[test]
fn a_patch_is_handed_over_as_written() {
    let mut world = World::new(None);
    let patch = "*** Begin Patch\n*** Update File: a.rs\n-one\n+two\n*** End Patch";
    world.ask("1", request("apply_patch", json!({ "command": patch })));
    let card = world.cards().remove(0);
    let input: serde_json::Value = serde_json::from_str(&card.input).expect("json");
    assert_eq!((card.tool.as_str(), input["command"].as_str()), ("apply_patch", Some(patch)));
}

#[test]
fn an_allow_that_is_not_taken_keeps_the_card() {
    let mut world = World::new(None);
    world.ask("1", request("Bash", json!({ "command": "ls" })));
    world.relay.refuse(Some(code::NOT_USER));
    world.decide("1", Verdict::Allow);
    assert_eq!(world.answers(), [("1".into(), Some(code::NOT_USER.to_owned()))]);
    assert_eq!(world.cards().len(), 1);
}

#[test]
fn hooks_another_plugin_holds_are_said_out_loud() {
    let (relay, fs) = fakes(None);
    relay.hold_elsewhere();
    let world = World::on(relay, fs, None);
    assert!(world.about().taken);
}

#[test]
fn reply_markers_set_your_turn_or_keep_working() {
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走" }));
    world.says("Stop", json!({ "last_assistant_message": "后台构建中\r\n⋯\u{FE0E}\r\n" }));
    assert_eq!(world.session("s").status, Status::Working);
    assert!(!world.session("s").your_turn);

    world.says("Stop", json!({ "last_assistant_message": "要继续吗？\n\n↩" }));
    assert_eq!(world.session("s").status, Status::Done);
    assert!(world.session("s").your_turn);

    world.says("UserPromptSubmit", json!({ "prompt": "继续" }));
    assert!(!world.session("s").your_turn);
    world.says("Stop", json!({ "last_assistant_message": "完工\n✓" }));
    assert_eq!(world.session("s").status, Status::Done);
    assert!(!world.session("s").your_turn);
}

#[test]
fn the_record_tells_the_model_pace_and_context_while_it_works_and_after() {
    const RECORD: &str = "C:/home/.codex/sessions/2027/01/02/rollout-s.jsonl";
    let line = |second: u32, kind: &str, payload: serde_json::Value| json!({ "timestamp": format!("2027-01-02T07:42:{second:02}.000Z"), "type": kind, "payload": payload }).to_string();
    let answer = |second: u32, input: u64| {
        let usage = json!({ "input_tokens": input, "output_tokens": 400 });
        let info = json!({ "last_token_usage": usage, "model_context_window": 800_000 });
        line(second, "token_usage_record", json!({ "model": "gpt-6.3-astra", "usage": usage })) + "\n" + &line(second, "event_msg", json!({ "type": "token_count", "info": info }))
    };
    let mut world = World::new(None);
    world.says("UserPromptSubmit", json!({ "prompt": "走", "transcript_path": RECORD }));
    assert!(world.session("s").facts.is_empty());
    let begun = [line(0, "event_msg", json!({ "type": "task_started" })), line(0, "turn_context", json!({ "model": "gpt-6.3-astra", "effort": "high" })), answer(10, 80_000)];
    world.fs.put(RECORD, begun.join("\n"));
    world.says("PostToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "transcript_path": RECORD }));
    let session = world.session("s");
    assert_eq!((session.status, session.speed, session.context_used, session.context_window), (Status::Working, 40, 80_000, 800_000));
    assert_eq!(session.facts, ["GPT-6.3 Astra · high"]);
    world.fs.put(RECORD, [answer(20, 90_000), answer(40, 160_000)].join("\n"));
    world.says("Stop", json!({ "last_assistant_message": "好了", "transcript_path": RECORD }));
    let session = world.session("s");
    assert_eq!((session.status, session.speed, session.context_used), (Status::Done, 20, 160_000));
    assert_eq!(session.facts, ["GPT-6.3 Astra · high"]);
}
