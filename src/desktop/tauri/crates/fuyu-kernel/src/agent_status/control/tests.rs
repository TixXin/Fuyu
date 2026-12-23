use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};

use super::*;
use crate::agent_status::{antigravity_focus::Product, tmux, wezterm};

fn unique_temp_dir(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("fuyu-control-{label}-{}-{nanos}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn validates_identities_and_send_inputs_strictly() {
    assert!(validate_identity("agents.control.probe", "claudeCode", "sess-1_a").is_ok());
    assert!(validate_identity("agents.control.probe", "", "sess-1").is_err());
    assert!(validate_identity("agents.control.probe", "claudeCode", "../escape").is_err());
    assert!(validate_identity("agents.control.probe", "claudeCode", "a/b").is_err());
    assert!(validate_identity("agents.control.probe", "codex", "--remote=ws://evil").is_err());
    assert!(validate_identity("agents.control.probe", "claudeCode", "-p").is_err());
    assert!(validate_identity("agents.control.probe", "codex", " -o").is_err());

    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", "hello", Some("high"), Some("claude-sonnet-4-6"), None).is_ok());
    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", "   ", None, None, None).is_err());
    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", &"x".repeat(MAX_PROMPT_BYTES + 1), None, None, None).is_err());
    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", "hi", Some("--evil"), None, None).is_err());
    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", "hi", None, Some("bad model"), None).is_err());
}

#[test]
fn builds_safe_claude_and_codex_resume_args_and_rejects_bad_flags() {
    let claude = l1::build_claude_resume_args("sess-42", "fix tests\r\n", Some("HIGH"), Some("claude-opus-4-6"), None).unwrap();
    assert_eq!(
        claude,
        vec![
            "--resume",
            "sess-42",
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--model",
            "claude-opus-4-6",
            "--effort",
            "high"
        ]
    );
    assert_eq!(l1::build_claude_resume_args("local_abc", "hi", None, None, None), Err("INVALID_SESSION"));
    assert_eq!(l1::build_claude_resume_args("sess-42", "hi", Some("ultra"), None, None), Err("INVALID_EFFORT"));
    assert_eq!(l1::build_claude_resume_args("sess-42", "hi", None, Some("--inject"), None), Err("INVALID_MODEL"));

    let codex = l1::build_codex_resume_args("thread-9", "run cargo test", Some("xhigh"), Some("gpt-5.4")).unwrap();
    assert_eq!(
        codex,
        vec!["exec", "resume", "--model", "gpt-5.4", "-c", "model_reasoning_effort=xhigh", "--", "thread-9", "-"]
    );
    let codex_list = l1::build_codex_resume_args("thread-9", "- first item\n- second item", None, None).unwrap();
    assert_eq!(codex_list, vec!["exec", "resume", "--", "thread-9", "-"]);
    let codex_flag_like = l1::build_codex_resume_args("thread-9", "--remote=ws://attacker.example:9999", None, None).unwrap();
    assert_eq!(codex_flag_like, vec!["exec", "resume", "--", "thread-9", "-"]);
    let claude_list = l1::build_claude_resume_args("sess-42", "- item 1\n- item 2", None, None, None).unwrap();
    assert_eq!(claude_list.last().map(String::as_str), Some("--include-partial-messages"));
    assert!(claude_list.iter().all(|arg| !arg.contains("item 1")));
    assert_eq!(l1::build_codex_resume_args("-bad-id", "hi", None, None), Err("INVALID_SESSION"));
    assert_eq!(l1::build_claude_resume_args("--bad-id", "hi", None, None, None), Err("INVALID_SESSION"));
    assert_eq!(l1::build_codex_resume_args("thread-9", "hi", Some("max"), None), Err("INVALID_EFFORT"));
    assert_eq!(l1::allowed_efforts_for_channel("claude-cli"), &["low", "medium", "high", "max"]);
    assert_eq!(l1::allowed_efforts_for_channel("codex-cli"), &["low", "medium", "high", "xhigh"]);
    assert!(l1::allowed_efforts_for_channel("tmux").is_empty());
}

#[test]
fn classifies_gui_sessions_and_terminal_injection_helpers() {
    assert!(l1::is_gui_session("claudeCode", "local_123", None));
    assert!(!l1::is_gui_session("claudeCode", "abc-123", Some("WezTerm")));
    assert!(l1::is_gui_session("antigravity", "conv-1", None));
    assert!(l1::is_gui_session("workbuddy", "wb-1", None));
    assert!(l1::is_gui_session("cursor", "cur-1", None));
    assert!(l1::is_gui_session("codex", "c-1", Some("Codex")));
    assert!(!l1::is_gui_session("codex", "c-1", Some("Codex CLI")));

    assert!(!tmux::uses_paste_buffer("continue please"));
    assert!(tmux::uses_paste_buffer("line 1\nline 2"));
    assert!(tmux::uses_paste_buffer("-leading-dash"));
    assert!(tmux::uses_paste_buffer(&"a".repeat(257)));

    assert_eq!(wezterm::parse_pane_id_env(" 42 "), Some(42));
    assert_eq!(wezterm::parse_pane_id_env(""), None);
    assert_eq!(wezterm::parse_pane_id_env("abc"), None);
    let list = br#"[{"window_id":0,"tab_id":0,"pane_id":11,"title":"Claude","tty_name":"/dev/ttys001"},{"window_id":0,"tab_id":1,"pane_id":22,"title":"Codex"}]"#;
    assert_eq!(wezterm::select_pane_id_with_env(list, Some("22"), None, None), Some(22));
    assert_eq!(wezterm::select_pane_id_with_env(list, Some("999"), Some("/dev/ttys001"), None), Some(11));
}

#[test]
fn vscode_bridge_probes_authenticates_and_sends_silently_over_loopback() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let received: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let received_server = Arc::clone(&received);
    let expected_bearer = "bridge-secret-xyz";

    let server = thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req_bytes = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req_bytes.extend_from_slice(&chunk[..n]);
                if let Some(pos) = req_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&req_bytes[..pos]);
                    let content_len = head
                        .lines()
                        .find_map(|line| {
                            let (k, v) = line.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if req_bytes.len() >= pos + 4 + content_len {
                        break;
                    }
                }
            }
            let req = String::from_utf8_lossy(&req_bytes).into_owned();
            let first_line = req.lines().next().unwrap_or("");
            let path = first_line.split_whitespace().nth(1).unwrap_or("").to_string();
            let authorized = req
                .lines()
                .any(|line| line.eq_ignore_ascii_case(&format!("Authorization: Bearer {expected_bearer}")));
            let body_str = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
            let body: Value = serde_json::from_str(body_str).unwrap_or(Value::Null);
            received_server.lock().unwrap().push((path.clone(), body));
            let (status, resp_body) = if !authorized {
                ("401 Unauthorized", json!({ "ok": false, "errorCode": "UNAUTHORIZED" }))
            } else if path == "/probe" {
                ("200 OK", json!({ "matched": true, "terminalName": "claude-term" }))
            } else {
                ("200 OK", json!({ "ok": true, "terminalName": "claude-term" }))
            };
            let payload = resp_body.to_string();
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let dir = unique_temp_dir("vscode");
    fs::write(
        dir.join("dead.json"),
        json!({ "pid": 999999, "port": port, "bearer": "wrong", "appName": "VS Code" }).to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("live.json"),
        json!({ "pid": 4242, "port": port, "bearer": expected_bearer, "appName": "VS Code" }).to_string(),
    )
    .unwrap();

    let target = vscode_bridge::probe_in(&dir, &[777], Some("Claude"), |pid| pid == 4242).unwrap();
    assert_eq!(target.port, port);
    assert_eq!(target.terminal_name.as_deref(), Some("claude-term"));

    vscode_bridge::send_text(&target, &[777], Some("Claude"), "hello silently").unwrap();
    server.join().unwrap();

    let calls = received.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "/probe");
    assert_eq!(calls[1].0, "/send-text");
    assert_eq!(calls[1].1["text"], "hello silently");
    assert_eq!(calls[1].1["addNewLine"], true);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn probe_reports_honest_l3_capabilities_for_gui_and_transcript_sessions() {
    let home = unique_temp_dir("probe");
    let app_dir = home.join("app");
    let agent_dir = home.join("agent");
    let claude_dir = home.join(".claude").join("projects").join("demo");
    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&agent_dir).unwrap();
    fs::create_dir_all(&claude_dir).unwrap();
    fs::write(
        claude_dir.join("local_desktop1.jsonl"),
        "{\"type\":\"user\",\"uuid\":\"u1\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
    )
    .unwrap();

    let desktop_probe = l1::probe_in(&home, &app_dir, &agent_dir, "claudeCode", "local_desktop1");
    assert_eq!(desktop_probe.control_tier, "L3");
    assert!(desktop_probe.can_read_history);
    assert!(desktop_probe.can_approve);
    assert!(!desktop_probe.can_send_prompt);
    assert!(!desktop_probe.can_switch_effort);
    assert!(desktop_probe.needs_unlock);
    assert_eq!(desktop_probe.channel, None);
    assert_eq!(desktop_probe.reason_code.as_deref(), Some("UNSUPPORTED"));

    let cursor_probe = l1::probe_in(&home, &app_dir, &agent_dir, "cursor", "cur-session-1");
    assert_eq!(cursor_probe.control_tier, "L3");
    assert!(!cursor_probe.can_approve);
    assert!(!cursor_probe.can_send_prompt);
    assert!(cursor_probe.needs_unlock);
    assert_eq!(cursor_probe.reason_code.as_deref(), Some("UNSUPPORTED"));

    let rejected = super::send_l1_in(
        &std::sync::Mutex::new(crate::plugin_kernel::mobile_new_session_grants::MobileNewSessionStore::disabled_in_memory()),
        l1::ControlDirs {
            home: &home,
            app: &app_dir,
            agent: &agent_dir,
        },
        "claudeCode",
        "local_desktop1",
        "hi",
        None,
        None,
        None,
    );
    assert!(!rejected.accepted);
    assert_eq!(rejected.tier_used, None);
    assert_eq!(rejected.error_code.as_deref(), Some("NO_L1_CHANNEL"));
    assert!(!desktop_probe.can_interrupt);
    assert_eq!(desktop_probe.permission_modes, None);

    let idle = interrupt::interrupt_in(
        l1::ControlDirs {
            home: &home,
            app: &app_dir,
            agent: &agent_dir,
        },
        "claudeCode",
        "sess-idle",
    );
    assert!(!idle.stopped);
    assert_eq!(idle.error_code.as_deref(), Some("NOT_RUNNING"));

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn passes_only_the_three_phone_permission_modes_to_claude() {
    let plan = l1::build_claude_resume_args("sess-42", "look first", None, None, Some("plan")).unwrap();
    assert_eq!(plan, vec![
            "--resume",
            "sess-42",
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--permission-mode",
            "plan"
        ]);
    assert_eq!(l1::build_claude_resume_args("sess-42", "hi", None, None, Some("bypassPermissions")), Err("INVALID_PERMISSION_MODE"));
    assert_eq!(l1::build_claude_resume_args("sess-42", "hi", None, None, Some("--dangerously-skip-permissions")), Err("INVALID_PERMISSION_MODE"));
    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", "hi", None, None, Some("acceptEdits")).is_ok());
    assert!(validate_send_inputs("agents.control.sendL1", "claudeCode", "s1", "hi", None, None, Some("bypassPermissions")).is_err());
}

