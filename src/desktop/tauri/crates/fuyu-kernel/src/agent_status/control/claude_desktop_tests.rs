use super::*;

fn composer(title: &str, value: &str) -> ComposerView {
    ComposerView {
        front: true,
        web_title: Some(format!("{title} - Claude Code")),
        role: Some("AXTextArea".to_string()),
        classes: vec!["tiptap".to_string(), "ProseMirror".to_string()],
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

#[test]
fn types_only_when_the_open_session_is_the_one_asked_for() {
    assert_eq!(check_composer(&composer("E113 手机回复", ""), Some("E113 手机回复")), Ok(()));
    assert_eq!(check_composer(&composer("另一条会话", ""), Some("E113 手机回复")), Err("WRONG_SESSION"));
    assert_eq!(check_composer(&composer("E113 手机回复 Claude 桌面版会话", ""), Some("E113 手机回复")), Err("WRONG_SESSION"));
    assert_eq!(check_composer(&composer("E113 手机回复 Claude 桌面版会话", ""), Some("E113 手机回复 Claude…")), Ok(()));
    assert_eq!(check_composer(&composer("E113  手机回复", ""), Some("E113 手机回复")), Ok(()));
    assert_eq!(check_composer(&composer("E113 手机回复", ""), None), Err("WRONG_SESSION"));
    assert!(!title_matches(Some(" - Claude Code"), Some("…")));
}

#[test]
fn refuses_when_claude_is_behind_or_focus_is_not_the_prompt_box() {
    let back = ComposerView { front: false, ..composer("t", "") };
    assert_eq!(check_composer(&back, Some("t")), Err("NOT_FRONT"));
    let search = ComposerView { role: Some("AXTextField".to_string()), classes: Vec::new(), ..composer("t", "") };
    assert_eq!(check_composer(&search, Some("t")), Err("NOT_IN_INPUT"));
    let plain_area = ComposerView { classes: vec!["tiptap".to_string()], ..composer("t", "") };
    assert_eq!(check_composer(&plain_area, Some("t")), Err("NOT_IN_INPUT"));
    assert_eq!(check_composer(&ComposerView { front: true, ..ComposerView::default() }, Some("t")), Err("NOT_IN_INPUT"));
}

#[test]
fn a_draft_in_the_prompt_box_blocks_typing_and_the_paste_must_land() {
    assert!(composer("t", "").is_blank());
    assert!(composer("t", " \n").is_blank());
    assert!(ComposerView::default().is_blank());
    assert!(!composer("t", "我的草稿").is_blank());
    assert!(composer("t", "看一下\n  第二行 ").holds("看一下 第二行"));
    assert!(!composer("t", "看一下").holds("看一下 第二行"));
    assert!(!composer("t", "anything").holds("   "));
    let long = "很长的一段话 ".repeat(60);
    assert!(composer("t", &long).holds(&long));
}

#[test]
fn a_turn_counts_only_when_a_user_message_with_the_text_appears() {
    let text = "请把测试跑一遍\n然后汇报";
    assert!(turn_started(&[message("assistant", "好的"), message("user", "请把测试跑一遍 然后汇报")], text));
    assert!(!turn_started(&[message("assistant", "请把测试跑一遍 然后汇报")], text));
    assert!(!turn_started(&[message("user", "别的话")], text));
    assert!(!turn_started(&[], text));
    let long = "x".repeat(500);
    assert!(turn_started(&[message("user", &long)], &long));
}

#[test]
fn every_error_code_has_its_own_message() {
    for code in ["UNSUPPORTED", "SCREEN_LOCKED", "NO_DESKTOP_SESSION", "SESSION_BUSY", "NO_TRANSCRIPT", "NO_ACCESSIBILITY", "APP_NOT_RUNNING", "NOT_FRONT", "WRONG_SESSION", "NOT_IN_INPUT", "INPUT_NOT_EMPTY", "PASTE_FAILED", "FOCUS_LOST", "DELIVERY_FAILED"] {
        assert_ne!(message_for(code), message_for("?"), "{code}");
        let result = rejected(code);
        assert!(!result.accepted);
        assert_eq!(result.error_code.as_deref(), Some(code));
    }
}

#[test]
fn plan_refuses_sessions_that_are_not_in_the_desktop_app() {
    let home = std::env::temp_dir().join(format!("fuyu-claude-desktop-plan-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    let dirs = ControlDirs { home: &home, app: &home, agent: &home };
    let expected = if supported() { "NO_DESKTOP_SESSION" } else { "UNSUPPORTED" };
    assert_eq!(plan_in(&dirs, "claudeCode", "terminal-only", false).err(), Some(expected));
    assert_eq!(plan_in(&dirs, "codex", "anything", false).err(), Some(expected));
    assert_eq!(desktop_app_in(&home, "claudeCode", "terminal-only", false), None);
    let _ = std::fs::remove_dir_all(&home);
}
