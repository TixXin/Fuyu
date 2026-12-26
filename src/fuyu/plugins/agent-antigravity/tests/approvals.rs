mod support;

use agent_antigravity::cards::ALLOW_JSON;
use fuyu_contracts_ai::ai::{AiV1, Status as AiStatus};
use fuyu_plugin::{Closed, Surface, api::Point};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_relay::{Asked, Gone, RelayV1, Reply, code};
use serde_json::json;
use support::{Builder, GEMINI, NOW, World};

#[test]
fn user_click_seals_allow_while_deny_and_handback_and_banner_slots_follow_rules() {
    let mut world = World::strict();
    world.ask_cmd("1", "s1", "pnpm build");

    let (slot, banner) = world.active_banner().expect("banner");
    assert_eq!(slot, "approval");
    assert_eq!(banner.body, "pnpm build");
    let keys: Vec<(&str, &str, u32, bool)> = banner
        .buttons
        .iter()
        .map(|b| (b.label.as_str(), b.shortcut.as_str(), b.delay_ms, b.after_reading))
        .collect();
    assert_eq!(
        keys,
        [
            ("拒绝", "Ctrl+Alt+N", 500, false),
            ("允许", "Ctrl+Alt+Y", 500, true),
            ("交回 Antigravity", "Ctrl+Alt+E", 0, false),
        ]
    );

    world.press_banner("approval", "允许");
    assert_eq!(
        world.relay.answered()[0].reply,
        Reply::Answer(ALLOW_JSON.to_owned())
    );
    assert!(world.active_banner().is_none());

    world.ask_cmd("2", "s2", "cargo clippy");
    world.ask_cmd("3", "s3", "npm publish");
    assert_eq!(
        world.banner("approval-next").map(|b| b.body),
        Some("cargo clippy · 还有 1 个".to_owned())
    );
    let banner_surface = Surface::new(Point::Banner, "approval-next");
    world.fake.submit(&banner_surface, "feedback-2", "先跑单测");
    world.press_banner("approval-next", "拒绝");
    assert_eq!(
        world.relay.answered()[1].reply,
        Reply::Deny(Some("先跑单测".to_owned()))
    );

    assert_eq!(
        world.banner("approval").map(|b| b.body),
        Some("npm publish".to_owned())
    );
    world.fake.close_banner("approval", Closed::Withdrawn);
    assert_eq!(world.relay.answered().len(), 2);

    world.ask_cmd("4", "s4", "git push");
    world.fake.close_banner("approval", Closed::Dismissed);
    assert_eq!(world.relay.answered()[2].reply, Reply::HandBack);
    assert_eq!(
        world.banner("approval-next").map(|b| b.body),
        Some("git push".to_owned())
    );
    world.fake.close_banner("approval-next", Closed::HandedBack);
    assert_eq!(world.relay.answered()[3].reply, Reply::HandBack);
}

#[test]
fn unsealed_or_refused_allow_never_passes_and_shows_explanation() {
    let mut world = World::strict();
    world.ask_cmd("1", "s1", "pnpm build");
    world.relay.refuse(Some(code::NOT_USER));
    world.click("允许");
    assert!(world.relay.answered().is_empty());
    assert!(world.shows("刚才点的和卡上现在的对不上"));
    assert!(world.active_banner().is_some());

    world.relay.refuse(None);
    world.click("拒绝");
    assert_eq!(
        world.relay.answered()[0].reply,
        Reply::Deny(Some("Denied on the Fuyu island".to_owned()))
    );
}

