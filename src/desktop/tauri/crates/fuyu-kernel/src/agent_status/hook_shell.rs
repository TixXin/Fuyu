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
    Unquoted,
}

impl HookShell {
    pub fn running(self, script: &Path, provider: &str, timeout: i64) -> Value {
        self.entry(timeout, script, &[provider], || agent_running_command(script, provider), any_shell_running_command)
    }

    pub fn running_with(self, script: &Path, provider: &str, arg: &str, timeout: i64) -> Value {
        self.entry(timeout, script, &[provider, arg], || agent_running_command_with(script, provider, arg), any_shell_running_command)
    }

    pub fn status(self, script: &Path, provider: &str, phase: &str, timeout: i64) -> Value {
        self.entry(timeout, script, &[provider, phase], || agent_status_command(script, provider, phase), any_shell_script_command)
    }

    fn entry(self, timeout: i64, script: &Path, args: &[&str], cmd: impl Fn() -> String, any: fn(&Path, &[&str]) -> String) -> Value {
        let command = match self {
            Self::Cmd => cmd(),
            Self::Any => any(script, args),
            Self::Unquoted => unquoted_command(script, args).unwrap_or_else(|| any(script, args)),
        };
        command_hook_entry(command, timeout)
    }
}

#[cfg(windows)]
fn unquoted_command(script: &Path, args: &[&str]) -> Option<String> {
    let plain = |path: &Path| {
        let text = path.to_string_lossy().replace('\\', "/");
        text.chars().all(|c| c.is_alphanumeric() || matches!(c, ':' | '/' | '.' | '_' | '-' | '~')).then_some(text)
    };
    let short = || Some(fuyu_platform::win32::known_folder::short_name_of(script.parent()?)?.join(script.file_name()?));
    let path = plain(script).or_else(|| plain(&short()?))?;
    let run = match script.extension().is_some_and(|kind| kind == "ps1") {
        true => {
            let powershell = super::system_programs::SystemPrograms::installed().with_forward_slashes().powershell;
            format!("{powershell} -NoProfile -ExecutionPolicy Bypass -File {path}")
        }
        false => path,
    };
    Some(format!("{run} {}", args.join(" ")))
}

#[cfg(not(windows))]
fn unquoted_command(_script: &Path, _args: &[&str]) -> Option<String> {
    None
}
