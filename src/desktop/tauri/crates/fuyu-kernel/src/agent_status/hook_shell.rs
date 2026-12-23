use std::path::Path;

use serde_json::Value;

use super::claude_hooks::command_hook_entry;
use super::codex_hooks::{
    agent_running_command, agent_running_command_with, agent_status_command, any_shell_running_command, any_shell_script_command,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookShell {
    Cmd,
    Any,
    NamedPowerShell,
}

impl HookShell {
    pub fn running(self, script: &Path, provider: &str, timeout: i64) -> Value {
        self.entry(timeout, || agent_running_command(script, provider), || any_shell_running_command(script, &[provider]))
    }

    pub fn running_with(self, script: &Path, provider: &str, arg: &str, timeout: i64) -> Value {
        self.entry(
            timeout,
            || agent_running_command_with(script, provider, arg),
            || any_shell_running_command(script, &[provider, arg]),
        )
    }

    pub fn status(self, script: &Path, provider: &str, phase: &str, timeout: i64) -> Value {
        self.entry(
            timeout,
            || agent_status_command(script, provider, phase),
            || any_shell_script_command(script, &[provider, phase]),
        )
    }

    fn entry(self, timeout: i64, cmd: impl Fn() -> String, any: impl Fn() -> String) -> Value {
        let mut entry = command_hook_entry(if self == Self::Cmd { cmd() } else { any() }, timeout);
        if cfg!(windows) && self == Self::NamedPowerShell {
            entry["hooks"][0]["shell"] = Value::from("powershell");
        }
        entry
    }
}
