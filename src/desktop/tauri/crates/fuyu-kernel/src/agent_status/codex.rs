use std::{
    fs,
    path::{Path, PathBuf},
};

use super::codex_hooks::{install_codex_status_hooks, uninstall_codex_status_hooks};
use super::codex_version::codex_runs_async_hooks;
use super::harness::{Harness, HookEnv, Hooks, RemoteFiles, StatusLight};
use super::hooks_state::{codex_hooks_state, HookInstallState};
use super::session_mode::hands_approvals_back;
use super::session_scan::{cached_permission_mode, read_tail};
use super::sessions::parse_codex_tail;
use super::markers::{
    CODEX_RUNNING_HOLD_FILE_NAME, CODEX_RUNNING_MARKER_FILE_NAME, CODEX_SAVED_INPUT_FILE_NAMES,
};

pub const PROVIDER: &str = "codex";

pub const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: Some(Hooks {
        install,
        check: hooks_state,
        uninstall,
    }),
    status_light: Some(StatusLight {
        running_marker: CODEX_RUNNING_MARKER_FILE_NAME,
        running_hold: CODEX_RUNNING_HOLD_FILE_NAME,
        saved_inputs: CODEX_SAVED_INPUT_FILE_NAMES,
    }),
    sessions: None,
    remote: Some(RemoteFiles {
        find: &[
            "find .codex/sessions -mindepth 4 -maxdepth 4 -type f -name '*.jsonl' -mmin -\"$W\" 2>/dev/null",
            "[ -f .codex/session_index.jsonl ] && echo .codex/session_index.jsonl",
        ],
        session_dirs: &[".codex/sessions/"],
        files: &[".codex/session_index.jsonl"],
        checkpoint_dirs: &[],
    }),
};

pub fn prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    vec![super::codex_usage::codex_home(home_dir).join("AGENTS.md")]
}

fn config_path(home_dir: &Path) -> PathBuf {
    super::codex_usage::codex_home(home_dir).join("config.toml")
}

fn install(env: &HookEnv) -> Result<(), String> {
    install_codex_status_hooks(
        &config_path(env.home_dir),
        env.running_script,
        env.status_script,
        codex_runs_async_hooks(env.home_dir) == Some(true),
    )
}

fn uninstall(env: &HookEnv) -> Result<(), String> {
    let config = config_path(env.home_dir);
    let had_config = config.exists();
    uninstall_codex_status_hooks(&config)?;
    let default_dir = env.home_dir.join(".codex");
    if had_config && !config.exists() && config.parent() == Some(default_dir.as_path()) {
        super::uninstall::remove_empty_dirs(&default_dir, env.home_dir);
    }
    Ok(())
}

fn hooks_state(env: &HookEnv) -> HookInstallState {
    codex_hooks_state(
        fs::read_to_string(config_path(env.home_dir)).ok().as_deref(),
        env.running_script,
        env.status_script,
        codex_runs_async_hooks(env.home_dir),
    )
}

pub fn reviews_its_own_approvals(session_id: &str, rollout: Option<&Path>) -> bool {
    let from_rollout = rollout
        .and_then(read_tail)
        .and_then(|tail| parse_codex_tail(&tail).permission_mode);
    hands_approvals_back(from_rollout.or_else(|| cached_permission_mode(PROVIDER, session_id)))
}
