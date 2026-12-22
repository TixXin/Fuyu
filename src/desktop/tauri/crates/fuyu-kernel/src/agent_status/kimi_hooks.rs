use std::{fs, path::Path};

use super::codex_hooks::{
    agent_running_command, agent_running_command_with, agent_status_command, append_hook_block, newline_of, remove_hook_blocks,
    tables_of_others, toml_basic_string, BlockEnd,
};
use super::harness::HookEnv;
use super::hooks_state::HookInstallState;
use super::kimi_code::{home, PROVIDER};
use super::uninstall::write_or_remove;
use super::{is_island_hook_text, normalize_windows_line_endings, write_text_file, AGENT_RUNNING_NOTIFICATION_ARG};

const BLOCK_BEGIN: &str = "# BEGIN Fuyu Agent Status Hooks (Kimi Code)";
const BLOCK_END: &str = "# END Fuyu Agent Status Hooks (Kimi Code)";
const CONFIG_FILE: &str = "config.toml";

pub fn hook_block(running_script: &Path, status_script: &Path) -> String {
    let hooks = [
        ("UserPromptSubmit", agent_running_command(running_script, PROVIDER), 5),
        ("PermissionRequest", agent_running_command_with(running_script, PROVIDER, AGENT_RUNNING_NOTIFICATION_ARG), 5),
        ("Stop", agent_status_command(status_script, PROVIDER, "completed"), 10),
        ("Interrupt", agent_status_command(status_script, PROVIDER, "completed"), 10),
        ("StopFailure", agent_status_command(status_script, PROVIDER, "failed"), 10),
    ];
    let entries: Vec<String> = hooks
        .iter()
        .map(|(event, command, timeout)| {
            format!(
                "[[hooks]]\nevent = \"{event}\"\ncommand = {}\ntimeout = {timeout}",
                toml_basic_string(command)
            )
        })
        .collect();
    format!("{BLOCK_BEGIN}\n{}\n{BLOCK_END}", entries.join("\n\n"))
}

pub fn with_block(content: &str, block: &str) -> Result<String, String> {
    let rest = without_block(content);
    if has_inline_hooks(&rest) {
        return Err("Kimi Code config.toml sets hooks as an inline array; the island cannot add [[hooks]] next to it. Move them to [[hooks]] tables first".to_string());
    }
    Ok(append_hook_block(&rest, &format!("{block}\n"), newline_of(content)))
}

fn without_block(content: &str) -> String {
    remove_hook_blocks(content, (BLOCK_BEGIN, BLOCK_END), BlockEnd::Newline, without_our_hooks)
}

fn without_our_hooks(block: &str) -> String {
    tables_of_others(block, |header, table| header == "[[hooks]]" && is_island_hook_text(table))
}

fn has_inline_hooks(content: &str) -> bool {
    let mut top_level = true;
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') {
            top_level = false;
        } else if top_level && line.strip_prefix("hooks").is_some_and(|rest| rest.trim_start().starts_with('=')) {
            return true;
        }
    }
    false
}

pub fn install(env: &HookEnv) -> Result<(), String> {
    let dir = home(env.home_dir);
    if !dir.is_dir() {
        return Ok(());
    }
    install_into(&dir, &hook_block(env.running_script, env.status_script))
}

pub fn install_into(dir: &Path, block: &str) -> Result<(), String> {
    let path = dir.join(CONFIG_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("Failed to read Kimi Code config.toml: {error}")),
    };
    let next = with_block(&content, block)?;
    if next != content {
        write_text_file(&path, &next)?;
    }
    Ok(())
}

pub fn uninstall(env: &HookEnv) -> Result<(), String> {
    uninstall_from(&home(env.home_dir))
}

pub fn uninstall_from(dir: &Path) -> Result<(), String> {
    let path = dir.join(CONFIG_FILE);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Failed to read Kimi Code config.toml: {error}")),
    };
    let cleaned = without_block(&content);
    if cleaned == content {
        return Ok(());
    }
    write_or_remove(&path, &cleaned, dir)
}

pub fn check(env: &HookEnv) -> HookInstallState {
    let dir = home(env.home_dir);
    if !dir.is_dir() {
        return HookInstallState::Absent;
    }
    let Ok(content) = fs::read_to_string(dir.join(CONFIG_FILE)) else {
        return HookInstallState::NotInstalled;
    };
    block_state(&content, &hook_block(env.running_script, env.status_script))
}

pub fn block_state(content: &str, block: &str) -> HookInstallState {
    let content = normalize_windows_line_endings(content);
    if content.contains(&normalize_windows_line_endings(block)) {
        HookInstallState::Current
    } else if content.contains(BLOCK_BEGIN) || is_island_hook_text(&content) {
        HookInstallState::Outdated
    } else {
        HookInstallState::NotInstalled
    }
}
