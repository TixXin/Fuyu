pub mod antigravity;
pub mod antigravity_focus;
pub mod antigravity_plugin;
pub mod antigravity_remote;
pub mod antigravity_statusline;
pub mod auto_hooks;
pub mod background_tasks;
pub mod claude_code;
pub mod claude_compat;
pub mod claude_desktop;
pub mod claude_desktop_focus;
pub mod claude_desktop_usage;
pub mod claude_hooks;
pub mod claude_statusline;
pub mod codex;
pub mod codex_hooks;
pub mod codex_oauth_usage;
pub mod codex_threads;
pub mod codex_usage;
pub mod codex_version;
pub mod command_flags;
pub mod commands;
pub mod config_dirs;
pub mod context_window;
pub mod control;
pub mod copilot;
pub mod copilot_hooks;
pub mod cost;
pub mod cursor;
pub mod cursor_focus;
pub mod doubao;
pub mod droid;
pub mod droid_hooks;
pub mod dsh;
pub mod dsh_hooks;
pub mod dsh_patch;
pub mod editor_extension;
pub mod editor_terminal;
pub mod env;
pub mod external;
pub mod failure_reason;
pub mod focus;
pub mod focus_log;
pub mod git_state;
pub mod grok;
pub mod harness;
pub mod hermes;
pub mod hook_turn;
pub mod hook_shell;
pub mod hooks_state;
pub mod host;
pub mod host_icon;
pub mod host_usage;
pub mod json_config;
pub mod json_text;
#[cfg(test)]
mod idle_probe;
pub mod kimi_code;
pub mod kimi_hooks;
pub mod magpie;
pub mod markers;
pub mod mcp_config;
pub mod merged_usage;
pub mod mimo;
pub mod notices;
pub mod notifications;
pub mod opencode;
pub mod orca;
pub mod orca_bots;
pub mod orca_focus;
pub mod orca_sessions;
pub mod pending_status;
pub mod per_agent_hooks;
pub mod pi;
pub mod push_detail;
pub mod quota;
pub mod quota_prefs;
pub mod remote_fetch;
pub mod remote_hosts;
pub mod remote_sessions;
pub mod remote_setup;
pub mod reply_marker;
pub mod reply_text;
pub mod session_files;
pub mod session_host;
pub mod session_memory;
pub mod session_mode;
pub mod session_process;
pub mod session_records;
pub mod scan_hub;
pub mod session_scan;
pub mod sessions;
pub mod snapshot;
pub mod sound_packs;
pub mod status_watch;
pub mod subagents;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod hook_config_safety_tests;
#[cfg(test)]
mod hook_lifecycle_tests;
#[cfg(test)]
mod script_folder_tests;
#[cfg(test)]
#[cfg(windows)]
mod windows_hook_scripts_tests;
#[cfg(test)]
#[cfg(not(windows))]
mod mac_hook_scripts_tests;
#[cfg(windows)]
mod system_programs;
pub mod third_party;
pub mod tide;
pub mod statusline_origin;
pub mod title;
pub mod tmux;
pub mod todo_list;
pub mod token_history;
pub mod tool_call;
pub mod trae;
pub mod transcript;
pub mod uninstall;
pub mod usage;
pub mod wezterm;
pub mod window_focus;
pub mod workbuddy;
pub mod workbuddy_focus;
#[cfg(windows)]
pub mod wt_focus;
pub mod zcode;

include!(concat!(env!("OUT_DIR"), "/compat_harnesses.rs"));

use std::{fs, path::Path};

use serde::Serialize;

pub use claude_compat::{claimed_elsewhere, compat_input, compat_reply};
pub use claude_desktop::app_dirs as claude_desktop_dirs;
pub use codex::reviews_its_own_approvals as codex_reviews_its_own_approvals;
pub use external::{clear_external_owner, clear_external_status, report_external_status};
pub use sessions::parse_timestamp_ms;
pub use snapshot::PersistedAgentStatus;
pub use uninstall::{cleanup_for_app_uninstall, restore_hooks_after_reinstall, AgentHooksUninstallResult};

use env::windows_home_dir;
use harness::HookEnv;
use hooks_state::{script_outdated, AgentHooksState};
use markers::{apply_agent_running_markers, remove_agent_marker_files, remove_legacy_hook_inputs};
use snapshot::{
    agent_status_snapshot_from_persisted, current_unix_millis, default_agent_phase,
    default_agent_status_snapshot, default_persisted_agent_status, AgentStatusSnapshot,
    AgentTaskStatus,
};

pub const PLUGIN_ID: &str = "agents";
pub const LAST_MESSAGE_MAX_CHARS: usize = 200;
pub const AGENT_STATUS_FILE_NAME: &str = "agent-status.json";

