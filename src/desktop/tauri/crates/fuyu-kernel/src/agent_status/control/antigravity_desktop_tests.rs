use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::*;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fuyu-ag-desktop-{label}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn composer(url: &str, value: &str) -> ComposerView {
    ComposerView {
        front: true,
        web_url: Some(url.to_string()),
        role: Some("AXTextArea".to_string()),
        description: Some("Message input".to_string()),
        value: Some(value.to_string()),
    }
}

fn message(role: &str, text: &str) -> TranscriptMessage {
    TranscriptMessage {
        id: format!("{role}-1"),
        seq: 1,
        role: role.to_string(),
        blocks: vec![TranscriptBlock::Text { text: text.to_string() }],
        model: None,
        effort: None,
        timestamp: None,
    }
}

fn write_hook(agent_dir: &Path, filename: &str, session_id: &str, transcript: &Path, cwd: Option<&str>) {
    let saved = agent_dir.join("agent-antigravity");
    fs::create_dir_all(&saved).unwrap();
    let payload = serde_json::json!({
        "conversationId": session_id,
        "transcriptPath": transcript.to_string_lossy(),
        "cwd": cwd,
    });
    fs::write(saved.join(filename), payload.to_string()).unwrap();
}

fn write_transcript(path: &Path, lines: &[serde_json::Value]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let body = lines.iter().map(serde_json::Value::to_string).collect::<Vec<_>>().join("\n");
    fs::write(path, format!("{body}\n")).unwrap();
}

#[test]
fn types_only_when_the_open_conversation_url_matches_the_session() {
    let id = "48d17611-4c81-4c5d-bbc9-10517e4400e8";
    assert_eq!(
        check_composer(&composer(&format!("http://127.0.0.1:41234/c/{id}?project=Fuyu"), ""), id),
        Ok(())
    );
    assert_eq!(check_composer(&composer(&format!("/c/{id}"), ""), id), Ok(()));
    assert_eq!(
        check_composer(&composer("http://127.0.0.1:41234/c/other-session?project=Fuyu", ""), id),
        Err("WRONG_SESSION")
    );
    assert_eq!(
        check_composer(&composer(&format!("http://127.0.0.1:41234/c/{id}2"), ""), id),
        Err("WRONG_SESSION")
    );
    assert_eq!(
        check_composer(&ComposerView { web_url: None, ..composer("/c/x", "") }, id),
        Err("WRONG_SESSION")
    );
}

#[test]
fn refuses_when_antigravity_is_behind_or_focus_is_not_the_message_input() {
    let id = "conv-1";
    let back = ComposerView { front: false, ..composer("/c/conv-1", "") };
    assert_eq!(check_composer(&back, id), Err("NOT_FRONT"));

    let search = ComposerView {
        role: Some("AXTextField".to_string()),
        description: Some("Search".to_string()),
        ..composer("/c/conv-1", "")
    };
    assert_eq!(check_composer(&search, id), Err("NOT_IN_INPUT"));

    let other_area = ComposerView {
        description: Some("Notes".to_string()),
        ..composer("/c/conv-1", "")
    };
    assert_eq!(check_composer(&other_area, id), Err("NOT_IN_INPUT"));

    assert_eq!(check_composer(&ComposerView { front: true, ..ComposerView::default() }, id), Err("NOT_IN_INPUT"));
}

#[test]
fn a_draft_blocks_typing_and_paste_must_land_in_the_message_input() {
    assert!(composer("/c/1", "").is_blank());
    assert!(composer("/c/1", " \n\t").is_blank());
    assert!(ComposerView::default().is_blank());
    assert!(!composer("/c/1", "还没发出的草稿").is_blank());

    assert!(composer("/c/1", "看一下\n  第二行 ").holds("看一下 第二行"));
    assert!(!composer("/c/1", "看一下").holds("看一下 第二行"));
    assert!(!composer("/c/1", "anything").holds("   "));
    let long = "很长的一段话 ".repeat(60);
    assert!(composer("/c/1", &long).holds(&long));
}

#[test]
fn desktop_app_matches_only_local_antigravity_desktop_on_macos() {
    let expected = supported().then(|| DESKTOP_APP.to_string());
    assert_eq!(desktop_app_from_product("antigravity", Some(antigravity_focus::Product::Desktop), false), expected);
    assert_eq!(desktop_app_from_product("antigravity", Some(antigravity_focus::Product::Ide), false), None);
    assert_eq!(desktop_app_from_product("antigravity", Some(antigravity_focus::Product::Cli), false), None);
    assert_eq!(desktop_app_from_product("antigravity", None, false), None);
    assert_eq!(desktop_app_from_product("antigravity", Some(antigravity_focus::Product::Desktop), true), None);
    assert_eq!(desktop_app_from_product("claudeCode", Some(antigravity_focus::Product::Desktop), false), None);
}

