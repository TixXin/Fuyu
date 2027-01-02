mod support;

use fuyu_contracts_agents::{
    Status,
    harness::HarnessV1,
};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_relay::{RelayV1, Told};
use serde_json::json;
use support::{GEMINI, NOW, World};

#[test]
fn hooks_track_session_phases_models_prompts_and_notices() {
    let mut world = World::new();

    world.told_status(
        "start",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "SessionStart",
            "workspacePaths": ["file:///C:/work/fuyu"],
            "modelName": "gemini-3.8-flash-high"
        }),
    );
    assert_eq!(world.sessions().len(), 1);
    assert_eq!(world.sessions()[0].status, Status::Idle);

    world.told_status(
        "running",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "PreInvocation",
            "lastUserInput": "<ADDITIONAL_METADATA>meta</ADDITIONAL_METADATA><USER_REQUEST>修复登录按钮样式\n第二行</USER_REQUEST>",
            "modelName": "gemini-3.8-flash-high"
        }),
    );
    let session = world.session("conv-1");
    assert_eq!((session.status.clone(), session.title.as_str()), (Status::Working, "修复登录按钮样式"), "{session:?}");
    assert!(session.facts.iter().any(|fact| fact == "Gemini 3.8 Flash · high"), "{session:?}");

    world.told_status(
        "ask",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "PreToolUse",
            "toolCall": {
                "name": "ask_question",
                "args": { "questions": [{ "question": "用深色还是浅色？" }] }
            }
        }),
    );
    assert_eq!(world.session("conv-1").status, Status::Waiting);

    world.told_status(
        "answered",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "PostToolUse",
            "toolCall": { "name": "ask_question", "args": {} }
        }),
    );
    assert_eq!(world.sessions()[0].status, Status::Working);

    world.told_status(
        "stop",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "Stop",
            "last_assistant_message": "已经修好了。\n✓"
        }),
    );
    assert_eq!(world.sessions()[0].status, Status::Done);

    world.told_status(
        "stop",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "StopFailure"
        }),
    );
    assert_eq!(world.sessions()[0].status, Status::Failed);
}

