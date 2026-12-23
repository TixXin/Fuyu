use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use serde_json::json;

use super::{
    antigravity_statusline, claude_statusline, install_agent_hook_scripts, AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_SESSION_SCRIPT_FILE_NAME,
    AGENT_STATUS_SCRIPT_FILE_NAME,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-script-folder-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(windows)]
fn script_command(script: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = if script.extension().is_some_and(|extension| extension == "cmd") {
        Command::new(script)
    } else {
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script);
        shell
    };
    command.creation_flags(super::command_flags::CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn script_command(script: &Path) -> Command {
    let mut command = Command::new("/bin/sh");
    command.arg(script);
    command
}

fn run(script: &Path, args: &[&str], variables: &[(&str, &str)], input: &str) -> Output {
    let mut command = script_command(script);
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for name in ["FUYU_AGENT_STATUS", "CURSOR_VERSION", "ORCA_AGENT_SESSION_ID", "ORCA_TERMINAL_HANDLE"] {
        command.env_remove(name);
    }
    command.envs(variables.iter().copied());
    let mut child = command.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn scripts_only_use_the_folder_they_are_in() {
    let root = temp_dir("own");
    let (home, other) = (root.join("home"), root.join("other"));
    let gemini = root.join("gemini");
    for dir in [&home, &other, &gemini.join("antigravity-cli")] {
        fs::create_dir_all(dir).unwrap();
    }
    install_agent_hook_scripts(&home).unwrap();
    claude_statusline::install(&root.join("settings.json"), &home).unwrap();
    antigravity_statusline::install(&gemini, &home).unwrap();
    for next in [claude_statusline::NEXT_FILE_NAME, antigravity_statusline::NEXT_FILE_NAME] {
        fs::write(home.join(next), "echo from-home").unwrap();
        fs::write(other.join(next), "echo from-other").unwrap();
    }
    let before = names(&other);
    let status_path = other.join("agent-status.json");
    let variables = [("FOCUSD_AGENT_STATUS_DIR", other.to_str().unwrap()), ("FOCUSD_AGENT_STATUS_PATH", status_path.to_str().unwrap())];

    let limits = json!({ "rate_limits": { "five_hour": { "used_percentage": 7 } } }).to_string();
    let context = json!({ "conversation_id": "c", "context_window": { "context_window_size": 5 } }).to_string();
    for (script, input, snapshot) in [
        (claude_statusline::SCRIPT_FILE_NAME, &limits, claude_statusline::SNAPSHOT_FILE_NAME),
        (antigravity_statusline::SCRIPT_FILE_NAME, &context, antigravity_statusline::SNAPSHOT_FILE_NAME),
    ] {
        let out = run(&home.join(script), &[], &variables, input);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-home", "{script}: {out:?}");
        assert_eq!(&fs::read_to_string(home.join(snapshot)).unwrap(), input, "{script}");
    }

    let session = json!({ "session_id": "s-1", "cwd": "work", "source": "startup" }).to_string();
    run(&home.join(AGENT_RUNNING_SCRIPT_FILE_NAME), &["codex"], &variables, "");
    run(&home.join(AGENT_RUNNING_SCRIPT_FILE_NAME), &["codex", "notification"], &variables, &session);
    run(&home.join(AGENT_STATUS_SCRIPT_FILE_NAME), &["qwen", "running"], &variables, "");
    run(&home.join(AGENT_SESSION_SCRIPT_FILE_NAME), &["codex", "start"], &variables, &session);
    for made in ["agent-codex-running.flag", "agent-qwen-running.flag", "agent-sessions"] {
        assert!(home.join(made).exists(), "{made}");
    }
    assert_eq!(names(&home.join("agent-notifications")).len(), 1);
    assert_eq!(names(&other), before);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn orca_ids_are_saved_only_when_they_are_plain_names() {
    let home = temp_dir("orca");
    install_agent_hook_scripts(&home).unwrap();
    let script = home.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    for id in ["e11360bf-A_1", "a b", "a&b", "a!b", ";ab"] {
        run(&script, &["codex", "notification"], &[("ORCA_AGENT_SESSION_ID", id)], "{\"n\":1}\n");
        run(&script, &["codex", "session"], &[("ORCA_TERMINAL_HANDLE", id)], "{\"n\":2}\n");
    }
    run(&script, &["codex", "session"], &[("ORCA_TERMINAL_HANDLE", "term_ab-1.2")], "{\"n\":2}\n");
    assert_eq!(names(&home.join("agent-notifications")).len(), 5, "the input itself is always kept");
    assert_eq!(names(&home.join("agent-orca-chats")), ["e11360bf-A_1.json"]);
    assert_eq!(names(&home.join("agent-terminals")), ["e11360bf-A_1.json", "term_ab-1.2.json"]);
    let saved = fs::read_to_string(home.join("agent-terminals").join("e11360bf-A_1.json")).unwrap();
    assert_eq!(saved.trim(), "{\"n\":2}");
    fs::remove_dir_all(&home).unwrap();
}
