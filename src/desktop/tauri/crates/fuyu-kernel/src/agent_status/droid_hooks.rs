use std::path::Path;

use serde_json::{json, Value};

use super::claude_compat;
use super::claude_hooks::{install_claude_code_hook_events, uninstall_nested_json_hooks};
use super::droid::{home, SPEC};
use super::harness::HookEnv;
use super::hooks_state::{hook_entries_state, HookInstallState};
use super::json_config::{read_value, JsonConfig};

const HOOKS_FILE: &str = "hooks.json";
const SETTINGS_FILE: &str = "settings.json";

pub fn hook_entries(env: &HookEnv) -> Vec<(&'static str, Value)> {
    claude_compat::hook_entries(&SPEC, env)
        .into_iter()
        .filter(|(event, _)| *event != "StopFailure")
        .collect()
}

pub fn install(env: &HookEnv) -> Result<(), String> {
    let dir = home(env.home_dir);
    if !dir.is_dir() {
        return Ok(());
    }
    install_into(&dir, hook_entries(env))
}

pub fn install_into(dir: &Path, entries: Vec<(&'static str, Value)>) -> Result<(), String> {
    let (path, nested) = target(dir);
    let mut config = JsonConfig::open(&path, &format!("Droid {}", file_name(&path)))?;
    let root = config.root()?;
    let hooks = if nested {
        let hooks = root.entry("hooks").or_insert_with(|| json!({}));
        if !hooks.is_object() {
            *hooks = json!({});
        }
        hooks.as_object_mut().ok_or_else(|| "Failed to prepare the Droid hooks object.".to_string())?
    } else {
        root
    };
    install_claude_code_hook_events(hooks, entries);
    config.save()
}

pub fn uninstall(env: &HookEnv) -> Result<(), String> {
    uninstall_from(&home(env.home_dir))
}

pub fn uninstall_from(dir: &Path) -> Result<(), String> {
    uninstall_nested_json_hooks(&dir.join(SETTINGS_FILE), "Droid", SETTINGS_FILE)?;
    let Some(mut config) = JsonConfig::open_filled(&dir.join(HOOKS_FILE), &format!("Droid {HOOKS_FILE}"))? else {
        return Ok(());
    };
    install_claude_code_hook_events(config.root()?, Vec::new());
    config.save_or_remove(&json!({}), dir)
}

pub fn check(env: &HookEnv) -> HookInstallState {
    let dir = home(env.home_dir);
    if !dir.is_dir() {
        return HookInstallState::Absent;
    }
    state_in(&dir, &hook_entries(env))
}

pub fn state_in(dir: &Path, entries: &[(&'static str, Value)]) -> HookInstallState {
    let (path, nested) = target(dir);
    let Some(config) = read_value(&path) else {
        return HookInstallState::NotInstalled;
    };
    hook_entries_state(if nested { &config["hooks"] } else { &config }, entries)
}

fn target(dir: &Path) -> (std::path::PathBuf, bool) {
    let hooks = dir.join(HOOKS_FILE);
    if hooks.exists() {
        (hooks, false)
    } else {
        (dir.join(SETTINGS_FILE), true)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}