#[test]
fn annotations_subagents_headless_cli_and_five_megabyte_transcript_tail_work() {
    let mut world = World::new();

    world.fs.put(
        &format!("{GEMINI}/antigravity/annotations/s-ann.pbtxt"),
        "title: \"\\344\\270\\255\\346\\226\\207\\x20Title\"\n",
    );
    let mut big_transcript = String::with_capacity(5 * 1024 * 1024 + 4096);
    big_transcript.push_str(r#"{"type":"USER_INPUT","content":"ignored head","created_at":"2027-01-15T07:55:00Z"}"#);
    big_transcript.push('\n');
    let filler_line = format!(
        "{{\"type\":\"TOOL_OUTPUT\",\"content\":\"{}\"}}\n",
        "x".repeat(4000)
    );
    while big_transcript.len() < 5 * 1024 * 1024 {
        big_transcript.push_str(&filler_line);
    }
    big_transcript.push_str(r#"{"type":"CHECKPOINT"}"#);
    big_transcript.push('\n');
    big_transcript.push_str(
        r#"{"type":"USER_INPUT","content":"<USER_REQUEST>最新一轮</USER_REQUEST>","created_at":"2027-01-15T07:59:30Z"}"#,
    );
    big_transcript.push('\n');
    big_transcript.push_str(
        r#"{"type":"PLANNER_RESPONSE","model":"gemini-3-pro","input_tokens":200000,"cache_read_tokens":62144,"content":"正在等后台编译完成\n⋯"}"#,
    );
    big_transcript.push('\n');

    let tp = format!("{GEMINI}/antigravity/brain/s-ann/.system_generated/logs/transcript.jsonl");
    world.fs.put(&tp, big_transcript);

    world.told_status(
        "stop",
        json!({
            "conversationId": "s-ann",
            "hookEventName": "Stop",
            "cwd": "C:/work/proj",
            "transcriptPath": format!("{GEMINI}/antigravity/brain/s-ann/.system_generated/logs/transcript_full.jsonl")
        }),
    );

    let s = &world.sessions()[0];
    assert_eq!(s.title, "中文 Title");
    assert_eq!(s.status, Status::Working, "background ⋯ marker keeps Working");
    assert_eq!(s.turn_ms, 1_799_999_970_000);
    let session = world.session("s-ann");
    assert_eq!(session.context_used * 4, session.context_window, "{session:?}");

    world.fake.pass(11 * 60_000);
    world.fake.emit(
        TimerV1::due(),
        &Due::new("stale".to_owned(), 1, 0, 0).with_missed(false),
    );
    assert_eq!(world.sessions()[0].status, Status::Done);

    world.fs.put(
        &format!("{GEMINI}/antigravity/annotations/s-arch.pbtxt"),
        "title: \"Old\"\narchived: true\n",
    );
    world.told_status(
        "start",
        json!({
            "conversationId": "s-arch",
            "cwd": "C:/work/proj",
            "transcriptPath": format!("{GEMINI}/antigravity/brain/s-arch/logs/transcript.jsonl")
        }),
    );
    assert!(!world.sessions().iter().any(|x| x.id == "s-arch"));

    let sub_tp = format!("{GEMINI}/antigravity/brain/s-sub/logs/transcript.jsonl");
    world.fs.put(&sub_tp, "{\"type\":\"SYSTEM_MESSAGE\",\"content\":\"subagent\"}\n");
    world.told_status(
        "start",
        json!({
            "conversationId": "s-sub",
            "cwd": "C:/work/proj",
            "transcriptPath": sub_tp
        }),
    );
    assert!(!world.sessions().iter().any(|x| x.id == "s-sub"));

    world.told_status(
        "start",
        json!({
            "conversationId": "s-headless",
            "transcriptPath": format!("{GEMINI}/antigravity-cli/brain/s-headless/logs/transcript.jsonl")
        }),
    );
    assert!(!world.sessions().iter().any(|x| x.id == "s-headless"));

    world.told_statusline(json!({
        "conversation_id": "s-ann",
        "context_window": {
            "context_window_size": 1_000_000,
            "current_usage": {
                "input_tokens": 800_000,
                "cache_read_input_tokens": 80_000
            }
        }
    }));
    let session = world.session("s-ann");
    assert_eq!((session.context_used, session.context_window), (880_000, 1_000_000));
}

#[test]
fn five_thousand_session_updates_stay_bounded_and_are_put_again_when_wanted() {
    let mut world = World::new();
    for i in 0..5_000 {
        let told = Told::new()
            .with_channel("status".to_owned())
            .with_args(vec!["antigravity".to_owned(), "start".to_owned()])
            .with_body(json!({
                "conversationId": format!("s-{}", i % 45),
                "cwd": "C:/work/batch",
                "lastUserInput": format!("Task number {i}")
            })
            .to_string())
            .with_arrived_ms(0);
        world.fake.emit(RelayV1::told(), &told);
    }
    assert_eq!(world.sessions().len(), 45);

    let puts_before = world.harness.puts.lock().expect("puts").len();
    world.fake.emit(HarnessV1::wanted(), &());
    assert_eq!(world.harness.puts.lock().expect("puts").len(), puts_before + 1);
}

#[test]
fn a_desktop_transcript_names_its_app_and_an_hour_old_wait_in_orca_is_stale() {
    let mut world = World::new();
    world.told_status(
        "stop",
        json!({
            "conversationId": "desk-1",
            "hookEventName": "Stop",
            "cwd": "C:/work/app",
            "lastUserInput": "Check desktop jump",
            "last_assistant_message": "All set\n✓",
            "transcriptPath": format!("{GEMINI}/antigravity/brain/desk-1/logs/transcript.jsonl")
        }),
    );
    let session = world.session("desk-1");
    assert_eq!((session.apps.first().map(String::as_str), session.reply_end.as_str()), (Some("antigravity"), "All set"), "{session:?}");

    let mut orca = World::new();
    let mut env = std::collections::BTreeMap::new();
    env.insert("ORCA_PANE_KEY".to_owned(), "pane-1".to_owned());
    let told = Told::new()
        .with_channel("status".to_owned())
        .with_args(vec!["antigravity".to_owned(), "ask".to_owned()])
        .with_body(json!({ "conversationId": "orca-1", "cwd": "C:/work/orca" }).to_string())
        .with_arrived_ms(NOW)
        .with_env(env);
    orca.fake.emit(RelayV1::told(), &told);
    assert!(!orca.sessions()[0].stale);
    orca.fake.pass(60 * 60_000);
    orca.fake.emit(
        TimerV1::due(),
        &Due::new("stale".to_owned(), 2, 0, 0).with_missed(false),
    );
    assert!(orca.sessions()[0].stale);
}

#[test]
fn the_pace_is_told_while_it_works_and_leaves_out_the_users_pauses() {
    let mut world = World::new();
    let tp = format!("{GEMINI}/antigravity/brain/s-pace/.system_generated/logs/transcript.jsonl");
    let lines = [
        json!({ "type": "USER_INPUT", "content": "go", "created_at": "2027-01-15T07:00:00Z" }),
        json!({ "type": "PLANNER_RESPONSE", "output_tokens": 900, "created_at": "2027-01-15T07:00:01Z" }),
        json!({ "type": "USER_INPUT", "content": "more", "created_at": "2027-01-15T07:59:00Z" }),
        json!({ "type": "PLANNER_RESPONSE", "output_tokens": 1_000, "created_at": "2027-01-15T07:59:10Z" }),
        json!({ "type": "GENERIC", "created_at": "2027-01-15T07:59:20Z" }),
        json!({ "type": "PLANNER_RESPONSE", "output_tokens": 50, "created_at": "2027-01-15T07:59:30Z" }),
    ];
    world.fs.put(&tp, lines.map(|line| line.to_string()).join("\n") + "\n");
    world.told_status(
        "running",
        json!({ "conversationId": "s-pace", "hookEventName": "PreInvocation", "cwd": "C:/work/proj", "transcriptPath": tp }),
    );
    let session = world.session("s-pace");
    assert_eq!(session.speed, 100, "{session:?}");
    assert_eq!(session.status, Status::Working);
}

fn time_passes(world: &mut World, ms: u64) {
    world.fake.pass(ms);
    world.fake.emit(TimerV1::due(), &Due::new("stale".to_owned(), 2, 0, 0).with_missed(false));
}

#[test]
fn a_turn_that_was_cut_off_stops_and_a_silent_one_is_called_so() {
    for (last, after_two, after_ten) in [
        (json!({ "type": "PLANNER_RESPONSE", "status": "CANCELED", "created_at": "2027-01-15T08:00:00Z" }), (Status::Idle, false), (Status::Idle, false)),
        (json!({ "type": "GENERIC", "status": "RUNNING", "created_at": "2027-01-15T08:00:00Z" }), (Status::Working, false), (Status::Working, true)),
    ] {
        let mut world = World::new();
        let tp = format!("{GEMINI}/antigravity-cli/brain/s-cut/.system_generated/logs/transcript.jsonl");
        world.told_status("running", json!({ "conversationId": "s-cut", "hookEventName": "PreInvocation", "cwd": "C:/work/proj", "transcriptPath": tp }));
        world.fs.put(&tp, last.to_string() + "\n");
        time_passes(&mut world, 60_000);
        assert_eq!(world.session("s-cut").status, Status::Working);
        time_passes(&mut world, 60_000);
        let session = world.session("s-cut");
        assert_eq!((session.status, session.stale), after_two);
        time_passes(&mut world, 8 * 60_000);
        let session = world.session("s-cut");
        assert_eq!((session.status, session.stale), after_ten);
    }
}

#[test]
fn a_record_that_grows_without_a_hook_is_not_silent() {
    let mut world = World::new();
    let tp = format!("{GEMINI}/antigravity-cli/brain/s-long/.system_generated/logs/transcript.jsonl");
    world.told_status("running", json!({ "conversationId": "s-long", "hookEventName": "PreInvocation", "cwd": "C:/work/proj", "transcriptPath": tp }));
    world.fs.put(&tp, json!({ "type": "GENERIC", "created_at": "2027-01-15T08:09:00Z" }).to_string() + "\n");
    time_passes(&mut world, 10 * 60_000);
    let session = world.session("s-long");
    assert_eq!((session.status, session.stale, session.updated_ms), (Status::Working, false, NOW + 9 * 60_000));
}

#[test]
fn the_time_of_a_turn_runs_through_its_model_calls_and_starts_over_with_the_next() {
    let mut world = World::new();
    let body = |event: &str| json!({ "conversationId": "s-turn", "hookEventName": event, "cwd": "C:/work/proj" });
    world.told_status("running", body("PreInvocation"));
    world.fake.pass(60_000);
    world.told_status("running", body("PreInvocation"));
    assert_eq!(world.session("s-turn").turn_ms, NOW);
    world.told_status("stop", json!({ "conversationId": "s-turn", "hookEventName": "Stop", "cwd": "C:/work/proj", "last_assistant_message": "好了\n✓" }));
    world.fake.pass(60_000);
    world.told_status("running", body("PreInvocation"));
    assert_eq!(world.session("s-turn").turn_ms, NOW + 120_000);
}
