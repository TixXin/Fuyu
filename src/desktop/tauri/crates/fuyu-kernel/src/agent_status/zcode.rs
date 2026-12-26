use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::claude_hooks::{command_hook_entry, install_claude_code_hook_events, turn_hook_entries, APPROVAL_HOOK_TIMEOUT_SECONDS};
use super::codex_hooks::{agent_running_command_with, agent_status_command};
use super::harness::{Harness, HookEnv, Hooks, StatusLight};
use super::hook_shell::HookShell;
use super::hooks_state::{hook_entries_state, HookInstallState};
use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
use super::opencode;
use super::sessions::{session_phase, AgentSessionSummary};
use super::json_config::{read_value, JsonConfig};
use super::uninstall::remove_file_if_exists;
use super::{is_island_hook_text, write_text_file, AGENT_APPROVAL_SCRIPT_FILE_NAME, AGENT_RUNNING_NOTIFICATION_ARG};

pub const PROVIDER: &str = "zcode";
pub const APP: &str = "zcode";
const LABEL: &str = "ZCode";
const HOME: &str = ".zcode";
const DB_ENV: &str = "ZCODE_SESSION_DB_PATH";
pub const SWITCH_FILE_NAME: &str = "agent-zcode-hooks-enabled.json";

pub const HARNESS: Harness = Harness {
    id: PROVIDER,
    hooks: Some(Hooks { install: install_hooks, check: hooks_state, uninstall: uninstall_hooks }),
    status_light: Some(StatusLight {
        running_marker: "agent-zcode-running.flag",
        running_hold: "agent-zcode-running-hold.flag",
        saved_inputs: &[],
    }),
    sessions: Some(|roots, now, window_ms| match roots.local_app_dir {
        Some(_) => sessions(&database_path(roots.home_dir, super::config_dirs::process_env), now, window_ms),
        None => Vec::new(),
    }),
    remote: None,
};

fn home(home_dir: &Path) -> PathBuf {
    super::config_dirs::override_for(PROVIDER).unwrap_or_else(|| home_dir.join(HOME))
}

pub fn prompt_files(home_dir: &Path) -> Vec<PathBuf> {
    vec![home(home_dir).join("AGENTS.md")]
}

fn lives_here(home_dir: &Path) -> bool {
    home(home_dir).is_dir()
}

fn config_path(home_dir: &Path) -> PathBuf {
    home(home_dir).join("cli").join("config.json")
}

fn switch_path(env: &HookEnv) -> PathBuf {
    env.running_script.with_file_name(SWITCH_FILE_NAME)
}

fn database_path(home_dir: &Path, env: impl Fn(&str) -> Option<std::ffi::OsString>) -> PathBuf {
    if let Some(custom) = super::config_dirs::override_for(PROVIDER) {
        let cli_db = custom.join("cli").join("db").join("db.sqlite");
        return if cli_db.is_file() { cli_db } else { custom.join("db.sqlite") };
    }
    env(DB_ENV)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home_dir.join(HOME).join("cli").join("db").join("db.sqlite"))
}

pub fn hook_entries(env: &HookEnv) -> Vec<(&'static str, Value)> {
    let approval_script = env.status_script.with_file_name(AGENT_APPROVAL_SCRIPT_FILE_NAME);
    let mut entries = turn_hook_entries(HookShell::Cmd, env.running_script, env.status_script, PROVIDER);
    entries.push((
        "PermissionRequest",
        command_hook_entry(agent_running_command_with(env.running_script, PROVIDER, AGENT_RUNNING_NOTIFICATION_ARG), 5),
    ));
    entries.push((
        "PermissionRequest",
        command_hook_entry(agent_status_command(&approval_script, PROVIDER, "permission"), APPROVAL_HOOK_TIMEOUT_SECONDS),
    ));
    let mut question = command_hook_entry(agent_status_command(&approval_script, PROVIDER, "question"), APPROVAL_HOOK_TIMEOUT_SECONDS);
    question["matcher"] = json!("AskUserQuestion");
    entries.push(("PreToolUse", question));
    entries
}