#[cfg(windows)]
pub const AGENT_RUNNING_SCRIPT_FILE_NAME: &str = "fuyu-agent-running.cmd";
#[cfg(windows)]
pub const AGENT_STATUS_SCRIPT_FILE_NAME: &str = "fuyu-agent-status.ps1";
#[cfg(windows)]
pub const AGENT_SESSION_SCRIPT_FILE_NAME: &str = "fuyu-agent-session.ps1";
#[cfg(not(windows))]
pub const AGENT_RUNNING_SCRIPT_FILE_NAME: &str = "fuyu-agent-running.sh";
#[cfg(not(windows))]
pub const AGENT_STATUS_SCRIPT_FILE_NAME: &str = "fuyu-agent-status.sh";
#[cfg(not(windows))]
pub const AGENT_SESSION_SCRIPT_FILE_NAME: &str = "fuyu-agent-session.sh";

pub const AGENT_HOOK_SIGNATURE: &str = "fuyu-agent-";
const LEGACY_AGENT_HOOK_SIGNATURE: &str = "focusd-agent-";
const LEGACY_SCRIPT_FILE_NAMES: [&str; 4] = [
    "focusd-agent-running.cmd",
    "focusd-agent-status.ps1",
    "focusd-agent-session.ps1",
    "focusd-agent-approval.ps1",
];

pub fn is_island_hook_text(text: &str) -> bool {
    text.contains(AGENT_HOOK_SIGNATURE) || text.contains(LEGACY_AGENT_HOOK_SIGNATURE)
}

pub const AGENT_RUNNING_NOTIFICATION_ARG: &str = "notification";

#[cfg(windows)]
pub const AGENT_RUNNING_SCRIPT: &str = include_str!("hooks/fuyu-agent-running.cmd");
#[cfg(windows)]
pub const AGENT_STATUS_SCRIPT: &str = include_str!("hooks/fuyu-agent-status.ps1");
#[cfg(windows)]
pub const AGENT_SESSION_SCRIPT: &str = include_str!("hooks/fuyu-agent-session.ps1");
#[cfg(windows)]
pub const AGENT_APPROVAL_SCRIPT_FILE_NAME: &str = "fuyu-agent-approval.ps1";
#[cfg(windows)]
pub const AGENT_APPROVAL_SCRIPT: &str = include_str!("hooks/fuyu-agent-approval.ps1");
#[cfg(not(windows))]
pub const AGENT_RUNNING_SCRIPT: &str = include_str!("hooks/fuyu-agent-running.sh");
#[cfg(not(windows))]
pub const AGENT_STATUS_SCRIPT: &str = include_str!("hooks/fuyu-agent-status.sh");
#[cfg(not(windows))]
pub const AGENT_SESSION_SCRIPT: &str = include_str!("hooks/fuyu-agent-session.sh");
#[cfg(not(windows))]
pub const AGENT_APPROVAL_SCRIPT_FILE_NAME: &str = "fuyu-agent-approval.sh";
#[cfg(not(windows))]
pub const AGENT_APPROVAL_SCRIPT: &str = include_str!("hooks/fuyu-agent-approval.sh");

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentHooksInstallResult {
    pub scripts_dir: String,
    pub status_path: String,
    pub installed_at: i64,
    pub remotes: Vec<remote_setup::RemoteResult>,
    pub dsh_bridge: Option<String>,
}

pub fn may_change_hook_files() -> bool {
    env::dev_lane().is_none()
}

pub fn may_auto_change_hooks_for(lane: Option<u32>, source: fuyu_base::home_dir::Source) -> bool {
    lane.is_none() && fuyu_base::home_dir::allows_auto_hooks(source)
}

pub fn may_auto_change_hooks() -> bool {
    may_auto_change_hooks_for(env::dev_lane(), fuyu_base::home_dir::source())
}

pub fn own_dir(app_dir: &Path) -> std::path::PathBuf {
    match fuyu_base::home_dir::current().filter(|_| !may_change_hook_files()) {
        Some(home) => home.to_path_buf(),
        None => app_dir.to_path_buf(),
    }
}

pub fn read_agent_status_in(app_dir: &Path) -> AgentStatusSnapshot {
    let status_path = app_dir.join(AGENT_STATUS_FILE_NAME);
    let status_path_display = status_path.to_string_lossy().to_string();
    let late = pending_status::read(app_dir);
    let persisted = fs::read_to_string(&status_path)
        .ok()
        .and_then(|content| serde_json::from_str::<PersistedAgentStatus>(&content).ok());
    let mut snapshot = match persisted {
        Some(persisted) => agent_status_snapshot_from_persisted(pending_status::merged(persisted, late), status_path_display),
        None if !late.is_empty() => {
            agent_status_snapshot_from_persisted(pending_status::merged(default_persisted_agent_status(), late), status_path_display)
        }
        None => default_agent_status_snapshot(status_path_display),
    };
    apply_agent_running_markers(app_dir, &mut snapshot);
    snapshot
}

