use std::{fs, path::Path};

use serde::Serialize;

use super::harness::{self, HookEnv, Hooks};
use super::{
    antigravity, antigravity_statusline, claude_code, claude_statusline, dsh, dsh_hooks, hook_turn, install_agent_hook_scripts, remove_legacy_hook_scripts,
    AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_STATUS_SCRIPT_FILE_NAME,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentHookResult {
    pub provider: String,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentHooksBatchResult {
    pub results: Vec<AgentHookResult>,
    pub dsh_bridge: Option<String>,
}

fn find_hooks(provider: &str) -> Option<&'static Hooks> {
    harness::with_hooks()
        .find(|(id, _)| *id == provider)
        .map(|(_, hooks)| hooks)
}

fn with_env<T>(app_dir: &Path, home_dir: &Path, run: impl FnOnce(&HookEnv) -> T) -> T {
    let running_script = app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status_script = app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    run(&HookEnv {
        home_dir,
        running_script: &running_script,
        status_script: &status_script,
    })
}

pub fn install_in(
    app_dir: &Path,
    home_dir: &Path,
    providers: &[String],
) -> Result<AgentHooksBatchResult, String> {
    fs::create_dir_all(app_dir)
        .map_err(|error| format!("Failed to create app data directory: {error}"))?;
    let _turn = hook_turn::take(home_dir)?;
    install_agent_hook_scripts(app_dir)?;
    let (results, dsh_bridge) = with_env(app_dir, home_dir, |env| {
        let results = providers
            .iter()
            .map(|provider| AgentHookResult {
                provider: provider.clone(),
                error: match find_hooks(provider) {
                    Some(hooks) => (hooks.install)(env).err(),
                    None => Some(format!("Unknown agent: {provider}")),
                },
            })
            .collect::<Vec<_>>();
        let dsh_bridge = providers
            .iter()
            .any(|provider| provider == dsh::PROVIDER)
            .then(|| dsh_hooks::bridge_lines(env))
            .flatten();
        (results, dsh_bridge)
    });
    remove_legacy_hook_scripts(app_dir);
    Ok(AgentHooksBatchResult { results, dsh_bridge })
}

pub fn install_in_with_mode(
    app_dir: &Path,
    home_dir: &Path,
    providers: &[String],
    automatic: bool,
    allow_auto: bool,
) -> Result<AgentHooksBatchResult, String> {
    if automatic && !allow_auto {
        return Ok(AgentHooksBatchResult { results: Vec::new(), dsh_bridge: None });
    }
    install_in(app_dir, home_dir, providers)
}

pub fn uninstall_in(app_dir: &Path, home_dir: &Path, provider: &str) -> Result<(), String> {
    let hooks = find_hooks(provider).ok_or_else(|| format!("Unknown agent: {provider}"))?;
    let _turn = hook_turn::take(home_dir)?;
    with_env(app_dir, home_dir, |env| (hooks.uninstall)(env))
}

pub fn has_hooks(provider: &str) -> bool {
    find_hooks(provider).is_some()
}

pub fn leave_folder(app_dir: &Path, home_dir: &Path, provider: &str, new_dir: &Path) -> Result<(), String> {
    let _turn = hook_turn::take(home_dir)?;
    match provider {
        claude_code::PROVIDER => claude_statusline::ORIGIN.keep_for(&new_dir.join("settings.json"), app_dir)?,
        antigravity::PROVIDER => antigravity_statusline::ORIGIN.keep_for(&antigravity_statusline::settings_path(new_dir), app_dir)?,
        _ => {}
    }
    uninstall_in(app_dir, home_dir, provider)
}

#[cfg(test)]
#[path = "per_agent_hooks_tests.rs"]
mod tests;