#[test]
fn truncated_and_four_megabyte_commands_omit_allow_and_escape_hidden_chars() {
    let cases = [
        format!("echo start_{}_end", "x".repeat(17_000)),
        format!("{}rm -rf build", "echo line\n".repeat(405)),
        format!("python -c \"{}\"", "a".repeat(3_500_000)),
    ];
    for (idx, cmd) in cases.iter().enumerate() {
        let mut world = World::strict();
        let id = format!("cut-{idx}");
        world.ask_cmd(&id, "s1", cmd);
        let (_, banner) = world.active_banner().expect("banner");
        let labels: Vec<&str> = banner.buttons.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["拒绝", "交回 Antigravity"], "case {idx}");
        assert!(world.shows("不提供岛上放行"), "case {idx}");
        assert!(!world.texts().iter().any(|t| t == "允许"), "case {idx}");
    }

    let mut bidi = World::strict();
    bidi.ask_cmd("b1", "s1", &format!("npm publish a\u{202e}b\n{}", ["echo ok"; 11].join("\n")));
    let tree_json = serde_json::to_string(&bidi.fake.render(&bidi.page())).expect("json");
    assert!(tree_json.contains(r"\u{202e}"), "{tree_json}");
    let scroll_pos = tree_json.find("往下滚").unwrap_or_else(|| panic!("no scroll warning in {tree_json}"));
    let code_pos = tree_json.find(r#""language":"bash""#).expect("code block");
    assert!(scroll_pos < code_pos);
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
    assert_eq!(
        world.banner("approval").map(|b| b.body),
        Some("npm publish --tag v1 · 还有 15 个".to_owned())
    );

    assert_eq!(
        world.fake.emit(
            RelayV1::gone(),
            &Gone {
                id: "same-1".to_owned()
            },
        ),
        1
    );
    assert_eq!(world.fake.plugin().queue.active[0].asked.id, "same-2");
    assert_eq!(world.fake.plugin().queue.queued.len(), 13);

    assert_eq!(
        world.fake.emit(
            RelayV1::gone(),
            &Gone {
                id: "other-1".to_owned()
            },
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
    let due = Due {
        id: "approval-deadline".to_owned(),
        seq: 1,
        due_ms: (NOW + 120_000) as i64,
        fired_ms: (NOW + 120_000) as i64,
        missed: false,
    };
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
    let late_asked = Asked {
        id: "late-1".to_owned(),
        channel: "approval".to_owned(),
        args: vec!["antigravity".to_owned()],
        body: json!({
            "conversationId": "s3",
            "toolCall": { "name": "run_command", "args": { "CommandLine": "pnpm build" } }
        })
        .to_string(),
        digest: "digest-late".to_owned(),
        arrived_ms: NOW - 125_000,
        ..Asked::default()
    };
    short_left.fake.emit(RelayV1::asked(), &late_asked);
    assert!(short_left.active_banner().is_none());
    let Reply::Deny(Some(unasked_msg)) = &short_left.relay.answered()[0].reply else {
        panic!("expected unasked deny when <20s left");
    };
    assert!(unasked_msg.contains("too many commands"));

    let mut stopping = World::triage();
    stopping.ask_cmd("stop-1", "s4", "rm -rf build");
    assert!(stopping.active_banner().is_some());
    let _ = stopping.fake.stop();
    let Reply::Deny(Some(stop_msg)) = &stopping.relay.answered()[0].reply else {
        panic!("expected deny on plugin stop in triage");
    };
    assert!(stop_msg.contains("stopped or restarted"));

    let mut to_turbo = World::strict();
    to_turbo.ask_cmd("t-1", "s5", "pnpm build");
    to_turbo.set_setting("mode", "turbo");
    assert_eq!(to_turbo.relay.answered()[0].reply, Reply::HandBack);
    assert!(to_turbo.active_banner().is_none());
}

#[test]
fn ai_triage_screens_commands_respects_cloud_switch_high_risk_and_timeout() {
    let mut no_ai = World::triage();
    assert!(no_ai.shows("还没配好模型"));
    no_ai.ask_cmd("1", "s1", "pnpm build");
    assert_eq!(no_ai.relay.answered()[0].reply, Reply::HandBack);
    assert!(no_ai.shows("AI 没答，未拦"));

    no_ai.ai.set_status(AiStatus {
        engine: "cloud".to_owned(),
        ready: true,
        local: false,
        ..AiStatus::default()
    });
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
    assert!(no_ai.active_banner().is_some(), "ALLOW must never pass, only LOW");
    no_ai.click("拒绝");

    let asked_before = no_ai.ai.asked().len();
    no_ai.ask_cmd("5", "s2", "git push --force origin main");
    assert_eq!(no_ai.ai.asked().len(), asked_before, "high risk bypasses AI");
    assert!(no_ai.active_banner().is_some());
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
    assert!(taken_world.shows("另一个插件接"));
    taken_world.ask_cmd("k1", "s1", "ls");
    assert!(!taken_world.shows("另一个插件接"));
}
