use super::*;
use crate::agent_status::transcript::{TranscriptBlock, TranscriptMessage};

fn target(app: &str, tty: &str) -> TerminalTarget {
    TerminalTarget {
        app: app.to_string(),
        tty: tty.to_string(),
    }
}

fn summary(phase: &'static str, closed: bool, remote_host: Option<&str>) -> AgentSessionSummary {
    AgentSessionSummary {
        provider: "codex",
        session_id: "sess-1".to_string(),
        cwd: None,
        title: None,
        title_source: None,
        model: None,
        effort: None,
        phase,
        last_message: None,
        reply_marker: None,
        reply_asks: false,
        updated_at: 0,
        host: None,
        turn_started_at: None,
        last_prompt: None,
        current_tool: None,
        permission_mode: None,
        subagents: 0,
        background_tasks: 0,
        compacting: false,
        todos: None,
        closed,
        remote_host: remote_host.map(str::to_string),
        parent_id: None,
        context_tokens: None,
        context_percent: None,
        failure_reason: None,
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
fn refuses_when_wrong_app_is_front_or_selected_tab_tty_differs() {
    let term = target("terminal", "/dev/ttys004");
    assert_eq!(check_terminal(Some("terminal"), Some("/dev/ttys004"), &term), Ok(()));
    assert_eq!(check_terminal(Some("Terminal"), Some("/dev/ttys004"), &term), Ok(()));
    assert_eq!(check_terminal(Some("ghostty"), Some("/dev/ttys004"), &term), Err("NOT_FRONT"));
    assert_eq!(check_terminal(None, Some("/dev/ttys004"), &term), Err("NOT_FRONT"));
    assert_eq!(check_terminal(Some("terminal"), Some("/dev/ttys005"), &term), Err("WRONG_SESSION"));
    assert_eq!(check_terminal(Some("terminal"), None, &term), Err("WRONG_SESSION"));
    assert_eq!(check_terminal(Some("terminal"), Some("/dev/tty"), &term), Err("WRONG_SESSION"));

    let iterm = target("iterm2", "/dev/ttys009");
    assert_eq!(check_terminal(Some("iterm"), Some("/dev/ttys009"), &iterm), Ok(()));
    assert_eq!(check_terminal(Some("iTerm2"), Some("/dev/ttys009"), &iterm), Ok(()));
    assert_eq!(check_terminal(Some("iterm"), Some("/dev/ttys010"), &iterm), Err("WRONG_SESSION"));

    let ghostty = target("ghostty", "/dev/ttys016");
    assert_eq!(check_terminal(Some("Ghostty"), Some("/dev/ttys016"), &ghostty), Ok(()));
}

#[test]
fn rejects_control_characters_other_than_newline_and_tab() {
    assert_eq!(validate_text("跑一下测试\n然后\t总结"), Ok(()));
    assert_eq!(validate_text("   \n\t "), Err("BAD_TEXT"));
    assert_eq!(validate_text("hello\x1b[31mred"), Err("BAD_TEXT"));
    assert_eq!(validate_text("hello\rworld"), Err("BAD_TEXT"));
    assert_eq!(validate_text("stop\x03"), Err("BAD_TEXT"));
    assert_eq!(validate_text("eof\x04"), Err("BAD_TEXT"));
    assert_eq!(validate_text("nul\0byte"), Err("BAD_TEXT"));
    assert_eq!(validate_text("del\x7f"), Err("BAD_TEXT"));
    assert_eq!(validate_text("csi\u{009b}2J"), Err("BAD_TEXT"));
}

#[test]
fn refuses_busy_sessions_and_remote_sessions() {
    assert_eq!(check_summary_ready(Some(&summary("running", false, None)), false), Err("SESSION_BUSY"));
    assert_eq!(check_summary_ready(Some(&summary("waiting", false, None)), false), Err("SESSION_BUSY"));
    assert_eq!(check_summary_ready(Some(&summary("running", true, None)), false), Ok(false));
    assert_eq!(check_summary_ready(Some(&summary("completed", false, None)), false), Ok(false));
    assert_eq!(check_summary_ready(Some(&summary("completed", false, Some("prod"))), false), Err("NO_DESKTOP_SESSION"));
    assert_eq!(check_summary_ready(None, false), Err("SESSION_BUSY"));
    assert_eq!(check_summary_ready(None, true), Err("SESSION_BUSY"));
    assert_eq!(check_summary_ready(Some(&summary("running", false, None)), true), Ok(true));
    assert_eq!(check_summary_ready(Some(&summary("waiting", false, None)), true), Err("SESSION_BUSY"));
    let agy = AgentSessionSummary { provider: "antigravity", ..summary("running", false, None) };
    assert_eq!(check_summary_ready(Some(&agy), true), Err("SESSION_BUSY"));
}

#[test]
fn resolves_only_local_running_non_l1_supported_terminals_with_valid_tty() {
    assert_eq!(
        resolve_target_fields(false, true, false, Some("/Applications/Ghostty.app/Contents/MacOS/ghostty"), Some("Ghostty"), Some("/dev/ttys012")),
        Some(target("ghostty", "/dev/ttys012"))
    );
    assert_eq!(
        resolve_target_fields(false, true, false, None, Some("iTerm2"), Some("/dev/ttys003")),
        Some(target("iterm2", "/dev/ttys003"))
    );
    assert_eq!(
        resolve_target_fields(true, true, false, None, Some("Terminal"), Some("/dev/ttys003")),
        None
    );
    assert_eq!(
        resolve_target_fields(false, false, false, None, Some("Terminal"), Some("/dev/ttys003")),
        None
    );
    assert_eq!(
        resolve_target_fields(false, true, true, None, Some("Terminal"), Some("/dev/ttys003")),
        None
    );
    assert_eq!(
        resolve_target_fields(false, true, false, None, Some("WezTerm"), Some("/dev/ttys003")),
        None
    );
    assert_eq!(
        resolve_target_fields(false, true, false, None, Some("Terminal"), Some("/dev/tty")),
        None
    );
    assert_eq!(
        resolve_target_fields(false, true, false, None, Some("Terminal"), None),
        None
    );
}

#[test]
fn only_a_user_message_counts_as_turn_started() {
    let text = "检查一下单测\n并汇报结果";
    assert!(!super::super::turn_started(&[message("assistant", "检查一下单测 并汇报结果")], text));
    assert!(super::super::turn_started(&[message("assistant", "好的"), message("user", "检查一下单测 并汇报结果")], text));
    assert!(!super::super::turn_started(&[message("user", "别的话")], text));
}

#[test]
fn every_error_code_has_its_own_message() {
    for code in [
        "UNSUPPORTED",
        "SCREEN_LOCKED",
        "NO_DESKTOP_SESSION",
        "SESSION_BUSY",
        "NO_TRANSCRIPT",
        "BAD_TEXT",
        "NO_ACCESSIBILITY",
        "NO_AUTOMATION",
        "APP_NOT_RUNNING",
        "NOT_FRONT",
        "WRONG_SESSION",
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
fn plan_refuses_bad_text_or_missing_session() {
    let home = std::env::temp_dir().join(format!("fuyu-terminal-plan-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    let dirs = ControlDirs { home: &home, app: &home, agent: &home };
    let bad = plan_in(&dirs, "codex", "missing", "hi\x1b[2J", false).err();
    assert_eq!(bad, Some(if supported() { "BAD_TEXT" } else { "UNSUPPORTED" }));
    let missing = plan_in(&dirs, "codex", "missing", "hello", false).err();
    assert_eq!(missing, Some(if supported() { "NO_DESKTOP_SESSION" } else { "UNSUPPORTED" }));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn desktop_app_from_ctx_routes_antigravity_desktop_and_keeps_cli_terminal() {
    let home = std::env::temp_dir().join(format!("fuyu-desktop-app-ctx-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    let base = || l1::SessionContext {
        cwd: None,
        title: None,
        host_app: None,
        host_exe: None,
        running: false,
        chain: Vec::new(),
        tty: None,
        wezterm_pane_env: None,
        remote: false,
        antigravity_product: None,
        codex_gui: false,
        phase: None,
        closed: false,
    };

    let ag_desktop = l1::SessionContext {
        antigravity_product: Some(super::super::super::antigravity_focus::Product::Desktop),
        ..base()
    };
    let expected_ag = supported().then(|| "antigravity".to_string());
    assert_eq!(desktop_app_from_ctx(&home, "antigravity", "conv-1", &ag_desktop), expected_ag);

    let ag_ide = l1::SessionContext {
        antigravity_product: Some(super::super::super::antigravity_focus::Product::Ide),
        ..base()
    };
    assert_eq!(desktop_app_from_ctx(&home, "antigravity", "conv-1", &ag_ide), None);

    let ag_cli_terminal = l1::SessionContext {
        running: true,
        chain: vec![42],
        host_app: Some("Terminal".to_string()),
        tty: Some("/dev/ttys005".to_string()),
        antigravity_product: Some(super::super::super::antigravity_focus::Product::Cli),
        ..base()
    };
    let expected_term = supported().then(|| "terminal".to_string());
    assert_eq!(desktop_app_from_ctx(&home, "antigravity", "conv-1", &ag_cli_terminal), expected_term);

    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn ready_before_paste_checks_target_after_the_slow_recheck_and_uses_its_busy_state() {
    let order = std::cell::RefCell::new(Vec::new());
    let result = ready_before_paste(
        || {
            order.borrow_mut().push("recheck");
            Ok(true)
        },
        || {
            order.borrow_mut().push("target");
            Ok(())
        },
    );
    assert_eq!(result, Ok(true));
    assert_eq!(*order.borrow(), vec!["recheck", "target"]);

    assert_eq!(ready_before_paste(|| Ok(false), || Ok(())), Ok(false));
}

#[test]
fn ready_before_paste_fails_closed_when_focus_moved_or_session_unreadable() {
    assert_eq!(ready_before_paste(|| Ok(false), || Err("FOCUS_LOST")), Err("FOCUS_LOST"));
    assert_eq!(ready_before_paste(|| Ok(false), || Err("NOT_FRONT")), Err("NOT_FRONT"));

    let target_checked = std::cell::Cell::new(false);
    let result = ready_before_paste(
        || Err("SESSION_BUSY"),
        || {
            target_checked.set(true);
            Ok(())
        },
    );
    assert_eq!(result, Err("SESSION_BUSY"));
    assert!(!target_checked.get());
}

#[test]
fn automation_permission_maps_os_status_to_probe_and_send_outcomes() {
    assert_eq!(AutomationPermission::from_os_status(0), AutomationPermission::Granted);
    assert_eq!(AutomationPermission::from_os_status(-1743), AutomationPermission::Denied);
    assert_eq!(AutomationPermission::from_os_status(-1744), AutomationPermission::NotDetermined);
    assert_eq!(AutomationPermission::from_os_status(-600), AutomationPermission::NotRunning);
    assert_eq!(AutomationPermission::from_os_status(-50), AutomationPermission::Unknown(-50));

    assert_eq!(automation_probe_reason(AutomationPermission::Granted), None);
    assert_eq!(automation_probe_reason(AutomationPermission::Denied), Some("NO_AUTOMATION"));
    assert_eq!(automation_probe_reason(AutomationPermission::NotDetermined), Some("NO_AUTOMATION"));
    assert_eq!(automation_probe_reason(AutomationPermission::NotRunning), Some("NO_CONTROL_CHANNEL"));
    assert_eq!(automation_probe_reason(AutomationPermission::Unknown(-1)), Some("NO_AUTOMATION"));

    assert_eq!(automation_send_result(AutomationPermission::Granted), Ok(()));
    assert_eq!(automation_send_result(AutomationPermission::Denied), Err("NO_AUTOMATION"));
    assert_eq!(automation_send_result(AutomationPermission::NotDetermined), Err("NO_AUTOMATION"));
    assert_eq!(automation_send_result(AutomationPermission::NotRunning), Err("APP_NOT_RUNNING"));
    assert_eq!(automation_send_result(AutomationPermission::Unknown(-1)), Err("NO_AUTOMATION"));
}

#[test]
fn evaluate_tab_check_aborts_on_automation_denial_or_timeout_without_retry() {
    let term = target("terminal", "/dev/ttys004");
    assert_eq!(evaluate_tab_check(Some("Terminal"), Ok(Some("/dev/ttys004")), &term), FocusStep::Ready);
    assert_eq!(evaluate_tab_check(Some("Ghostty"), Ok(Some("/dev/ttys004")), &term), FocusStep::RetryNotFront);
    assert_eq!(evaluate_tab_check(Some("Terminal"), Ok(Some("/dev/ttys009")), &term), FocusStep::RetryWrongSession);
    assert_eq!(
        evaluate_tab_check(Some("Terminal"), Err(TabScriptFailure::NotAuthorized), &term),
        FocusStep::Abort("NO_AUTOMATION")
    );
    assert_eq!(
        evaluate_tab_check(Some("Terminal"), Err(TabScriptFailure::TimedOut), &term),
        FocusStep::Abort("WRONG_SESSION")
    );

    assert_eq!(focus_timeout_code(FocusStep::Abort("NO_AUTOMATION")), "NO_AUTOMATION");
    assert_eq!(focus_timeout_code(FocusStep::Abort("WRONG_SESSION")), "WRONG_SESSION");
    assert_eq!(focus_timeout_code(FocusStep::RetryWrongSession), "WRONG_SESSION");
    assert_eq!(focus_timeout_code(FocusStep::RetryNotFront), "NOT_FRONT");
}