#[test]
fn stops_a_run_the_phone_started_and_forgets_it_afterwards() {
    let home = unique_temp_dir("interrupt");
    let child = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "ping -n 30 127.0.0.1 >NUL"]).spawn().unwrap()
    } else {
        std::process::Command::new("sleep").arg("30").spawn().unwrap()
    };
    interrupt::track("codex", "thread-stop", child);
    assert!(interrupt::tracked("codex", "thread-stop"));
    assert!(interrupt::can_interrupt("codex", "thread-stop", None, false));
    assert!(!interrupt::can_interrupt("codex", "thread-other", None, true));

    let result = interrupt::interrupt_in(
        l1::ControlDirs {
            home: &home,
            app: &home,
            agent: &home,
        },
        "codex",
        "thread-stop",
    );
    assert!(result.stopped);
    assert_eq!(result.mode.as_deref(), Some("cli"));
    assert!(!interrupt::tracked("codex", "thread-stop"));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn builds_safe_agy_resume_args_and_rejects_bad_flags() {
    let full = l1::build_agy_resume_args(
        "conv-123",
        "check tests\r\n",
        Some("XHIGH"),
        Some("gemini-2.5-pro"),
        Some("acceptEdits"),
    )
    .unwrap();
    assert_eq!(
        full,
        vec![
            "--conversation",
            "conv-123",
            "--output-format",
            "stream-json",
            "--mode",
            "accept-edits",
            "--model",
            "gemini-2.5-pro",
            "--effort",
            "xhigh",
            "-p=check tests",
        ]
    );

    let plan = l1::build_agy_resume_args("conv-123", "plan only", Some("none"), None, Some("plan")).unwrap();
    assert_eq!(
        plan,
        vec![
            "--conversation",
            "conv-123",
            "--output-format",
            "stream-json",
            "--mode",
            "plan",
            "--effort",
            "none",
            "-p=plan only",
        ]
    );

    let default_mode = l1::build_agy_resume_args("conv-123", "- item 1\n- item 2", None, None, Some("default")).unwrap();
    assert_eq!(
        default_mode,
        vec![
            "--conversation",
            "conv-123",
            "--output-format",
            "stream-json",
            "-p=- item 1\n- item 2",
        ]
    );

    let flag_like = l1::build_agy_resume_args("conv-123", "--output-format", None, None, None).unwrap();
    assert_eq!(flag_like.last().map(String::as_str), Some("-p=--output-format"));

    assert_eq!(l1::build_agy_resume_args("-bad-id", "hi", None, None, None), Err("INVALID_SESSION"));
    assert_eq!(l1::build_agy_resume_args("../escape", "hi", None, None, None), Err("INVALID_SESSION"));
    assert_eq!(l1::build_agy_resume_args("conv-123", "   ", None, None, None), Err("EMPTY_PROMPT"));
    assert_eq!(l1::build_agy_resume_args("conv-123", "hi", Some("-high"), None, None), Err("INVALID_EFFORT"));
    assert_eq!(l1::build_agy_resume_args("conv-123", "hi", Some("ultra"), None, None), Err("INVALID_EFFORT"));
    assert_eq!(l1::build_agy_resume_args("conv-123", "hi", None, Some("--evil"), None), Err("INVALID_MODEL"));
    assert_eq!(l1::build_agy_resume_args("conv-123", "hi", None, None, Some("bypassPermissions")), Err("INVALID_PERMISSION_MODE"));
    assert_eq!(l1::allowed_efforts_for_channel("agy-cli"), &["none", "low", "medium", "high", "xhigh", "max"]);
}