pub fn clear_agent_status_in(app_dir: &Path, provider: &str) -> Result<AgentStatusSnapshot, String> {
    let builtin = harness::with_status_light().find(|(id, _)| *id == provider);
    fs::create_dir_all(app_dir)
        .map_err(|error| format!("Failed to create app data directory: {error}"))?;

    let status_path = app_dir.join(AGENT_STATUS_FILE_NAME);
    let status_path_display = status_path.to_string_lossy().to_string();
    let mut persisted = match fs::read_to_string(&status_path) {
        Ok(content) => serde_json::from_str::<PersistedAgentStatus>(&content)
            .unwrap_or_else(|_| default_persisted_agent_status()),
        Err(_) => default_persisted_agent_status(),
    };

    let now = current_unix_millis();
    let cleared_status = AgentTaskStatus {
        phase: default_agent_phase(),
        task_id: None,
        updated_at: now,
    };

    if let Some((id, light)) = builtin {
        persisted.agents.insert(id, cleared_status);
        remove_agent_marker_files(app_dir, light.running_marker, light.running_hold, light.saved_inputs);
    } else {
        if let Some(entry) = persisted.third_party.get_mut(provider) {
            entry.phase = default_agent_phase();
            entry.task_id = None;
            entry.updated_at = now;
        }
        third_party::clear_markers(app_dir, provider);
    }

    let prefix = format!("{provider}-");
    for entry in fs::read_dir(app_dir.join(notifications::NOTIFICATIONS_DIR)).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            fs::remove_file(entry.path()).ok();
        }
    }

    pending_status::remove(app_dir, provider);

    persisted.updated_at = now;
    let content = serde_json::to_string_pretty(&persisted)
        .map_err(|error| format!("Failed to serialize agent status: {error}"))?;
    write_private_text_file(&status_path, &content)?;
    env::notify_host_changed();

    Ok(agent_status_snapshot_from_persisted(
        persisted,
        status_path_display,
    ))
}

pub fn install_agent_status_hooks_in(app_dir: &Path) -> Result<AgentHooksInstallResult, String> {
    fs::create_dir_all(app_dir)
        .map_err(|error| format!("Failed to create app data directory: {error}"))?;

    let home_dir = windows_home_dir()?;
    let turn = hook_turn::take(&home_dir)?;
    install_agent_hook_scripts(app_dir)?;

    let running_script_path = app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status_script_path = app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    let env = HookEnv {
        home_dir: &home_dir,
        running_script: &running_script_path,
        status_script: &status_script_path,
    };
    let errors: Vec<String> = harness::with_hooks()
        .filter_map(|(id, hooks)| (hooks.install)(&env).err().map(|error| format!("{id}: {error}")))
        .collect();
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    let dsh_bridge = dsh_hooks::bridge_lines(&env);
    drop(turn);
    reply_marker::repair();

    Ok(AgentHooksInstallResult {
        scripts_dir: app_dir.to_string_lossy().to_string(),
        status_path: app_dir
            .join(AGENT_STATUS_FILE_NAME)
            .to_string_lossy()
            .to_string(),
        installed_at: current_unix_millis(),
        remotes: {
            let remotes = remote_setup::install_hooks(app_dir);
            remove_legacy_hook_scripts(app_dir);
            remotes
        },
        dsh_bridge,
    })
}

pub fn remove_legacy_hook_scripts(app_dir: &Path) {
    for name in LEGACY_SCRIPT_FILE_NAMES {
        let _ = fs::remove_file(app_dir.join(name));
    }
}

pub fn reinstall_local_hooks_in(app_dir: &Path, home_dir: &Path, allow_auto: bool) -> Result<bool, String> {
    if !allow_auto {
        return Ok(false);
    }
    let _turn = hook_turn::take(home_dir)?;
    let state = read_agent_hooks_state_in(app_dir, home_dir);
    let installed = |id: &str| state.agents.get(id).is_some_and(|hooks| hooks.is_installed());
    if !state.agents.keys().any(|id| installed(id)) {
        return Ok(false);
    }
    install_agent_hook_scripts(app_dir)?;
    let running_script_path = app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status_script_path = app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    let env = HookEnv {
        home_dir,
        running_script: &running_script_path,
        status_script: &status_script_path,
    };
    for (id, hooks) in harness::with_hooks() {
        if installed(id) {
            (hooks.install)(&env)?;
        }
    }
    remove_legacy_hook_scripts(app_dir);
    Ok(true)
}

