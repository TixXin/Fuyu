mod support;

use fuyu_contracts_agents::{
    Status,
    harness::HarnessV1,
    jump::{Landed, Reach, Why},
};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_desktop::windows::{Bounds, Window, WindowsV1};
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
    assert_eq!(world.harness.latest().len(), 1);
    assert_eq!(world.harness.latest()[0].status, Status::Idle);

    world.told_status(
        "running",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "PreInvocation",
            "lastUserInput": "<ADDITIONAL_METADATA>meta</ADDITIONAL_METADATA><USER_REQUEST>修复登录按钮样式\n第二行</USER_REQUEST>",
            "modelName": "gemini-3.8-flash-high"
        }),
    );
    assert_eq!(
        world.fake.trail("status").expect("trail").text,
        "Antigravity 工作中 1"
    );
    let rows = world.rows().join(" | ");
    assert!(rows.contains("修复登录按钮样式"), "{rows}");
    assert!(rows.contains("Gemini 3.8 Flash · high"), "{rows}");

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
    assert_eq!(
        world.fake.trail("status").expect("trail").text,
        "Antigravity 等你回答"
    );
    assert_eq!(
        world.fake.banner("notice").map(|b| (b.title, b.body)),
        Some(("Antigravity 在等你回答".to_owned(), "修复登录按钮样式".to_owned()))
    );

    world.told_status(
        "answered",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "PostToolUse",
            "toolCall": { "name": "ask_question", "args": {} }
        }),
    );
    assert_eq!(world.harness.latest()[0].status, Status::Working);

    world.told_status(
        "stop",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "Stop",
            "last_assistant_message": "已经修好了。\n✓"
        }),
    );
    assert!(world.fake.trail("status").is_none());
    assert_eq!(world.harness.latest()[0].status, Status::Done);
    assert_eq!(
        world.fake.banner("notice").map(|b| b.title),
        Some("Antigravity 做完了".to_owned())
    );

    world.told_status(
        "stop",
        json!({
            "conversationId": "conv-1",
            "hookEventName": "StopFailure"
        }),
    );
    assert_eq!(world.harness.latest()[0].status, Status::Failed);
    assert_eq!(
        world.fake.banner("notice").map(|b| b.title),
        Some("Antigravity 出错了".to_owned())
    );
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

    let s = &world.harness.latest()[0];
    assert_eq!(s.title, "中文 Title");
    assert_eq!(s.status, Status::Working, "background ⋯ marker keeps Working");
    assert_eq!(s.turn_ms, 1_799_999_970_000);
    let rows = world.rows().join(" | ");
    assert!(rows.contains("上下文 25%"), "{rows}");

    world.fake.pass(11 * 60_000);
    world.fake.emit(
        TimerV1::due(),
        &Due {
            id: "stale".to_owned(),
            seq: 1,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert_eq!(world.harness.latest()[0].status, Status::Done);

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
    assert!(!world.harness.latest().iter().any(|x| x.id == "s-arch"));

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
    assert!(!world.harness.latest().iter().any(|x| x.id == "s-sub"));

    world.told_status(
        "start",
        json!({
            "conversationId": "s-headless",
            "transcriptPath": format!("{GEMINI}/antigravity-cli/brain/s-headless/logs/transcript.jsonl")
        }),
    );
    assert!(!world.harness.latest().iter().any(|x| x.id == "s-headless"));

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
    assert!(world.rows().join(" | ").contains("上下文 88%"));
}

#[test]
fn five_thousand_session_updates_stay_bounded_and_virtual_list_paginates() {
    let mut world = World::new();
    for i in 0..5_000 {
        let told = Told {
            channel: "status".to_owned(),
            args: vec!["antigravity".to_owned(), "start".to_owned()],
            body: json!({
                "conversationId": format!("s-{}", i % 45),
                "cwd": "C:/work/batch",
                "lastUserInput": format!("Task number {i}")
            })
            .to_string(),
            arrived_ms: 0,
            ..Told::default()
        };
        world.fake.emit(RelayV1::told(), &told);
    }
    let page = world.page();
    assert_eq!(world.fake.rows(&page, "sessions", 0, 10).len(), 10);
    assert_eq!(world.fake.rows(&page, "sessions", 20, 35).len(), 15);

    let puts_before = world.harness.puts.lock().expect("puts").len();
    world.fake.emit(HarnessV1::wanted(), &());
    assert_eq!(world.harness.puts.lock().expect("puts").len(), puts_before + 1);
}

#[test]
fn jump_prefers_desktop_app_for_desktop_transcripts_and_front_window_clears_unseen() {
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
    assert!(world.rows().join(" | ").contains("没看"));

    world.terminals.answer(Landed {
        reach: Reach::Window,
        why: None,
        extension: String::new(),
        ..Landed::default()
    });
    world.click("跳过去");

    let jumped = world.terminals.jumped();
    assert_eq!(jumped.len(), 1);
    assert_eq!(jumped[0].apps[0], "antigravity");
    assert_eq!(jumped[0].reply, "All set");
    assert!(!world.rows().join(" | ").contains("没看"));
    assert_eq!(world.harness.seen_ids(), vec!["desk-1".to_owned()]);
    assert!(world.shows("已切到窗口"));

    world.told_status(
        "stop",
        json!({
            "conversationId": "desk-1",
            "hookEventName": "Stop",
            "last_assistant_message": "Need input?"
        }),
    );
    assert!(world.fake.plugin().unseen.contains("desk-1"));

    world.terminals.set_front(vec!["desk-1".to_owned()]);
    world.fake.emit(
        WindowsV1::front(),
        &Some(Window {
            id: 42,
            title: String::new(),
            app: None,
            pid: 100,
            bounds: Bounds::default(),
            minimized: false,
            maximized: false,
        }),
    );
    assert!(!world.fake.plugin().unseen.contains("desk-1"));

    world.terminals.answer(Landed {
        reach: Reach::Nowhere,
        why: Some(Why::NotRunning),
        extension: String::new(),
        ..Landed::default()
    });
    world.click("跳过去");
    assert!(world.shows("应用没开着"));

    let mut orca = World::new();
    let mut env = std::collections::BTreeMap::new();
    env.insert("ORCA_PANE_KEY".to_owned(), "pane-1".to_owned());
    let told = Told {
        channel: "status".to_owned(),
        args: vec!["antigravity".to_owned(), "ask".to_owned()],
        body: json!({ "conversationId": "orca-1", "cwd": "C:/work/orca" }).to_string(),
        arrived_ms: NOW,
        env,
        ..Told::default()
    };
    orca.fake.emit(RelayV1::told(), &told);
    assert!(!orca.harness.latest()[0].stale);
    orca.fake.pass(60 * 60_000);
    orca.fake.emit(
        TimerV1::due(),
        &Due {
            id: "stale".to_owned(),
            seq: 2,
            due_ms: 0,
            fired_ms: 0,
            missed: false,
        },
    );
    assert!(orca.harness.latest()[0].stale);
}