fn hooks_state(env: &HookEnv) -> HookInstallState {
    if !lives_here(env.home_dir) {
        return HookInstallState::Absent;
    }
    let Some(config) = read_value(&config_path(env.home_dir)) else {
        return HookInstallState::NotInstalled;
    };
    match hook_entries_state(&config["hooks"]["events"], &hook_entries(env)) {
        HookInstallState::Current if config["hooks"]["enabled"] != Value::Bool(true) => HookInstallState::Outdated,
        state => state,
    }
}

fn install_hooks(env: &HookEnv) -> Result<(), String> {
    if !lives_here(env.home_dir) {
        return Ok(());
    }
    let path = config_path(env.home_dir);
    let mut config = JsonConfig::open(&path, &format!("{LABEL} config.json"))?;
    let root = config.root()?;
    let unprepared = || format!("Failed to prepare {LABEL} hooks object.");
    let hooks = object_entry(root, "hooks").ok_or_else(unprepared)?;
    let before = hooks.insert("enabled".to_string(), Value::Bool(true)).unwrap_or_default();
    if before != Value::Bool(true) || !is_island_hook_text(&hooks.get("events").map(Value::to_string).unwrap_or_default()) {
        write_text_file(&switch_path(env), &before.to_string())?;
    }
    let events = object_entry(hooks, "events").ok_or_else(unprepared)?;
    install_claude_code_hook_events(events, hook_entries(env));
    config.save()
}

pub fn uninstall_hooks(env: &HookEnv) -> Result<(), String> {
    let switch = switch_path(env);
    remove_from_config(env, read_value(&switch))?;
    remove_file_if_exists(&switch)
}

fn remove_from_config(env: &HookEnv, switch: Option<Value>) -> Result<(), String> {
    let Some(mut config) = JsonConfig::open_filled(&config_path(env.home_dir), &format!("{LABEL} config.json"))? else {
        return Ok(());
    };
    let original = config.value.clone();
    let root = config.root()?;
    if let Some(Value::Object(hooks)) = root.get_mut("hooks") {
        if let Some(Value::Object(events)) = hooks.get_mut("events") {
            install_claude_code_hook_events(events, Vec::new());
        }
    }
    if Some(&*root) == original.as_object() {
        return Ok(());
    }
    if let Some(Value::Object(hooks)) = root.get_mut("hooks") {
        if hooks.get("events").and_then(Value::as_object).is_some_and(Map::is_empty) {
            hooks.remove("events");
        }
        if hooks.get("enabled") == Some(&Value::Bool(true)) {
            match &switch {
                Some(Value::Null) => {
                    hooks.remove("enabled");
                }
                Some(before) => {
                    hooks.insert("enabled".to_string(), before.clone());
                }
                None if hooks.len() == 1 => hooks.clear(),
                None => {}
            }
        }
        if hooks.is_empty() {
            root.remove("hooks");
        }
    }
    config.save_or_remove(&json!({}), &home(env.home_dir))
}

fn object_entry<'a>(parent: &'a mut Map<String, Value>, key: &str) -> Option<&'a mut Map<String, Value>> {
    let value = parent.entry(key).or_insert_with(|| json!({}));
    if !value.is_object() {
        *value = json!({});
    }
    value.as_object_mut()
}

fn sessions(db: &Path, now: i64, window_ms: i64) -> Vec<AgentSessionSummary> {
    opencode::cached_rows(db, now - window_ms)
        .into_iter()
        .map(|row| {
            let mut summary = row.summary;
            summary.provider = PROVIDER;
            summary.phase = session_phase(row.state, now - summary.updated_at, AGENT_RUNNING_STALE_AFTER_MS);
            summary
        })
        .collect()
}

#[cfg(test)]
#[path = "zcode_tests.rs"]
mod tests;
