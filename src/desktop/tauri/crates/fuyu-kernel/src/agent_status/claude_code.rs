use std::{
    fs,
    path::{Path, PathBuf},
};

use super::claude_statusline;
use super::claude_hooks::{has_exec_form_hooks, has_fixed_port_hooks, has_unguarded_windows_hooks, install_claude_code_status_hooks, uninstall_claude_code_status_hooks, ApprovalHook};
use super::harness::{Harness, HookEnv, Hooks, RemoteFiles, StatusLight};
use super::hooks_state::{claude_code_hooks_state, HookInstallState};
use super::markers::{
    CLAUDE_CODE_RUNNING_HOLD_FILE_NAME, CLAUDE_CODE_RUNNING_MARKER_FILE_NAME,
    CLAUDE_CODE_SAVED_INPUT_FILE_NAMES,
};

pub const PROVIDER: &str = "claudeCode";

pub const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: Some(Hooks {
        install,
        check: hooks_state,
        uninstall,
    }),
    status_light: Some(StatusLight {
        running_marker: CLAUDE_CODE_RUNNING_MARKER_FILE_NAME,
        running_hold: CLAUDE_CODE_RUNNING_HOLD_FILE_NAME,
        saved_inputs: CLAUDE_CODE_SAVED_INPUT_FILE_NAMES,
    }),
    sessions: None,
    remote: Some(RemoteFiles {
        find: &["find .claude/projects -mindepth 2 -maxdepth 2 -type f -name '*.jsonl' -mmin -\"$W\" 2>/dev/null"],
        session_dirs: &[".claude/projects/"],
        files: &[],
        checkpoint_dirs: &[],
    }),
};

pub fn config_dir(home_dir: &Path) -> PathBuf {
    super::config_dirs::override_for(PROVIDER)
        .or_else(|| {
            super::config_dirs::process_env("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
        })
        .unwrap_or_else(|| home_dir.join(".claude"))
}

pub fn prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    vec![config_dir(home_dir).join("CLAUDE.md")]
}

fn default_dir(home_dir: &Path) -> PathBuf {
    home_dir.join(".claude")
}

fn settings_path(home_dir: &Path) -> PathBuf {
    config_dir(home_dir).join("settings.json")
}

fn install(env: &HookEnv) -> Result<(), String> {
    install_claude_code_status_hooks(
        &settings_path(env.home_dir),
        env.running_script,
        env.status_script,
        approval_hook().as_ref(),
        crate::agent_approval::hook_endpoint_unknown(),
    )?;
    match env.running_script.parent() {
        Some(app_dir) => {
            let settings = settings_path(env.home_dir);
            claude_statusline::ORIGIN.adopt(app_dir, [&settings, &default_dir(env.home_dir).join("settings.json")])?;
            claude_statusline::install(&settings, app_dir)
        }
        None => Ok(()),
    }
}

pub fn upgrade_exec_form_hooks(app_dir: &Path, home_dir: &Path) -> Result<bool, String> {
    let _turn = super::hook_turn::take(home_dir)?;
    let Ok(text) = fs::read_to_string(settings_path(home_dir)) else {
        return Ok(false);
    };
    let Ok(config) = super::json_text::parse(&text) else {
        return Ok(false);
    };
    let unguarded = cfg!(windows) && has_unguarded_windows_hooks(&config["hooks"]);
    if !unguarded && !has_exec_form_hooks(&config["hooks"]) && !has_fixed_port_hooks(&config["hooks"]) {
        return Ok(false);
    }
    super::install_agent_hook_scripts(app_dir)?;
    let running_script = app_dir.join(super::AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status_script = app_dir.join(super::AGENT_STATUS_SCRIPT_FILE_NAME);
    install(&HookEnv { home_dir, running_script: &running_script, status_script: &status_script })?;
    Ok(true)
}

fn uninstall(env: &HookEnv) -> Result<(), String> {
    let settings = settings_path(env.home_dir);
    let default_dir = default_dir(env.home_dir);
    let had_settings = settings.exists();
    let status_line = env.running_script.parent().map_or(Ok(()), |app_dir| {
        claude_statusline::ORIGIN.adopt(app_dir, [&settings, &default_dir.join("settings.json")])?;
        claude_statusline::uninstall(&settings, app_dir)
    });
    uninstall_claude_code_status_hooks(&settings)?;
    status_line?;
    if had_settings && !settings.exists() && settings.parent() == Some(default_dir.as_path()) {
        super::uninstall::remove_empty_dirs(&default_dir, env.home_dir);
    }
    Ok(())
}

fn hooks_state(env: &HookEnv) -> HookInstallState {
    let settings = settings_path(env.home_dir);
    let text = fs::read_to_string(&settings).ok();
    let state = claude_code_hooks_state(text.as_deref(), env.running_script, env.status_script, approval_hook().as_ref());
    match (state, env.running_script.parent()) {
        (HookInstallState::Current, Some(app_dir))
            if claude_statusline::never_installed(text.as_deref(), app_dir)
                || claude_statusline::ORIGIN.out_of_place(&settings, app_dir)
                || claude_statusline::script_outdated(text.as_deref(), app_dir) =>
        {
            HookInstallState::Outdated
        }
        _ => state,
    }
}

fn approval_hook() -> Option<ApprovalHook> {
    crate::agent_approval::hook_token().map(|_| ApprovalHook)
}