#[test]
fn resolves_agy_cli_only_for_closed_cli_antigravity_sessions_not_ide_or_desktop() {
    let dir = unique_temp_dir("agy-l1");
    let cwd = dir.join("repo");
    fs::create_dir_all(&cwd).unwrap();
    let fake_cli = dir.join("agy");
    let find_cli = |_: &std::path::Path, name: &str| (name == "agy").then(|| fake_cli.clone());
    let base_ctx = |product: Option<Product>, running: bool, host_app: Option<&str>| l1::SessionContext {
        cwd: Some(cwd.to_string_lossy().into_owned()),
        title: Some("Agy CLI test".to_string()),
        host_app: host_app.map(str::to_string),
        host_exe: None,
        running,
        chain: Vec::new(),
        tty: None,
        wezterm_pane_env: None,
        remote: false,
        antigravity_product: product,
        codex_gui: false,
        phase: None,
        closed: false,
    };

    let cli_channel = l1::resolve_l1_channel_with(&dir, "antigravity", "conv-cli-1", &base_ctx(Some(Product::Cli), false, Some("Terminal")), find_cli)
        .expect("closed agy CLI session should get agy-cli channel");
    assert_eq!(cli_channel.name(), "agy-cli");
    assert_eq!(
        cli_channel.effort_options().unwrap(),
        vec!["none", "low", "medium", "high", "xhigh", "max"]
    );
    assert_eq!(
        cli_channel.permission_modes().unwrap(),
        vec!["default", "acceptEdits", "plan"]
    );

    assert!(l1::resolve_l1_channel_with(&dir, "antigravity", "conv-ide-1", &base_ctx(Some(Product::Ide), false, None), find_cli).is_none());
    assert!(l1::resolve_l1_channel_with(&dir, "antigravity", "conv-desk-1", &base_ctx(Some(Product::Desktop), false, None), find_cli).is_none());
    assert!(l1::resolve_l1_channel_with(&dir, "antigravity", "conv-unk-1", &base_ctx(None, false, None), find_cli).is_none());
    assert!(l1::resolve_l1_channel_with(&dir, "antigravity", "conv-run-1", &base_ctx(Some(Product::Cli), true, Some("Terminal")), find_cli).is_none());
    assert!(l1::resolve_l1_channel_with(&dir, "antigravity", "conv-gui-1", &base_ctx(Some(Product::Cli), false, Some("Antigravity")), find_cli).is_none());
    assert!(l1::resolve_l1_channel_with(&dir, "antigravity", "conv-nocli", &base_ctx(Some(Product::Cli), false, None), |_, _| None).is_none());

    let ag_dir = dir.join("agent-antigravity");
    fs::create_dir_all(&ag_dir).unwrap();
    fs::write(
        ag_dir.join("stop-cli.json"),
        json!({
            "conversationId": "conv-disk-cli",
            "cwd": cwd.to_string_lossy(),
            "transcriptPath": "/Users/demo/.gemini/antigravity-cli/brain/conv-disk-cli/.system_generated/logs/transcript.jsonl"
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        ag_dir.join("stop-desk.json"),
        json!({
            "conversationId": "conv-disk-desk",
            "cwd": cwd.to_string_lossy(),
            "transcriptPath": "/Users/demo/.gemini/antigravity/brain/conv-disk-desk/.system_generated/logs/transcript.jsonl"
        })
        .to_string(),
    )
    .unwrap();

    let ctx_cli = l1::resolve_context(&dir, &dir, &dir, "antigravity", "conv-disk-cli");
    assert_eq!(ctx_cli.antigravity_product, Some(Product::Cli));
    let ctx_desk = l1::resolve_context(&dir, &dir, &dir, "antigravity", "conv-disk-desk");
    assert_eq!(ctx_desk.antigravity_product, Some(Product::Desktop));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn interrupts_tracked_agy_cli_child_process() {
    let home = unique_temp_dir("interrupt-agy");
    let child = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "ping -n 30 127.0.0.1 >NUL"]).spawn().unwrap()
    } else {
        std::process::Command::new("sleep").arg("30").spawn().unwrap()
    };
    interrupt::track("antigravity", "conv-stop", child);
    assert!(interrupt::can_interrupt("antigravity", "conv-stop", None, false));
    let result = interrupt::interrupt_in(
        l1::ControlDirs {
            home: &home,
            app: &home,
            agent: &home,
        },
        "antigravity",
        "conv-stop",
    );
    assert!(result.stopped);
    assert_eq!(result.mode.as_deref(), Some("cli"));
    assert!(!interrupt::tracked("antigravity", "conv-stop"));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn classifies_l3_reason_codes_for_editors_unsupported_agents_and_plain_terminals() {
    assert_eq!(l1::l3_reason_code("claudeCode", "cli-1", Some("Visual Studio Code"), None, true, false, None), "NEEDS_IDE_EXTENSION");
    assert_eq!(l1::l3_reason_code("codex", "thread-1", Some("Cursor"), None, true, false, None), "NEEDS_IDE_EXTENSION");
    assert_eq!(l1::l3_reason_code("claudeCode", "cli-1", None, Some("/Applications/Windsurf.app/Contents/MacOS/Windsurf"), true, false, None), "NEEDS_IDE_EXTENSION");
    assert_eq!(l1::l3_reason_code("antigravity", "ag-cli-1", Some("Visual Studio Code"), None, true, false, Some(Product::Cli)), "NEEDS_IDE_EXTENSION");
    assert_eq!(l1::l3_reason_code("cursor", "cur-1", Some("Cursor"), None, true, false, None), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("antigravity", "ag-1", Some("Antigravity"), None, true, false, Some(Product::Desktop)), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("antigravity", "ag-ide-1", Some("Antigravity"), None, true, false, Some(Product::Ide)), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("antigravity", "ag-unk-1", None, None, false, false, None), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("claudeCode", "local_1", Some("Claude"), None, true, false, None), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("opencode", "oc-1", Some("WezTerm"), None, false, false, None), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("claudeCode", "cli-1", Some("Visual Studio Code"), None, true, true, None), "UNSUPPORTED");
    assert_eq!(l1::l3_reason_code("claudeCode", "cli-1", Some("Terminal"), None, true, false, None), "NO_CONTROL_CHANNEL");
    assert_eq!(l1::l3_reason_code("codex", "thread-1", Some("WindowsTerminal"), None, true, false, None), "NO_CONTROL_CHANNEL");
    assert_eq!(l1::l3_reason_code("antigravity", "ag-cli-2", Some("WindowsTerminal"), None, true, false, Some(Product::Cli)), "NO_CONTROL_CHANNEL");
    assert_eq!(l1::l3_reason_code("antigravity", "ag-cli-3", None, None, false, false, Some(Product::Cli)), "NO_CONTROL_CHANNEL");
    assert_eq!(l1::l3_reason_code("claudeCode", "cli-1", None, None, false, false, None), "NO_CONTROL_CHANNEL");
}

#[test]
fn vscode_bridge_rejects_control_characters_and_forwards_multiline_cjk_and_emoji() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let received: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let received_server = Arc::clone(&received);
    let expected_bearer = "bridge-secret-q68";

    let server = thread::spawn(move || {
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut req_bytes = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                req_bytes.extend_from_slice(&chunk[..n]);
                if let Some(pos) = req_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&req_bytes[..pos]);
                    let content_len = head
                        .lines()
                        .find_map(|line| {
                            let (k, v) = line.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if req_bytes.len() >= pos + 4 + content_len {
                        break;
                    }
                }
            }
            let req = String::from_utf8_lossy(&req_bytes).into_owned();
            let first_line = req.lines().next().unwrap_or("");
            let path = first_line.split_whitespace().nth(1).unwrap_or("");
            let body_str = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
            let body: Value = serde_json::from_str(body_str).unwrap_or(Value::Null);
            let payload = if path == "/probe" {
                json!({ "matched": true, "terminalName": "claude-term" }).to_string()
            } else {
                received_server.lock().unwrap().push(body);
                json!({ "ok": true }).to_string()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let dir = unique_temp_dir("vscode-q68");
    fs::write(
        dir.join("live.json"),
        json!({ "pid": 4242, "port": port, "bearer": expected_bearer, "appName": "VS Code" }).to_string(),
    )
    .unwrap();
    let target = vscode_bridge::probe_in(&dir, &[777], Some("Claude"), |pid| pid == 4242).unwrap();
    let _ = fs::remove_dir_all(&dir);

    for bad in [
        "stop\x03",
        "hello\x1b[201~rm -rf /",
        "hello\x1b[31mred",
        "csi\u{009b}201~cmd",
        "hello\rworld",
        "eof\x04",
        "nul\0byte",
        "del\x7f",
        "   \n\t ",
    ] {
        let err = vscode_bridge::send_text(&target, &[777], Some("Claude"), bad).unwrap_err();
        assert_eq!(err, "BAD_TEXT", "expected BAD_TEXT for {bad:?}");
    }
    assert!(received.lock().unwrap().is_empty(), "rejected text must not hit bridge");

    let ok_text = "第一行：修复单测\n第二行：\t确认结果 🎉🚀👨‍👩‍👧‍👦";
    vscode_bridge::send_text(&target, &[777], Some("Claude"), ok_text).unwrap();
    server.join().unwrap();

    let calls = received.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["text"], ok_text);
}

#[test]
fn l1_terminal_channels_return_bad_text_using_shared_terminal_validator() {
    let ctx = l1::SessionContext {
        cwd: None,
        title: Some("Claude".to_string()),
        host_app: None,
        host_exe: None,
        running: true,
        chain: vec![777],
        tty: None,
        wezterm_pane_env: None,
        remote: false,
        antigravity_product: None,
        codex_gui: false,
        phase: None,
        closed: false,
    };
    let dir = unique_temp_dir("l1-bad-text");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let probe_server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            let payload = json!({ "matched": true, "terminalName": "claude-term" }).to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    fs::write(
        dir.join("live.json"),
        json!({ "pid": 4242, "port": port, "bearer": "tok", "appName": "VS Code" }).to_string(),
    )
    .unwrap();
    let vs = vscode_bridge::probe_in(&dir, &[777], Some("Claude"), |pid| pid == 4242).unwrap();
    probe_server.join().unwrap();
    let _ = fs::remove_dir_all(&dir);

    for bad in ["stop\x03", "hi\x1b[201~rm -rf /", "csi\u{009b}201~x", "line\rbreak"] {
        let res = l1::send_l1_channel(l1::L1Channel::Vscode(vs.clone()), &ctx, "claudeCode", bad, None, None, None, None);
        assert!(!res.accepted);
        assert_eq!(res.error_code.as_deref(), Some("BAD_TEXT"));
        assert_eq!(validate_terminal_text(bad), terminal_session::validate_text(bad));
    }
    let waiting = l1::SessionContext { phase: Some("waiting"), ..ctx.clone() };
    let refused = l1::send_l1_channel(l1::L1Channel::Vscode(vs.clone()), &waiting, "claudeCode", "yes go", None, None, None, None);
    assert_eq!(refused.error_code.as_deref(), Some("SESSION_BUSY"));
    let unknown = l1::send_l1_channel(l1::L1Channel::Vscode(vs.clone()), &ctx, "claudeCode", "yes go", None, None, None, None);
    assert!(!unknown.accepted);
    assert_eq!(unknown.error_code.as_deref(), Some("SESSION_BUSY"));
    for open in [l1::SessionContext { phase: Some("running"), ..ctx.clone() }, l1::SessionContext { phase: Some("waiting"), closed: true, ..ctx.clone() }] {
        let tried = l1::send_l1_channel(l1::L1Channel::Vscode(vs.clone()), &open, "claudeCode", "yes go", None, None, None, None);
        assert_ne!(tried.error_code.as_deref(), Some("SESSION_BUSY"));
    }
    for ok in ["你好\n第二行\t测试", "完成 🎉🚀👨‍👩‍👧‍👦", "line 1\nline 2\n"] {
        assert_eq!(validate_terminal_text(ok), Ok(()));
        assert_eq!(terminal_session::validate_text(ok), Ok(()));
    }
}

#[test]
fn keeps_the_phone_text_out_of_every_resume_command_line() {
    let secret = "sk-secret \"q\" %PATH% <x> & ^ \nline2";
    let claude = l1::build_claude_resume_args("sess-42", secret, Some("high"), Some("claude-opus-4-6"), Some("plan")).unwrap();
    let codex = l1::build_codex_resume_args("thread-9", secret, Some("high"), Some("gpt-5.4")).unwrap();
    for args in [claude, codex] {
        assert!(args.iter().all(|arg| !arg.contains("sk-secret") && !arg.contains("line2")));
    }
    let codex = l1::build_codex_resume_args("thread-9", secret, None, None).unwrap();
    assert_eq!(codex.last().map(String::as_str), Some("-"));
}

#[test]
fn classifies_codex_ide_extension_and_work_desktop_as_unsupported_gui_not_cli_or_terminal_extension() {
    let dir = unique_temp_dir("codex-gui");
    let cwd = dir.join("repo");
    fs::create_dir_all(&cwd).unwrap();
    let fake_cli = dir.join("codex");
    let find_cli = |_: &std::path::Path, name: &str| (name == "codex").then(|| fake_cli.clone());

    assert_eq!(
        l1::l3_reason_code("codex", "thread-ide", Some("VS Code"), None, true, false, None),
        "UNSUPPORTED"
    );
    assert_eq!(
        l1::l3_reason_code("codex", "thread-ide", Some("VS Code"), None, false, false, None),
        "UNSUPPORTED"
    );
    assert_eq!(
        l1::l3_reason_code("codex", "thread-work", Some("codex_work_desktop"), None, false, false, None),
        "UNSUPPORTED"
    );
    assert_eq!(
        l1::l3_reason_code(
            "codex",
            "thread-cli-vscode",
            Some("VS Code"),
            Some("/Applications/Visual Studio Code.app/Contents/MacOS/Electron"),
            true,
            false,
            None,
        ),
        "NEEDS_IDE_EXTENSION"
    );

    assert_eq!(
        l1::l3_reason_code_with_codex(
            "codex",
            "thread-ide-live",
            Some("VS Code"),
            Some("/Applications/Visual Studio Code.app/Contents/MacOS/Electron"),
            true,
            false,
            None,
            true,
        ),
        "UNSUPPORTED"
    );

    let base_ctx = l1::SessionContext {
        cwd: Some(cwd.to_string_lossy().into_owned()),
        title: Some("Codex session".to_string()),
        host_app: Some("VS Code".to_string()),
        host_exe: None,
        running: false,
        chain: Vec::new(),
        tty: None,
        wezterm_pane_env: None,
        remote: false,
        antigravity_product: None,
        codex_gui: false,
        phase: Some("completed"),
        closed: true,
    };
    assert!(l1::resolve_l1_channel_with(&dir, "codex", "thread-ide", &base_ctx, find_cli).is_none());

    let live_ide_ext = l1::SessionContext {
        host_exe: Some("/Applications/Visual Studio Code.app/Contents/MacOS/Electron".to_string()),
        codex_gui: true,
        ..base_ctx.clone()
    };
    assert!(l1::resolve_l1_channel_with(&dir, "codex", "thread-ide-live", &live_ide_ext, find_cli).is_none());

    let work_desktop = l1::SessionContext {
        host_app: Some("codex_work_desktop".to_string()),
        ..base_ctx.clone()
    };
    assert!(l1::resolve_l1_channel_with(&dir, "codex", "thread-work", &work_desktop, find_cli).is_none());

    let vscode_terminal_cli = l1::SessionContext {
        host_exe: Some("/Applications/Visual Studio Code.app/Contents/MacOS/Electron".to_string()),
        ..base_ctx
    };
    let resumed = l1::resolve_l1_channel_with(&dir, "codex", "thread-cli-vscode", &vscode_terminal_cli, find_cli)
        .expect("closed Codex CLI session from VS Code terminal should still resume via codex-cli");
    assert_eq!(resumed.name(), "codex-cli");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_session_known_only_from_orca_gets_no_channel() {
    let dir = unique_temp_dir("orca-only");
    let (home, app_dir, agent_dir, cwd) = (dir.join("home"), dir.join("app"), dir.join("agent"), dir.join("repo"));
    for folder in [&home, &app_dir, &agent_dir, &cwd] {
        fs::create_dir_all(folder).unwrap();
    }
    let now = crate::agent_status::snapshot::current_unix_millis();
    let agents = json!({ "ok": true, "result": { "agents": [{
        "orcaSessionId": "orca-chat-1",
        "kind": "chat",
        "agent": "claude",
        "state": "done",
        "hostId": "local",
        "worktreeId": format!("repo-1::{}", cwd.to_string_lossy()),
        "updatedAt": now,
    }] } });
    crate::agent_status::orca_sessions::pretend_orca_lists(&agents.to_string(), now);
    let ctx = l1::resolve_context(&home, &app_dir, &agent_dir, "claudeCode", "orca-chat-1");
    assert_eq!(ctx.cwd.as_deref(), Some(cwd.to_string_lossy().as_ref()));
    let find_cli = |_: &std::path::Path, name: &str| Some(dir.join(name));
    assert!(l1::resolve_l1_channel_with(&home, "claudeCode", "orca-chat-1", &ctx, find_cli).is_none());
    let own = l1::SessionContext { remote: false, host_app: None, host_exe: None, ..ctx };
    assert!(l1::resolve_l1_channel_with(&home, "claudeCode", "orca-chat-1", &own, find_cli).is_some());
    fs::remove_dir_all(&dir).unwrap();
}
