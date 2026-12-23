use super::*;
use std::fs;

fn paths() -> (&'static Path, &'static Path) {
    if cfg!(windows) {
        (Path::new(r"C:\Users\a b\fuyu-agent-running.cmd"), Path::new(r"C:\Users\a b\fuyu-agent-status.ps1"))
    } else {
        (Path::new("/Users/a b/.fuyu/fuyu-agent-running.sh"), Path::new("/Users/a b/.fuyu/fuyu-agent-status.sh"))
    }
}

#[test]
fn every_hook_is_one_command_string_without_args() {
    let (running, status) = paths();
    for (event, entry) in claude_code_installed_entries(running, status, Some(&ApprovalHook)) {
        for hook in entry["hooks"].as_array().unwrap() {
            assert!(hook.get("args").is_none(), "{event}: {hook}");
            if hook["type"] == json!("command") {
                let command = hook["command"].as_str().unwrap();
                assert!(command.contains("fuyu-agent-") && command.contains("claudeCode"), "{event}: {command}");
                assert!(!command.contains("curl"), "{event}: {command}");
            }
        }
    }
}

#[test]
fn hooks_pass_the_waiting_notifications_and_phases() {
    let (running, status) = paths();
    let mut hooks = Map::new();
    install_claude_code_hook_events(&mut hooks, claude_code_hook_entries(running, status));
    let command = |event: &str| hooks[event][0]["hooks"][0]["command"].as_str().unwrap().replace('\'', "");
    let running = command("UserPromptSubmit");
    assert!(running.contains("fuyu-agent-running") && running.contains("claudeCode") && !running.contains("notification"), "{running}");
    for event in ["Notification", "PermissionRequest", "PreCompact", "PostCompact"] {
        assert!(command(event).contains("claudeCode notification"), "{event}");
    }
    assert!(command("Stop").contains("fuyu-agent-status") && command("Stop").contains("claudeCode completed"));
    assert!(command("StopFailure").contains("claudeCode failed"));
    assert!(command("SessionStart").contains("fuyu-agent-session") && command("SessionStart").contains("claudeCode start"));
    for event in ["SessionStart", "UserPromptSubmit", "PreToolUse", "Notification", "PermissionRequest", "PreCompact", "PostCompact"] {
        assert_eq!(hooks[event][0]["hooks"][0]["async"], json!(true), "{event} should run asynchronously");
    }
    for event in ["SessionEnd", "Stop", "StopFailure"] {
        assert!(hooks[event][0]["hooks"][0].get("async").is_none(), "{event} should stay synchronous");
    }
    assert_eq!(hooks["Notification"][0]["matcher"], json!(CLAUDE_CODE_WAITING_NOTIFICATIONS));
    assert_eq!(hooks["PreToolUse"][0]["matcher"], json!("*"));
    assert!(hooks["PermissionRequest"][0].get("matcher").is_none());
}

#[test]
fn windows_commands_run_through_powershell_only_when_the_script_exists() {
    let guarded = |script: &str, rest: &[&str]| guarded_powershell_command("powershell.exe", Path::new(script), rest);
    assert_eq!(
        guarded(r"C:\Users\a b\fuyu-agent-running.cmd", &["claudeCode"]),
        r#"powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "if (Test-Path -LiteralPath 'C:/Users/a b/fuyu-agent-running.cmd') { & 'C:/Users/a b/fuyu-agent-running.cmd' claudeCode }""#
    );
    assert_eq!(
        guarded(r"C:\Users\O'Neil\fuyu-agent-status.ps1", &["claudeCode", "completed"]),
        r#"powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "if (Test-Path -LiteralPath 'C:/Users/O''Neil/fuyu-agent-status.ps1') { & 'C:/Users/O''Neil/fuyu-agent-status.ps1' claudeCode completed }""#
    );
}

