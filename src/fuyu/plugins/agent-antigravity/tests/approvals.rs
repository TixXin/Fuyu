mod support;

use agent_antigravity::cards::ALLOW_JSON;
use fuyu_contracts_ai::ai::{AiV1, Status as AiStatus};
use fuyu_contracts_agents::approvals::Verdict;
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_relay::{Asked, Gone, RelayV1, Reply, code};
use serde_json::json;
use support::{Builder, GEMINI, NOW, World};

fn ids(world: &World) -> Vec<String> {
    world.cards().into_iter().map(|card| card.id).collect()
}

#[test]
fn a_decision_reaches_antigravity_and_only_the_two_oldest_are_handed_over() {
    let mut world = World::strict();
    world.ask_cmd("1", "s1", "pnpm build");
    let card = world.cards().remove(0);
    assert_eq!((card.agent.as_str(), card.tool.as_str(), card.session.as_str()), ("antigravity", "run_command", "s1"));
    assert!(card.input.contains("pnpm build"), "{card:?}");
    world.decide("1", Verdict::Allow);
    assert_eq!(world.relay.answered()[0].reply, Reply::Answer(ALLOW_JSON.to_owned()));
    assert!(world.cards().is_empty());
    assert_eq!(world.answers(), [("1".into(), None)]);

    world.ask_cmd("2", "s2", "cargo clippy");
    world.ask_cmd("3", "s3", "npm publish");
    assert_eq!(ids(&world), ["2", "3"]);
    world.decide_with("2", Verdict::Deny, |said| said.message = "先跑单测".into());
    assert_eq!(world.relay.answered()[1].reply, Reply::Deny(Some("先跑单测".to_owned())));
    assert_eq!(ids(&world), ["3"]);
    world.decide("3", Verdict::HandBack);
    assert_eq!(world.relay.answered()[2].reply, Reply::HandBack);
    assert!(world.cards().is_empty());
}

#[test]
fn an_allow_nobody_pressed_or_the_program_refused_never_passes() {
    let mut world = World::strict();
    world.ask_cmd("1", "s1", "pnpm build");
    world.decide_with("1", Verdict::Allow, |_| {});
    world.relay.refuse(Some(code::NOT_USER));
    world.decide("1", Verdict::Allow);
    assert!(world.relay.answered().is_empty());
    assert_eq!(world.answers(), [("1".into(), Some(code::NOT_USER.into())), ("1".into(), Some(code::NOT_USER.into()))]);
    assert_eq!(world.cards().len(), 1);

    world.relay.refuse(None);
    world.decide("1", Verdict::Deny);
    assert_eq!(world.relay.answered()[0].reply, Reply::Deny(Some("Denied on the Fuyu island".to_owned())));
}

#[test]
fn a_huge_command_is_handed_over_bounded() {
    let cases = [
        format!("echo start_{}_end", "x".repeat(17_000)),
        format!("{}rm -rf build", "echo line\n".repeat(405)),
        format!("python -c \"{}\"", "a".repeat(3_500_000)),
    ];
    for (idx, cmd) in cases.iter().enumerate() {
        let mut world = World::strict();
        world.ask_cmd(&format!("cut-{idx}"), "s1", cmd);
        let card = world.cards().remove(0);
        assert!(card.input.len() <= 64 * 1024, "case {idx}: {}", card.input.len());
        assert!(card.input.len() >= cmd.len().min(16_000), "case {idx}");
    }
}

#[test]
fn per_session_queue_and_concurrent_burst_and_gone_cleanup_work() {
    let mut world = World::strict();
    for i in 1..=15 {
        world.ask_cmd(&format!("same-{i}"), "s-same", &format!("npm publish --tag v{i}"));
    }
    world.ask_cmd("other-1", "s-other", "cargo publish");

    assert_eq!(world.fake.plugin().queue.active.len(), 2);
    assert_eq!(world.fake.plugin().queue.queued.len(), 14);
    assert_eq!(ids(&world), ["same-1", "other-1"]);

    assert_eq!(
        world.fake.emit(
            RelayV1::gone(),
            &Gone::new("same-1".to_owned()),
        ),
        1
    );
    assert_eq!(world.fake.plugin().queue.active[0].asked.id, "same-2");
    assert_eq!(world.fake.plugin().queue.queued.len(), 13);

    assert_eq!(
        world.fake.emit(
            RelayV1::gone(),
            &Gone::new("other-1".to_owned()),
        ),
        1
    );
    assert_eq!(world.fake.plugin().queue.active.len(), 1);
}

