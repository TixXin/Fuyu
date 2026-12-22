use std::{
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

use serde_json::{json, Value};

use super::command_flags::CREATE_NO_WINDOW;
use super::{install_agent_hook_scripts, AGENT_STATUS_FILE_NAME, AGENT_STATUS_SCRIPT_FILE_NAME};

fn app_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu 钩子&'x [{name}] {}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    install_agent_hook_scripts(&dir).unwrap();
    dir
}

fn quiet(command: &mut Command, flags: u32) -> &mut Command {
    command
        .env_remove("FUYU_AGENT_STATUS")
        .env_remove("FOCUSD_AGENT_STATUS_DIR")
        .env_remove("FOCUSD_AGENT_STATUS_PATH")
        .env_remove("CURSOR_VERSION")
        .env_remove("ORCA_AGENT_SESSION_ID")
        .creation_flags(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
}

fn powershell(script: &Path, args: &[&str], flags: u32, input: &str) -> Output {
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script).args(args);
    feed(quiet(&mut command, flags).spawn().unwrap(), input).wait_with_output().unwrap()
}

fn feed(mut child: Child, input: &str) -> Child {
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_status_script_keeps_the_text_other_agents_saved() {
    let dir = app_dir("status");
    let path = dir.join(AGENT_STATUS_FILE_NAME);
    for name in ["中", "我的代理"] {
        let other = json!({ "phase": "running", "name": name, "title": "修复😀", "cwd": "D:\\项目", "updatedAt": 7 });
        fs::write(&path, json!({ "codex": { "phase": "running", "updatedAt": 5 }, "my-agent": other, "updatedAt": 7 }).to_string()).unwrap();
        let out = powershell(&dir.join(AGENT_STATUS_SCRIPT_FILE_NAME), &["claudeCode", "completed"], CREATE_NO_WINDOW, "");
        assert!(out.status.success(), "{out:?}");
        let status = read_json(&path);
        assert_eq!(status["my-agent"], other);
        assert_eq!(status["codex"]["phase"], json!("running"));
        assert_eq!(status["claudeCode"]["phase"], json!("completed"));
    }
    fs::remove_dir_all(&dir).unwrap();
}