#[cfg(windows)]
#[test]
fn windows_commands_run_from_folders_with_shell_characters_in_their_name() {
    use std::process::Command;

    let root = std::env::temp_dir().join(format!("fuyu-claude-quoting-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for name in ["O'Neil", "O\u{2019}Neil", "\u{2018}a\u{201a}\u{201b}", "a$b", "a`b", "a & (b) [中文]", "a%TEMP%b", "a$b %TEMP% & c!d^e", "a%TEMP%b c;d,e=f"] {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fuyu-agent-running.cmd");
        fs::write(&script, "@echo ran %1 %2\r\n").unwrap();
        if let Some((before_space, _)) = name.split_once(' ') {
            fs::write(root.join(format!("{before_space}.cmd")), "@echo wrong program\r\n").unwrap();
        }
        let command = claude_code_running_command(&script, &["claudeCode", "notification"]);
        let line = json!({ "Stop": [command_hook_entry(command.clone(), 5)] });
        assert!(value_contains_island_hook_signature(&line) && !has_unguarded_windows_hooks(&line));
        let out = Command::new("powershell.exe").args(["-NoProfile", "-Command", &command]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ran claudeCode notification", "{command}: {out:?}");
        assert!(!command.contains('$') && !command.contains('`'), "a POSIX shell would expand {command}");
        let git_bash = Path::new(r"C:\Program Files\Git\bin\bash.exe");
        if git_bash.is_file() {
            let out = Command::new(git_bash).args(["-c", &command]).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ran claudeCode notification", "Git Bash: {command}: {out:?}");
        }
    }
    let shared = claude_code_running_command(Path::new(r"\\server\a%TEMP%b\fuyu-agent-running.cmd"), &["claudeCode"]);
    assert!(!shared.contains('\\'), "Git Bash turns two backslashes into one: {shared}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unguarded_windows_hooks_from_older_versions_are_found() {
    let old = json!({ "Stop": [{ "hooks": [{ "type": "command", "command": "powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"C:/u/fuyu-agent-status.ps1\" claudeCode completed" }] }] });
    let running = json!({ "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "\"C:/u/fuyu-agent-running.cmd\" claudeCode" }] }] });
    let guarded = json!({ "Stop": [{ "hooks": [{ "type": "command", "command": guarded_powershell_command("powershell.exe", Path::new("C:/u/fuyu-agent-status.ps1"), &["claudeCode", "completed"]) }] }] });
    let mac = json!({ "Stop": [{ "hooks": [{ "type": "command", "command": "[ -f '/u/fuyu-agent-status.sh' ] && exec /bin/sh '/u/fuyu-agent-status.sh' claudeCode completed || exit 0" }] }] });
    let user = json!({ "Stop": [{ "hooks": [{ "type": "command", "command": "my-own-hook" }] }] });
    assert!(has_unguarded_windows_hooks(&old) && has_unguarded_windows_hooks(&running));
    assert!(!has_unguarded_windows_hooks(&guarded) && !has_unguarded_windows_hooks(&mac) && !has_unguarded_windows_hooks(&user));
    assert!(value_contains_island_hook_signature(&old) && value_contains_island_hook_signature(&guarded));
}