#[test]
fn a_turn_counts_only_when_a_user_message_with_the_text_appears() {
    let text = "请把测试跑一遍\n然后汇报";
    assert!(turn_started(&[message("assistant", "好的"), message("user", "请把测试跑一遍 然后汇报")], text));
    assert!(!turn_started(&[message("assistant", "请把测试跑一遍 然后汇报")], text));
    assert!(!turn_started(&[message("user", "别的话")], text));
    assert!(!turn_started(&[], text));
}

#[test]
fn every_error_code_has_its_own_message() {
    for code in [
        "UNSUPPORTED",
        "SCREEN_LOCKED",
        "NO_DESKTOP_SESSION",
        "SESSION_BUSY",
        "NO_TRANSCRIPT",
        "NO_ACCESSIBILITY",
        "APP_NOT_RUNNING",
        "NOT_FRONT",
        "WRONG_SESSION",
        "NOT_IN_INPUT",
        "INPUT_NOT_EMPTY",
        "PASTE_FAILED",
        "FOCUS_LOST",
        "DELIVERY_FAILED",
    ] {
        assert_ne!(message_for(code), message_for("?"), "{code}");
        let result = rejected(code);
        assert!(!result.accepted);
        assert_eq!(result.error_code.as_deref(), Some(code));
    }
}

#[test]
fn plan_validates_product_busy_state_transcript_and_turn_started() {
    let root = temp_dir("plan");
    let home = root.join("home");
    let app = root.join("app");
    let agent = root.join("agent");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(&agent).unwrap();
    let dirs = ControlDirs { home: &home, app: &app, agent: &agent };

    let ide_transcript = home.join(".gemini/antigravity-ide/brain/ide-1/.system_generated/logs/transcript.jsonl");
    write_transcript(&ide_transcript, &[serde_json::json!({ "type": "USER_INPUT", "content": "hi" })]);
    write_hook(&agent, "stop-ide.json", "ide-1", &ide_transcript, Some("/work/Fuyu"));

    let cli_transcript = home.join(".gemini/antigravity-cli/brain/cli-1/.system_generated/logs/transcript.jsonl");
    write_transcript(&cli_transcript, &[serde_json::json!({ "type": "USER_INPUT", "content": "hi" })]);
    write_hook(&agent, "stop-cli.json", "cli-1", &cli_transcript, Some("/work/Fuyu"));

    let no_log_path = home.join(".gemini/antigravity/brain/no-log/.system_generated/logs/transcript.jsonl");
    write_hook(&agent, "stop-nolog.json", "no-log", &no_log_path, Some("/work/Fuyu"));

    let busy_transcript = home.join(".gemini/antigravity/brain/busy-1/.system_generated/logs/transcript.jsonl");
    write_transcript(&busy_transcript, &[serde_json::json!({ "type": "USER_INPUT", "content": "working" })]);
    write_hook(&agent, "running-busy.json", "busy-1", &busy_transcript, Some("/work/Fuyu"));

    let ready_transcript = home.join(".gemini/antigravity/brain/ready-1/.system_generated/logs/transcript.jsonl");
    write_transcript(
        &ready_transcript,
        &[
            serde_json::json!({ "type": "USER_INPUT", "content": "<USER_REQUEST>first</USER_REQUEST>" }),
            serde_json::json!({ "type": "PLANNER_RESPONSE", "content": "done" }),
        ],
    );
    write_hook(&agent, "stop-ready.json", "ready-1", &ready_transcript, Some("/work/Fuyu"));

    if !supported() {
        assert_eq!(plan_in(&dirs, "antigravity", "ready-1"), Err("UNSUPPORTED"));
        let _ = fs::remove_dir_all(&root);
        return;
    }

    assert_eq!(plan_in(&dirs, "claudeCode", "ready-1"), Err("NO_DESKTOP_SESSION"));
    assert_eq!(plan_in(&dirs, "antigravity", "missing"), Err("NO_DESKTOP_SESSION"));
    assert_eq!(plan_in(&dirs, "antigravity", "ide-1"), Err("NO_DESKTOP_SESSION"));
    assert_eq!(plan_in(&dirs, "antigravity", "cli-1"), Err("NO_DESKTOP_SESSION"));
    assert_eq!(plan_in(&dirs, "antigravity", "no-log"), Err("NO_TRANSCRIPT"));
    assert_eq!(plan_in(&dirs, "antigravity", "busy-1"), Err("SESSION_BUSY"));

    let plan = plan_in(&dirs, "antigravity", "ready-1").expect("ready desktop plan");
    assert_eq!(plan.session_id, "ready-1");
    assert_eq!(plan.folder.as_deref(), Some("Fuyu"));
    assert!(!turn_started_in(&dirs, &plan, "follow up"));

    write_transcript(
        &ready_transcript,
        &[
            serde_json::json!({ "type": "USER_INPUT", "content": "<USER_REQUEST>first</USER_REQUEST>" }),
            serde_json::json!({ "type": "PLANNER_RESPONSE", "content": "done" }),
            serde_json::json!({ "type": "USER_INPUT", "content": "<USER_REQUEST>follow up</USER_REQUEST>" }),
        ],
    );
    assert!(turn_started_in(&dirs, &plan, "follow up"));

    let _ = fs::remove_dir_all(&root);
}
