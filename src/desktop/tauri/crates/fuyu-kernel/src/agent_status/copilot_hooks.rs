use std::{fs, path::Path};

use serde_json::{json, Map, Value};

use super::claude_hooks::{powershell_batch_call, powershell_literal, APPROVAL_HOOK_TIMEOUT_SECONDS};
use super::codex_hooks::cmd_would_expand;
use super::copilot::{home, PROVIDER};
use super::harness::HookEnv;
use super::hooks_state::HookInstallState;
use super::{write_text_file, AGENT_APPROVAL_SCRIPT_FILE_NAME, AGENT_RUNNING_NOTIFICATION_ARG};

pub const HOOKS_FILE: &str = "hooks/fuyu-island.json";

struct Hook {
    event: &'static str,
    script: Script,
    args: &'static [&'static str],
    timeout: i64,
}

#[derive(Clone, Copy)]
enum Script {
    Running,
    Status,
    Approval,
}

const HOOKS: [Hook; 5] = [
    Hook { event: "UserPromptSubmit", script: Script::Running, args: &[], timeout: 5 },
    Hook { event: "PreToolUse", script: Script::Running, args: &[], timeout: 5 },
    Hook { event: "PermissionRequest", script: Script::Running, args: &[AGENT_RUNNING_NOTIFICATION_ARG], timeout: 5 },
    Hook { event: "PermissionRequest", script: Script::Approval, args: &["permission"], timeout: APPROVAL_HOOK_TIMEOUT_SECONDS },
    Hook { event: "Stop", script: Script::Status, args: &["completed"], timeout: 10 },
];

pub fn hooks_config(env: &HookEnv) -> Value {
    let approval = env.status_script.with_file_name(AGENT_APPROVAL_SCRIPT_FILE_NAME);
    let mut events = Map::new();
    for hook in &HOOKS {
        let script = match hook.script {
            Script::Running => env.running_script,
            Script::Status => env.status_script,
            Script::Approval => approval.as_path(),
        };
        let entry = json!({
            "type": "command",
            "bash": bash_command(script, hook.args),
            "powershell": powershell_command(hook.script, script, hook.args),
            "timeoutSec": hook.timeout,
        });
        if let Value::Array(list) = events.entry(hook.event).or_insert_with(|| json!([])) {
            list.push(entry);
        }
    }
    json!({ "version": 1, "hooks": events })
}

fn bash_command(script: &Path, args: &[&str]) -> String {
    let quoted = format!("'{}'", script.to_string_lossy().replace('\'', "'\\''"));
    let run = [format!("/bin/sh {quoted} {PROVIDER}")]
        .into_iter()
        .chain(args.iter().map(|arg| (*arg).to_string()))
        .collect::<Vec<_>>()
        .join(" ");
    format!("[ -f {quoted} ] && exec {run} || exit 0")
}

fn powershell_command(kind: Script, script: &Path, args: &[&str]) -> String {
    let path = script.to_string_lossy();
    let quoted = powershell_literal(&path);
    if matches!(kind, Script::Running) && cmd_would_expand(&path) {
        let args = [PROVIDER].into_iter().chain(args.iter().copied()).collect::<Vec<_>>().join(" ");
        let run = powershell_batch_call("cmd.exe", &path, &args);
        return format!("if (Test-Path -LiteralPath {quoted}) {{ {run}; exit $LASTEXITCODE }} else {{ exit 0 }}");
    }
    let head = match kind {
        Script::Running => format!("& {quoted} {PROVIDER}"),
        Script::Status | Script::Approval => {
            format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -File {quoted} {PROVIDER}")
        }
    };
    let run = [head].into_iter().chain(args.iter().map(|arg| (*arg).to_string())).collect::<Vec<_>>().join(" ");
    format!("if (Test-Path -LiteralPath {quoted}) {{ {run}; exit $LASTEXITCODE }} else {{ exit 0 }}")
}

pub fn install(env: &HookEnv) -> Result<(), String> {
    let dir = home(env.home_dir);
    if !dir.is_dir() {
        return Ok(());
    }
    install_into(&dir, &hooks_config(env))
}

pub fn uninstall(env: &HookEnv) -> Result<(), String> {
    let dir = home(env.home_dir);
    super::uninstall::remove_own_file(&dir.join(HOOKS_FILE), &dir)
}

pub fn install_into(dir: &Path, config: &Value) -> Result<(), String> {
    let path = dir.join(HOOKS_FILE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Failed to create the Copilot hooks folder: {error}"))?;
    }
    let content = serde_json::to_string_pretty(config).map_err(|error| format!("Failed to serialize Copilot hooks: {error}"))?;
    write_text_file(&path, &content)
}

pub fn check(env: &HookEnv) -> HookInstallState {
    let dir = home(env.home_dir);
    if !dir.is_dir() {
        return HookInstallState::Absent;
    }
    state_in(&dir, &hooks_config(env))
}

pub fn state_in(dir: &Path, config: &Value) -> HookInstallState {
    let Ok(content) = fs::read_to_string(dir.join(HOOKS_FILE)) else {
        return HookInstallState::NotInstalled;
    };
    match serde_json::from_str::<Value>(&content) {
        Ok(installed) if &installed == config => HookInstallState::Current,
        _ => HookInstallState::Outdated,
    }
}