#[cfg(windows)]
#[test]
fn windows_hooks_are_guarded_and_fail_open_when_the_script_is_missing() {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    let (running, status) = paths();
    let entries = claude_code_installed_entries(running, status, Some(&ApprovalHook));
    for (event, entry) in &entries {
        let command = entry["hooks"][0]["command"].as_str().unwrap();
        assert!(command.starts_with("powershell.exe ") && command.contains("Test-Path -LiteralPath"), "{event}: {command}");
    }
    let dir = std::env::temp_dir().join(format!("fuyu-claude-guard-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fuyu-agent-running.cmd");
    let command = claude_code_running_command(&script, &["claudeCode"]);
    let run = || {
        let mut child = Command::new("cmd.exe").raw_arg(format!("/d /s /c \"{command}\"")).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(b"{}\r\n").unwrap();
        child.wait_with_output().unwrap()
    };
    let out = run();
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    fs::write(&script, "@echo off\r\nset /p line=\r\necho %*^|%line%\r\n").unwrap();
    let out = run();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "claudeCode|{}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn approval_hook_sits_beside_the_status_hook_and_repair_replaces_it() {
    let (running, status) = paths();
    let mine = json!({ "hooks": [{ "type": "command", "command": "my-own-hook" }] });
    let mut hooks = Map::new();
    hooks.insert("PermissionRequest".to_string(), json!([mine]));

    let legacy_http = json!({ "hooks": [{ "type": "http", "url": "http://127.0.0.1:56439/claude/permission-request", "headers": { "Authorization": "Bearer old", "X-Fuyu-Hook": "fuyu-agent-approval" } }] });
    hooks.get_mut("PermissionRequest").unwrap().as_array_mut().unwrap().push(legacy_http);
    assert!(has_fixed_port_hooks(&Value::Object(hooks.clone())));
    install_claude_code_hook_events(&mut hooks, claude_code_installed_entries(running, status, Some(&ApprovalHook)));
    install_claude_code_hook_events(&mut hooks, claude_code_installed_entries(running, status, Some(&ApprovalHook)));

    assert!(!has_fixed_port_hooks(&Value::Object(hooks.clone())));
    let entries = hooks["PermissionRequest"].as_array().unwrap();
    assert_eq!(entries.len(), 3, "the user's hook, the status hook and the approval hook");
    assert_eq!(entries[0], mine);
    let hook = &entries[2]["hooks"][0];
    let command = hook["command"].as_str().unwrap().replace('\'', "");
    assert_eq!(hook["type"], json!("command"));
    assert!(command.contains("fuyu-agent-approval") && command.contains("claudeCode") && !command.contains("127.0.0.1"), "{command}");
    assert_eq!(hook["timeout"], json!(APPROVAL_HOOK_TIMEOUT_SECONDS));
    assert!(hook.get("async").is_none(), "interactive permission approval must stay synchronous");
    assert!(!hooks.values().any(|entries| entries.to_string().contains("56439")), "the old hook with a fixed port is gone");
    let pre_tool = hooks["PreToolUse"].as_array().unwrap();
    assert_eq!(pre_tool[0]["hooks"][0]["async"], json!(true), "PreToolUse(*) running marker should be async");
    assert_eq!(pre_tool[1]["matcher"], json!("AskUserQuestion"));
    assert!(pre_tool[1]["hooks"][0]["command"].as_str().unwrap().replace('\'', "").contains("claudeCode question"));
    assert!(pre_tool[1]["hooks"][0].get("async").is_none(), "AskUserQuestion bridge must stay synchronous");

    for event in ACTIVITY_EVENTS {
        let activity = &hooks[event].as_array().unwrap().last().unwrap()["hooks"][0];
        let command = activity["command"].as_str().unwrap().replace('\'', "");
        assert!(command.contains("fuyu-agent-approval") && command.contains("claudeCode activity") && !command.contains("127.0.0.1"), "{event}: {command}");
        assert_eq!(activity["async"], json!(true));
        assert!(is_approval_hook(activity) && value_contains_island_hook_signature(activity));
    }
    assert_eq!(hooks["Stop"].as_array().unwrap().len(), 2, "the status hook and one activity hook");

    install_claude_code_hook_events(&mut hooks, claude_code_installed_entries(running, status, None));
    assert_eq!(hooks["PermissionRequest"].as_array().unwrap().len(), 2);
    assert_eq!(hooks["Stop"].as_array().unwrap().len(), 1);
    assert!(hooks.get("PostToolUse").is_none() && hooks.get("PermissionDenied").is_none(), "emptied events are dropped");
}

#[test]
fn exec_form_hooks_from_older_versions_are_found_and_replaced() {
    let (running, status) = paths();
    let legacy = json!({ "type": "command", "command": "curl.exe", "args": ["-H", "X-Fuyu-Hook: fuyu-agent-activity", "--data-binary", "@-"], "async": true });
    let user_exec = json!({ "type": "command", "command": "node", "args": ["mine.js"] });
    let mut hooks = Map::new();
    hooks.insert("PostToolUse".to_string(), json!([{ "hooks": [legacy] }, { "hooks": [user_exec.clone()] }]));
    assert!(has_exec_form_hooks(&Value::Object(hooks.clone())));

    install_claude_code_hook_events(&mut hooks, claude_code_installed_entries(running, status, None));
    let after = Value::Object(hooks);
    assert!(!has_exec_form_hooks(&after));
    assert_eq!(after["PostToolUse"], json!([{ "hooks": [user_exec] }]), "the user's own exec hook stays");
}

#[cfg(not(windows))]
#[test]
fn mac_commands_run_the_script_and_fail_open_when_it_is_missing() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!("fuyu-claude-hooks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("a b")).unwrap();
    let script = dir.join("a b/fuyu-agent-running.sh");
    let run = |command: &str| {
        let mut child = Command::new("/bin/sh").arg("-c").arg(command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(b"{\"x\":\"$(echo injected)\"}\n").unwrap();
        child.wait_with_output().unwrap()
    };
    let command = claude_code_running_command(&script, &["claudeCode", "activity", "http://127.0.0.1:1/claude/activity", "t'k"]);

    let out = run(&command);
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");

    fs::write(&script, "read line\nprintf '%s|' \"$@\" \"$line\"\n").unwrap();
    let out = run(&command);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "claudeCode|activity|http://127.0.0.1:1/claude/activity|t'k|{\"x\":\"$(echo injected)\"}|");
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(not(windows))]
#[test]
fn mac_scripts_never_block_and_skip_claude_code_under_cursor() {
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!("fuyu-claude-scripts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    super::super::install_agent_hook_scripts(&dir).unwrap();
    let run = |script: &str, args: &[&str], cursor: bool| {
        let mut command = Command::new("/bin/sh");
        command.arg(dir.join(script)).args(args).env_remove("CURSOR_VERSION").env_remove("FOCUSD_AGENT_STATUS_DIR").env_remove("FOCUSD_AGENT_STATUS_PATH").stdin(Stdio::null());
        if cursor {
            command.env("CURSOR_VERSION", "3.1.0");
        }
        command.output().unwrap().status.code()
    };
    let running = super::super::AGENT_RUNNING_SCRIPT_FILE_NAME;
    let status = super::super::AGENT_STATUS_SCRIPT_FILE_NAME;
    let session = super::super::AGENT_SESSION_SCRIPT_FILE_NAME;

    for (script, args) in [(running, vec![]), (running, vec!["bad!"]), (running, vec!["antigravity", "x"]), (status, vec!["claudeCode", "x"]), (status, vec![""])] {
        assert_ne!(run(script, &args, false), Some(2), "{script} {args:?}");
    }

    assert_eq!(run(running, &["claudeCode"], true), Some(0));
    assert_eq!(run(status, &["claudeCode", "completed"], true), Some(0));
    assert_eq!(run(session, &["claudeCode", "start"], true), Some(0));
    assert!(!dir.join("agent-claudeCode-running.flag").exists() && !dir.join("agent-status.json").exists());

    assert_eq!(run(running, &["claudeCode", "activity", "http://127.0.0.1:1/claude/activity", "t"], false), Some(0));
    assert!(!dir.join("agent-claudeCode-running.flag").exists(), "activity does not mark the turn running");
    assert_eq!(run(running, &["claudeCode"], false), Some(0));
    assert!(dir.join("agent-claudeCode-running.flag").exists());
    fs::remove_dir_all(&dir).unwrap();
}

mod approval_script_finds_a_live_island {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use std::{fs, thread};

    use crate::agent_approval::hook_auth::{body_hash, reply_signature, request_signature};

    const DECISION: &str = r#"{"hookSpecificOutput":{"decision":{"behavior":"allow"}}}"#;

    #[derive(Clone, Copy, PartialEq)]
    enum Reply {
        Signed,
        Unsigned,
        SignedWith(&'static str),
        HangUp,
    }

    struct Seen {
        hits: AtomicUsize,
        token_sent: AtomicBool,
    }

    fn island(token: &'static str) -> (u16, Arc<Seen>) {
        island_answering(token, Reply::Signed)
    }

    fn island_answering(token: &'static str, reply: Reply) -> (u16, Arc<Seen>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Seen { hits: AtomicUsize::new(0), token_sent: AtomicBool::new(false) });
        let counted = Arc::clone(&seen);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let (mut line, mut path, mut headers) = (String::new(), String::new(), Vec::new());
                let header = |name: &str, all: &[(String, String)]| all.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()).unwrap_or_default();
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim_end().is_empty() {
                        break;
                    }
                    let text = line.trim_end();
                    if text.contains(token) {
                        counted.token_sent.store(true, Ordering::SeqCst);
                    }
                    if path.is_empty() {
                        counted.hits.fetch_add(1, Ordering::SeqCst);
                        path = text.split(' ').nth(1).unwrap_or_default().to_string();
                    } else if let Some((name, value)) = text.split_once(':') {
                        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
                    }
                }
                let length = header("content-length", &headers).parse().unwrap_or(0);
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                if reply == Reply::HangUp {
                    continue;
                }
                let (nonce, time) = (header("x-fuyu-nonce", &headers), header("x-fuyu-time", &headers));
                let authorized = reply != Reply::Signed || header("x-fuyu-signature", &headers) == request_signature(token, &nonce, &time, &path, &body);
                let (status, text) = if authorized { ("200 OK", DECISION) } else { ("401 Unauthorized", r#"{"error":"Missing or wrong signature."}"#) };
                let key = match reply {
                    Reply::Signed => Some(token),
                    Reply::Unsigned => None,
                    Reply::SignedWith(other) => Some(other),
                    Reply::HangUp => None,
                };
                let signature = key
                    .filter(|_| authorized)
                    .map(|key| format!("X-Fuyu-Signature: {}\r\n", reply_signature(key, &nonce, &body_hash(&body), &body_hash(text.as_bytes()))))
                    .unwrap_or_default();
                let _ = write!(&stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{signature}Connection: close\r\n\r\n{text}", text.len());
            }
        });
        (port, seen)
    }

    fn dead_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    fn token(fill: char) -> String {
        std::iter::repeat_n(fill, 64).collect()
    }

    fn point(dir: &Path, file: &str, port: u16, token: &str) {
        fs::write(dir.join(file), format!(r#"{{"port":{port},"token":"{token}"}}"#)).unwrap();
    }

    fn ask(dir: &Path) -> (String, Duration) {
        let started = Instant::now();
        let script = dir.join(super::super::super::AGENT_APPROVAL_SCRIPT_FILE_NAME);
        #[cfg(windows)]
        let mut command = Command::new("powershell.exe");
        #[cfg(windows)]
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
        #[cfg(not(windows))]
        let mut command = Command::new("/bin/sh");
        let mut child = command
            .arg(script)
            .args(["codex", "permission"])
            .env_remove("FUYU_AGENT_STATUS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(br#"{"session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#).unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(0));
        (String::from_utf8(output.stdout).unwrap(), started.elapsed())
    }

    fn scripts(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fuyu-approval-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        super::super::super::install_agent_hook_scripts(&dir).unwrap();
        dir
    }

    #[test]
    fn a_development_build_alone_gets_the_request_through_its_lane_file() {
        let dir = scripts("lane");
        let lane_token: &'static str = Box::leak(token('b').into_boxed_str());
        let (lane, _) = island(lane_token);
        point(&dir, "agent-approval.json", dead_port(), &token('a'));
        point(&dir, "agent-approval.lane-1.json", lane, lane_token);
        assert_eq!(ask(&dir).0, DECISION);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_release_answers_first_and_the_lane_is_never_asked() {
        let dir = scripts("release");
        let release_token: &'static str = Box::leak(token('a').into_boxed_str());
        let lane_token: &'static str = Box::leak(token('b').into_boxed_str());
        let (release, _) = island(release_token);
        let (lane, lane_hits) = island(lane_token);
        point(&dir, "agent-approval.json", release, release_token);
        point(&dir, "agent-approval.lane-1.json", lane, lane_token);
        assert_eq!(ask(&dir).0, DECISION);
        assert_eq!(lane_hits.hits.load(Ordering::SeqCst), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_refused_token_is_never_passed_on_as_a_decision() {
        let dir = scripts("refused");
        let lane_token: &'static str = Box::leak(token('b').into_boxed_str());
        let (other, other_hits) = island(lane_token);
        point(&dir, "agent-approval.json", other, &token('a'));
        assert_eq!(ask(&dir).0, "", "a 401 body is not a decision");
        assert_eq!(other_hits.hits.load(Ordering::SeqCst), 1);
        point(&dir, "agent-approval.lane-2.json", other, lane_token);
        assert_eq!(ask(&dir).0, DECISION, "after a 401 the next island is tried");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn with_no_island_running_the_agent_gets_its_own_prompt_at_once() {
        let dir = scripts("none");
        point(&dir, "agent-approval.json", dead_port(), &token('a'));
        point(&dir, "agent-approval.lane-1.json", dead_port(), &token('b'));
        let (output, took) = ask(&dir);
        assert_eq!(output, "");
        assert!(took < Duration::from_secs(3), "{took:?}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_token_never_leaves_the_hook() {
        let dir = scripts("secret");
        let release_token: &'static str = Box::leak(token('c').into_boxed_str());
        let (release, seen) = island_answering(release_token, Reply::Signed);
        point(&dir, "agent-approval.json", release, release_token);
        assert_eq!(ask(&dir).0, DECISION);
        assert_eq!(seen.hits.load(Ordering::SeqCst), 1);
        assert!(!seen.token_sent.load(Ordering::SeqCst), "the token went out with the request");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_answer_without_the_islands_signature_is_never_passed_on() {
        let dir = scripts("unsigned");
        let release_token: &'static str = Box::leak(token('d').into_boxed_str());
        let lane_token: &'static str = Box::leak(token('e').into_boxed_str());
        let (unsigned, unsigned_seen) = island_answering(release_token, Reply::Unsigned);
        point(&dir, "agent-approval.json", unsigned, release_token);
        assert_eq!(ask(&dir).0, "", "a reply with no signature is not a decision");
        assert_eq!(unsigned_seen.hits.load(Ordering::SeqCst), 1);
        let (forged, _) = island_answering(release_token, Reply::SignedWith(lane_token));
        point(&dir, "agent-approval.json", forged, release_token);
        assert_eq!(ask(&dir).0, "", "a reply signed with another key is not a decision");
        let (lane, _) = island(lane_token);
        point(&dir, "agent-approval.lane-1.json", lane, lane_token);
        assert_eq!(ask(&dir).0, DECISION, "after an unsigned reply the next island is tried");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_island_that_hangs_up_does_not_keep_the_hook_from_the_next_one() {
        let dir = scripts("hangup");
        let release_token: &'static str = Box::leak(token('a').into_boxed_str());
        let lane_token: &'static str = Box::leak(token('b').into_boxed_str());
        let (hangs_up, seen) = island_answering(release_token, Reply::HangUp);
        let (lane, _) = island(lane_token);
        point(&dir, "agent-approval.json", hangs_up, release_token);
        point(&dir, "agent-approval.lane-1.json", lane, lane_token);
        assert_eq!(ask(&dir).0, DECISION);
        assert_eq!(seen.hits.load(Ordering::SeqCst), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