pub fn reinstall_hooks_after_rename_in(app_dir: &Path) -> Result<bool, String> {
    if !may_auto_change_hooks() {
        return Ok(false);
    }
    let home_dir = windows_home_dir()?;
    if !reinstall_local_hooks_in(app_dir, &home_dir, true)? {
        return Ok(false);
    }
    for remote in remote_setup::install_hooks(app_dir) {
        if let Some(error) = remote.error {
            eprintln!("could not reinstall the hooks on {}: {error}", remote.host);
        }
    }
    Ok(true)
}

pub fn read_agent_hooks_state(app_dir: &Path) -> Result<AgentHooksState, String> {
    let home_dir = windows_home_dir()?;
    Ok(read_agent_hooks_state_in(app_dir, &home_dir))
}

pub fn read_agent_hooks_state_in(app_dir: &Path, home_dir: &Path) -> AgentHooksState {
    let read = |path: &Path| fs::read_to_string(path).ok();
    let running_script_path = app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status_script_path = app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    let env = HookEnv {
        home_dir,
        running_script: &running_script_path,
        status_script: &status_script_path,
    };
    let agents: std::collections::BTreeMap<_, _> =
        harness::with_hooks().map(|(id, hooks)| (id, (hooks.check)(&env))).collect();
    let hooks_installed = agents.values().any(|state| state.is_installed());
    let scripts_outdated = script_outdated(
        read(&app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME)).as_deref(),
        AGENT_RUNNING_SCRIPT,
        hooks_installed,
    ) || script_outdated(
        read(&app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME)).as_deref(),
        AGENT_STATUS_SCRIPT,
        hooks_installed,
    ) || script_outdated(
        read(&app_dir.join(AGENT_SESSION_SCRIPT_FILE_NAME)).as_deref(),
        AGENT_SESSION_SCRIPT,
        hooks_installed,
    ) || script_outdated(
        read(&app_dir.join(AGENT_APPROVAL_SCRIPT_FILE_NAME)).as_deref(),
        AGENT_APPROVAL_SCRIPT,
        hooks_installed,
    );

    AgentHooksState {
        agents,
        scripts_outdated,
    }
}

#[cfg(windows)]
pub fn install_agent_hook_scripts(app_dir: &Path) -> Result<(), String> {
    remove_legacy_hook_inputs(app_dir);
    write_text_file(
        &app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME),
        &normalize_windows_line_endings(AGENT_RUNNING_SCRIPT),
    )?;
    write_text_file(
        &app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME),
        &normalize_windows_line_endings(AGENT_STATUS_SCRIPT),
    )?;
    write_text_file(
        &app_dir.join(AGENT_SESSION_SCRIPT_FILE_NAME),
        &normalize_windows_line_endings(AGENT_SESSION_SCRIPT),
    )?;
    write_text_file(
        &app_dir.join(AGENT_APPROVAL_SCRIPT_FILE_NAME),
        &normalize_windows_line_endings(AGENT_APPROVAL_SCRIPT),
    )
}

#[cfg(not(windows))]
pub fn install_agent_hook_scripts(app_dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    remove_legacy_hook_inputs(app_dir);
    for (name, text) in [
        (AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_RUNNING_SCRIPT),
        (AGENT_STATUS_SCRIPT_FILE_NAME, AGENT_STATUS_SCRIPT),
        (AGENT_SESSION_SCRIPT_FILE_NAME, AGENT_SESSION_SCRIPT),
        (AGENT_APPROVAL_SCRIPT_FILE_NAME, AGENT_APPROVAL_SCRIPT),
    ] {
        let path = app_dir.join(name);
        write_text_file(&path, &text.replace("\r\n", "\n"))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("Failed to make {} runnable: {error}", path.display()))?;
    }
    Ok(())
}

pub fn write_text_file(path: &Path, content: &str) -> Result<(), String> {
    write_with(path, content, fuyu_base::fs_write::replace_file_keeping_mode)
}

pub fn write_private_text_file(path: &Path, content: &str) -> Result<(), String> {
    write_with(path, content, fuyu_base::fs_write::replace_file)
}

fn write_with(path: &Path, content: &str, replace: fn(&Path, &[u8]) -> std::io::Result<()>) -> Result<(), String> {
    if let Ok(target) = fs::read_link(path) {
        return Err(format!(
            "{} is a symlink to {}; the island does not change it. Change that file yourself",
            path.display(),
            target.display()
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Failed to create {}: {error}", parent.display()))?;
    }

    replace(path, content.as_bytes())
        .map_err(|error| format!("Failed to replace {}: {error}", path.display()))
}

pub fn normalize_windows_line_endings(content: &str) -> String {
    content.replace("\r\n", "\n").replace('\n', "\r\n")
}