#[test]
fn unanswered_timeouts_and_stop_and_turbo_switch_follow_mode_policy() {
    let mut strict = World::strict();
    strict.ask_cmd("1", "s1", "pnpm build");
    strict.fake.pass(120_000);
    let due = Due::new("approval-deadline".to_owned(), 1, (NOW + 120_000) as i64, (NOW + 120_000) as i64).with_missed(false);
    strict.fake.emit(TimerV1::due(), &due);
    let Reply::Deny(Some(reason)) = &strict.relay.answered()[0].reply else {
        panic!("expected deny on strict 120s timeout");
    };
    assert!(reason.contains("nobody answered"));

    let mut triage = World::triage();
    triage.ask_cmd("2", "s2", "rm -rf dist");
    triage.fake.pass(120_000);
    triage.fake.emit(TimerV1::due(), &due);
    assert_eq!(triage.relay.answered()[0].reply, Reply::HandBack);

    let mut short_left = World::strict();
    let late_asked = Asked::new()
        .with_id("late-1".to_owned())
        .with_channel("approval".to_owned())
        .with_args(vec!["antigravity".to_owned()])
        .with_body(json!({
            "conversationId": "s3",
            "toolCall": { "name": "run_command", "args": { "CommandLine": "pnpm build" } }
        })
        .to_string())
        .with_digest("digest-late".to_owned())
        .with_arrived_ms(NOW - 125_000);
    short_left.fake.emit(RelayV1::asked(), &late_asked);
    assert!(short_left.cards().is_empty());
    let Reply::Deny(Some(unasked_msg)) = &short_left.relay.answered()[0].reply else {
        panic!("expected unasked deny when <20s left");
    };
    assert!(unasked_msg.contains("too many commands"));

    let mut stopping = World::triage();
    stopping.ask_cmd("stop-1", "s4", "rm -rf build");
    assert_eq!(stopping.cards().len(), 1);
    let _ = stopping.fake.stop();
    let Reply::Deny(Some(stop_msg)) = &stopping.relay.answered()[0].reply else {
        panic!("expected deny on plugin stop in triage");
    };
    assert!(stop_msg.contains("stopped or restarted"));

    let mut to_turbo = World::strict();
    to_turbo.ask_cmd("t-1", "s5", "pnpm build");
    to_turbo.set_setting("mode", "turbo");
    assert_eq!(to_turbo.relay.answered()[0].reply, Reply::HandBack);
    assert!(to_turbo.cards().is_empty());
}

#[test]
fn ai_triage_screens_commands_respects_cloud_switch_high_risk_and_timeout() {
    let mut no_ai = World::triage();
    assert!(no_ai.shows("还没配好模型"));
    no_ai.ask_cmd("1", "s1", "pnpm build");
    assert_eq!(no_ai.relay.answered()[0].reply, Reply::HandBack);
    assert!(no_ai.shows("AI 没答，未拦"));

    no_ai.ai.set_status(AiStatus::new().with_engine("cloud".to_owned()).with_ready(true).with_local(false));
    no_ai.fake.emit(AiV1::changed(), &());
    assert!(no_ai.shows("尚未打开「允许把命令发给云端模型」"));
    no_ai.ask_cmd("2", "s1", "pnpm build");
    assert_eq!(no_ai.ai.asked().len(), 0);
    assert_eq!(no_ai.relay.answered()[1].reply, Reply::HandBack);

    no_ai.set_setting("allowCloudAi", true);
    assert!(no_ai.shows("发给所选云端模型"));

    no_ai.ai.answer(&["LOW"]);
    no_ai.ask_cmd("3", "s1", "pnpm build");
    assert_eq!(no_ai.ai.asked().len(), 1);
    assert_eq!(no_ai.relay.answered()[2].reply, Reply::HandBack);
    assert!(no_ai.shows("AI：低风险"));

    no_ai.ai.answer(&["ALLOW"]);
    no_ai.ask_cmd("4", "s1", "mv a.txt b.txt");
    assert_eq!(no_ai.cards().len(), 1, "ALLOW must never pass, only LOW");
    no_ai.decide("4", Verdict::Deny);

    let asked_before = no_ai.ai.asked().len();
    no_ai.ask_cmd("5", "s2", "git push --force origin main");
    assert_eq!(no_ai.ai.asked().len(), asked_before, "high risk bypasses AI");
    assert_eq!(no_ai.cards().len(), 1);
}

#[test]
fn cli_rules_and_recent_memory_only_and_taken_notice_work() {
    let mut world = World::strict();
    world.fs.put(
        &format!("{GEMINI}/antigravity-cli/settings.json"),
        r#"{"permissions":{"allow":["command(cargo test)"]}}"#,
    );
    let cli_call = json!({
        "conversationId": "cli-1",
        "transcriptPath": format!("{GEMINI}/antigravity-cli/brain/cli-1/transcript.jsonl"),
        "toolCall": {
            "name": "run_command",
            "args": { "CommandLine": "cargo test --lib", "Cwd": "C:/work" }
        }
    });
    world.ask_raw("c1", "approval", cli_call);
    assert_eq!(world.relay.answered()[0].reply, Reply::HandBack);
    assert!(world.shows("没打扰"));

    for i in 0..8 {
        world.ask_cmd(&format!("r-{i}"), "s1", &format!("ls dir_{i}"));
    }
    assert_eq!(world.fake.plugin().recent.len(), 6);
    let saved = world.fake.stop();
    assert!(saved.get("recent").is_none());

    let taken_builder = Builder::new().with_gemini_dir();
    taken_builder.relay.hold_elsewhere();
    let mut taken_world = taken_builder.start();
    assert!(taken_world.about().taken);
    taken_world.ask_cmd("k1", "s1", "ls");
    assert!(!taken_world.about().taken);
}
